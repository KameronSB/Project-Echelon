mod force_policy;
use super::*;
use crate::{ArmyFormationResult, OffensiveExecutionAction, OffensivePlanCommandResult};
use CommanderAction as A;
use IntelligenceReason as R;
use ech_core::{Elevation, MicroHexTile, TerrainClass};
const SIDE: FactionId = FactionId::SideA;
const DIV: FormationId = FormationId::new(110);
const REG: FormationId = FormationId::new(112);

fn plain() -> MicroHexMap {
    let mut map = MicroHexMap::new();
    for q in -16..=16 {
        for r in -16..=16 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    map
}
fn fixture() -> GameState {
    let map = plain();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    crate::build_northern_italy_free_play(map, rivers).unwrap()
}
fn issue(game: &mut GameState, cmd: GameCommand) -> CommandResult {
    game.apply_country_command(game.unique_country_for_faction(SIDE).unwrap(), &cmd)
        .unwrap()
}
fn enable(game: &mut GameState, formation: FormationId, mode: CommanderMode) {
    let policy = CommanderPolicy {
        mode,
        permissions: CommanderPermissions {
            manage_operations: true,
            suspend: true,
            resume: true,
            commit_reserves: true,
            request_support: true,
        },
    };
    assert_eq!(
        issue(
            game,
            GameCommand::SetCommanderPolicy {
                issuing_faction: SIDE,
                formation,
                policy
            }
        ),
        CommandResult::Intelligence(IntelligenceResult::Configured)
    );
}
fn form_army(game: &mut GameState) -> (FormationId, FormationId) {
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = issue(
        game,
        GameCommand::FormArmy {
            issuing_faction: SIDE,
            subordinate_formations: [110, 112, 115, 130, 140].map(FormationId::new).to_vec(),
        },
    ) else {
        panic!("expected Army")
    };
    let corps = game
        .oob
        .effective_parent(REG, game.clock.elapsed())
        .unwrap()
        .id();
    (army, corps)
}
fn front(game: &mut GameState, id: FormationId, start: i32, end: i32) -> FrontLineOrderId {
    let edges = (start..=end)
        .flat_map(|r| {
            let cell = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(cell, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = issue(
        game,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: id,
            edges,
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}")
    };
    order_id
}

#[test]
fn intelligence_scoring_prefers_safe_action_then_utility_then_stable_identity() {
    let choice = |action, score, permitted, blocker| CommanderCandidate {
        action,
        reason: R::Gaps,
        score,
        permitted,
        blocker,
    };
    let candidates = [
        choice(A::CommitReserve(DIV), 90, true, None),
        choice(A::CommitReserve(REG), 90, true, None),
        choice(A::Resume, 150, false, None),
        choice(A::Suspend, 120, true, Some(R::FailedContact)),
        choice(A::Continue, 1, true, None),
    ];
    for shift in 0..candidates.len() {
        let mut rotated = candidates;
        rotated.rotate_left(shift);
        assert_eq!(
            rotated.into_iter().max_by_key(CommanderCandidate::rank),
            candidates.first().copied()
        );
    }
}
#[test]
fn intelligence_rejects_bad_save_schedule_and_future_decision() {
    let mut game = fixture();
    enable(&mut game, DIV, CommanderMode::Assisted);
    game.advance_one_tick();
    game.validate_intelligence().unwrap();
    let mut corrupt = game.clone();
    corrupt.intelligence.due.clear();
    assert!(crate::FrozenSimulation::capture(&corrupt).is_err());
    game.intelligence
        .controllers
        .get_mut(&DIV)
        .unwrap()
        .decision
        .as_mut()
        .unwrap()
        .tick += 1;
    assert!(crate::FrozenSimulation::capture(&game).is_err());
}
#[test]
fn intelligence_never_takes_over_the_scripted_encounter() {
    let encounter =
        crate::build_playable_encounter(plain(), crate::EncounterRules::default()).unwrap();
    let mut game = encounter.state;
    let mut baseline = game.clone();
    for formation in game
        .oob
        .formations()
        .map(FormationRecord::id)
        .collect::<Vec<_>>()
    {
        assert!(!game.commander_eligible(formation));
    }
    let formation = encounter.player_formation;
    let result = game.apply_command(&GameCommand::SetCommanderPolicy {
        issuing_faction: SIDE,
        formation,
        policy: CommanderPolicy::assisted(),
    });
    assert_eq!(
        result,
        CommandResult::Intelligence(IntelligenceResult::Rejected(R::Authority))
    );
    for _ in 0..96 {
        assert_eq!(
            baseline.advance_one_tick_detailed(),
            game.advance_one_tick_detailed()
        );
    }
    assert!(game == baseline);
}

#[test]
fn intelligence_relay_follows_effective_superiors_and_closes_every_hop() {
    let mut game = fixture();
    let (army, corps) = form_army(&mut game);
    front(&mut game, REG, -3, 4);
    for id in [REG, corps] {
        enable(&mut game, id, CommanderMode::Delegated);
    }
    enable(&mut game, army, CommanderMode::Assisted);
    game.advance_ticks(9);
    let first = game.commander_requests(REG).next().unwrap().clone();
    assert_eq!((first.to, first.status), (corps, RequestStatus::Accepted));
    let second = game.commander_requests(army).next().unwrap().clone();
    assert_eq!((second.from, second.supporting), (corps, Some(first.id)));
    assert_eq!(second.status, RequestStatus::Blocked);
    assert_eq!(game.intelligence_diagnostics().submissions, 2);
    game.validate_intelligence().unwrap();
    let mut timeout = game.clone();
    timeout.advance_ticks(200);
    for id in [REG, army] {
        assert_eq!(timeout.commander_requests(id).count(), 1);
        assert_eq!(
            timeout.commander_requests(id).next().unwrap().status,
            RequestStatus::Expired
        );
    }
    enable(&mut game, REG, CommanderMode::Manual);
    for id in [REG, army] {
        assert_eq!(
            game.commander_requests(id).next().unwrap().status,
            RequestStatus::Withdrawn
        );
    }
    game.validate_intelligence().unwrap();
}

#[test]
fn intelligence_effective_reparenting_preserves_controller_and_invalidates_reports() {
    let mut game = fixture();
    let (army, corps) = form_army(&mut game);
    let next = game
        .oob
        .effective_children(army, game.clock.elapsed())
        .into_iter()
        .map(FormationRecord::id)
        .find(|&id| id != corps)
        .unwrap();
    enable(&mut game, REG, CommanderMode::Delegated);
    // A real loss of organisation in a test fixture gives the Regiment a
    // local readiness shortage without adding a binding operation.
    let units = game.effective_operational_manoeuvre_battalion_ids(REG);
    for id in &units {
        game.units.get_mut(id).unwrap().apply_combat_losses(80, 0);
    }
    game.note_command_unit_changes(&units);
    game.refresh_operational_summaries();
    game.refresh_intelligence_observations(&units);
    game.advance_one_tick();
    assert_eq!(game.commander_requests(REG).next().unwrap().to, corps);
    let actor = game.unique_country_for_faction(SIDE).unwrap();
    let preview = game
        .preview_handoff(actor, &[REG], crate::HandoffAction::ReportTo(next))
        .unwrap();
    let result = issue(&mut game, preview.command());
    assert_eq!(
        game.oob
            .effective_parent(REG, game.clock.elapsed())
            .unwrap()
            .id(),
        next,
        "{result:?}"
    );
    assert_eq!(
        game.commander_requests(REG).next().unwrap().status,
        RequestStatus::Withdrawn
    );
    assert_eq!(game.intelligence_diagnostics().controllers, 1);
    assert_eq!(
        game.effective_operational_manoeuvre_battalion_ids(REG),
        units
    );
    game.advance_ticks(4);
    assert_eq!(
        game.commander_decision(REG).unwrap().assessment.superior,
        Some(next)
    );
    game.validate_intelligence().unwrap();
}

#[test]
fn intelligence_barriers_and_recovery_require_real_coverage_and_readiness() {
    let mut game = fixture();
    enable(&mut game, DIV, CommanderMode::Assisted);
    let mut a = game.observe_command(SIDE, DIV).unwrap();
    a.source = Some(front(&mut game, DIV, -3, 4));
    a.components = 1;
    a.geometry_valid = true;
    a.coverage = Some(CommandCoverage {
        frontage: 4,
        occupied: 4,
        required_power: 16,
        present_power: 20,
        assigned_power: 20,
        ..Default::default()
    });
    assert!(!a.recovered(), "supply access still unknown");
    let supply = a.supply.as_mut().unwrap();
    supply.unknown_access = 0;
    assert!(a.recovered());
    a.organisation_bp = Some(6_000);
    assert!(!a.recovered() && a.shortage().is_none());
    a.organisation_bp = Some(4_999);
    assert_eq!(a.shortage(), Some(R::Readiness));
    a.supply.as_mut().unwrap().stock_bp = 2999;
    assert_eq!(a.shortage(), Some(R::Supply));
    a.components = 2;
    assert_eq!(a.protected(), Some(R::Topology));
    a.components = 1;
    a.geometry_valid = false;
    assert_eq!(a.protected(), Some(R::Topology));
    a.geometry_valid = true;
    a.projection_pending = true;
    assert_eq!(a.protected(), Some(R::Topology));
    a.projection_pending = false;
    a.in_combat = 1;
    assert_eq!(a.protected(), Some(R::Combat));
    a.manual_orders = 1;
    assert_eq!(a.protected(), Some(R::Protected));
}

#[test]
fn intelligence_failed_contact_is_preserved_even_under_full_delegation() {
    let mut game = fixture();
    let demo = crate::prepare_intelligence_demo(&mut game).unwrap();
    let id = demo.assisted_plan;
    let latch = MicroHexCoord::new(1, -4);
    game.offensive
        .records
        .get_mut(&id)
        .unwrap()
        .execution
        .failed_contacts
        .insert(latch);
    enable(&mut game, DIV, CommanderMode::Delegated);
    let decision = game.evaluate_commander(DIV).unwrap();
    assert!(
        decision
            .candidates
            .iter()
            .any(|c| c.action == A::Suspend && c.blocker == Some(R::FailedContact)),
        "{decision:?}"
    );
    assert!(!decision.can_approve());
    game.advance_one_tick();
    assert!(
        game.offensive_plan(id)
            .unwrap()
            .execution
            .failed_contacts
            .contains(&latch)
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 0);
}

#[test]
fn intelligence_manual_reactivation_revokes_the_controller_pause_token() {
    let mut game = fixture();
    let ids = crate::prepare_intelligence_demo(&mut game).unwrap();
    enable(&mut game, DIV, CommanderMode::Delegated);
    game.advance_one_tick();
    assert!(game.intelligence.controllers[&DIV].pause.is_some());
    for action in [
        OffensiveExecutionAction::Resume,
        OffensiveExecutionAction::Pause,
    ] {
        assert_eq!(
            issue(
                &mut game,
                GameCommand::SetOffensiveExecution {
                    issuing_faction: SIDE,
                    plan_id: ids.assisted_plan,
                    action
                }
            ),
            CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(
                ids.assisted_plan
            ))
        );
    }
    assert!(game.intelligence.controllers[&DIV].pause.is_none());
    game.advance_ticks(64);
    let d = game.commander_decision(DIV).unwrap();
    assert!(
        d.candidates
            .iter()
            .any(|c| c.action == A::Resume && c.blocker == Some(R::PlayerPaused))
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 1);
}

#[test]
fn intelligence_resume_requires_own_pause_sustained_recovery_and_unchanged_plan() {
    let mut game = fixture();
    let source = front(&mut game, DIV, -2, 0);
    game.advance_ticks(100);
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = issue(
        &mut game,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SIDE,
            source,
            objective_cells: (-2..=0).map(|r| MicroHexCoord::new(2, r)).collect(),
        },
    ) else {
        panic!("authored attack")
    };
    assert_eq!(
        issue(
            &mut game,
            GameCommand::SetOffensiveExecution {
                issuing_faction: SIDE,
                plan_id,
                action: OffensiveExecutionAction::Execute
            }
        ),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(plan_id))
    );
    let units = game.effective_operational_manoeuvre_battalion_ids(DIV);
    for id in &units {
        game.units.get_mut(id).unwrap().apply_combat_losses(55, 0);
    }
    game.note_command_unit_changes(&units);
    enable(&mut game, DIV, CommanderMode::Delegated);
    game.advance_one_tick();
    let d = game.commander_decision(DIV).unwrap();
    assert_eq!(d.action, A::Suspend, "{d:?}");
    assert_eq!(d.outcome, DecisionOutcome::Executed);
    for id in &units {
        game.units
            .get_mut(id)
            .unwrap()
            .recover_organisation(100, 25);
    }
    game.note_command_unit_changes(&units);
    game.refresh_operational_summaries();
    game.refresh_intelligence_observations(&units);
    game.advance_ticks(utility::COMMITMENT - 1);
    assert_eq!(game.intelligence_diagnostics().submissions, 1);
    for _ in 0..100 {
        game.advance_one_tick();
        if game
            .commander_last_action(DIV)
            .is_some_and(|a| a.action == A::Resume)
        {
            break;
        }
    }
    let d = game.commander_decision(DIV).unwrap();
    assert_eq!(d.action, A::Resume, "{d:?}");
    assert_eq!(
        game.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Active
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 2);
}

