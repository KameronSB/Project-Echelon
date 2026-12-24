//! Stable command selections and a paged view of the effective hierarchy.
//! Only explicit review actions prepare commands. Rows never change authority.
use super::*;
use crate::hierarchy_input::{
    self, HierarchyAction,
    gesture::{self, Drag, Outcome},
};
use bevy::{ui::CalculatedClip, window::PrimaryWindow};
use ech_sim::GameState;
use std::collections::BTreeMap;

const TREE_PAGE: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Source {
    Independent(usize),
    Tree(usize),
    Detach,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Control {
    Open,
    Expand,
    Compact,
    All,
    Clear,
    Create(HierarchyAction),
    Choose(reinforcement::Choice),
    Duty(handoff::Duty),
    Assign,
    CancelAssign,
    Pick(Source),
    Branch(usize),
    Earlier,
    Later,
    Inspect,
    Locate,
    Confirm,
    Cancel,
    NextChange,
    PreviousChange,
}

#[derive(Component, Clone, Copy)]
enum Pane {
    Main,
    Tree,
    Branch(usize),
    Review,
    Change(usize),
}

#[derive(Clone, Copy)]
pub(super) enum Caption {
    Selection,
    Chooser(reinforcement::Content),
    Reason,
    ReviewTitle,
    Scope,
    Change(usize),
    Staffing,
    Impact,
    Position,
    Entry(usize),
    Branch(usize),
    Drop,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Press {
    drag: Drag,
    source: Option<Source>,
    ctrl: bool,
    shift: bool,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Manager {
    pub(super) expanded: bool,
    pub(super) intent: Option<HierarchyAction>,
    pub(super) press: Option<Press>,
    pub(super) review: Option<review::Review>,
    pub(super) chooser: Option<reinforcement::Chooser>,
    pub(super) review_page: usize,
    pub(super) assigning: bool,
    pub(super) anchor: Option<FormationId>,
    pub(super) branches: BTreeSet<FormationId>,
    pub(super) page: usize,
    pub(super) tree: Vec<(FormationId, usize, bool)>,
    pub(super) stamp: Option<(CountryId, u64, u64, String)>,
    pub(super) selection: Option<(u64, u64, u64, Option<UnitId>, bool)>,
    pub(super) battalions: usize,
    pub(super) destinations: BTreeMap<Option<FormationId>, gesture::Hint>,
    pub(super) hover_revisions: [u64; 5],
}

pub(crate) fn wide_organisation(world: &World) -> bool {
    world.get_resource::<PersonnelUi>().is_some_and(|ui| {
        ui.manager.chooser.is_none() && (ui.manager.expanded || ui.manager.review.is_some())
    })
}

pub(crate) fn spawn_organisation_entry(
    panel: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
) {
    panel
        .spawn((
            Button,
            Action::Manage(Control::Open),
            UiButtonEnabled(true),
            Node {
                position_type: PositionType::Absolute,
                top: px(5.),
                right: px(56.),
                width: px(90.),
                height: px(28.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new("Organise"),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(theme.text),
            ));
        });
}

fn column() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(4.),
        flex_shrink: 0.,
        ..default()
    }
}

fn caption(body: &mut ChildSpawnerCommands, key: Caption, theme: &OperationalUiTheme) {
    label(body, LabelKind::Manage(key), theme);
}

pub(super) fn pick(body: &mut ChildSpawnerCommands, key: Source, theme: &OperationalUiTheme) {
    body.spawn((
        Button,
        Action::Manage(Control::Pick(key)),
        UiButtonEnabled(true),
        Node {
            flex_grow: 1.,
            min_width: px(0.),
            flex_basis: px(0.),
            min_height: px(28.),
            padding: UiRect::all(px(5.)),
            flex_direction: FlexDirection::Column,
            row_gap: px(2.),
            ..default()
        },
        BackgroundColor(theme.button_normal),
    ))
    .with_children(|p| match key {
        Source::Detach => label(p, LabelKind::Manage(Caption::Drop), theme),
        Source::Tree(slot) => label(p, LabelKind::Manage(Caption::Entry(slot)), theme),
        Source::Independent(slot) => {
            use assignment::Field::{Availability, Forces, Leader, Name};
            for field in [Name, Leader, Forces, Availability] {
                label(p, LabelKind::Row(slot, field), theme);
            }
        }
    });
}

#[derive(Component)]
pub(super) struct DropHint;

pub(super) fn spawn_hint(commands: &mut Commands, theme: &OperationalUiTheme) {
    commands.spawn((
        DropHint,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
        TextColor(theme.text),
        BackgroundColor(theme.tooltip_background),
        GlobalZIndex(1101),
        Visibility::Hidden,
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            width: px(310.),
            padding: UiRect::all(px(8.)),
            ..default()
        },
    ));
}

