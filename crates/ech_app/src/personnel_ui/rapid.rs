//! Fast reporting changes use the same country command and paged handoff review as Organise.
use super::*;
use crate::{
    hierarchy_input::{HierarchySources, gesture},
    selection::{CameraGestureMotion, CounterOverlapState, selection_cancel_key},
    toolbar::ActiveMapTool,
    units::micro_stacks::MicroCounterHover,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Destination {
    Portrait(gesture::Target),
    Headquarters(UnitId, FormationId),
    Overlap(Vec<(UnitId, FormationId)>),
    Front(ech_sim::FrontLineOrderId, u64, u64),
}

struct Press {
    stamp: gesture::Stamp,
    point: Vec2,
    target: Destination,
    sources: HierarchySources,
}

#[derive(Default, Resource)]
pub(super) struct Pending(Option<Press>);

const OVERLAP_PAGE_SIZE: usize = 6;

#[derive(Clone)]
struct OverlapSelection {
    country: CountryId,
    membership: u64,
    structure: u64,
    sources: HierarchySources,
    choices: Vec<(UnitId, FormationId)>,
    page: usize,
}

#[derive(Default, Resource)]
pub(super) struct OverlapChooser {
    selection: Option<OverlapSelection>,
    dirty: bool,
}

#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
pub(crate) enum TransferChoice {
    Target(FormationId),
    Previous,
    Next,
    Cancel,
}

#[derive(Component)]
pub(super) struct TransferChoicePanel;

#[derive(Component)]
pub(super) struct TransferChoiceViewport;

pub(super) fn scroll_overlap(
    chooser: Res<OverlapChooser>,
    wheel: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    mut panels: Query<(&ComputedNode, &mut ScrollPosition), With<TransferChoiceViewport>>,
) {
    if chooser.selection.is_none() {
        return;
    }
    let Some(wheel) = wheel else {
        return;
    };
    if wheel.delta.y == 0. {
        return;
    }
    for (node, mut scroll) in &mut panels {
        let limit = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.);
        scroll.y = (scroll.y - wheel.delta.y * 24.).clamp(0., limit);
    }
}

pub(crate) fn overlap_open(world: &World) -> bool {
    world
        .get_resource::<OverlapChooser>()
        .is_some_and(|chooser| chooser.selection.is_some())
}

#[cfg(any(debug_assertions, test))]
pub(crate) fn overlap_targets(world: &World) -> Vec<FormationId> {
    world
        .resource::<OverlapChooser>()
        .selection
        .as_ref()
        .map_or_else(Vec::new, |selection| {
            selection.choices.iter().map(|(_, id)| *id).collect()
        })
}

fn open_overlap(
    world: &mut World,
    sources: HierarchySources,
    mut choices: Vec<(UnitId, FormationId)>,
) {
    let sim = world.resource::<SimulationResource>();
    let Some(country) = sim.strategic_country() else {
        return;
    };
    choices.sort_unstable_by_key(|(unit, formation)| (*formation, *unit));
    choices.dedup_by_key(|(_, formation)| *formation);
    let selection = OverlapSelection {
        country,
        membership: sim.state().operational_membership_revision(),
        structure: sim.state().oob_structure_revision(),
        sources,
        choices,
        page: 0,
    };
    let mut chooser = world.resource_mut::<OverlapChooser>();
    chooser.selection = Some(selection);
    chooser.dirty = true;
}

pub(super) fn cancel_overlap(world: &mut World) {
    let mut chooser = world.resource_mut::<OverlapChooser>();
    chooser.selection = None;
    chooser.dirty = true;
}

