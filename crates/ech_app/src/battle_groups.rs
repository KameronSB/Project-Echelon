//! Transient, explicit attachment authoring. The existing host remains the sole executor.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use std::collections::{BTreeMap, BTreeSet};

use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
};
use ech_sim::{
    BattleGroupAction, BattleGroupCommandResult, BattleGroupPreview, BattleGroupRequest,
    FormationId, UnitId, UnitRole,
};

use crate::{
    operational_ui::{FormationSelection, InspectorFocus, InspectorState},
    selection::MapSelection,
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
};

const PAGE_SIZE: usize = 5;

#[cfg(debug_assertions)]
#[path = "battle_groups_probe.rs"]
mod probe;

pub(crate) struct BattleGroupsPlugin;
impl Plugin for BattleGroupsPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(debug_assertions)]
        if let Some(directory) = std::env::var_os("ECH_BATTLE_GROUP_CAPTURE_DIR") {
            probe::install(app, directory.into());
        }
        app.init_session_resource::<BattleGroupUi>()
            .add_session_systems(
                PreUpdate,
                edit_fields
                    .after(crate::ui_theme::route_ui_input)
                    .before(crate::clock::AuthoritativeFrameBoundary),
            )
            .add_session_systems(
                Update,
                (
                    open_from_toolbar,
                    interact,
                    observe_outcome,
                    update_inspector_button,
                    scroll_dialog,
                    rebuild_dialog,
                )
                    .chain()
                    .after(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied),
            );
    }
}