/// Render the reason without moving the row under the pointer.
pub(super) fn hint(world: &mut World) {
    let display = dragging(world.resource()).is_some();
    let point = if display { cursor(world) } else { None };
    let Some(point) = point else {
        for mut v in world
            .query_filtered::<&mut Visibility, With<DropHint>>()
            .iter_mut(world)
        {
            v.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let hit = gesture::hit(world, point);
    let Ok(window) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
    else {
        return;
    };
    let scale = world.resource::<bevy::ui::UiScale>().0 * window.scale_factor();
    let pos = point / scale;
    let max = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    ) / scale;
    let ui = world.resource::<PersonnelUi>();
    let sim = world.resource::<SimulationResource>();
    let Some(owner) = sim.strategic_country() else {
        return;
    };
    let Some(press) = dragging(ui) else { return };
    let state = sim.state();
    let revisions = [
        state.independent_commands_revision(),
        state.battle_group_revision(),
        state.handoff_revision(),
        state.front_line_revision(),
        state.combat_revision(),
    ];
    let external = !world.resource::<HudLayout>().visible(HudPanel::Assignment);
    let stale = external && revisions != ui.manager.hover_revisions;
    if let Some(parent) = hit.map(|h| h.parent)
        && (stale || !ui.manager.destinations.contains_key(&parent))
    {
        let result = destination_status(sim.state(), owner, &press.selected, parent);
        let mut ui = world.resource_mut::<PersonnelUi>();
        // The open manager owns its page of previews. Outside the manager,
        // retain only the hovered result, including any new combat blocker.
        if external {
            ui.manager.destinations.clear();
            ui.manager.hover_revisions = revisions;
        }
        ui.manager.destinations.insert(parent, result);
    }
    let ui = world.resource::<PersonnelUi>();
    let sim = world.resource::<SimulationResource>();
    let Some(drag) = dragging(ui) else {
        return;
    };
    let details = if let Some(target) = hit {
        let parent = target.parent;
        let destination = parent
            .and_then(|id| sim.state().oob().formation(id))
            .map_or("Independent", |f| f.technical_label());
        match ui.manager.destinations.get(&parent) {
            Some(Ok((message, conditional))) => format!(
                "{} {destination} · {message}",
                if *conditional { "~" } else { "+" }
            ),
            Some(Err(reason)) => format!("Unavailable · {reason}"),
            None => "Move onto a destination".into(),
        }
    } else {
        "Drop on a commander card, a hierarchy row or Independent. Release outside to cancel."
            .into()
    };
    let details = format!(
        "Commands {} · Battalions {}\n{details}",
        drag.selected.len(),
        drag.battalions
    );
    for (mut node, mut v, mut text) in world
        .query_filtered::<(&mut Node, &mut Visibility, &mut Text), With<DropHint>>()
        .iter_mut(world)
    {
        node.left = px((pos.x + 14.).min(max.x - 318.).max(0.));
        node.top = px(if pos.y > max.y - 132. {
            (pos.y - 125.).max(0.)
        } else {
            pos.y + 18.
        });
        v.set_if_neq(Visibility::Visible);
        text.set_if_neq(Text::new(details.clone()));
    }
}

pub(super) fn setup(body: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    use Action::Manage as M;
    use Control::*;
    label(body, LabelKind::Feedback, theme);
    body.spawn((
        Pane::Review,
        Node {
            padding: UiRect::all(px(12.)),
            row_gap: px(10.),
            ..column()
        },
        BackgroundColor(theme.row_alternate),
    ))
    .with_children(|review| {
        caption(review, Caption::ReviewTitle, theme);
        controls(
            review,
            theme,
            &[(M(Confirm), "Confirm"), (M(Cancel), "Cancel")],
        );
        caption(review, Caption::Scope, theme);
        for slot in 0..PAGE_SIZE {
            review
                .spawn((
                    Pane::Change(slot),
                    Node {
                        padding: UiRect::axes(px(12.), px(7.)),
                        border: UiRect::left(px(3.)),
                        ..column()
                    },
                    BackgroundColor(theme.surface),
                    BorderColor::all(theme.accent),
                ))
                .with_children(|p| caption(p, Caption::Change(slot), theme));
        }
        controls(
            review,
            theme,
            &[
                (M(PreviousChange), "Previous changes"),
                (M(NextChange), "Next changes"),
            ],
        );
        caption(review, Caption::Staffing, theme);
        caption(review, Caption::Impact, theme);
    });
    reinforcement::setup(body, theme);
    body.spawn((Pane::Main, column())).with_children(|main| {
        crate::ui_theme::widgets::heading(main, "Command organisation", theme);
        controls(
            main,
            theme,
            &[
                (M(Expand), "Show hierarchy"),
                (M(Compact), "Compact"),
                (Action::Search, "Search"),
                (Action::Back, "Back to OOB"),
            ],
        );
        label(main, LabelKind::Search, theme);
        caption(main, Caption::Selection, theme);
        controls(
            main,
            theme,
            &[
                (M(All), "Select all eligible"),
                (M(Clear), "Clear selection"),
                (M(Create(HierarchyAction::CreateCorps)), "Create Corps"),
                (M(Create(HierarchyAction::FormArmy)), "Form Army"),
                (M(Create(HierarchyAction::FormArmyGroup)), "Form Army Group"),
                (M(Assign), "Transfer to…"),
                (M(CancelAssign), "Cancel assignment"),
                (M(Inspect), "Inspect"),
                (M(Locate), "Locate"),
                (Action::UseMarked, "Orders"),
            ],
        );
        handoff::setup(main, theme);
        caption(main, Caption::Reason, theme);
        main.spawn(Node {
            column_gap: px(8.),
            flex_shrink: 0.,
            align_items: AlignItems::FlexStart,
            ..default()
        })
        .with_children(|columns| {
            columns
                .spawn(Node {
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    min_width: px(0.),
                    ..column()
                })
                .with_children(|left| assignment::setup_roots(left, theme));
            columns
                .spawn((
                    Pane::Tree,
                    Node {
                        flex_basis: px(0.),
                        flex_grow: 1.,
                        min_width: px(0.),
                        ..column()
                    },
                ))
                .with_children(|tree| {
                    crate::ui_theme::widgets::heading(tree, "Operational hierarchy", theme);
                    caption(tree, Caption::Position, theme);
                    controls(tree, theme, &[(M(Earlier), "Previous"), (M(Later), "Next")]);
                    for slot in 0..TREE_PAGE {
                        tree.spawn((
                            Pane::Branch(slot),
                            Node {
                                column_gap: px(3.),
                                flex_shrink: 0.,
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            row.spawn((
                                Button,
                                M(Branch(slot)),
                                UiButtonEnabled(false),
                                Node {
                                    width: px(30.),
                                    padding: UiRect::left(px(8.)),
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(theme.button_normal),
                            ))
                            .with_children(|p| caption(p, Caption::Branch(slot), theme));
                            pick(row, Source::Tree(slot), theme);
                        });
                    }
                });
        });
    });
}

pub(super) fn scroll_top(world: &mut World) {
    for (role, mut pos) in world
        .query::<(&HudPanel, &mut ScrollPosition)>()
        .iter_mut(world)
    {
        if *role == HudPanel::Assignment {
            pos.y = 0.;
        }
    }
}

fn tree_entry(ui: &PersonnelUi, slot: usize) -> Option<(FormationId, usize, bool)> {
    ui.manager
        .tree
        .get(ui.manager.page * TREE_PAGE + slot)
        .copied()
}

fn id_for(ui: &PersonnelUi, source: Source) -> Option<FormationId> {
    match source {
        Source::Independent(slot) => assignment::candidate(ui, slot),
        Source::Tree(slot) => tree_entry(ui, slot).map(|e| e.0),
        Source::Detach => None,
    }
}

/// Locate the next visible transfer control without scrolling or changing the
/// selection. With no destination, only resolve the existing review button.
pub(crate) fn assignment_picker(
    world: &mut World,
    target: impl Into<Option<FormationId>>,
) -> Option<Entity> {
    let wanted = if let Some(target) = target.into() {
        if !world
            .get_resource::<HudLayout>()?
            .visible(HudPanel::Assignment)
        {
            return crate::command_cards::organise_entity(world);
        }
        let ui = world.get_resource::<PersonnelUi>()?;
        if ui.manager.review.is_some() {
            Control::Confirm
        } else if ui.manager.assigning {
            let slot =
                (0..TREE_PAGE).find(|&slot| id_for(ui, Source::Tree(slot)) == Some(target))?;
            Control::Pick(Source::Tree(slot))
        } else {
            Control::Assign
        }
    } else {
        Control::Confirm
    };
    world
        .query::<(Entity, &Action, &InheritedVisibility)>()
        .iter(world)
        .find_map(|(entity, action, visible)| {
            (*action == Action::Manage(wanted) && visible.get()).then_some(entity)
        })
}

pub(super) fn refresh(world: &mut World, owner: CountryId) {
    let sim = world.resource::<SimulationResource>();
    let state = sim.state();
    let ui = world.resource::<PersonnelUi>();
    let selected = world.resource::<FormationSelection>();
    let units = world.resource::<MapSelection>();
    let selection = (
        selected.revision(),
        state.operational_membership_revision(),
        state.manoeuvre_roster_revision(),
        units.single_selected_unit(),
        units.units().is_empty(),
    );
    let sync = ui.manager.selection != Some(selection);
    let stamp = (
        owner,
        state.oob_structure_revision(),
        state.operational_membership_revision(),
        ui.search.clone(),
    );
    let rebuild = ui.manager.expanded && ui.manager.stamp.as_ref() != Some(&stamp);
    if !sync && !rebuild {
        return;
    }
    let visible = handoff::sources(world);
    // Never silently submit a national subset of a mixed selection.
    let visible = if visible
        .iter()
        .all(|&id| state.command_formation_country(id) == Some(owner))
    {
        visible
    } else {
        Vec::new()
    };
    let marks: BTreeSet<_> = state
        .oob()
        .canonicalise_formation_selection(&visible, state.clock().elapsed())
        .into_iter()
        .collect();
    let battalions = marks.iter().map(|id| reinforcement::size(state, *id)).sum();
    let mut tree = Vec::new();
    if rebuild {
        let now = state.clock().elapsed();
        let search = ui.search.to_lowercase();
        let mut pending: Vec<_> = state
            .oob()
            .formations()
            .filter(|r| {
                r.is_active()
                    && state.oob().effective_parent(r.id(), now).is_none()
                    && state.command_formation_country(r.id()) == Some(owner)
            })
            .map(|r| (r.id(), 0))
            .collect();
        pending.sort_by_key(|(id, _)| std::cmp::Reverse(*id));
        while let Some((id, depth)) = pending.pop() {
            let Some(record) = state.oob().formation(id) else {
                continue;
            };
            let children = state.oob().effective_children(id, now);
            if search.is_empty() || record.technical_label().to_lowercase().contains(&search) {
                tree.push((id, depth, !children.is_empty()));
            }
            if !search.is_empty() || ui.manager.branches.contains(&id) {
                pending.extend(
                    children
                        .into_iter()
                        .rev()
                        .filter(|r| {
                            r.is_active() && state.command_formation_country(r.id()) == Some(owner)
                        })
                        .map(|r| (r.id(), depth + 1)),
                );
            }
        }
    }
    let mut ui = world.resource_mut::<PersonnelUi>();
    if sync {
        if ui.marked != marks {
            ui.manager.assigning = false;
            ui.manager.anchor = None;
            if ui.manager.chooser.is_some() && !reinforcement::same_sources(&ui, &marks) {
                ui.manager.chooser = None;
                ui.feedback = "Selection changed. Choose the destination again.".into();
            }
        }
        ui.marked = marks;
        ui.manager.battalions = battalions;
        ui.manager.selection = Some(selection);
    }
    if rebuild {
        ui.manager.page = ui
            .manager
            .page
            .min(tree.len().saturating_sub(1) / TREE_PAGE);
        ui.manager.tree = tree;
        ui.manager.stamp = Some(stamp);
    }
    ui.displayed = None;
}

/// Current/maximum on-map battalion totals used by both the organisation
/// list and the shelf. A missing denominator stays unavailable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CommandCondition {
    pub(crate) strength: Option<f32>,
    pub(crate) organisation: Option<f32>,
    pub(crate) staffing: bool,
    pub(crate) stock: bool,
}

impl CommandCondition {
    pub(crate) fn warnings(self) -> &'static str {
        match (self.staffing, self.stock) {
            (true, true) => "!P  !S",
            (true, false) => "!P",
            (false, true) => "!S",
            (false, false) => "",
        }
    }

    pub(crate) fn percent(ratio: Option<f32>) -> String {
        ratio.map_or_else(
            || "–".into(),
            |value| format!("{}%", (value * 10_000.).round() as u32 / 100),
        )
    }

    pub(super) fn summary(self) -> String {
        format!(
            "STR {}    ORG {}  {}",
            Self::percent(self.strength),
            Self::percent(self.organisation),
            self.warnings()
        )
    }
}

pub(crate) fn formation_summary(
    state: &GameState,
    id: FormationId,
    battalions: &[UnitId],
) -> CommandCondition {
    // Use the OOB and inspector weighting for heterogeneous battalions.
    // Both the command shelf and this panel omit HQs and off-map reserves.
    let mut present = battalions.iter().copied().filter(|unit| {
        state
            .unit(*unit)
            .is_some_and(|u| u.is_on_map() && u.role() == ech_sim::UnitRole::Battalion)
    });
    let readiness = crate::readiness::derive_readiness(state, present.clone());
    let has_org = present.any(|unit| {
        state
            .unit(unit)
            .is_some_and(|u| u.maximum_organisation().value() > 0)
    });
    CommandCondition {
        strength: (readiness.maximum_personnel > 0)
            .then_some(f32::from(readiness.personnel_strength_bps) / 10000.),
        organisation: has_org.then_some(f32::from(readiness.organisation_bps) / 10000.),
        staffing: state.formation_personnel_summary(id).is_some_and(|p| {
            p.actual.regular < p.authorised.regular
                || p.actual.ncos < p.authorised.ncos
                || p.actual.officers < p.authorised.officers
        }),
        stock: battalions
            .iter()
            .copied()
            .chain(state.oob().formation(id).and_then(|f| f.hq_unit()))
            .any(|unit| {
                state
                    .unit_supply_status(unit)
                    .is_some_and(|s| s.stock < s.capacity)
            }),
    }
}

pub(super) fn eligible(state: &GameState, id: FormationId, intent: HierarchyAction) -> bool {
    let Some(f) = state.oob().formation(id) else {
        return false;
    };
    match intent {
        HierarchyAction::FormArmy => state.validate_army_sources(f.faction(), &[id]).is_ok(),
        HierarchyAction::FormArmyGroup => state
            .validate_army_group_sources(f.faction(), &[id])
            .is_ok(),
        HierarchyAction::CreateCorps => matches!(
            state.validate_corps_sources(f.faction(), &[id]),
            Ok(_) | Err(ech_sim::CorpsCreationRejection::TooFewFormations { .. })
        ),
    }
}

pub(super) fn selection_command(
    world: &World,
    action: HierarchyAction,
) -> Result<GameCommand, String> {
    let sim = world.resource::<SimulationResource>();
    let ui = world.resource::<PersonnelUi>();
    let sources = hierarchy_input::HierarchySources {
        formations: ui.marked.iter().copied().collect(),
        physical_units: Vec::new(),
    };
    hierarchy_input::resolve_sources(action, sim, &sources)
}

pub(super) fn target(
    state: &GameState,
    owner: CountryId,
    ids: &[FormationId],
    parent: Option<FormationId>,
) -> Result<GameCommand, String> {
    let needs_handoff = ids.iter().any(|&id| {
        state
            .oob()
            .formation(id)
            .is_some_and(|f| f.kind() == FormationKind::BattalionFormation)
            || (parent.is_none() && state.oob().administrative_parent(id).is_some())
            || state.operation_participation(id) != ech_sim::HandoffDuties::default()
            || state
                .handoff_for(id)
                .is_some_and(|r| matches!(r.status, ech_sim::HandoffStatus::Waiting(_)))
    });
    if !needs_handoff && let Ok(command) = state.preview_command_transfer(owner, ids, parent) {
        return Ok(command);
    }
    let action = parent.map_or(
        ech_sim::HandoffAction::Independent,
        ech_sim::HandoffAction::ReportTo,
    );
    state
        .preview_handoff(owner, ids, action)
        .map(|p| p.command())
        .map_err(|r| r.to_string())
}

fn destination_status(
    state: &GameState,
    owner: CountryId,
    ids: &[FormationId],
    parent: Option<FormationId>,
) -> gesture::Hint {
    if let Some(id) = parent {
        return assignment_hint(state, owner, ids, id)
            .unwrap_or_else(|| Err("Select a different destination.".into()));
    }
    target(state, owner, ids, None).map(|command| {
        if let GameCommand::Reorganise { preview, .. } = command
            && let Some(waiting) = preview.waiting
        {
            return (format!("Deferred · {waiting}"), true);
        }
        ("Review independence".into(), false)
    })
}

fn dragging(ui: &PersonnelUi) -> Option<&Drag> {
    ui.manager
        .press
        .as_ref()
        .map(|p| &p.drag)
        .filter(|d| d.active)
}

pub(crate) fn dragging_formations(ui: &PersonnelUi) -> Option<&[FormationId]> {
    dragging(ui).map(|press| press.selected.as_slice())
}

fn transfer_sources(ui: &PersonnelUi) -> Option<Vec<FormationId>> {
    if let Some(press) = dragging(ui) {
        Some(press.selected.clone())
    } else if ui.manager.assigning {
        Some(ui.marked.iter().copied().collect())
    } else {
        None
    }
}

/// Build previews for the bounded page on a display revision. Pointer motion
/// reads the published results. Actual drops revalidate the stable IDs.
pub(super) fn refresh_destinations(world: &mut World, owner: CountryId) {
    let ui = world.resource::<PersonnelUi>();
    let Some(ids) = transfer_sources(ui) else {
        if !ui.manager.destinations.is_empty() {
            world
                .resource_mut::<PersonnelUi>()
                .manager
                .destinations
                .clear();
        }
        return;
    };
    let state = world.resource::<SimulationResource>().state();
    let rows = (0..PAGE_SIZE)
        .filter_map(|slot| assignment::candidate(ui, slot))
        .chain((0..TREE_PAGE).filter_map(|slot| tree_entry(ui, slot).map(|entry| entry.0)));
    let mut destinations = BTreeMap::new();
    for parent in std::iter::once(None).chain(rows.map(Some)) {
        destinations
            .entry(parent)
            .or_insert_with(|| destination_status(state, owner, &ids, parent));
    }
    world.resource_mut::<PersonnelUi>().manager.destinations = destinations;
}

pub(super) fn destination(ui: &PersonnelUi, parent: Option<FormationId>) -> Option<String> {
    if dragging(ui).is_some() {
        return None;
    }
    Some(match ui.manager.destinations.get(&parent)? {
        Ok((message, _)) => message.clone(),
        Err(reason) => format!("Unavailable · {reason}"),
    })
}

pub(super) fn describe(key: Caption, ui: &PersonnelUi, state: &GameState) -> String {
    let name = |id| {
        state
            .oob()
            .formation(id)
            .map_or("Independent", |f| f.technical_label())
    };
    match key {
        Caption::Reason => String::new(),
        Caption::Chooser(field) => reinforcement::describe(ui, state, field),
        Caption::Selection => {
            if ui.manager.assigning
                && let Some(ids) = transfer_sources(ui)
            {
                return format!(
                    "Assigning {} · choose a destination or Independent. Esc cancels.",
                    ids.len()
                );
            }
            let intent = match ui.manager.intent {
                Some(HierarchyAction::CreateCorps) => "Corps · select at least two lower commands",
                Some(HierarchyAction::FormArmyGroup) => "Army Group · select one or more Armies",
                _ => "Army · select one or more commands",
            };
            let focus = if ui.manager.intent.is_some() {
                intent
            } else {
                "Ctrl toggles   ·   Shift selects a range"
            };
            let battalions = ui.manager.battalions;
            let hint = if !ui.marked.is_empty() && !ui.manager.expanded {
                "\nCtrl + right-click HQ or line to assign\nV Leave Frontline · U Make Independent"
            } else {
                ""
            };
            format!(
                "{focus}\n{} selected  ·  {battalions} Bn{hint}",
                ui.marked.len()
            )
        }
        Caption::ReviewTitle
        | Caption::Scope
        | Caption::Change(_)
        | Caption::Staffing
        | Caption::Impact => {
            let Some(review) = ui.manager.review.as_ref() else {
                return String::new();
            };
            let view = &review.description;
            match key {
                Caption::ReviewTitle => view.title.clone(),
                Caption::Scope => view.scope.clone(),
                Caption::Change(slot) => view
                    .lines
                    .get(ui.manager.review_page * PAGE_SIZE + slot)
                    .cloned()
                    .unwrap_or_default(),
                Caption::Staffing => view.staffing.clone(),
                _ => view.impact.clone(),
            }
        }
        Caption::Position => format!(
            "{} commands shown · Page {} / {}\nExpand with + or drag a command to its superior.",
            ui.manager.tree.len(),
            ui.manager.page + 1,
            ui.manager.tree.len().div_ceil(TREE_PAGE).max(1)
        ),
        Caption::Drop => destination(ui, None).map_or_else(
            || "INDEPENDENT COMMANDS".into(),
            |s| format!("Independent    |    {s}"),
        ),
        Caption::Branch(slot) => tree_entry(ui, slot).map_or_else(String::new, |(id, _, has)| {
            if !has {
                "·"
            } else if ui.manager.branches.contains(&id) {
                "−"
            } else {
                "+"
            }
            .into()
        }),
        Caption::Entry(slot) => {
            let Some((id, depth, _)) = tree_entry(ui, slot) else {
                return String::new();
            };
            let Some(record) = state.oob().formation(id) else {
                return String::new();
            };
            let mark = crate::military::symbol(record.kind());
            let details = destination(ui, Some(id)).unwrap_or_else(|| {
                let op = state.oob().effective_parent(id, state.clock().elapsed());
                let organic = state.oob().administrative_parent(id);
                match (op, organic) {
                    (None, None) => "Independent command".into(),
                    (_, Some(home)) if !home.is_active() => format!(
                        "{}  ·  Former command {} disbanded",
                        op.map_or("Independent", |parent| parent.technical_label()),
                        home.technical_label()
                    ),
                    (None, Some(parent)) => {
                        format!("Independent  ·  Organic to {}", parent.technical_label())
                    }
                    (Some(parent), None) => format!(
                        "Reports to {}  ·  No organic parent",
                        parent.technical_label()
                    ),
                    (Some(parent), Some(home)) if parent.id() == home.id() => {
                        format!("Organic to {}", parent.technical_label())
                    }
                    (Some(parent), Some(home)) => format!(
                        "Reports to {}  ·  Organic to {}",
                        parent.technical_label(),
                        home.technical_label()
                    ),
                }
            });
            let retained = if state.command_retained(id) {
                "  ·  Retain when empty"
            } else if state.reinforcement_front(id).is_some() {
                "  ·  Outside current orders"
            } else if state.formation_kept_independent(id) {
                "  ·  Kept independent"
            } else {
                ""
            };
            format!(
                "{}{}{}   {}{retained}\n{details}",
                if ui.marked.contains(&id) { "> " } else { "" },
                "    ".repeat(depth.min(6)),
                mark,
                name(id)
            )
        }
    }
}

pub(super) fn selected_ids(ui: &PersonnelUi, id: FormationId) -> Vec<FormationId> {
    if ui.marked.contains(&id) {
        ui.marked.iter().copied().collect()
    } else {
        vec![id]
    }
}

fn select(world: &mut World, ids: &[FormationId], primary: Option<FormationId>) {
    let state = world.resource::<SimulationResource>().state();
    let canonical = state
        .oob()
        .canonicalise_formation_selection(ids, state.clock().elapsed());
    // Reuse the map and shelf's cleanup of incompatible combat and line
    // context. The range is local and never expands into physical orders.
    let mut context =
        bevy::ecs::system::SystemState::<crate::selection::SelectionContext>::new(world);
    if let Ok(mut selection_context) = context.get_mut(world) {
        selection_context.activate_hq_selection(false);
    }
    let mut selected = world.resource_mut::<FormationSelection>();
    selected.replace_commands(&canonical, primary);
    let mut units = world.resource_mut::<MapSelection>();
    units.clear_units();
    units.set_selected(None);
    world.resource_mut::<InspectorState>().focus_formation();
    world
        .resource_mut::<crate::toolbar::ToolbarState>()
        .activate(match canonical.len() {
            0 => crate::toolbar::ToolbarContext::Hidden,
            1 => crate::toolbar::ToolbarContext::FormationSelection,
            _ => crate::toolbar::ToolbarContext::GroupingSelection,
        });
    let mut ui = world.resource_mut::<PersonnelUi>();
    ui.marked = canonical.into_iter().collect();
    ui.manager.chooser = None;
    ui.manager.selection = None;
    ui.displayed = None;
    ui.feedback.clear();
    ui.chosen = None;
}

pub(super) fn click_row(world: &mut World, source: Source, ctrl: bool, shift: bool) {
    let ui = world.resource::<PersonnelUi>();
    let id = id_for(ui, source);
    if ui.manager.assigning {
        if id.is_some() || source == Source::Detach {
            transfer(world, &ui.marked.iter().copied().collect::<Vec<_>>(), id);
        }
        return;
    }
    let Some(id) = id else { return };
    if world
        .resource::<SimulationResource>()
        .state()
        .oob()
        .formation(id)
        .is_some_and(|record| record.kind() == FormationKind::BattalionFormation)
    {
        if !ctrl && !shift {
            select_battalion(world, id);
        }
        return;
    }
    let mut ids = if ctrl && world.resource::<MapSelection>().units().is_empty() {
        ui.marked.clone()
    } else {
        BTreeSet::new()
    };
    let range = if shift && let Some(anchor) = ui.manager.anchor {
        let rows: Vec<_> = match source {
            Source::Independent(_) => ui.candidates.iter().map(|r| r.0).collect(),
            _ => ui.manager.tree.iter().map(|r| r.0).collect(),
        };
        rows.iter()
            .position(|x| *x == anchor)
            .zip(rows.iter().position(|x| *x == id))
            .map(|(a, b)| rows[a.min(b)..=a.max(b)].to_vec())
    } else {
        None
    };
    if let Some(range) = range {
        let state = world.resource::<SimulationResource>().state();
        ids.extend(range.into_iter().filter(|&id| {
            state
                .oob()
                .formation(id)
                .is_some_and(|record| record.kind() != FormationKind::BattalionFormation)
        }));
    } else {
        if !ids.insert(id) {
            ids.remove(&id);
        }
        world.resource_mut::<PersonnelUi>().manager.anchor = Some(id);
    }
    select(world, &ids.into_iter().collect::<Vec<_>>(), Some(id));
}

fn select_battalion(world: &mut World, id: FormationId) {
    assignment::select_command(world, id);
    world
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Assignment);
    let mut ui = world.resource_mut::<PersonnelUi>();
    ui.manager.selection = None;
    ui.manager.anchor = None;
    ui.chosen = None;
    ui.feedback.clear();
    ui.displayed = None;
}