fn choose_overlap(world: &mut World, action: TransferChoice) {
    let Some(selection) = world.resource::<OverlapChooser>().selection.clone() else {
        return;
    };
    let sim = world.resource::<SimulationResource>();
    if sim.strategic_country() != Some(selection.country)
        || sim.state().operational_membership_revision() != selection.membership
        || sim.state().oob_structure_revision() != selection.structure
        || HierarchySources::capture(world.resource(), world.resource()) != selection.sources
    {
        cancel_overlap(world);
        manager::notify(
            world,
            "Selection or hierarchy changed. Choose the destination again.",
        );
        return;
    }
    match action {
        TransferChoice::Cancel => cancel_overlap(world),
        TransferChoice::Previous | TransferChoice::Next => {
            let mut chooser = world.resource_mut::<OverlapChooser>();
            if let Some(selection) = &mut chooser.selection {
                selection.page = if action == TransferChoice::Next {
                    (selection.page + 1)
                        .min(selection.choices.len().saturating_sub(1) / OVERLAP_PAGE_SIZE)
                } else {
                    selection.page.saturating_sub(1)
                };
            }
            chooser.dirty = true;
        }
        TransferChoice::Target(id) => {
            // Only the shown page is actionable, even if retained UI geometry
            // from an earlier frame still reports an interaction.
            let valid = selection
                .choices
                .iter()
                .skip(selection.page * OVERLAP_PAGE_SIZE)
                .take(OVERLAP_PAGE_SIZE)
                .any(|&(unit, formation)| {
                    formation == id
                        && crate::selection::formation_for_hq(sim, unit) == Some(id)
                        && sim.unit(unit).is_some_and(|unit| {
                            unit.is_on_map()
                                && sim
                                    .state()
                                    .occupants_at(unit.position())
                                    .contains(&unit.id())
                                && world
                                    .get_resource::<crate::combat::CombatVisibilityPolicy>()
                                    .is_none_or(|policy| policy.permits(unit.faction()))
                        })
                });
            cancel_overlap(world);
            if valid {
                request(world, Some(id));
            } else {
                manager::notify(world, "HQ unavailable. Choose the destination again.");
            }
        }
    }
}

pub(super) fn overlap_input(
    mut commands: Commands,
    chooser: Res<OverlapChooser>,
    buttons: Query<(&TransferChoice, &Interaction), Changed<Interaction>>,
) {
    if chooser.selection.is_some()
        && let Some(action) = buttons.iter().find_map(|(action, interaction)| {
            (*interaction == Interaction::Pressed).then_some(*action)
        })
    {
        commands.queue(move |world: &mut World| choose_overlap(world, action));
    }
}