#[cfg(test)]
#[path = "battle_groups_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Component, Eq, PartialEq)]
pub(crate) enum Action {
    Manage,
    PreviousHost,
    NextHost,
    EditName,
    EditDuration,
    Roster,
    Candidates,
    Toggle(UnitId),
    PreviousPage,
    NextPage,
    Preview,
    ApproveHandoffs,
    Dissolve,
    Confirm,
    Close,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Field {
    #[default]
    None,
    Name,
    Duration,
}

#[derive(Default, Resource)]
pub(crate) struct BattleGroupUi {
    open: bool,
    hosts: Vec<FormationId>,
    host: Option<FormationId>,
    candidates: Vec<UnitId>,
    host_members: BTreeSet<UnitId>,
    additions: Vec<UnitId>,
    removals: Vec<UnitId>,
    name: String,
    duration: String,
    field: Field,
    preview: Option<BattleGroupPreview>,
    approved: bool,
    dissolving: bool,
    candidate_view: bool,
    page: usize,
    queued: bool,
    outcome_revision: u64,
    feedback: String,
    dirty: bool,
    /// Diagnostic work count: changes only on explicit preview actions.
    preview_runs: u64,
    dialog_rebuilds: u64,
}

#[derive(Component)]
struct Dialog;
#[derive(Component)]
struct DialogViewport;
#[derive(Component)]
struct InspectorButton;

pub(crate) fn selection_unavailable(
    simulation: &SimulationResource,
    selection: &MapSelection,
) -> Option<String> {
    if selection.units().is_empty() {
        return Some("Ctrl-select individual friendly Battalions first.".into());
    }
    let mut faction = None;
    for id in selection.units().iter() {
        let Some(unit) = simulation.unit(id) else {
            return Some(format!("Unit {id} is unavailable."));
        };
        if unit.role() != UnitRole::Battalion || !unit.is_on_map() {
            return Some(
                "Select on-map Battalions only; HQs and whole formations are not loans.".into(),
            );
        }
        if !simulation.can_command_faction(unit.faction())
            || faction.is_some_and(|f| f != unit.faction())
        {
            return Some("All selected Battalions must belong to one friendly faction.".into());
        }
        faction = Some(unit.faction());
    }
    None
}

fn eligible_host(simulation: &SimulationResource, id: FormationId) -> bool {
    let Some(record) = simulation.state().oob().formation(id) else {
        return false;
    };
    record.is_active()
        && record.capabilities().can_execute_operations()
        && simulation.can_command_faction(record.faction())
        && matches!(
            record.kind(),
            ech_sim::FormationKind::Regiment
                | ech_sim::FormationKind::Brigade
                | ech_sim::FormationKind::Division
        )
        && record
            .hq_unit()
            .and_then(|id| simulation.unit(id))
            .is_some_and(|unit| {
                unit.role() == UnitRole::Headquarters
                    && unit.is_on_map()
                    && unit.faction() == record.faction()
            })
}

/// Open an exact, reviewed temporary attachment or return from a hierarchy gesture.
/// Existing organic membership never becomes a group-owned loan.
pub(crate) fn open_direct_loan(
    world: &mut World,
    host: FormationId,
    selected: &[UnitId],
) -> Result<(), String> {
    let simulation = world.resource::<SimulationResource>();
    let state = simulation.state();
    let selection = world.resource::<MapSelection>();
    if !selection.units().iter().eq(selected.iter().copied()) {
        return Err("Battalion selection changed. Choose the host again.".into());
    }
    if let Some(reason) = selection_unavailable(simulation, selection) {
        return Err(reason);
    }
    let country = simulation
        .strategic_country()
        .ok_or("Choose a controlled country.")?;
    if !eligible_host(simulation, host) || state.command_formation_country(host) != Some(country) {
        return Err(
            "Choose a friendly Regiment, Brigade or Division with its own eligible physical HQ."
                .into(),
        );
    }
    let all_owned = selected
        .iter()
        .all(|&id| state.unit_country(id) == Some(country));
    if !all_owned {
        return Err("Every selected Battalion must belong to your controlled country.".into());
    }
    let host_members = state.effective_operational_manoeuvre_battalion_ids(host);
    let returning = state.battle_group_for_host(host).is_some_and(|group| {
        selected
            .iter()
            .all(|id| group.loans.iter().any(|loan| loan.unit_id == *id))
    });
    if !returning && selected.iter().any(|id| host_members.contains(id)) {
        return Err("The selection includes current host members. Select new Battalions or select only this host's temporary loans to review a return.".into());
    }
    let selected = selected.to_vec();
    crate::command_tray::close(world);
    world.resource_scope(|world, mut ui: Mut<BattleGroupUi>| {
        let simulation = world.resource::<SimulationResource>();
        if returning {
            ui.open(simulation, Vec::new(), Some(host));
            ui.removals = selected;
            ui.rebuild_preview(simulation);
        } else {
            ui.open(simulation, selected, Some(host));
        }
    });
    Ok(())
}

impl BattleGroupUi {
    /// Guides follow the displayed preview instead of repeating a no-op edit.
    pub(crate) fn reviewing_dissolution(&self) -> bool {
        self.open && self.dissolving && self.preview.is_some()
    }

    /// Inspect the rendered review without validating again or changing draft state.
    #[cfg(debug_assertions)]
    pub(crate) fn probe_review(&self) -> (Option<FormationId>, Option<&BattleGroupPreview>, &str) {
        (self.host, self.preview.as_ref(), &self.feedback)
    }

    pub(crate) const fn blocks_simulation(&self) -> bool {
        self.open
    }

    fn open(
        &mut self,
        simulation: &SimulationResource,
        selected: Vec<UnitId>,
        preferred: Option<FormationId>,
    ) {
        *self = Self::default();
        self.open = true;
        let faction = selected
            .first()
            .and_then(|id| simulation.unit(*id))
            .map(ech_sim::Unit::faction)
            .or_else(|| {
                preferred
                    .and_then(|id| simulation.state().oob().formation(id))
                    .map(ech_sim::FormationRecord::faction)
            });
        self.hosts = simulation
            .state()
            .oob()
            .formations()
            .filter(|record| {
                eligible_host(simulation, record.id())
                    && faction.is_none_or(|f| f == record.faction())
            })
            .map(ech_sim::FormationRecord::id)
            .collect();
        self.host = preferred
            .filter(|id| self.hosts.contains(id))
            .or_else(|| self.hosts.first().copied());
        self.additions = selected;
        self.choose_host(simulation);
    }

