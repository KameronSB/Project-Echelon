use super::*;
use crate::{
    battle_groups::{Action as GroupAction, BattleGroupUi},
    simulation::CommandOutcome,
    toolbar::ActiveMapTool,
};
use ech_sim::{CommandResult, FrozenSimulation, TacticalAdvanceMode, UnitRole};

/// Candidate native routes share the same real pointer injector as the older
/// stability routes. Only camera, browser filters and framework input are set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    Order(FormationId, Cell),
    Review(bool),
    OpenModePanel,
    BeginPlan,
    Mode(TacticalAdvanceMode),
    ConfirmAdvance,
    Admission(FormationId, Option<TacticalAdvanceMode>),
    Refusal,
    ReviewSuperior,
    SuperiorReview,
    CancelParentReview,
    ParentReviewCancelled,
    CompactSelect(FormationId),
    Physical(FormationId, bool, bool),
    WaitTick(u64),
    Unit(UnitId, bool),
    Transfer(FormationId, bool),
    ResolveDestination(FormationId),
    ConfirmTransfer,
    Transferred,
    LoanPreview(usize),
    Group(GroupAction),
    Loans(&'static [UnitId]),
}

#[derive(Default, Resource)]
pub(super) struct Evidence {
    combat_seen: bool,
    before: Option<GameState>,
    route: Option<&'static str>,
    overlap: bool,
    exact_participants: BTreeSet<UnitId>,
    terminals: BTreeSet<Cell>,
    compact_prepared: bool,
    compact_attempts: u8,
}

const LOANS: [UnitId; 2] = [UnitId::new(1020), UnitId::new(1021)];
const FIRST_LOAN: &[UnitId] = &[LOANS[0]];
const SECOND_LOAN: &[UnitId] = &[LOANS[1]];

pub(super) fn supports(route: &str) -> bool {
    route.starts_with("v12-")
}

fn target(default: Cell) -> Cell {
    match (
        std::env::var("ECH_V12_TARGET_Q"),
        std::env::var("ECH_V12_TARGET_R"),
    ) {
        (Ok(q), Ok(r)) => Cell::new(q.parse().unwrap(), r.parse().unwrap()),
        (Err(_), Err(_)) => default,
        _ => panic!("supply both target coordinates"),
    }
}