#[test]
fn intelligence_an_allied_battalion_does_not_grant_national_execution_rights() {
    let mut game = fixture();
    let ids = crate::prepare_intelligence_demo(&mut game).unwrap();
    enable(&mut game, ids.assisted, CommanderMode::Assisted);
    let actor = game.unique_country_for_faction(SIDE).unwrap();
    let ally = CountryId::new(300);
    let other = game.country(actor).unwrap().clone();
    game.countries.entries.insert(ally, other);
    let battalion = game
        .offensive_plan(ids.assisted_plan)
        .unwrap()
        .execution
        .participants
        .first()
        .unwrap()
        .unit_id;
    let reserve = *game
        .reserve_formation(ids.reserve)
        .unwrap()
        .participants
        .first()
        .unwrap();
    game.countries.unit_owners.insert(battalion, ally);
    game.countries.unit_owners.insert(reserve, ally);
    assert_eq!(game.command_formation_country(ids.assisted), Some(actor));
    assert!(
        !game
            .observe_command(SIDE, ids.assisted)
            .unwrap()
            .offensive
            .unwrap()
            .safe
    );
    assert!(
        !game
            .observe_command(SIDE, ids.corps)
            .unwrap()
            .reserves
            .first()
            .unwrap()
            .eligible
    );
}