fn cursor(world: &mut World) -> Option<Vec2> {
    world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .ok()?
        .physical_cursor_position()
}

fn begin(world: &mut World, source: Source) {
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let mouse = world
        .get_resource::<ButtonInput<MouseButton>>()
        .is_some_and(|b| b.just_pressed(MouseButton::Left));
    if !mouse || world.resource::<PersonnelUi>().manager.assigning {
        click_row(world, source, ctrl, shift);
        return;
    }
    let ui = world.resource::<PersonnelUi>();
    let Some(id) = id_for(ui, source) else {
        return;
    };
    let ids = selected_ids(ui, id);
    let Some(drag) = Drag::begin(world, id, ids) else {
        return;
    };
    world.resource_mut::<PersonnelUi>().manager.press = Some(Press {
        drag,
        source: Some(source),
        ctrl,
        shift,
    });
}

fn hit(world: &mut World, point: Vec2) -> Option<Source> {
    world
        .query::<(
            &Action,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&CalculatedClip>,
            &InheritedVisibility,
        )>()
        .iter(world)
        .find_map(|(action, node, transform, clip, visible)| {
            if let Action::Manage(Control::Pick(source)) = action
                && visible.get()
                && crate::ui_theme::ui_node_contains_point(node, transform, clip, point)
            {
                Some(*source)
            } else {
                None
            }
        })
}