    fn choose_host(&mut self, simulation: &SimulationResource) {
        self.removals.clear();
        self.dissolving = false;
        self.preview = None;
        self.approved = false;
        self.page = 0;
        self.field = Field::None;
        self.dirty = true;
        let Some(host) = self.host else {
            self.feedback =
                "No eligible friendly Regiment, Brigade or Division has its own physical HQ."
                    .into();
            return;
        };
        let record = simulation.state().oob().formation(host);
        self.host_members = simulation
            .state()
            .effective_operational_manoeuvre_battalion_ids(host)
            .into_iter()
            .collect();
        self.name = simulation.state().battle_group_for_host(host).map_or_else(
            || "Temporary battle group".into(),
            |group| group.name.clone(),
        );
        self.candidates = simulation
            .state()
            .units()
            .filter(|unit| {
                unit.role() == UnitRole::Battalion
                    && unit.is_on_map()
                    && record.is_some_and(|r| r.faction() == unit.faction())
            })
            .map(ech_sim::Unit::id)
            .collect();
        self.feedback = "Choose host, name and optional duration in simulation ticks, then Preview. Existing operations never silently admit new loans.".into();
        self.rebuild_preview(simulation);
    }

    fn request(&self, simulation: &SimulationResource) -> Result<BattleGroupRequest, String> {
        let host = self.host.ok_or("Choose an eligible host.")?;
        let record = simulation
            .state()
            .oob()
            .formation(host)
            .ok_or("Host is unavailable.")?;
        // Host members already appear in the preview. Existing attachments
        // must never become group-owned loans merely because they were selected.
        let existing_members = simulation
            .state()
            .effective_operational_manoeuvre_battalion_ids(host)
            .into_iter()
            .collect::<BTreeSet<_>>();
        let additions = self
            .additions
            .iter()
            .copied()
            .filter(|id| !existing_members.contains(id))
            .collect();
        let action = if let Some(group) = simulation.state().battle_group_for_host(host) {
            if self.dissolving {
                BattleGroupAction::Dissolve { group_id: group.id }
            } else {
                BattleGroupAction::Update {
                    group_id: group.id,
                    name: Some(self.name.clone()),
                    add_units: additions,
                    remove_units: self.removals.clone(),
                }
            }
        } else {
            if self.dissolving {
                return Err("This group has already ended. Close the dialog.".into());
            }
            let duration_ticks =
                if self.duration.trim().is_empty() {
                    None
                } else {
                    Some(self.duration.parse::<u64>().map_err(
                        |_| "Duration must be a positive whole number of simulation ticks.",
                    )?)
                };
            BattleGroupAction::Create {
                host,
                name: self.name.clone(),
                loan_units: additions,
                duration_ticks,
            }
        };
        Ok(BattleGroupRequest {
            issuing_faction: record.faction(),
            action,
        })
    }

    fn rebuild_preview(&mut self, simulation: &SimulationResource) {
        self.preview_runs += 1;
        self.approved = false;
        self.preview = None;
        self.dirty = true;
        let result = self.request(simulation).and_then(|request| {
            simulation
                .state()
                .preview_battle_group(&request)
                .map_err(|reason| reason.to_string())
        });
        match result {
            Ok(preview) => {
                self.feedback = if preview.required_handoffs.is_empty() {
                    "Preview ready. Confirm changes membership only. Use the host's existing Hold / Capture / Reposition controls for orders.".into()
                } else {
                    "Review every affected plan below. Explicit approval is required before Confirm; cancelling a plan does not restore earlier routes.".into()
                };
                self.preview = Some(preview);
            }
            Err(reason) => {
                self.feedback =
                    format!("Cannot preview: {reason}. No membership or orders changed.")
            }
        }
    }