fn choice_button(
    parent: &mut ChildSpawnerCommands,
    action: TransferChoice,
    text: String,
    theme: &OperationalUiTheme,
) {
    parent
        .spawn((
            Button,
            action,
            UiButtonEnabled(true),
            Node {
                min_height: px(30.),
                padding: UiRect::axes(px(8.), px(5.)),
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_child((
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(14.),
                ..default()
            },
            TextColor(theme.text),
        ));
}

pub(super) fn render_overlap(
    mut commands: Commands,
    mut chooser: ResMut<OverlapChooser>,
    simulation: Res<SimulationResource>,
    theme: Res<OperationalUiTheme>,
    panels: Query<Entity, With<TransferChoicePanel>>,
) {
    if !chooser.dirty {
        return;
    }
    chooser.dirty = false;
    for entity in &panels {
        commands.entity(entity).despawn();
    }
    let Some(selection) = &chooser.selection else {
        return;
    };
    let count = if selection.sources.physical_units.is_empty() {
        format!("{} whole formations", selection.sources.formations.len())
    } else {
        format!(
            "{} physical Battalions",
            selection.sources.physical_units.len()
        )
    };
    let pages = selection.choices.len().div_ceil(OVERLAP_PAGE_SIZE);
    commands.spawn((
        Name::new("Overlapping command destination chooser"),
        TransferChoicePanel,
        UiPointerSurface,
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
    )).with_children(|root| {
        root.spawn((
            TransferChoiceViewport,
            ScrollPosition::default(),
            Node {
                width: px(530.),
                max_width: percent(94.),
                max_height: percent(94.),
                flex_direction: FlexDirection::Column,
                row_gap: px(5.),
                padding: UiRect::all(px(12.)),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(theme.panel_background),
        )).with_children(|panel| {
            panel.spawn((
                Text::new(format!("CHOOSE EXACT DESTINATION\n{count} selected - page {} / {pages}\nA choice opens normal admission for this specific command.", selection.page + 1)),
                TextFont {font_size: FontSize::Px(15.), ..default()},
                TextColor(theme.text),
            ));
            for &(unit, id) in selection.choices.iter().skip(selection.page * OVERLAP_PAGE_SIZE).take(OVERLAP_PAGE_SIZE) {
                let name = simulation.state().oob().formation(id).map_or("Unavailable", |f| f.technical_label());
                let hq = format!("HQ #{}", unit.value());
                choice_button(panel, TransferChoice::Target(id), format!("{name} - #F{}\n{hq}", id.value()), &theme);
            }
            if selection.page > 0 {
                choice_button(panel, TransferChoice::Previous, "Previous destinations".into(), &theme);
            }
            if selection.page + 1 < pages {
                choice_button(panel, TransferChoice::Next, "Next destinations".into(), &theme);
            }
            choice_button(panel, TransferChoice::Cancel, "Cancel".into(), &theme);
        });
    });
}

/// Inspector actions describe the relationship the player actually saw.
/// Recheck it after deferred UI commands and before requesting a new review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandShortcut {
    Parent(FormationId),
    Withdraw(ech_sim::FrontLineOrderId),
    EndLine(ech_sim::FrontLineOrderId),
    Independent(FormationId),
    Transfer(FormationId),
}

impl CommandShortcut {
    pub(crate) fn choices(sim: &SimulationResource, id: FormationId) -> [Option<Self>; 4] {
        let game = sim.state();
        let Some(record) = game
            .oob()
            .formation(id)
            .filter(|f| f.is_active() && sim.can_command_faction(f.faction()))
        else {
            return [None; 4];
        };
        let parent = game
            .oob()
            .effective_parent(id, game.clock().elapsed())
            .map(|p| p.id());
        let mut actions = [parent.map(Self::Parent), None, None, None];
        if sim.encounter_finished()
            || sim
                .strategic_country()
                .is_none_or(|actor| game.command_formation_country(id) != Some(actor))
        {
            return actions;
        }
        actions[1] = if game.can_amend_operation(id, false) {
            game.operation_source_for(id).map(Self::Withdraw)
        } else {
            game.front_line_order_for_formation(id)
                .map(|line| Self::EndLine(line.id()))
        };
        if record.hq_unit().is_some()
            && matches!(
                record.kind(),
                ech_sim::FormationKind::ArmyCorps
                    | ech_sim::FormationKind::Army
                    | ech_sim::FormationKind::ArmyGroup
                    | ech_sim::FormationKind::AdHocGroup
                    | ech_sim::FormationKind::Division
                    | ech_sim::FormationKind::Brigade
                    | ech_sim::FormationKind::Regiment
            )
        {
            actions[2] = parent.map(Self::Independent);
            actions[3] = Some(Self::Transfer(id));
        }
        actions
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Parent(_) => "Go to parent",
            Self::Withdraw(_) => "Leave frontline [V]",
            Self::EndLine(_) => "Leave owned frontline [V]",
            Self::Independent(_) => "Make independent [U]",
            Self::Transfer(_) => "Transfer...",
        }
    }

    pub(crate) fn open(self, world: &mut World, owner: FormationId) {
        if !world.resource::<FormationSelection>().iter().eq([owner])
            || !world.resource::<MapSelection>().units().is_empty()
            || !Self::choices(world.resource::<SimulationResource>(), owner).contains(&Some(self))
        {
            manager::notify(world, "Command changed. Select the formation again.");
            return;
        }
        if blocked(world) {
            manager::notify(
                world,
                "Finish the active tool or review before changing command.",
            );
            return;
        }
        match self {
            Self::Parent(id) => inspect(world, id),
            Self::Withdraw(_) | Self::EndLine(_) => front_request(world, None),
            Self::Independent(_) => request(world, None),
            Self::Transfer(_) => super::open_assignment_choices(world),
        }
    }
}

fn destination(world: &mut World, point: Vec2, scale: f32) -> Result<Destination, &'static str> {
    if let Some(target) = gesture::hit(world, point) {
        return if target.parent.is_some() || target.panel == HudPanel::Assignment {
            Ok(Destination::Portrait(target))
        } else {
            Err("Independent opens the roster. Use U or Make independent to change command.")
        };
    }
    // The exposed micro counter is the pointer surface. Use its exact projected
    // siblings and any explicit HQ stack face to discover covered destinations.
    // Never infer a target from terrain or a macro summary.
    let hover = world.get_resource::<MicroCounterHover>();
    let exposed = hover.is_some_and(|h| h.rect.is_some_and(|r| r.contains(point / scale)));
    let sim = world.resource::<SimulationResource>();
    if exposed {
        let state = sim.state();
        let mut headquarters = BTreeSet::new();
        if let Some(hover) = hover {
            if let Some(filter) = hover.target {
                headquarters.extend(filter.headquarters_candidates(state));
            }
            if let Some(id) = hover.unit {
                headquarters.insert(id);
            }
        }
        if let Some(overlaps) = world.get_resource::<CounterOverlapState>() {
            for (key, rect) in overlaps.published() {
                if rect.contains(point / scale)
                    && let crate::operational_ui::LocalInspection::Micro(filter) = key
                {
                    headquarters.extend(filter.headquarters_candidates(state));
                }
            }
        }
        let choices = headquarters
            .into_iter()
            .filter_map(|unit| {
                let physical = sim.unit(unit)?;
                if !physical.is_on_map() || !state.occupants_at(physical.position()).contains(&unit)
                {
                    return None;
                }
                let formation = crate::selection::formation_for_hq(sim, unit)?;
                Some((unit, formation))
            })
            .collect::<Vec<_>>();
        if let [(unit, id)] = choices.as_slice()
            && hover.is_some_and(|h| !h.group_summary && h.unit == Some(*unit))
        {
            return Ok(Destination::Headquarters(*unit, *id));
        }
        if !choices.is_empty() {
            return Ok(Destination::Overlap(choices));
        }
    }
    if !exposed
        && !world
            .get_resource::<CounterOverlapState>()
            .is_some_and(|overlaps| {
                overlaps
                    .published()
                    .any(|(_, rect)| rect.contains(point / scale))
            })
    {
        let corps = world.resource::<FormationSelection>().iter().all(|id| {
            sim.state()
                .oob()
                .formation(id)
                .is_some_and(|f| f.kind() == ech_sim::FormationKind::ArmyCorps)
        });
        if let Some((source, revision, participation)) =
            crate::frontline::assignment_at_cursor(world, corps)
        {
            return Ok(Destination::Front(source, revision, participation));
        }
    }
    Err("Ctrl + right-click a friendly command portrait, exposed HQ, HQ stack or frontline.")
}