pub(crate) fn organisation_at(world: &mut World, point: Vec2) -> Option<Option<FormationId>> {
    let source = hit(world, point)?;
    let parent = id_for(world.resource(), source);
    (parent.is_some() || source == Source::Detach).then_some(parent)
}

pub(crate) fn scroll_organisation(world: &mut World, point: Vec2) {
    let Some(source) = hit(world, point) else {
        return;
    };
    let mut ui = world.resource_mut::<PersonnelUi>();
    match source {
        Source::Tree(slot) => {
            let Some((id, _, children)) = tree_entry(&ui, slot) else {
                return;
            };
            if children && ui.manager.branches.insert(id) {
                ui.manager.stamp = None;
            } else if slot == 0 {
                ui.manager.page = ui.manager.page.saturating_sub(1);
            } else if slot + 1 == TREE_PAGE
                && (ui.manager.page + 1) * TREE_PAGE < ui.manager.tree.len()
            {
                ui.manager.page += 1;
            } else {
                return;
            }
        }
        Source::Independent(0) => ui.page = ui.page.saturating_sub(1),
        Source::Independent(slot)
            if slot + 1 == PAGE_SIZE && (ui.page + 1) * PAGE_SIZE < ui.candidates.len() =>
        {
            ui.page += 1
        }
        _ => return,
    }
    ui.displayed = None;
}