pub(super) fn steps(route: &str) -> Vec<super::Step> {
    use super::Step as S;
    let mut steps = Vec::new();
    if matches!(route, "v12-piacenza-live-a" | "v12-piacenza-live-b") {
        use crate::hierarchy_input::HierarchyAction::{CreateCorps, FormArmy};
        let offset = if route.ends_with("-b") { 100 } else { 0 };
        let id = |n: u32| FormationId::new(n + offset);
        steps.extend([
            S::OpenTray,
            S::Tray(id(110), false),
            S::Tray(id(130), true),
            S::Create(CreateCorps),
            S::Button("Confirm"),
            S::CloseReports,
            S::OpenTray,
            S::Tray(id(112), false),
            S::Tray(id(115), true),
            S::Tray(id(140), true),
            S::Create(CreateCorps),
            S::Button("Confirm"),
            S::CloseReports,
            S::OpenTray,
            S::TrayCorps(0, false),
            S::Create(FormArmy),
            S::Button("Confirm"),
            S::CheckFirstArmy,
            S::CloseReports,
            S::OpenTray,
            S::TrayCorps(1, false),
            S::CloseReports,
            S::AssignArmy,
            S::CheckArmyAssignment,
            S::CloseAssignment,
            S::Root(FormationKind::Army),
            S::CloseReports,
            S::Draw,
            S::PiacenzaStroke,
            S::Commit,
            S::Speed,
            S::Pause,
            S::V12(Step::WaitTick(600)),
            S::PauseContact,
        ]);
    }
    if route == "v12-loan" || route == "v12-loan-single" {
        let multi = route == "v12-loan";
        let count = if multi { 2 } else { 1 };
        steps.push(S::V12(Step::Unit(LOANS[0], false)));
        if multi {
            steps.push(S::V12(Step::Unit(LOANS[1], true)));
        }
        steps.push(S::V12(Step::Transfer(FIRST, false)));
        if multi {
            steps.push(S::Snapshot("00-overlap-destinations"));
        }
        steps.extend([
            S::V12(Step::ResolveDestination(FIRST)),
            S::V12(Step::LoanPreview(count)),
            S::Snapshot("01-direct-attachment-review"),
            S::V12(Step::Group(GroupAction::Confirm)),
            S::V12(Step::Loans(if multi { &LOANS } else { FIRST_LOAN })),
            S::Snapshot("02-attached"),
        ]);
        if multi {
            steps.extend([
                // F110's nine original Battalions sort before both loans.
                // The first loan is the final entry on the second roster page.
                S::V12(Step::Group(GroupAction::NextPage)),
                S::V12(Step::Group(GroupAction::Toggle(LOANS[0]))),
                S::V12(Step::Group(GroupAction::Preview)),
                S::Snapshot("03-return-one-review"),
                S::V12(Step::Group(GroupAction::Confirm)),
                S::V12(Step::Loans(SECOND_LOAN)),
                S::Snapshot("04-one-returned"),
            ]);
        }
        steps.extend([
            S::V12(Step::Group(GroupAction::Dissolve)),
            S::V12(Step::Group(GroupAction::Confirm)),
            S::V12(Step::Loans(&[])),
            S::Snapshot("05-organic-command-restored"),
            S::V12(Step::Group(GroupAction::Close)),
        ]);
        return steps;
    }
    if route == "v12-transfer" {
        steps.extend([
            S::Oob(FIRST, false),
            S::V12(Step::Transfer(FormationId::new(0), true)),
            S::V12(Step::ResolveDestination(FormationId::new(0))),
            S::Snapshot("01-transfer-review"),
            S::V12(Step::ConfirmTransfer),
            S::V12(Step::Transferred),
            S::Snapshot("02-transfer-accepted"),
            S::CloseAssignment,
        ]);
        return steps;
    }
    let (owner, cell, mode, refused, contact, multiple) = match route {
        "v12-vacant" | "v12-vacant-running" => (
            FormationId::new(112),
            Cell::new(1, 0),
            None,
            false,
            false,
            false,
        ),
        "v12-defended" => (FIRST, Cell::new(1, 2), None, false, true, false),
        "v12-piacenza" | "v12-piacenza-compact" => {
            (THIRD, Cell::new(1, 1), None, false, false, false)
        }
        "v12-piacenza-live-a" => (THIRD, Cell::new(1, 0), None, false, false, false),
        "v12-piacenza-live-b" => (
            FormationId::new(240),
            Cell::new(0, -6),
            None,
            false,
            false,
            false,
        ),
        "v12-broad" => (
            FIRST,
            Cell::new(2, 5),
            Some(TacticalAdvanceMode::Broad),
            false,
            false,
            true,
        ),
        "v12-penetrate" => (
            FIRST,
            Cell::new(2, 5),
            Some(TacticalAdvanceMode::Concentrated),
            false,
            false,
            true,
        ),
        "v12-review" => (THIRD, Cell::new(1, -4), None, true, false, false),
        _ => panic!("unknown V1.2 native route {route}"),
    };
    if route == "v12-piacenza-compact" {
        steps.push(S::V12(Step::CompactSelect(owner)));
    } else {
        steps.push(S::Oob(owner, false));
    }
    if route == "v12-vacant-running" {
        steps.extend([S::ContactSpeed, S::Pause]);
    }
    // These historical trials exercise the reviewed tactical plan. A plain
    // right-click now intentionally bypasses this workflow.
    steps.push(S::V12(Step::OpenModePanel));
    if let Some(mode) = mode {
        steps.extend([
            S::V12(Step::Mode(mode)),
            S::Snapshot("00-explicit-mode-selected"),
        ]);
    }
    steps.extend([
        S::V12(Step::BeginPlan),
        S::Snapshot("01-whole-command-selected"),
        S::V12(Step::Order(owner, target(cell))),
        S::Snapshot("02-hostile-pointer-result"),
    ]);
    if refused {
        steps.extend([
            S::V12(Step::Refusal),
            S::V12(Step::ReviewSuperior),
            S::V12(Step::ReviewSuperior),
            S::V12(Step::SuperiorReview),
            S::Snapshot("03-parent-reviewed"),
            S::V12(Step::CancelParentReview),
            S::V12(Step::ParentReviewCancelled),
            S::Snapshot("04-parent-review-cancelled"),
        ]);
        return steps;
    }
    steps.push(S::V12(Step::Review(
        owner == THIRD || owner == FormationId::new(240),
    )));
    steps.extend([
        S::V12(Step::ConfirmAdvance),
        S::V12(Step::Admission(owner, mode)),
        S::Snapshot("04-admitted"),
    ]);
    if route != "v12-vacant-running" {
        steps.extend([if contact { S::ContactSpeed } else { S::Speed }, S::Pause]);
    }
    steps.extend([
        S::V12(Step::Physical(owner, contact, multiple)),
        S::PauseContact,
        S::Snapshot("05-physical-outcome"),
    ]);
    if route == "v12-piacenza" {
        steps.extend([
            S::OpenSave,
            S::SubmitSave,
            S::WaitSaved,
            S::SelectLoad,
            S::SubmitLoad,
            S::WaitLoaded,
            S::CheckRestored,
            S::Snapshot("06-save-restored"),
        ]);
    }
    steps
}

