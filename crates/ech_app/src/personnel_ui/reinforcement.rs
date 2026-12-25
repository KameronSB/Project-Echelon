//! A shelf proposal keeps the command selection intact. Armies delegate to
//! Corps, so lower formations choose a real Corps before transfer review.
use super::*;
use crate::hierarchy_input::{self, HierarchyAction, HierarchySources};
use ech_sim::{CommandAssignmentRejection as R, GameState};

pub(super) fn name(state: &GameState, id: FormationId) -> &str {
    state
        .oob()
        .formation(id)
        .map_or("Unavailable command", |f| f.technical_label())
}

/// Keep stable IDs in diagnostics. Player-facing refusals refer to the actual
/// command which owns the conflicting responsibility.
pub(crate) fn assignment_reason(state: &GameState, reason: &R) -> String {
    let label = |id| name(state, id);
    match *reason {
        R::UnknownFormation(_) => "This command no longer exists. Select a current command.".into(),
        R::UnavailableHeadquarters(id) => format!("{} needs a live physical HQ.", label(id)),
        R::OrganicSuperior(id) => format!(
            "{} remains the organic superior. Choose another operational superior.",
            label(id)
        ),
        R::TimedAssignment(id) => {
            format!("Wait for {} to finish its temporary assignment.", label(id))
        }
        R::OperationalConflict(id) => format!(
            "Release the operation or reserve involving {} first.",
            label(id)
        ),
        R::FrontLineConflict(id) => format!(
            "{} has a conflicting frontline duty. Select an uncommitted reinforcement.",
            label(id)
        ),
        R::RelocationConflict(id) => {
            format!("Finish or cancel relocation for {} first.", label(id))
        }
        R::BattleGroupLoan(id) => format!("Return {} through its battle group first.", label(id)),
        _ => reason.to_string(),
    }
}

pub(super) fn size(state: &GameState, id: FormationId) -> usize {
    state
        .effective_operational_manoeuvre_battalion_ids(id)
        .len()
}

pub(super) fn marked_name(state: &GameState, id: FormationId) -> String {
    state.oob().formation(id).map_or_else(
        || "Unavailable command".into(),
        |record| {
            format!(
                "{}  {}",
                crate::military::symbol(record.kind()),
                record.technical_label()
            )
        },
    )
}

pub(super) fn membership(state: &GameState, target: FormationId, ids: &[FormationId]) -> String {
    let before = size(state, target);
    let added = ids
        .iter()
        .copied()
        .filter(|&id| {
            !state
                .oob()
                .is_effective_ancestor_of(target, id, state.clock().elapsed())
        })
        .map(|id| size(state, id))
        .sum::<usize>();
    format!(
        "{}   ·   {before} to {} Bn",
        marked_name(state, target),
        before + added
    )
}

fn needs_corps(state: &GameState, ids: &[FormationId], target: FormationId) -> bool {
    state
        .oob()
        .formation(target)
        .is_some_and(|f| f.kind() == FormationKind::Army)
        && !ids.is_empty()
        && ids.iter().all(|&id| {
            state.oob().formation(id).is_some_and(|f| {
                matches!(
                    f.kind(),
                    FormationKind::Division
                        | FormationKind::Brigade
                        | FormationKind::Regiment
                        | FormationKind::AdHocGroup
                )
            })
        })
}

/// This query walks only the target Army's immediate Corps. The shelf caches
/// the result alongside the selection and command revisions.
fn destinations(
    state: &GameState,
    owner: CountryId,
    ids: &[FormationId],
    army: FormationId,
) -> Vec<Destination> {
    let mut rows: Vec<_> = state
        .oob()
        .effective_children(army, state.clock().elapsed())
        .into_iter()
        .filter(|child| {
            child.kind() == FormationKind::ArmyCorps
                && child.is_active()
                && state.command_formation_country(child.id()) == Some(owner)
        })
        .map(|child| {
            let id = child.id();
            let transfer = manager::target(state, owner, ids, Some(id));
            Destination {
                id,
                current: size(state, id),
                transfer,
            }
        })
        .collect();
    // Tie-breaking depends on persistent identities, never on display names,
    // tree expansion or order of pointer events.
    rows.sort_by_key(|row| (row.transfer.is_err(), row.current, row.id));
    rows
}