/// External rows use exactly the same drag state as the retained organisation
/// panel. Keep the ordinary control's click until the drag threshold is met.
pub(crate) fn assignment_pointer(world: &mut World, card: Option<FormationId>) {
    let mouse = world.resource::<ButtonInput<MouseButton>>();
    let right = mouse.just_pressed(MouseButton::Right);
    let left = mouse.just_pressed(MouseButton::Left);
    // Only an unmodified right-click proposes a portrait assignment.
    // Ctrl needs current HQ geometry in rapid::route. Other chords must
    // never turn an interrupted waypoint or camera gesture into a transfer.
    if right
        && world.resource::<ButtonInput<KeyCode>>().any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ])
    {
        return;
    }
    let ui = world.resource::<PersonnelUi>();
    if let Some(press) = &ui.manager.press {
        if press.source.is_none() {
            finish(world);
        }
        return;
    }
    if !(left || right)
        || mouse.pressed(MouseButton::Middle)
        || (right && mouse.pressed(MouseButton::Left))
        || world
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::Escape)
        || gesture::modal(world)
    {
        return;
    }
    let Some(point) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .ok()
        .filter(|w| w.focused)
        .and_then(Window::physical_cursor_position)
    else {
        return;
    };
    let target = gesture::hit(world, point);
    if right {
        if let Some(target) = target {
            let ids = handoff::sources(world);
            if let Some(id) = target.parent
                && ids == [id]
                && world.resource::<MapSelection>().units().is_empty()
            {
                super::rapid::context(world, id);
            } else if target.parent.is_some() || target.panel == HudPanel::Assignment {
                propose(world, &ids, target.parent);
            }
        }
        return;
    }
    let source = match target {
        Some(gesture::Target {
            panel: HudPanel::Assignment,
            ..
        }) => return,
        Some(gesture::Target {
            panel: HudPanel::CommandTray,
            ..
        }) => crate::command_tray::pressed_row(world),
        Some(gesture::Target {
            panel: HudPanel::Oob,
            parent,
        }) => parent.filter(|id| {
            world
                .resource::<crate::oob_panel::OobPanelState>()
                .pressed_formation()
                == Some(*id)
        }),
        _ => card,
    };
    let Some(id) = source else {
        return;
    };
    let selected = world.resource::<FormationSelection>();
    let units = world.resource::<MapSelection>();
    let state = world.resource::<SimulationResource>().state();
    let selected_physical = state
        .oob()
        .formation(id)
        .and_then(|r| r.unit().or(r.hq_unit()))
        .is_some_and(|u| units.units().contains(u));
    let ids = if selected.contains(id)
        || selected_physical && (!selected.is_empty() || units.units().len() > 1)
    {
        handoff::sources(world)
    } else {
        vec![id]
    };
    if let Some(drag) = Drag::begin(world, id, ids) {
        world.resource_mut::<PersonnelUi>().manager.press = Some(Press {
            drag,
            source: None,
            ctrl: false,
            shift: false,
        });
        finish(world);
    }
}