fn destination(world: &World, id: FormationId) -> FormationId {
    if id.value() == 0 {
        commands(world, FormationKind::ArmyCorps)[1]
    } else {
        id
    }
}

pub(super) fn prepare(world: &mut World, step: Step) {
    match step {
        Step::Order(owner, cell) => {
            let game = state(world);
            let faction = game.oob().formation(owner).unwrap().faction();
            assert_eq!(
                game.control_at(cell),
                Some(TerritorialControl::Controlled(faction.opposite()))
            );
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(owner)
            );
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert_eq!(*world.resource::<ActiveMapTool>(), ActiveMapTool::None);
            let tick = game.clock().elapsed();
            let before = game.clone();
            let revision = world.resource::<CommandOutcome>().advance_revision;
            let mut run = world.resource_mut::<Run>();
            run.objective = Some((cell, tick));
            run.before = Some(before);
            run.advance_revision = revision;
            focus(world, cell);
        }
        Step::CompactSelect(id) => {
            if !world.resource::<Evidence>().compact_prepared {
                let record = state(world).oob().formation(id).unwrap();
                let faction = record.faction();
                world
                    .resource_mut::<crate::oob_panel::OobPanelState>()
                    .configure_hierarchy_probe_for(&format!("#F{id}"), faction);
                world.resource_mut::<Evidence>().compact_prepared = true;
            }
        }
        Step::Unit(id, _) => {
            let faction = state(world).unit(id).unwrap().faction();
            let filter = format!("#U{id}");
            world
                .resource_mut::<crate::oob_panel::OobPanelState>()
                .configure_hierarchy_probe_for(&filter, faction);
        }
        Step::Transfer(id, card) => {
            let target = destination(world, id);
            let game = state(world);
            let position = game.unit(hq(world, target)).unwrap().position();
            let overlap = game
                .occupants_at(position)
                .iter()
                .filter(|&&id| {
                    game.unit(id)
                        .is_some_and(|u| u.role() == UnitRole::Headquarters)
                })
                .count()
                > 1;
            let before = game.clone();
            world.resource_mut::<Evidence>().before = Some(before);
            world.resource_mut::<Evidence>().overlap = overlap;
            world.resource_mut::<Evidence>().route = Some(if card {
                "portrait (or exposed HQ where unavailable)"
            } else {
                "exposed HQ"
            });
            focus(world, position);
        }
        _ => {}
    }
}