pub(super) fn context(world: &mut World, id: FormationId) {
    if blocked(world) || !world.resource::<FormationSelection>().iter().eq([id]) {
        return;
    }
    if CommandShortcut::choices(world.resource::<SimulationResource>(), id)
        .iter()
        .all(Option::is_none)
    {
        return;
    }
    crate::command_tray::close(world);
    inspect(world, id);
    crate::operational_ui::dossier::show_formation_command(world, id);
}

fn blocked(world: &World) -> bool {
    let ui = world.resource::<PersonnelUi>();
    ui.searching
        || ui.manager.press.is_some()
        || ui.manager.assigning
        || super::review_visible(world)
        || gesture::modal(world)
        || world
            .get_resource::<ActiveMapTool>()
            .is_some_and(|tool| *tool != ActiveMapTool::None)
        || world
            .get_resource::<crate::frontline::FrontLineToolState>()
            .is_some_and(|tool| tool.blocks_map_orders())
        || world
            .get_resource::<crate::relocation::RelocationUi>()
            .is_some_and(|ui| ui.blocks_map_orders())
        || world
            .get_resource::<CameraGestureMotion>()
            .is_some_and(|motion| motion.moving)
        || world
            .get_resource::<bevy::input::mouse::AccumulatedMouseScroll>()
            .is_some_and(|s| s.delta != Vec2::ZERO)
}