pub(super) fn notify(world: &mut World, reason: &str) {
    if let Some(mut feedback) =
        world.get_resource_mut::<crate::selection::ContextualOrderFeedback>()
    {
        feedback.set(reason);
        let revision = feedback.revision();
        world.resource_mut::<PersonnelUi>().gesture_notice = Some(revision);
    }
}

fn clear_notice(world: &mut World) {
    let revision = world.resource_mut::<PersonnelUi>().gesture_notice.take();
    if let Some(mut feedback) =
        world.get_resource_mut::<crate::selection::ContextualOrderFeedback>()
        && revision == Some(feedback.revision())
    {
        feedback.set("");
    }
}

pub(super) fn propose(world: &mut World, ids: &[FormationId], parent: Option<FormationId>) -> bool {
    if gesture::modal(world) {
        return false;
    }
    if ids.is_empty() {
        notify(
            world,
            "Select a command or one physical battalion to transfer.",
        );
        return false;
    }
    if parent.is_some_and(|id| ids.contains(&id)) {
        notify(world, "Choose a destination outside the selected commands.");
        return false;
    }
    let sim = world.resource::<SimulationResource>();
    let Some(owner) = sim.strategic_country() else {
        return false;
    };
    if ids
        .iter()
        .any(|&id| sim.state().command_formation_country(id) != Some(owner))
    {
        notify(
            world,
            "Only commands belonging to your country can be transferred.",
        );
        return false;
    }
    world
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Assignment);
    if world.resource::<HudLayout>().details() == HudDetails::Assignment {
        crate::command_tray::close(world);
        transfer(world, ids, parent);
        let manager = &world.resource::<PersonnelUi>().manager;
        if manager.review.is_some() || manager.chooser.is_some() {
            clear_notice(world);
        }
        return true;
    }
    false
}