pub(super) fn right(step: Step) -> bool {
    matches!(step, Step::Order(..) | Step::Transfer(..))
}

pub(super) fn ctrl(step: Step) -> bool {
    matches!(step, Step::Unit(_, true) | Step::Transfer(..))
}

pub(super) fn point(world: &mut World, step: Step) -> Option<Vec2> {
    match step {
        Step::Order(_, cell) => map_point(world, cell),
        Step::Unit(id, _) => Some(
            crate::oob_panel::probe_unit_row_point(world, id)
                .unwrap_or_else(|| panic!("missing rendered Battalion {id}")),
        ),
        Step::OpenModePanel => Some(
            button_point(world, ToolbarAction::Relocate)
                .expect("rendered Relocate command panel entry"),
        ),
        Step::BeginPlan => {
            Some(button_point(world, RelocationAction::Begin).expect("rendered planning tool"))
        }
        Step::Mode(mode) => Some(
            button_point(world, RelocationAction::AdvanceMode(mode))
                .unwrap_or_else(|| panic!("missing advance mode {mode:?}")),
        ),
        Step::ConfirmAdvance => {
            if world.resource::<RelocationUi>().drafting {
                Some(
                    button_point(world, RelocationAction::Confirm)
                        .expect("rendered advance approval"),
                )
            } else {
                None
            }
        }
        Step::CancelParentReview => Some(
            button_point(world, RelocationAction::CancelPreview)
                .expect("rendered Cancel parent proposal"),
        ),
        Step::CompactSelect(id) => {
            if let Some(point) = crate::oob_panel::probe_formation_row_point(world, id) {
                return Some(point);
            }
            {
                let mut evidence = world.resource_mut::<Evidence>();
                evidence.compact_attempts += 1;
                assert!(
                    evidence.compact_attempts <= 10,
                    "bounded compact browser exposure"
                );
            }
            world.resource_mut::<Run>().paging = true;
            if world
                .resource::<crate::hud::HudLayout>()
                .visible(crate::hud::HudPanel::Oob)
            {
                return Some(
                    crate::oob_panel::probe_next_point(world)
                        .expect("rendered compact browser page control"),
                );
            }
            let entity = crate::hud_probe::rendered_button(world, "OOB")
                .or_else(|| crate::hud_probe::rendered_button(world, "Panels"))
                .expect("rendered compact browser entry");
            Some(center(world, entity))
        }
        Step::ReviewSuperior => {
            if world
                .resource::<RelocationUi>()
                .probe_advance_review()
                .is_some()
            {
                None
            } else {
                Some(
                    button_point(world, RelocationAction::ReviewSuperior)
                        .expect("rendered superior review"),
                )
            }
        }
        Step::Transfer(id, card) => {
            let target = destination(world, id);
            if card
                && let Some(entity) = crate::command_cards::card_entity(world, target)
                && crate::hud_probe::rendered_geometry(world, entity)
            {
                return Some(center(world, entity));
            }
            world.resource_mut::<Evidence>().route = Some("exposed HQ");
            let unit = hq(world, target);
            if world.resource::<Evidence>().overlap {
                let counters = &world.resource::<MicroCounterDiagnostics>().counters;
                if let Some(stack) = counters.iter().find(|counter| {
                    counter.members.contains(&unit)
                        && counter
                            .members
                            .iter()
                            .filter(|&&id| {
                                state(world)
                                    .unit(id)
                                    .is_some_and(|u| u.role() == UnitRole::Headquarters)
                            })
                            .count()
                            > 1
                }) {
                    return Some(stack.rect.center());
                }
            }
            Some(unit_point(world, unit).expect("exposed destination HQ counter"))
        }
        Step::ResolveDestination(id) => {
            let targets = crate::personnel_ui::overlap_targets(world);
            if targets.is_empty() {
                let evidence = world.resource::<Evidence>();
                assert!(
                    !evidence.overlap || evidence.route != Some("exposed HQ"),
                    "shared HQ counter did not offer an exact destination chooser"
                );
                return None;
            }
            let wanted = destination(world, id);
            if wanted == FIRST && world.resource::<Evidence>().overlap {
                assert!(
                    targets.contains(&FormationId::new(115)),
                    "missing other colocated HQ"
                );
            }
            assert!(targets.contains(&wanted));
            eprintln!("V1.2 exact overlapping destination set {targets:?}, choose {wanted}");
            Some(
                button_point(world, crate::personnel_ui::TransferChoice::Target(wanted))
                    .expect("rendered exact overlap destination"),
            )
        }
        Step::ConfirmTransfer => {
            crate::hud_probe::rendered_button(world, "Confirm").map(|entity| center(world, entity))
        }
        Step::Group(action) => Some(
            button_point(world, action)
                .unwrap_or_else(|| panic!("rendered attachment control {action:?}")),
        ),
        _ => None,
    }
}