#[test]
fn intelligence_rejection_delays_retries_and_latches_the_same_inputs() {
    let mut game = fixture();
    let ids = crate::prepare_intelligence_demo(&mut game).unwrap();
    enable(&mut game, DIV, CommanderMode::Delegated);
    let mut recommendation = game.evaluate_commander(DIV).unwrap();
    assert_eq!(recommendation.action, A::Suspend);
    // Simulate an intervening admission. The normal transition validator
    // refuses a second Pause on an already paused offensive.
    let before = game.clone();
    issue(
        &mut game,
        GameCommand::SetOffensiveExecution {
            issuing_faction: SIDE,
            plan_id: ids.assisted_plan,
            action: OffensiveExecutionAction::Pause,
        },
    );
    assert_eq!(
        game.admit_proposal(&mut recommendation, true, &mut Vec::new()),
        IntelligenceResult::Rejected(R::Refused)
    );
    assert_eq!(game.intelligence_diagnostics().rejected, 1);
    let c = game.intelligence.controllers.get(&DIV).unwrap();
    assert_eq!(c.retry, utility::BACKOFF);
    let mut retry = before;
    retry
        .intelligence
        .controllers
        .get_mut(&DIV)
        .unwrap()
        .rejected = c.rejected;
    assert!(
        retry
            .evaluate_commander(DIV)
            .unwrap()
            .candidates
            .iter()
            .any(|c| c.action == A::Suspend && c.blocker == Some(R::Refused))
    );
    game.advance_ticks(utility::BACKOFF - 1);
    assert_eq!(game.intelligence_diagnostics().submissions, 1);
}