/// Resolve both edges against the published geometry. A cancelled chord cannot fall
/// through to the right-button movement system, which consumes Ctrl at press.
pub(super) fn route(world: &mut World) {
    let mouse = world.resource::<ButtonInput<MouseButton>>();
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let unassign = keys.just_pressed(KeyCode::KeyU) && !control;
    let leave = keys.just_pressed(KeyCode::KeyV) && !control;
    let down = mouse.just_pressed(MouseButton::Right) && control;
    if !down && !unassign && !leave && world.resource::<Pending>().0.is_none() {
        return;
    }
    let up = mouse.just_released(MouseButton::Right);
    let held = mouse.pressed(MouseButton::Right);
    let cancelled = keys.any_pressed([
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]) || selection_cancel_key(keys)
        || mouse.any_pressed([MouseButton::Left, MouseButton::Middle])
        || mouse.any_just_released([MouseButton::Left, MouseButton::Middle])
        || blocked(world);
    let previous = world.resource_mut::<Pending>().0.take();
    if cancelled {
        return;
    }
    let sources = HierarchySources::capture(world.resource(), world.resource());
    if !sources.physical_units.is_empty() {
        if unassign || leave {
            manager::notify(
                world,
                "Select whole formations for independence or frontline release.",
            );
            return;
        }
        if !sources.formations.is_empty() {
            manager::notify(
                world,
                "Choose whole formations or physical Battalions for this transfer.",
            );
            return;
        }
        if down
            && let Some(reason) =
                crate::battle_groups::selection_unavailable(world.resource(), world.resource())
        {
            manager::notify(world, &reason);
            return;
        }
    }
    if unassign || leave {
        if previous.is_none()
            && !held
            && !up
            && world
                .resource::<UiInputCapture>()
                .shortcut_available(|surface| {
                    world.get::<HudPanel>(surface) == Some(&HudPanel::Assignment)
                })
            && world
                .query_filtered::<&Window, With<bevy::window::PrimaryWindow>>()
                .single(world)
                .is_ok_and(|window| window.focused)
        {
            if leave && !unassign {
                front_request(world, None);
            } else if !leave {
                request(world, None);
            }
        }
        return;
    }
    if !control || (!held && !up) {
        return;
    }
    let Some((stamp, point)) = gesture::Stamp::current(world) else {
        return;
    };
    let target = match destination(world, point, stamp.ratio()) {
        Ok(hit) => hit,
        Err(reason) => {
            if down {
                manager::notify(world, reason);
            }
            return;
        }
    };
    let press = if down {
        Press {
            stamp,
            point,
            target: target.clone(),
            sources: sources.clone(),
        }
    } else if let Some(press) = previous {
        press
    } else {
        return;
    };
    if press.stamp != stamp
        || target != press.target
        || sources != press.sources
        || point.distance(press.point) > 6. * stamp.ratio()
    {
        return;
    }
    if !up {
        world.resource_mut::<Pending>().0 = Some(press);
        return;
    }
    let parent = match target {
        Destination::Front(source, ..) => {
            if sources.physical_units.is_empty() {
                front_request(world, Some(source));
            } else {
                manager::notify(
                    world,
                    "Loan individual Battalions to an eligible HQ or command portrait.",
                );
            }
            return;
        }
        Destination::Overlap(choices) => {
            open_overlap(world, sources, choices);
            return;
        }
        Destination::Headquarters(_, id) => Some(id),
        Destination::Portrait(hit) => hit.parent,
    };
    request(world, parent);
}