/// A conditional destination needs a Corps choice, handoff or separate admission.
pub(crate) fn assignment_hint(
    state: &GameState,
    owner: CountryId,
    ids: &[FormationId],
    target: FormationId,
) -> Option<Result<(String, bool), String>> {
    if ids.is_empty() || ids == [target] {
        return None;
    }
    if needs_corps(state, ids, target) {
        let rows = destinations(state, owner, ids, target);
        return Some(match rows.first() {
            Some(Destination {
                id,
                transfer: Ok(command),
                ..
            }) => {
                let mode = if matches!(command, GameCommand::Reorganise { .. }) {
                    " · review handoff"
                } else if state.command_has_retained_orders(*id) {
                    " · membership only"
                } else {
                    ""
                };
                Ok((
                    format!("Choose Corps · suggested {}{mode}", name(state, *id)),
                    true,
                ))
            }
            Some(Destination {
                transfer: Err(reason),
                ..
            }) => Err(format!("No eligible Corps · {reason}")),
            None => Err("No subordinate Corps. Create a Corps first.".into()),
        });
    }
    Some(
        manager::target(state, owner, ids, Some(target)).map(|command| {
            if let GameCommand::Reorganise { preview, .. } = command {
                (
                    preview.waiting.map_or_else(
                        || "Review handoff".into(),
                        |reason| format!("Deferred · {reason}"),
                    ),
                    true,
                )
            } else if state.command_has_retained_orders(target) {
                (
                    "Assign command only · current orders unchanged".into(),
                    true,
                )
            } else {
                ("Review assignment".into(), false)
            }
        }),
    )
}

#[derive(Debug, Eq, PartialEq)]
struct Destination {
    id: FormationId,
    current: usize,
    transfer: Result<GameCommand, String>,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Chooser {
    army: FormationId,
    ids: Vec<FormationId>,
    country: CountryId,
    membership: u64,
    dependencies: [u64; 6],
    rows: Vec<Destination>,
    create: Result<GameCommand, String>,
    page: usize,
}

impl Chooser {
    fn dependencies(state: &GameState) -> [u64; 6] {
        [
            state.independent_commands_revision(),
            state.front_line_revision(),
            state.manoeuvre_roster_revision(),
            state.battle_group_revision(),
            state.handoff_revision(),
            state.combat_revision(),
        ]
    }

    fn new(
        sim: &SimulationResource,
        country: CountryId,
        ids: &[FormationId],
        army: FormationId,
    ) -> Self {
        let state = sim.state();
        let create = hierarchy_input::resolve_sources(
            HierarchyAction::CreateCorps,
            sim,
            &HierarchySources {
                formations: ids.to_vec(),
                physical_units: Vec::new(),
            },
        );
        Self {
            army,
            ids: ids.to_vec(),
            country,
            membership: state.operational_membership_revision(),
            dependencies: Self::dependencies(state),
            rows: destinations(state, country, ids, army),
            create,
            page: 0,
        }
    }

    fn index(&self, slot: usize) -> usize {
        self.page * PAGE_SIZE + slot
    }