fn check_loan(world: &World, expected: &[UnitId]) {
    let count = expected.len();
    let before = world.resource::<Evidence>().before.as_ref().unwrap();
    let game = state(world);
    assert_eq!(game.clock().elapsed(), before.clock().elapsed());
    assert!(
        game.units().eq(before.units()),
        "a loan altered physical units"
    );
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(FIRST),
        "modal confirmation must retain its selected host"
    );
    assert!(
        world.resource::<MapSelection>().units().is_empty(),
        "attachment modal release selected a unit behind the dialog"
    );
    let group = game.battle_group_for_host(FIRST);
    assert_eq!(group.is_some(), count != 0);
    let actual = group.map_or_else(Vec::new, |group| {
        group.loans.iter().map(|loan| loan.unit_id).collect()
    });
    assert_eq!(actual, expected);
    assert_eq!(
        game.effective_operational_manoeuvre_battalion_ids(FIRST)
            .len(),
        before
            .effective_operational_manoeuvre_battalion_ids(FIRST)
            .len()
            + count
    );
    assert_eq!(
        game.effective_operational_manoeuvre_battalion_ids(SECOND)
            .len(),
        before
            .effective_operational_manoeuvre_battalion_ids(SECOND)
            .len()
            - count
    );
    for id in LOANS {
        let old = before.oob().battalion_formation_for_unit(id).unwrap();
        let new = game.oob().battalion_formation_for_unit(id).unwrap();
        assert_eq!(new.id(), old.id());
        assert_eq!(new.administrative_parent(), old.administrative_parent());
        assert_eq!(
            game.unit_supply_status(id).map(|s| s.stock),
            before.unit_supply_status(id).map(|s| s.stock)
        );
        let parent = game
            .oob()
            .effective_parent(new.id(), game.clock().elapsed())
            .map(|p| p.id());
        assert_eq!(
            parent,
            if actual.contains(&id) {
                Some(FIRST)
            } else {
                old.administrative_parent()
            }
        );
    }
    eprintln!(
        "V1.2 loan effective host=F110 roster={actual:?}; organic ancestry and physical units retained. Receipt={:?}",
        world.resource::<CommandOutcome>().battle_group_result
    );
}