fn front_request(world: &mut World, target: Option<ech_sim::FrontLineOrderId>) {
    let ids = world
        .resource::<FormationSelection>()
        .iter()
        .collect::<Vec<_>>();
    let sim = world.resource::<SimulationResource>();
    if ids.is_empty() {
        manager::notify(
            world,
            "Select a formation card or double-click its HQ first.",
        );
        return;
    }
    let proposal = (|| {
        let country = sim.strategic_country().ok_or("Select a country first.")?;
        let state = sim.state();
        let Some(source) = target else {
            return handoff::prepare(sim, &ids, handoff::Duty::Withdraw);
        };
        let superior = state
            .front_line_order(source)
            .ok_or("Frontline changed.")?
            .commanding_formation();
        let action = if ids
            .iter()
            .all(|&id| state.operation_source_for(id) == Some(source))
        {
            ech_sim::HandoffAction::Join(source)
        } else {
            ech_sim::HandoffAction::ReportAndJoin { superior, source }
        };
        state
            .preview_handoff(country, &ids, action)
            .map(|p| p.command())
            .map_err(|r| r.to_string())
    })();
    match proposal {
        Ok(cmd) if sim.permits_command(&cmd) => {
            crate::command_tray::close(world);
            review_command(world, cmd);
        }
        Ok(_) => manager::notify(world, "That frontline is outside your command."),
        Err(reason) => manager::notify(world, &format!("Frontline · {reason}")),
    }
}

pub(super) fn request(world: &mut World, parent: Option<FormationId>) {
    let ids: Vec<_> = world.resource::<FormationSelection>().iter().collect();
    let physical = world
        .resource::<MapSelection>()
        .units()
        .iter()
        .collect::<Vec<_>>();
    if !physical.is_empty() {
        if !ids.is_empty() {
            manager::notify(
                world,
                "Choose whole formations or physical Battalions for this transfer.",
            );
        } else if let Some(host) = parent {
            if let Err(reason) = crate::battle_groups::open_direct_loan(world, host, &physical) {
                manager::notify(world, &reason);
            }
        } else {
            manager::notify(
                world,
                "Choose a host HQ or portrait for temporary Battalion attachment.",
            );
        }
        return;
    }
    if ids.is_empty() {
        manager::notify(world, "Select whole formations to change command.");
        return;
    }
    let sim = world.resource::<SimulationResource>();
    let Some(owner) = sim.strategic_country() else {
        return;
    };
    if parent.is_some_and(|parent| {
        ids.iter().all(|&id| {
            sim.state()
                .oob()
                .effective_parent(id, sim.state().clock().elapsed())
                .is_some_and(|current| current.id() == parent)
        })
    }) {
        manager::notify(
            world,
            "Already reports here. Use Make independent [U] to leave the command.",
        );
        return;
    }
    let proposal = match sim.state().preview_rapid_assignment(owner, &ids, parent) {
        Ok(proposal) if sim.permits_command(&proposal.command) => proposal,
        Ok(_) => {
            manager::notify(world, "This country cannot change that command.");
            return;
        }
        Err(reason) => {
            manager::notify(world, &format!("Cannot change command · {reason}"));
            return;
        }
    };
    crate::command_tray::close(world);
    if proposal.requires_review {
        review_command(world, proposal.command);
    } else {
        manager::cancel(world);
        queued(world, proposal.command);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlap_choice_preserves_stable_sources_and_cancels_changed_selection() {
        let mut world = World::new();
        world.insert_resource(SimulationResource::provisional());
        world.init_resource::<FormationSelection>();
        world.init_resource::<MapSelection>();
        world.init_resource::<PersonnelUi>();
        world.init_resource::<OverlapChooser>();
        world.init_resource::<CommandQueue>();
        world.init_resource::<crate::selection::ContextualOrderFeedback>();
        let source = FormationId::new(140);
        world.resource_mut::<FormationSelection>().select(source);
        let before = world.resource::<SimulationResource>().state().clone();
        let candidates = [FormationId::new(115), FormationId::new(110)]
            .map(|id| (before.oob().formation(id).unwrap().hq_unit().unwrap(), id));
        let sources = HierarchySources::capture(world.resource(), world.resource());
        open_overlap(
            &mut world,
            sources,
            vec![candidates[0], candidates[1], candidates[0]],
        );
        assert!(overlap_open(&world));
        assert_eq!(
            overlap_targets(&world),
            [FormationId::new(110), FormationId::new(115)]
        );
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
        assert!(world.resource::<CommandQueue>().is_empty());
        world
            .resource_mut::<FormationSelection>()
            .select(FormationId::new(112));
        choose_overlap(&mut world, TransferChoice::Target(FormationId::new(110)));
        assert!(!overlap_open(&world));
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
        assert!(world.resource::<CommandQueue>().is_empty());
    }
}