pub(super) fn finish_gesture(world: &mut World) {
    if world
        .resource::<PersonnelUi>()
        .manager
        .press
        .as_ref()
        .is_some_and(|p| p.source.is_some())
    {
        finish(world);
    }
}

fn finish(world: &mut World) {
    let Some(mut press) = world.resource_mut::<PersonnelUi>().manager.press.take() else {
        return;
    };
    let was_dragging = press.drag.active;
    if let Some(source) = press.source
        && (!world.resource::<HudLayout>().visible(HudPanel::Assignment)
            || (!was_dragging && id_for(world.resource(), source) != Some(press.drag.source)))
    {
        world.resource_mut::<PersonnelUi>().displayed = None;
        return;
    }
    let outcome = press.drag.update(world);
    let mut ui = world.resource_mut::<PersonnelUi>();
    if was_dragging != press.drag.active || outcome != Outcome::Held {
        ui.manager.destinations.clear();
        ui.displayed = None;
    }
    match outcome {
        Outcome::Held => ui.manager.press = Some(press),
        Outcome::Click => {
            if let Some(source) = press.source
                && let Some(point) = cursor(world)
                && hit(world, point) == Some(source)
            {
                click_row(world, source, press.ctrl, press.shift);
            }
        }
        Outcome::Cancel(reason) => {
            if press.drag.active {
                notify(world, reason);
            }
        }
        Outcome::Review(parent) => {
            propose(world, &press.drag.selected, parent);
        }
    }
}

pub(super) fn transfer(world: &mut World, ids: &[FormationId], parent: Option<FormationId>) {
    if handoff::sources(world) != ids {
        if let &[id] = ids
            && world
                .resource::<SimulationResource>()
                .state()
                .oob()
                .formation(id)
                .is_some_and(|r| r.kind() == FormationKind::BattalionFormation)
        {
            select_battalion(world, id);
        } else {
            select(world, ids, ids.first().copied());
        }
    }
    if let Some(target) = parent
        && reinforcement::choose_if_army(world, ids, target)
    {
        return;
    }
    let sim = world.resource::<SimulationResource>();
    let Some(owner) = sim.strategic_country() else {
        return;
    };
    match target(sim.state(), owner, ids, parent) {
        Ok(command) => review_command(world, command),
        Err(reason) => {
            // A collapsed dock can retain an unrelated proposal. Never show
            // its Confirm button next to a new destination's rejection.
            let mut ui = world.resource_mut::<PersonnelUi>();
            ui.manager.review = None;
            ui.manager.chooser = None;
            ui.manager.assigning = false;
            ui.manager.press = None;
            ui.chosen = None;
            ui.searching = false;
            ui.feedback = reason;
            ui.displayed = None;
            scroll_top(world);
        }
    }
}

pub(super) fn cancel(world: &mut World) -> bool {
    let mut ui = world.resource_mut::<PersonnelUi>();
    if ui.manager.press.take().is_none()
        && ui.manager.review.take().is_none()
        && ui.manager.chooser.take().is_none()
        && !std::mem::take(&mut ui.manager.assigning)
        && ui.chosen.take().is_none()
    {
        return false;
    }
    ui.displayed = None;
    ui.feedback.clear();
    scroll_top(world);
    true
}

pub(super) fn handle(world: &mut World, action: Control) {
    use Control::*;
    match action {
        Open => open_organisation(world, None),
        Choose(choice) => reinforcement::handle(world, choice),
        Duty(duty) => handoff::handle(world, duty),
        Clear => {
            select(world, &[], None);
            let mut ui = world.resource_mut::<PersonnelUi>();
            ui.manager.anchor = None;
            ui.manager.assigning = false;
        }
        Confirm => confirm_review(world),
        PreviousChange | NextChange => {
            let mut ui = world.resource_mut::<PersonnelUi>();
            let page = ui.manager.review_page;
            if let Some(review) = &ui.manager.review {
                let last = review.description.lines.len().saturating_sub(1) / PAGE_SIZE;
                ui.manager.review_page = if action == PreviousChange {
                    page.saturating_sub(1)
                } else {
                    page.saturating_add(1).min(last)
                };
            }
            scroll_top(world);
        }
        Cancel | CancelAssign => {
            cancel(world);
        }
        Create(intent) => match selection_command(world, intent) {
            Ok(command) => review_command(world, command),
            Err(reason) => world.resource_mut::<PersonnelUi>().feedback = reason,
        },
        Pick(source) => begin(world, source),
        All => {
            let state = world.resource::<SimulationResource>().state();
            let ui = world.resource::<PersonnelUi>();
            let intent = ui.manager.intent.unwrap_or(HierarchyAction::FormArmy);
            let ids = ui
                .candidates
                .iter()
                .map(|r| r.0)
                .filter(|id| eligible(state, *id, intent))
                .collect::<Vec<_>>();
            select(world, &ids, ids.first().copied());
        }
        Inspect | Locate => {
            if let Some(id) = world
                .resource::<FormationSelection>()
                .selected()
                .or_else(|| world.resource::<PersonnelUi>().marked.first().copied())
            {
                if action == Inspect {
                    assignment::select_command(world, id)
                } else {
                    assignment::locate(world, id)
                }
            }
        }
        Expand | Compact | Assign => {
            let mut ui = world.resource_mut::<PersonnelUi>();
            ui.manager.expanded = action != Compact;
            ui.manager.assigning = action == Assign;
            ui.chosen = None;
            ui.feedback.clear();
            scroll_top(world);
        }
        Earlier | Later => {
            let mut ui = world.resource_mut::<PersonnelUi>();
            if action == Earlier {
                ui.manager.page = ui.manager.page.saturating_sub(1)
            } else {
                ui.manager.page += 1;
            }
            scroll_top(world);
        }
        Branch(slot) => {
            let mut ui = world.resource_mut::<PersonnelUi>();
            if let Some((id, _, true)) = tree_entry(&ui, slot) {
                if !ui.manager.branches.insert(id) {
                    ui.manager.branches.remove(&id);
                }
                ui.manager.stamp = None;
            }
        }
    }
}