fn check_admission(world: &mut World, owner: FormationId, mode: Option<TacticalAdvanceMode>) {
    let run = world.resource::<Run>();
    let outcome = world.resource::<CommandOutcome>();
    let game = state(world);
    assert!(
        outcome.advance_revision > run.advance_revision,
        "missing authoritative command receipt"
    );
    assert_eq!(outcome.advance_receipt.as_ref().unwrap().0, owner);
    assert!(
        matches!(
            outcome.result,
            Some(CommandResult::FrontLineObjective(
                ech_sim::FrontLineObjectiveCommandResult::Updated { .. }
            )) | Some(CommandResult::GroupAreaAdvance(_))
        ),
        "unexpected authoritative receipt {outcome:?}"
    );
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(owner)
    );
    let (target, started) = run.objective.unwrap();
    let before = run.before.as_ref().unwrap();
    let members: BTreeSet<_> = game
        .effective_operational_manoeuvre_battalion_ids(owner)
        .into_iter()
        .collect();
    let objective = game
        .frontline_objectives()
        .find(|item| item.objective.target == target);
    let mut exact_participants = members.clone();
    let mut terminals = BTreeSet::new();
    if let Some(objective) = objective {
        assert!(
            objective.participants.is_subset(&members),
            "subordinate order absorbed sibling units"
        );
        assert!(!objective.participants.is_empty());
        exact_participants = objective.participants.clone();
        if let Some(plan) = objective
            .offensive_plan
            .and_then(|id| game.offensive_plan(id))
        {
            eprintln!("V1.2 plan participants {:?}", plan.execution.participants);
            terminals = plan
                .execution
                .participants
                .iter()
                .flat_map(|p| p.objectives.iter().copied())
                .collect();
            if let Some(mode) = mode {
                assert_eq!(game.tactical_advance_mode(plan.id), Some(mode));
                assert!(
                    terminals.len() >= 2,
                    "the chosen mode has no lateral terminal"
                );
                assert!(terminals.contains(&target));
            }
        }
        eprintln!(
            "V1.2 retained point owner={} execution={} participants={:?}",
            objective.owner, objective.execution_owner, objective.participants
        );
    }
    if mode.is_some() {
        assert!(terminals.len() >= 2, "modal choice had no retained lanes");
    }
    for (line_id, line) in before.front_line_orders().map(|line| (line.id(), line)) {
        if line.commanding_formation() != owner {
            assert!(
                game.front_line_order(line_id).is_some(),
                "subordinate order deleted superior/sibling line"
            );
        }
    }
    assert_eq!(
        before
            .oob()
            .effective_parent(owner, before.clock().elapsed())
            .map(|p| p.id()),
        game.oob()
            .effective_parent(owner, game.clock().elapsed())
            .map(|p| p.id()),
    );
    let digest = FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap();
    fs::write(run.directory.join("v12-admission.txt"), format!(
        "start={started:?} admitted_tick={:?} owner={owner} target={target:?}\nreceipt={outcome:?}\ndigest={digest:?}\n",
        game.clock().elapsed()
    )).unwrap();
    eprintln!(
        "V1.2 admission owner={owner} target={target:?} receipt={outcome:?} terminals={terminals:?}"
    );
    let mut evidence = world.resource_mut::<Evidence>();
    evidence.exact_participants = exact_participants;
    evidence.terminals = terminals;
}

fn physical(world: &mut World, owner: FormationId, contact: bool, multiple: bool) -> bool {
    let game = state(world);
    let run = world.resource::<Run>();
    let (target, started) = run.objective.unwrap();
    let tick = game.clock().elapsed().value();
    let before = run.before.as_ref().unwrap();
    let members = &world.resource::<Evidence>().exact_participants;
    let faction = game.oob().formation(owner).unwrap().faction();
    let battle = game.combats().any(|combat| {
        combat
            .attackers()
            .any(|member| members.contains(&member.unit_id()))
    });
    let seen = world.resource::<Evidence>().combat_seen || battle;
    let mut occupied_captures = BTreeSet::new();
    for &id in members {
        let Some(unit) = game.unit(id) else {
            continue;
        };
        let cell = unit.position();
        if before.control_at(cell) == Some(TerritorialControl::Controlled(faction.opposite()))
            && game.control_at(cell) == Some(TerritorialControl::Controlled(faction))
            && game.occupants_at(cell).contains(&id)
        {
            occupied_captures.insert(cell);
        }
    }
    let terminal_holders = &world.resource::<Evidence>().terminals;
    let success = occupied_captures.contains(&target)
        && (!multiple || occupied_captures.intersection(terminal_holders).count() >= 2);
    let expired = tick >= started.value() + 800;
    if !success && !expired {
        if battle && !world.resource::<Evidence>().combat_seen {
            let path = run.directory.join("physical-contact.ppm");
            world.resource_mut::<Evidence>().combat_seen = true;
            crate::hud_probe::save_screenshot(world, path);
        }
        return false;
    }
    eprintln!(
        "V1.2 outcome owner={owner} target={target:?} tick={tick} actual occupied captures={occupied_captures:?} combat={seen}"
    );
    assert!(
        success,
        "physical capture outcome unmet after 800 ticks: {occupied_captures:?}"
    );
    assert!(!contact || seen, "expected real defended contact");
    assert!(members.iter().any(|&id| game.unit(id).is_some_and(|unit| {
        before
            .unit(id)
            .is_some_and(|old| unit.position() != old.position())
    })));
    let headquarters = game.unit(hq(world, owner)).unwrap();
    assert_eq!(headquarters.role(), UnitRole::Headquarters);
    assert_eq!(
        game.control_at(headquarters.position()),
        Some(TerritorialControl::Controlled(faction))
    );
    assert!(
        !occupied_captures.contains(&headquarters.position()),
        "HQ followed lead fighting units into captured contact"
    );
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    let digest = FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap();
    fs::write(run.directory.join("v12-physical.txt"), format!(
        "tick={tick} owner={owner} target={target:?} captures={occupied_captures:?}\ncombat_observed={seen}\nhq={:?}\ndigest={digest:?}\n", headquarters.position()
    )).unwrap();
    true
}