    fn changed(&mut self) {
        self.preview = None;
        self.approved = false;
        self.dirty = true;
        self.feedback = "Draft changed. Preview again before confirming.".into();
    }
}

pub(crate) fn spawn_inspector_control(
    panel: &mut ChildSpawnerCommands,
    theme: &crate::ui_theme::OperationalUiTheme,
) {
    panel
        .spawn((
            Button,
            Action::Manage,
            InspectorButton,
            crate::ui_theme::UiButtonEnabled(true),
            Node {
                position_type: PositionType::Absolute,
                left: px(10.),
                bottom: px(5.),
                height: px(26.),
                padding: UiRect::axes(px(8.), px(3.)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_child((
            Text::new("Manage battle group"),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(theme.text),
        ));
}

fn update_inspector_button(
    simulation: Res<SimulationResource>,
    formations: Res<FormationSelection>,
    inspector: Res<InspectorState>,
    visibility: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    mut buttons: Query<&mut Node, With<InspectorButton>>,
    mut ui: ResMut<BattleGroupUi>,
    toolbar: Option<Res<crate::toolbar::ToolbarState>>,
) {
    if ui.open
        && ui
            .host
            .and_then(|host| simulation.state().oob().formation(host))
            .is_some_and(|record| {
                visibility
                    .as_deref()
                    .is_some_and(|policy| !policy.permits(record.faction()))
            })
    {
        ui.open = false;
        ui.dirty = true;
    }
    let show =
        inspector.focus() == InspectorFocus::Formation
            && toolbar.as_deref().is_none_or(|toolbar| {
                toolbar.context() == crate::toolbar::ToolbarContext::FormationSelection
            })
            && formations.selected().is_some_and(|host| {
                eligible_host(&simulation, host)
                    && simulation.state().oob().formation(host).is_some_and(|f| {
                        visibility.as_deref().is_none_or(|v| v.permits(f.faction()))
                    })
            });
    for mut node in &mut buttons {
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

fn open_from_toolbar(
    interactions: Query<(&Interaction, &crate::toolbar::ToolbarAction), Changed<Interaction>>,
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    mut ui: ResMut<BattleGroupUi>,
    visibility: Option<Res<crate::combat::CombatVisibilityPolicy>>,
) {
    if interactions.iter().any(|(interaction, action)| {
        *interaction == Interaction::Pressed
            && *action == crate::toolbar::ToolbarAction::CreateBattleGroup
    }) && selection_unavailable(&simulation, &selection).is_none()
        && selection.units().iter().all(|id| {
            simulation.unit(id).is_some_and(|unit| {
                visibility
                    .as_deref()
                    .is_none_or(|policy| policy.permits(unit.faction()))
            })
        })
    {
        ui.open(&simulation, selection.units().iter().collect(), None);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn interact(
    interactions: Query<
        (&Interaction, &Action, &crate::ui_theme::UiButtonEnabled),
        Changed<Interaction>,
    >,
    simulation: Res<SimulationResource>,
    mut formations: ResMut<FormationSelection>,
    mut inspector: ResMut<InspectorState>,
    mut selection: ResMut<MapSelection>,
    mut ui: ResMut<BattleGroupUi>,
    mut queue: ResMut<CommandQueue>,
    outcome: Res<CommandOutcome>,
    mut capture: Option<ResMut<crate::ui_theme::UiInputCapture>>,
    visibility: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    toolbar: Option<Res<crate::toolbar::ToolbarState>>,
) {
    for (interaction, action, enabled) in &interactions {
        if *interaction != Interaction::Pressed || !enabled.0 || ui.queued {
            continue;
        }
        if *action == Action::Manage {
            if inspector.focus() == InspectorFocus::Formation
                && toolbar.as_deref().is_none_or(|toolbar| {
                    toolbar.context() == crate::toolbar::ToolbarContext::FormationSelection
                })
                && let Some(host) = formations.selected()
                && eligible_host(&simulation, host)
                && simulation
                    .state()
                    .oob()
                    .formation(host)
                    .is_some_and(|f| visibility.as_deref().is_none_or(|v| v.permits(f.faction())))
            {
                ui.open(&simulation, Vec::new(), Some(host));
            }
            continue;
        }
        if !ui.open {
            continue;
        }
        match *action {
            Action::Manage => {}
            Action::Close => {
                ui.open = false;
                ui.dirty = true;
            }
            Action::EditName => {
                ui.field = Field::Name;
                ui.dirty = true;
            }
            Action::EditDuration => {
                ui.field = Field::Duration;
                ui.dirty = true;
            }
            Action::PreviousHost | Action::NextHost => {
                if !ui.hosts.is_empty() {
                    let current = ui
                        .host
                        .and_then(|id| ui.hosts.iter().position(|candidate| *candidate == id))
                        .unwrap_or(0);
                    let index = if *action == Action::NextHost {
                        (current + 1) % ui.hosts.len()
                    } else {
                        (current + ui.hosts.len() - 1) % ui.hosts.len()
                    };
                    ui.host = ui.hosts.get(index).copied();
                    ui.choose_host(&simulation);
                }
            }
            Action::Candidates | Action::Roster => {
                ui.candidate_view = *action == Action::Candidates;
                ui.page = 0;
                ui.dirty = true;
            }
            Action::PreviousPage => {
                ui.page = ui.page.saturating_sub(1);
                ui.dirty = true;
            }
            Action::NextPage => {
                ui.page += 1;
                ui.dirty = true;
            }
            Action::Toggle(id) => {
                let owned = ui
                    .host
                    .and_then(|host| simulation.state().battle_group_for_host(host))
                    .is_some_and(|group| group.loans.iter().any(|loan| loan.unit_id == id));
                let values = if owned {
                    &mut ui.removals
                } else {
                    &mut ui.additions
                };
                if values.contains(&id) {
                    values.retain(|other| *other != id);
                } else {
                    values.push(id);
                    values.sort();
                }
                ui.changed();
            }
            Action::Preview => ui.rebuild_preview(&simulation),
            Action::ApproveHandoffs => {
                ui.approved = !ui.approved;
                ui.dirty = true;
            }
            Action::Dissolve => {
                ui.dissolving = true;
                ui.rebuild_preview(&simulation);
            }
            Action::Confirm => {
                if let Some(preview) = ui.preview.clone()
                    && (preview.required_handoffs.is_empty() || ui.approved)
                {
                    let command = ech_sim::GameCommand::ApplyBattleGroup {
                        approved_handoffs: if ui.approved {
                            preview.required_handoffs.clone()
                        } else {
                            Vec::new()
                        },
                        preview: Box::new(preview),
                    };
                    if simulation.permits_command(&command)
                        && ui
                            .host
                            .and_then(|host| simulation.state().oob().formation(host))
                            .is_some_and(|record| {
                                visibility
                                    .as_deref()
                                    .is_none_or(|policy| policy.permits(record.faction()))
                            })
                    {
                        queue.push(command);
                        ui.queued = true;
                        ui.outcome_revision = outcome.battle_group_revision;
                        ui.feedback =
                            "Queued for authoritative validation. Wait for acceptance.".into();
                        ui.dirty = true;
                        if let Some(host) = ui.host {
                            formations.select(host);
                            inspector.focus_formation();
                            selection.clear_units();
                        }
                    } else {
                        ui.feedback = "This host is outside your command authority.".into();
                        ui.dirty = true;
                    }
                }
            }
        }
        if let Some(capture) = capture.as_deref_mut() {
            capture.capture_pointer();
        }
    }
}

fn edit_fields(
    mut events: MessageReader<KeyboardInput>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut ui: ResMut<BattleGroupUi>,
    mut capture: Option<ResMut<crate::ui_theme::UiInputCapture>>,
) {
    if !ui.open {
        events.clear();
        return;
    }
    if let Some(capture) = capture.as_deref_mut() {
        capture.capture_pointer();
    }
    if keys.just_pressed(KeyCode::Escape) {
        ui.open = false;
        ui.dirty = true;
    }
    for event in events
        .read()
        .filter(|event| event.state == ButtonState::Pressed)
    {
        let numeric = ui.field == Field::Duration;
        let value = match ui.field {
            Field::Name => &mut ui.name,
            Field::Duration => &mut ui.duration,
            Field::None => continue,
        };
        if event.key_code == KeyCode::Backspace {
            value.pop();
        } else if let Some(text) = &event.text {
            for character in text
                .chars()
                .filter(|c| !c.is_control() && (!numeric || c.is_ascii_digit()))
            {
                if value.len() + character.len_utf8() <= ech_sim::MAX_BATTLE_GROUP_NAME_BYTES {
                    value.push(character);
                }
            }
        }
        ui.changed();
    }
    keys.reset_all();
}

fn observe_outcome(
    outcome: Res<CommandOutcome>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<BattleGroupUi>,
) {
    if !ui.queued || ui.outcome_revision == outcome.battle_group_revision {
        return;
    }
    ui.queued = false;
    ui.outcome_revision = outcome.battle_group_revision;
    ui.dirty = true;
    match &outcome.battle_group_result {
        Some(Ok(
            BattleGroupCommandResult::Created { .. } | BattleGroupCommandResult::Updated { .. },
        )) => {
            ui.additions.clear();
            ui.removals.clear();
            ui.choose_host(&simulation);
            ui.feedback = "Accepted. Inspect the full host roster below; close to use its existing commands. Newly attached members need explicit admission to an existing operation.".into();
        }
        Some(Ok(BattleGroupCommandResult::Dissolved { .. })) => {
            ui.preview = None;
            ui.feedback = "Dissolved. The host and organic members remain. Current parentage and later manual orders are preserved.".into();
        }
        Some(result) => {
            ui.preview = None;
            ui.feedback =
                format!("Rejected without mutation: {result:?}. Refresh Preview before retrying.");
        }
        None => {}
    }
}

fn button(
    parent: &mut ChildSpawnerCommands,
    action: Action,
    label: String,
    enabled: bool,
    theme: &crate::ui_theme::OperationalUiTheme,
) {
    parent
        .spawn((
            Button,
            action,
            crate::ui_theme::UiButtonEnabled(enabled),
            Node {
                min_height: px(27.),
                padding: UiRect::axes(px(8.), px(4.)),
                ..default()
            },
            BackgroundColor(if enabled {
                theme.button_normal
            } else {
                Color::srgb(0.13, 0.14, 0.16)
            }),
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(if enabled {
                theme.text
            } else {
                Color::srgb(0.5, 0.5, 0.5)
            }),
        ));
}

fn scroll_dialog(
    ui: Res<BattleGroupUi>,
    wheel: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    mut panels: Query<(&ComputedNode, &mut ScrollPosition), With<DialogViewport>>,
) {
    if !ui.open {
        return;
    }
    let delta = wheel.as_deref().map_or(0., |wheel| wheel.delta.y * 28.);
    for (node, mut scroll) in &mut panels {
        let maximum =
            ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.);
        let next = (scroll.y - delta).clamp(0., maximum);
        if scroll.y != next {
            scroll.y = next;
        }
    }
}

fn rebuild_dialog(
    mut commands: Commands,
    mut ui: ResMut<BattleGroupUi>,
    simulation: Res<SimulationResource>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    roots: Query<Entity, With<Dialog>>,
) {
    if !ui.dirty {
        return;
    }
    ui.dirty = false;
    ui.dialog_rebuilds += 1;
    for entity in &roots {
        commands.entity(entity).despawn();
    }
    if !ui.open {
        return;
    }
    let state = simulation.state();
    let existing = ui.host.and_then(|host| state.battle_group_for_host(host));
    let host_name = ui
        .host
        .and_then(|host| state.oob().formation(host))
        .map_or("Unavailable", ech_sim::FormationRecord::technical_label);
    let mut description = format!(
        "TEMPORARY BATTLE GROUP\nHost: {host_name}\nTime is paused during review; close resumes the previous clock setting.\n{}",
        ui.feedback
    );
    if let Some(group) = existing {
        description.push_str(&format!(
            "\nGroup {} | {} owned loans | expires {}",
            group.id.value(),
            group.loans.len(),
            group.expires_at.map_or_else(
                || "only on dissolve".into(),
                |tick| format!("at tick {}", tick.value())
            )
        ));
        if group.return_unresolved {
            description.push_str(
                "\nReturn unresolved; ownership retained. Retry on the next simulation tick.",
            );
        }
    }
    let rows = if ui.candidate_view {
        ui.candidates.clone()
    } else {
        ui.preview.as_ref().map_or_else(
            || {
                existing.map_or_else(Vec::new, |group| {
                    group.loans.iter().map(|loan| loan.unit_id).collect()
                })
            },
            |preview| preview.roster.iter().map(|member| member.unit_id).collect(),
        )
    };
    if let Some(preview) = &ui.preview {
        let mut sources = BTreeMap::new();
        for member in &preview.roster {
            *sources
                .entry((member.source, member.loan))
                .or_insert(0usize) += 1;
        }
        description.push_str(&format!(
            "\nExact preview: {} physical Battalions (HQs excluded).",
            preview.roster.len()
        ));
        for ((source, loan), count) in sources {
            let name = state.oob().formation(source).map_or(
                "Unavailable source",
                ech_sim::FormationRecord::technical_label,
            );
            description.push_str(&format!(
                "\n{count} from {name}{}",
                if loan {
                    " [loan]"
                } else {
                    " [host / existing attachment]"
                }
            ));
        }
        description.push_str("\nAffected plans requiring hand-off:");
        if preview.required_handoffs.is_empty() {
            description.push_str(" none");
        }
        for handoff in &preview.required_handoffs {
            let detail = match *handoff {
                ech_sim::BattleGroupHandoff::FrontLine(id) => format!(
                    "Delete entire frontline {id}, its objective/defence and owned automatic tasks; preserve later manual orders"
                ),
                ech_sim::BattleGroupHandoff::Relocation(id) => {
                    format!(
                        "Cancel entire relocation {id:?} and its owned tasks; preserve later manual orders"
                    )
                }
                ech_sim::BattleGroupHandoff::ReserveFormation { owner, formation } => {
                    format!("Release reserve designation {formation} (owner {owner})")
                }
            };
            description.push_str(&format!("\n{detail}"));
        }
    }
    ui.page = ui.page.min(rows.len().saturating_sub(1) / PAGE_SIZE);
    let enabled = !ui.queued;
    commands
        .spawn((
            Dialog,
            Name::new("Temporary battle group dialog"),
            crate::ui_theme::UiPointerSurface,
            crate::ui_theme::UiKeyboardSurface,
            GlobalZIndex(100),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.82)),
        ))
        .with_children(|root| {
            root.spawn((
                DialogViewport,
                Node {
                    width: px(650.),
                    max_width: percent(95.),
                    max_height: percent(94.),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(px(12.)),
                    row_gap: px(6.),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollPosition::default(),
                BackgroundColor(theme.panel_background),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(description),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(theme.text),
                    Node {
                        flex_shrink: 0.,
                        ..default()
                    },
                ));
                panel
                    .spawn(Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(5.),
                        row_gap: px(4.),
                        flex_shrink: 0.,
                        ..default()
                    })
                    .with_children(|row| {
                        button(row, Action::PreviousHost, "< Host".into(), enabled, &theme);
                        button(row, Action::NextHost, "Host >".into(), enabled, &theme);
                        button(
                            row,
                            Action::EditName,
                            format!(
                                "Name{}: {}",
                                if ui.field == Field::Name {
                                    " (typing)"
                                } else {
                                    ""
                                },
                                ui.name
                            ),
                            enabled,
                            &theme,
                        );
                        button(
                            row,
                            Action::EditDuration,
                            if existing.is_some() {
                                "Expiry fixed at creation".into()
                            } else {
                                format!(
                                    "Ticks{}: {}",
                                    if ui.field == Field::Duration {
                                        " (typing)"
                                    } else {
                                        ""
                                    },
                                    if ui.duration.is_empty() {
                                        "no expiry"
                                    } else {
                                        &ui.duration
                                    }
                                )
                            },
                            enabled && existing.is_none(),
                            &theme,
                        );
                        button(row, Action::Roster, "Roster".into(), enabled, &theme);
                        button(
                            row,
                            Action::Candidates,
                            "Add Battalions".into(),
                            enabled,
                            &theme,
                        );
                    });
                for id in rows.iter().skip(ui.page * PAGE_SIZE).take(PAGE_SIZE) {
                    let label = state
                        .unit(*id)
                        .map_or("Unavailable", ech_sim::Unit::technical_label);
                    let owned = existing
                        .is_some_and(|group| group.loans.iter().any(|loan| loan.unit_id == *id));
                    let source = state
                        .oob()
                        .battalion_formation_for_unit(*id)
                        .and_then(|f| f.administrative_parent())
                        .and_then(|id| state.oob().formation(id))
                        .map_or("Unknown parent", ech_sim::FormationRecord::technical_label);
                    let operation = if ui.removals.contains(id) {
                        "UNDO REMOVE"
                    } else if owned {
                        "Remove loan"
                    } else if ui.additions.contains(id) {
                        "UNDO ADD"
                    } else {
                        "Add loan"
                    };
                    let host_member = ui.host_members.contains(id) && !owned;
                    button(
                        panel,
                        Action::Toggle(*id),
                        format!(
                            "{label} [{id}] / admin: {source} | {}",
                            if host_member {
                                "host member"
                            } else {
                                operation
                            }
                        ),
                        enabled && !host_member,
                        &theme,
                    );
                }
                panel
                    .spawn(Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(5.),
                        row_gap: px(4.),
                        flex_shrink: 0.,
                        ..default()
                    })
                    .with_children(|row| {
                        button(
                            row,
                            Action::PreviousPage,
                            "< Page".into(),
                            enabled && ui.page > 0,
                            &theme,
                        );
                        button(
                            row,
                            Action::NextPage,
                            format!("Page {} >", ui.page + 1),
                            enabled && (ui.page + 1) * PAGE_SIZE < rows.len(),
                            &theme,
                        );
                        button(
                            row,
                            Action::Preview,
                            "Preview / refresh".into(),
                            enabled,
                            &theme,
                        );
                        button(
                            row,
                            Action::Dissolve,
                            "Preview dissolve".into(),
                            enabled && existing.is_some(),
                            &theme,
                        );
                        if ui
                            .preview
                            .as_ref()
                            .is_some_and(|p| !p.required_handoffs.is_empty())
                        {
                            button(
                                row,
                                Action::ApproveHandoffs,
                                format!(
                                    "{} Approve listed hand-offs",
                                    if ui.approved { "[x]" } else { "[ ]" }
                                ),
                                enabled,
                                &theme,
                            );
                        }
                        button(
                            row,
                            Action::Confirm,
                            if ui.dissolving {
                                "Confirm dissolve"
                            } else {
                                "Confirm"
                            }
                            .into(),
                            enabled
                                && ui
                                    .preview
                                    .as_ref()
                                    .is_some_and(|p| p.required_handoffs.is_empty() || ui.approved),
                            &theme,
                        );
                        button(row, Action::Close, "Close".into(), enabled, &theme);
                    });
            });
        });
}