pub(super) fn apply(world: &mut World) {
    let ui = world.resource::<PersonnelUi>();
    let reviewing = ui.manager.review.is_some();
    let choosing = ui.manager.chooser.is_some();
    let choices = reinforcement::button_states(ui);
    let review_count = ui
        .manager
        .review
        .as_ref()
        .map_or(0, |r| r.description.lines.len());
    let review_page = ui.manager.review_page;
    let expanded = ui.manager.expanded;
    let page = ui.manager.page;
    let rows = ui.manager.tree.len();
    let assigning = ui.manager.assigning;
    let has_selection = !ui.marked.is_empty();
    let corps = selection_command(world, HierarchyAction::CreateCorps);
    let army = selection_command(world, HierarchyAction::FormArmy);
    let army_group = selection_command(world, HierarchyAction::FormArmyGroup);
    let has_corps = ui.marked.iter().any(|id| {
        world
            .resource::<SimulationResource>()
            .state()
            .oob()
            .formation(*id)
            .is_some_and(|f| f.kind() == FormationKind::ArmyCorps)
    });
    let state = world.resource::<SimulationResource>().state();
    let duties = handoff::options(world.resource::<SimulationResource>(), ui);
    let reinforcement = ui
        .marked
        .iter()
        .any(|&id| state.reinforcement_front(id).is_some());
    let reason = if !has_selection || assigning || reviewing || choosing {
        String::new()
    } else if let Some(intent) = ui.manager.intent {
        match intent {
            HierarchyAction::CreateCorps => corps.as_ref(),
            HierarchyAction::FormArmy => army.as_ref(),
            HierarchyAction::FormArmyGroup => army_group.as_ref(),
        }
        .err()
        .cloned()
        .unwrap_or_default()
    } else if !duties.detail.is_empty() {
        duties.detail
    } else if reinforcement {
        // The held-out formation can be inspected even though it cannot
        // immediately form another command under the retained operation.
        "Inspect the assigned formation to review frontline participation.".into()
    } else if army_group.is_ok() {
        String::new()
    } else if let Err(reason) = &army {
        format!("Form Army · {reason}")
    } else if let Err(reason) = &corps {
        if has_corps {
            "Form Army can retain existing Corps.".into()
        } else if ui.marked.len() == 1 {
            "Create Corps needs at least two lower commands.".into()
        } else {
            reason.clone()
        }
    } else {
        String::new()
    };
    let mut branches = [false; TREE_PAGE];
    for (slot, value) in branches.iter_mut().enumerate() {
        *value = tree_entry(ui, slot).is_some_and(|entry| entry.2) && ui.search.is_empty();
    }
    for (label, mut text, mut node) in world
        .query::<(&Label, &mut Text, &mut Node)>()
        .iter_mut(world)
    {
        if matches!(label.0, LabelKind::Manage(Caption::Reason)) {
            node.display = if reason.is_empty() {
                Display::None
            } else {
                Display::Flex
            };
            text.0.clone_from(&reason);
        }
    }
    for mut node in world
        .query_filtered::<&mut Node, With<reinforcement::ChooserPane>>()
        .iter_mut(world)
    {
        node.display = if choosing {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (pane, mut node) in world.query::<(&Pane, &mut Node)>().iter_mut(world) {
        let visible = match pane {
            Pane::Main => !reviewing && !choosing,
            Pane::Review => reviewing,
            Pane::Change(slot) => review_page * PAGE_SIZE + slot < review_count,
            Pane::Tree => expanded,
            Pane::Branch(slot) => page * TREE_PAGE + slot < rows,
        };
        node.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (action, mut node, mut enabled) in world
        .query::<(&Action, &mut Node, &mut UiButtonEnabled)>()
        .iter_mut(world)
    {
        let Action::Manage(control) = action else {
            continue;
        };
        use Control::*;
        if let Duty(duty) = *control {
            enabled.0 = duties.buttons.contains(&duty);
            node.display = if enabled.0 {
                Display::Flex
            } else {
                Display::None
            };
            continue;
        }
        if let Choose(choice) = *control {
            let (show, active) = choices.for_choice(choice);
            node.display = if show { Display::Flex } else { Display::None };
            enabled.0 = active;
            continue;
        }
        node.display = if matches!(control, PreviousChange | NextChange)
            && review_count <= PAGE_SIZE
            || matches!(control, Expand) && expanded
            || matches!(control, Compact) && !expanded
            || matches!(control, CancelAssign) && !assigning
            || matches!(control, Assign) && (assigning || duties.lock_transfer)
            || matches!(control, Create(_)) && (duties.physical || duties.lock_transfer)
        {
            Display::None
        } else {
            Display::Flex
        };
        enabled.0 = match control {
            Earlier => page > 0,
            Later => (page + 1) * TREE_PAGE < rows,
            Branch(slot) => branches.get(*slot).copied().unwrap_or(false),
            Inspect | Locate | Clear => has_selection,
            Assign => has_selection && !duties.lock_transfer,
            Confirm => reviewing,
            PreviousChange => review_page > 0,
            NextChange => (review_page + 1) * PAGE_SIZE < review_count,
            Create(HierarchyAction::CreateCorps) => corps.is_ok(),
            Create(HierarchyAction::FormArmy) => army.is_ok(),
            Create(HierarchyAction::FormArmyGroup) => army_group.is_ok(),
            _ => true,
        };
    }
}

pub(super) fn row_color(
    ui: &PersonnelUi,
    source: Source,
    theme: &OperationalUiTheme,
    interaction: Interaction,
) -> Color {
    let parent = id_for(ui, source);
    if let Some(preview) = ui.manager.destinations.get(&parent) {
        let level = gesture::Availability::of(preview);
        let amount = if interaction == Interaction::None {
            0.20
        } else {
            0.35
        };
        return theme.panel_background.mix(&level.color(theme), amount);
    }
    theme.button_color(
        interaction,
        true,
        parent.is_some_and(|id| ui.marked.contains(&id)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::ContextualOrderFeedback;

    #[test]
    fn gesture_cleanup_only_clears_its_own_notice() {
        let mut world = World::new();
        world.init_resource::<PersonnelUi>();
        world.init_resource::<ContextualOrderFeedback>();
        notify(&mut world, "Transfer cancelled.");
        clear_notice(&mut world);
        assert!(
            world
                .resource::<ContextualOrderFeedback>()
                .message()
                .is_empty()
        );
        notify(&mut world, "Transfer cancelled.");
        world
            .resource_mut::<ContextualOrderFeedback>()
            .set_receipt("Accepted".into(), "Unrelated order".into());
        clear_notice(&mut world);
        let receipt = world.resource::<ContextualOrderFeedback>();
        assert_eq!(receipt.message(), "Accepted");
        assert_eq!(receipt.receipt_detail(), "Unrelated order");
    }
}