/// Invoked after the production schedules. False means keep waiting at this
/// step; it can never inject a command, change a tick or manufacture capture.
pub(super) fn verify(world: &mut World, step: Step, phase: u32) -> bool {
    if let Step::WaitTick(until) = step {
        return state(world).clock().elapsed().value() >= until;
    }
    if let Step::Physical(owner, contact, multiple) = step {
        return physical(world, owner, contact, multiple);
    }
    if let Step::Order(owner, cell) = step
        && phase == 9
    {
        let picked = world.resource::<MapSelection>().hovered();
        assert_eq!(picked, Some(cell), "production pointer missed target");
        eprintln!(
            "V1.2 pointer selected={owner} cursor={:?} terrain={picked:?} tool={:?}",
            world.resource::<Run>().point,
            world.resource::<ActiveMapTool>()
        );
    }
    if phase < 16 {
        return false;
    }
    let game = state(world);
    match step {
        Step::Review(required) => {
            let ui = world.resource::<RelocationUi>();
            if required {
                assert!(
                    ui.probe_advance_review().is_some(),
                    "no admissible review: {}",
                    ui.feedback
                );
                assert!(
                    ui.drafting,
                    "required explicit review unavailable: {}",
                    ui.feedback
                );
            }
            eprintln!(
                "V1.2 hostile outcome: draft={} {}",
                ui.drafting, ui.feedback
            );
        }
        Step::Mode(mode) => {
            let highlighted = world
                .resource::<crate::ui_theme::OperationalUiTheme>()
                .selection_highlight;
            let selected = world
                .query::<(&RelocationAction, &BackgroundColor)>()
                .iter(world)
                .any(|(action, color)| {
                    *action == RelocationAction::AdvanceMode(mode) && color.0 == highlighted
                });
            assert!(selected, "actual mode control did not select {mode:?}");
            assert!(world.resource::<CommandQueue>().is_empty());
        }
        Step::Admission(owner, mode) => check_admission(world, owner, mode),
        Step::Refusal => {
            let run = world.resource::<Run>();
            let ui = world.resource::<RelocationUi>();
            let feedback = world.resource::<crate::selection::ContextualOrderFeedback>();
            let outcome = world.resource::<CommandOutcome>();
            assert_eq!(run.advance_revision, outcome.advance_revision);
            assert!(game == run.before.as_ref().unwrap());
            assert!(!ui.feedback.is_empty());
            let text = format!("{} {}", ui.feedback, feedback.message());
            assert!(
                text.contains("Corps")
                    || text.contains("Army")
                    || text.contains("superior")
                    || text.contains("parent"),
                "missing actionable superior: {text}"
            );
            fs::write(run.directory.join("v12-refusal.txt"), &text).unwrap();
            eprintln!("V1.2 retained authority after explicit refusal {text}");
        }
        Step::SuperiorReview => {
            let run = world.resource::<Run>();
            let ui = world.resource::<RelocationUi>();
            let source = ui.formation.expect("superior review retains a command");
            assert_ne!(source, THIRD);
            assert!(
                game.oob()
                    .is_effective_ancestor_of(source, THIRD, game.clock().elapsed())
            );
            assert_eq!(ui.destination, Some(run.objective.unwrap().0));
            assert!(
                ui.probe_advance_review().is_some(),
                "parent could not review the proposed target: {}",
                ui.feedback
            );
            assert!(
                game == run.before.as_ref().unwrap(),
                "parent review changed authoritative state before confirmation"
            );
            eprintln!(
                "V1.2 approved route available from superior {source}, explicit confirmation still needed: {}",
                ui.feedback
            );
        }
        Step::ParentReviewCancelled => {
            let run = world.resource::<Run>();
            let ui = world.resource::<RelocationUi>();
            assert!(!ui.drafting);
            assert!(ui.probe_advance_review().is_none());
            assert!(world.resource::<CommandQueue>().is_empty());
            assert_eq!(
                world.resource::<CommandOutcome>().advance_revision,
                run.advance_revision
            );
            assert!(
                game == run.before.as_ref().unwrap(),
                "cancelled parent review changed authority"
            );
            eprintln!(
                "V1.2 parent review cancelled through rendered control; exact authority retained"
            );
        }
        Step::CompactSelect(id) => {
            if world.resource::<Run>().paging {
                return false;
            }
            assert_eq!(world.resource::<FormationSelection>().selected(), Some(id));
            assert!(world.resource::<MapSelection>().units().is_empty());
            eprintln!("V1.2 compact filtered OOB selection F{id} at configured scale");
        }
        Step::Unit(id, ctrl) => {
            let selected = world.resource::<MapSelection>().units();
            assert!(selected.iter().any(|unit| unit == id));
            assert_eq!(selected.iter().count(), if ctrl { 2 } else { 1 });
            assert!(world.resource::<FormationSelection>().is_empty());
        }
        Step::LoanPreview(count) => {
            let ui = world.resource::<BattleGroupUi>();
            let (host, preview, feedback) = ui.probe_review();
            let preview =
                preview.unwrap_or_else(|| panic!("missing direct loan proposal: {feedback}"));
            assert_eq!(host, Some(FIRST));
            assert_eq!(
                preview.roster.iter().filter(|member| member.loan).count(),
                count
            );
            eprintln!("V1.2 exact direct loan review host={host:?}: {feedback}");
        }
        Step::Loans(expected) => check_loan(world, expected),
        Step::Transferred => {
            let before = world.resource::<Evidence>().before.as_ref().unwrap();
            let dest = commands(world, FormationKind::ArmyCorps)[1];
            assert_eq!(
                game.oob()
                    .effective_parent(FIRST, game.clock().elapsed())
                    .unwrap()
                    .id(),
                dest
            );
            assert_eq!(
                game.formation_relocation(FIRST),
                before.formation_relocation(FIRST)
            );
            let original = before.oob().formation(FIRST).unwrap();
            assert_eq!(
                game.oob().formation(FIRST).unwrap().administrative_parent(),
                original.administrative_parent()
            );
            for id in before.effective_operational_manoeuvre_battalion_ids(FIRST) {
                assert_eq!(game.unit(id), before.unit(id));
                assert_eq!(game.order(id), before.order(id));
                assert_eq!(game.relocation_owner(id), before.relocation_owner(id));
            }
            eprintln!(
                "V1.2 live march transferred via {:?} to {dest}; all members, leases and organic parent retained. Receipt={:?}",
                world.resource::<Evidence>().route,
                world.resource::<CommandOutcome>().result
            );
        }
        _ => {}
    }
    true
}