    fn row(&self, slot: usize) -> Option<&Destination> {
        self.rows.get(self.index(slot))
    }
}

/// Never silently retarget an accepted proposal. Refresh a still open list
/// only when its sources and command hierarchy are unchanged.
pub(super) fn refresh(world: &mut World) {
    let Some(old) = world.resource::<PersonnelUi>().manager.chooser.as_ref() else {
        return;
    };
    let sim = world.resource::<SimulationResource>();
    if sim.strategic_country() != Some(old.country)
        || sim.state().operational_membership_revision() != old.membership
    {
        manager::cancel(world);
        world.resource_mut::<PersonnelUi>().feedback =
            "The hierarchy changed. Choose the destination again.".into();
        return;
    }
    if old.dependencies != Chooser::dependencies(sim.state()) {
        let mut revised = Chooser::new(sim, old.country, &old.ids, old.army);
        revised.page = old
            .page
            .min(revised.rows.len().saturating_sub(1) / PAGE_SIZE);
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.manager.chooser = Some(revised);
        ui.displayed = None;
    }
}

pub(super) fn same_sources(ui: &PersonnelUi, marks: &BTreeSet<FormationId>) -> bool {
    ui.manager
        .chooser
        .as_ref()
        .is_some_and(|chooser| chooser.ids.iter().eq(marks.iter()))
}

pub(crate) fn propose_card_assignment(world: &mut World, target: FormationId) -> bool {
    if !world.contains_resource::<PersonnelUi>() {
        return false;
    }
    let ids = handoff::sources(world);
    manager::propose(world, &ids, Some(target))
}

/// One entry for drag, keyboard, tree and right-click. The selected Army
/// never becomes the source when the user is choosing a destination.
pub(super) fn choose_if_army(world: &mut World, ids: &[FormationId], army: FormationId) -> bool {
    let sim = world.resource::<SimulationResource>();
    let Some(country) = sim.strategic_country() else {
        return false;
    };
    if !needs_corps(sim.state(), ids, army) {
        return false;
    }
    let chooser = Chooser::new(sim, country, ids, army);
    let mut ui = world.resource_mut::<PersonnelUi>();
    ui.manager.chooser = Some(chooser);
    ui.manager.review = None;
    ui.manager.assigning = false;
    ui.manager.press = None;
    ui.searching = false;
    ui.chosen = None;
    ui.feedback.clear();
    ui.displayed = None;
    manager::scroll_top(world);
    true
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Choice {
    Corps(usize),
    Create,
    Previous,
    Next,
}

#[derive(Clone, Copy)]
pub(super) enum Content {
    Title,
    Sources,
    Corps(usize),
    Guidance,
}

#[derive(Component)]
pub(super) struct ChooserPane;

pub(super) fn setup(body: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    let label = |p: &mut ChildSpawnerCommands, field| {
        super::label(
            p,
            LabelKind::Manage(manager::Caption::Chooser(field)),
            theme,
        )
    };
    let action = |item| Action::Manage(manager::Control::Choose(item));
    body.spawn((
        ChooserPane,
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(7.),
            flex_shrink: 0.,
            padding: UiRect::all(px(6.)),
            ..default()
        },
    ))
    .with_children(|p| {
        label(p, Content::Title);
        label(p, Content::Sources);
        for slot in 0..PAGE_SIZE {
            p.spawn((
                Button,
                action(Choice::Corps(slot)),
                UiButtonEnabled(false),
                Node {
                    padding: UiRect::axes(px(8.), px(7.)),
                    flex_shrink: 0.,
                    ..default()
                },
                BackgroundColor(theme.button_normal),
            ))
            .with_children(|row| label(row, Content::Corps(slot)));
        }
        controls(
            p,
            theme,
            &[
                (action(Choice::Previous), "Previous"),
                (action(Choice::Next), "Next"),
                (Action::Manage(manager::Control::Cancel), "Cancel"),
            ],
        );
        label(p, Content::Guidance);
        controls(
            p,
            theme,
            &[(action(Choice::Create), "Create additional Corps")],
        );
    });
}

pub(super) fn describe(ui: &PersonnelUi, state: &GameState, field: Content) -> String {
    let Some(chooser) = &ui.manager.chooser else {
        return String::new();
    };
    match field {
        Content::Title => format!("Choose a Corps  ·  {}", name(state, chooser.army)),
        Content::Sources => {
            let sources = match chooser.ids.as_slice() {
                [id] => marked_name(state, *id),
                ids => format!("{} selected commands", ids.len()),
            };
            let scope = if chooser.rows.first().is_some_and(|row|row.transfer.is_ok()) {
                format!("{}\nSuggested Corps has the fewest battalions. Choose any eligible row to review.", membership(state, chooser.army, &chooser.ids))
            } else { "No eligible subordinate Corps".into() };
            format!("{sources}\n{scope}")
        }
        Content::Corps(slot) => {
            let Some(row) = chooser.row(slot) else { return String::new(); };
            match &row.transfer {
                Ok(command) => {
                    let marker = if chooser.index(slot) == 0 { "Suggested  ·  " } else { "" };
                    let impact = match command{
                        GameCommand::Reorganise{preview,..} if preview.waiting.is_some() => "Review deferred handoff",
                        GameCommand::Reorganise{..} => "Review handoff",
                        _ if state.command_has_retained_orders(row.id) => "Membership only · current orders unchanged",
                        _=>"Review command assignment",
                    };
                    format!("{marker}{}\n{impact}",membership(state,row.id,&chooser.ids))
                }
                Err(reason) => format!("{}   ·   {} Bn\nUnavailable · {reason}",marked_name(state,row.id),row.current),
            }
        }
        Content::Guidance => match &chooser.create {
            Ok(_) => "Alternatively create an independent Corps, then assign it to this Army separately. No sector is allocated.".into(),
            Err(_) if chooser.ids.len() < 2 => "An additional Corps needs at least two eligible formations.".into(),
            Err(reason) => format!("Additional Corps unavailable · {reason}"),
        },
    }
}

fn controls_for(ui: &PersonnelUi, choice: Choice) -> (bool, bool) {
    let Some(chooser) = &ui.manager.chooser else {
        return (false, false);
    };
    match choice {
        Choice::Corps(slot) => (
            chooser.row(slot).is_some(),
            chooser.row(slot).is_some_and(|r| r.transfer.is_ok()),
        ),
        Choice::Previous => (chooser.rows.len() > PAGE_SIZE, chooser.page > 0),
        Choice::Next => (
            chooser.rows.len() > PAGE_SIZE,
            chooser.index(PAGE_SIZE) < chooser.rows.len(),
        ),
        Choice::Create => (chooser.create.is_ok(), chooser.create.is_ok()),
    }
}

/// Copy only the visible button flags before mutating the retained widgets.
pub(super) struct Buttons {
    choices: [(bool, bool); PAGE_SIZE],
    previous: (bool, bool),
    next: (bool, bool),
    create: (bool, bool),
}

pub(super) fn button_states(ui: &PersonnelUi) -> Buttons {
    Buttons {
        choices: std::array::from_fn(|slot| controls_for(ui, Choice::Corps(slot))),
        previous: controls_for(ui, Choice::Previous),
        next: controls_for(ui, Choice::Next),
        create: controls_for(ui, Choice::Create),
    }
}

impl Buttons {
    pub(super) fn for_choice(&self, choice: Choice) -> (bool, bool) {
        match choice {
            Choice::Corps(slot) => self.choices.get(slot).copied().unwrap_or_default(),
            Choice::Create => self.create,
            Choice::Previous => self.previous,
            Choice::Next => self.next,
        }
    }
}

pub(super) fn handle(world: &mut World, action: Choice) {
    let Some(chooser) = world.resource::<PersonnelUi>().manager.chooser.as_ref() else {
        return;
    };
    if !controls_for(world.resource(), action).1 {
        return;
    }
    let sim = world.resource::<SimulationResource>();
    if sim.strategic_country() != Some(chooser.country)
        || sim.state().operational_membership_revision() != chooser.membership
        || world
            .resource::<FormationSelection>()
            .iter()
            .ne(chooser.ids.iter().copied())
    {
        manager::cancel(world);
        world.resource_mut::<PersonnelUi>().feedback =
            "The hierarchy or selection changed. Choose the destination again.".into();
        return;
    }
    let command = match action {
        Choice::Previous | Choice::Next => {
            if let Some(active) = &mut world.resource_mut::<PersonnelUi>().manager.chooser {
                active.page = if action == Choice::Previous {
                    active.page.saturating_sub(1)
                } else {
                    active.page + 1
                };
            }
            manager::scroll_top(world);
            return;
        }
        Choice::Create => chooser.create.as_ref().ok(),
        Choice::Corps(slot) => chooser.row(slot).and_then(|row| row.transfer.as_ref().ok()),
    };
    if let Some(command) = command {
        review_command(world, command.clone());
    }
}

/// The native route uses the published row identities before revealing a
/// clipped button and sending ordinary framework input to its geometry.
#[cfg(any(debug_assertions, test))]
pub(crate) fn independent_row_entity(world: &mut World, id: FormationId) -> Option<Entity> {
    let ui = world.resource::<PersonnelUi>();
    if ui.manager.chooser.is_some() || ui.manager.review.is_some() {
        return None;
    }
    let slot = (0..PAGE_SIZE).find(|&s| assignment::candidate(ui, s) == Some(id))?;
    row_entity(
        world,
        manager::Control::Pick(manager::Source::Independent(slot)),
    )
}

#[cfg(any(debug_assertions, test))]
pub(crate) fn destination_row_entity(world: &mut World, id: FormationId) -> Option<Entity> {
    let chooser = world.resource::<PersonnelUi>().manager.chooser.as_ref()?;
    let slot = (0..PAGE_SIZE).find(|&s| chooser.row(s).is_some_and(|row| row.id == id))?;
    row_entity(world, manager::Control::Choose(Choice::Corps(slot)))
}

#[cfg(any(debug_assertions, test))]
fn row_entity(world: &mut World, control: manager::Control) -> Option<Entity> {
    world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| (*action == Action::Manage(control)).then_some(entity))
}
