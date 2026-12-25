// Included inside the existing elastic-frontline fixture module.
use crate::{
    DestinationIntentSource, DestinationIntentStatus, OffensiveExecutionAction as ExecutionAction,
    OffensiveExecutionPhase as ExecutionPhase, OffensiveParticipantStatus,
    OffensivePlanCommandResult, OffensivePlanId, OffensivePlanRejection,
};

fn advance_execution_ticks(state: &mut GameState, count: u64) {
    for _ in 0..count {
        state.advance_one_tick();
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

fn execution_fixture() -> (GameState, FrontLineOrderId, OffensivePlanId) {
    let mut state = line_state(-2);
    let source = create_front_line(&mut state);
    advance_execution_ticks(&mut state, 40);
    for unit_id in [BATTALION_A, BATTALION_B] {
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id,
            destination: MicroHexCoord::new(0, 0),
        });
    }
    advance_execution_ticks(&mut state, 60);
    let plan = create_objective(&mut state, source);
    use_v2_reserve_baseline(&mut state, plan);
    (state, source, plan)
}

fn use_v2_reserve_baseline(state: &mut GameState, plan_id: OffensivePlanId) {
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveReservePolicy {
            issuing_faction: FactionId::SideA,
            plan_id,
            policy: crate::OffensiveReservePolicy::None,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::PolicyChanged(plan_id))
    );
}

fn execution_command(state: &mut GameState, plan_id: OffensivePlanId, action: ExecutionAction) {
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveExecution {
            issuing_faction: FactionId::SideA,
            plan_id,
            action,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(plan_id))
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn combat_support_preparation_watches_only_cells_near_known_defenders() {
    let (mut game, _, id) = execution_fixture();
    let target = MicroHexCoord::new(1, 0);
    game.insert_unit(Unit::new(
        UnitId::new(99),
        FactionId::SideB,
        "Observed defender",
        target,
        MovementProfile::ProvisionalGround,
    ))
    .unwrap();
    execution_command(&mut game, id, ExecutionAction::Execute);
    let plan = game.offensive_plan(id).unwrap();
    let mut execution = plan.execution.clone();
    execution.last_inputs = Some(game.offensive_planner_inputs(plan, &execution));
    for (q, expected) in [(1, true), (2, true), (3, true), (4, false), (-2, false)] {
        assert_eq!(
            super::offensive_execution::preparation_changed_near(
                &execution,
                &[MicroHexCoord::new(q, 0)]
            ),
            expected,
            "q = {q}"
        );
    }
}

#[test]
fn execution_shared_contact_routing_keeps_indexes_valid_before_unrelated_completion() {
    let (mut state, _, id) = execution_fixture();
    for (unit_id, faction, q) in [
        (99, FactionId::SideB, 1),
        (100, FactionId::SideA, 5),
        (101, FactionId::SideB, 6),
    ] {
        state
            .insert_unit(Unit::new(
                UnitId::new(unit_id),
                faction,
                "Contact regression",
                MicroHexCoord::new(q, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    let shared = state.engagement_for_unit(BATTALION_A).unwrap();
    assert_eq!(state.engagement_for_unit(BATTALION_B), Some(shared));
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(100)],
        target: MicroHexCoord::new(6, 0),
    });
    let unrelated = state.engagement_for_unit(UnitId::new(100)).unwrap();
    assert_ne!(shared, unrelated);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    state
        .units
        .get_mut(&BATTALION_A)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(1000),
            crate::UnitDisposition::Active,
        );
    // The first casualty leaves a shared battle which still has another attacker.
    // Check the pulse itself: finishing an unrelated combat only detects the damage later.
    state.resolve_combat_pulse(shared);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    assert_eq!(
        state.combat(shared).unwrap().status(),
        crate::CombatStatus::Active
    );
    assert_eq!(state.engagement_for_unit(BATTALION_A), None);
    assert_eq!(state.engagement_for_unit(BATTALION_B), Some(shared));
    state.cancel_combat(unrelated);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    for _ in 0..40 {
        advance_execution_ticks(&mut state, 1);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert!(
        state
            .destination_intent(BATTALION_A)
            .unwrap()
            .status()
            .is_terminal()
    );
}

#[test]
fn execution_lifecycle_preserves_authored_identity_and_planned_state_is_idle() {
    let (mut state, source, id) = execution_fixture();
    let objective = state.offensive_plan(id).unwrap().objective_cells.clone();
    let before = state.clone();
    advance_execution_ticks(&mut state, 10);
    assert_eq!(state.destination_intents, before.destination_intents);
    assert_eq!(state.combats, before.combats);
    assert_eq!(state.control, before.control);
    execution_command(&mut state, id, ExecutionAction::Execute);
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.phase,
        ExecutionPhase::Active
    );
    assert_eq!(state.offensive.controllers.len(), 2);
    assert!(!state.offensive.controllers.contains_key(&HEADQUARTERS));
    advance_execution_ticks(&mut state, 1);
    assert!(
        matches!(state.destination_intent(BATTALION_A).unwrap().source(), DestinationIntentSource::OffensivePlan { plan_id } if plan_id == id)
    );
    assert_eq!(
        state.apply_command(&GameCommand::EditOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            objective_cells: objective.clone()
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(
            OffensivePlanRejection::ExecutionMustBeCancelled
        ))
    );
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert!(state.offensive.controllers.is_empty());
    assert!(!state.has_active_destination_intent(BATTALION_A));
    let participants = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .clone();
    advance_execution_ticks(&mut state, 3);
    assert!(state.combats.is_empty());
    execution_command(&mut state, id, ExecutionAction::Resume);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .map(|p| (&p.objectives, &p.lane))
            .collect::<Vec<_>>(),
        participants
            .iter()
            .map(|p| (&p.objectives, &p.lane))
            .collect::<Vec<_>>()
    );
    execution_command(&mut state, id, ExecutionAction::Cancel);
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.phase,
        ExecutionPhase::Planned
    );
    assert_eq!(state.offensive_plan(id).unwrap().objective_cells, objective);
    assert!(state.front_line_order(source).is_some());
    state.apply_command(&GameCommand::DeleteOffensivePlan {
        issuing_faction: FactionId::SideA,
        plan_id: id,
    });
    assert!(state.offensive_plan(id).is_none());
}

#[test]
fn execution_friendly_advance_completes_without_defensive_order_fighting_or_hq_attacks() {
    let (mut state, source, id) = execution_fixture();
    execution_command(&mut state, id, ExecutionAction::Execute);
    for _ in 0..100 {
        advance_execution_ticks(&mut state, 1);
        for unit in [BATTALION_A, BATTALION_B] {
            if state.offensive.controllers.contains_key(&unit) {
                assert!(!matches!(
                    state.order(unit).unwrap().source(),
                    MovementPlanSource::FrontLine { .. }
                ));
            }
        }
        assert!(state.destination_intent(HEADQUARTERS).is_none());
        assert_eq!(
            state.control_at(state.unit(HEADQUARTERS).unwrap().position()),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        if state.offensive_plan(id).unwrap().execution.phase == ExecutionPhase::Completed {
            break;
        }
    }
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.phase,
        ExecutionPhase::Completed
    );
    assert!(state.offensive.controllers.is_empty());
    assert!(state.active_destination_intent_ids.is_empty());
    assert!(state.offensive_plan(id).unwrap().objective_cells.iter().all(|c| state.control_at(*c) == Some(TerritorialControl::Controlled(FactionId::SideA))));
    assert_eq!(state.front_line_order(source).unwrap().edges(), &[edge(0)]);
}

#[test]
fn execution_manual_shift_advance_overrides_without_inheriting_automatic_goal_and_reconsiders_after_queue()
 {
    let (mut state, _, id) = execution_fixture();
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    for destination in [MicroHexCoord::new(-1, 0), MicroHexCoord::new(0, 0)] {
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: BATTALION_A,
                destination,
                append: true
            }),
            CommandResult::DestinationIntentSet { .. }
                | CommandResult::DestinationIntentAppended { .. }
        ));
    }
    assert_eq!(
        state
            .destination_intent(BATTALION_A)
            .unwrap()
            .destinations()
            .collect::<Vec<_>>(),
        vec![MicroHexCoord::new(-1, 0), MicroHexCoord::new(0, 0)]
    );
    advance_execution_ticks(&mut state, 1);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == BATTALION_A)
            .unwrap()
            .status,
        OffensiveParticipantStatus::ManualOverride
    );
    let manual = state.destination_intent(BATTALION_A).unwrap().clone();
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert_eq!(state.destination_intent(BATTALION_A), Some(&manual));
    execution_command(&mut state, id, ExecutionAction::Resume);
    for _ in 0..30 {
        advance_execution_ticks(&mut state, 1);
        if matches!(
            state.destination_intent(BATTALION_A).unwrap().source(),
            DestinationIntentSource::OffensivePlan { .. }
        ) {
            break;
        }
    }
    assert!(matches!(
        state.destination_intent(BATTALION_A).unwrap().source(),
        DestinationIntentSource::OffensivePlan { .. }
    ));
}

#[test]
fn execution_manual_move_shift_queue_survives_cancel_and_source_deletion() {
    for delete_source in [false, true] {
        let (mut state, source, id) = execution_fixture();
        execution_command(&mut state, id, ExecutionAction::Execute);
        advance_execution_ticks(&mut state, 1);
        for destination in [MicroHexCoord::new(-1, 0), MicroHexCoord::new(-2, 0)] {
            assert!(matches!(
                state.apply_command(&GameCommand::AppendMovementWaypoint {
                    unit_id: BATTALION_A,
                    destination
                }),
                CommandResult::MovementWaypointAppended { .. }
            ));
        }
        let manual = state.order(BATTALION_A).unwrap().clone();
        assert_eq!(manual.waypoint_count(), 2);
        if delete_source {
            state.apply_command(&GameCommand::DeleteFrontLineOrder {
                issuing_faction: FactionId::SideA,
                order_id: source,
            });
            assert!(state.offensive_plan(id).is_none());
        } else {
            execution_command(&mut state, id, ExecutionAction::Cancel);
        }
        assert_eq!(state.order(BATTALION_A), Some(&manual));
        assert!(state.offensive.controllers.is_empty());
        assert!(state.offensive.active.is_empty());
    }
}

#[test]
fn execution_unresolved_source_suspends_and_recovery_requires_explicit_resume() {
    let (mut state, _, id) = execution_fixture();
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    let fixed = state.offensive_plan(id).unwrap().objective_cells.clone();
    // Keep the objective hostile, remove the local continuous boundary.
    for q in 1..=6 {
        state
            .set_control(
                MicroHexCoord::new(q, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
    }
    advance_execution_ticks(&mut state, 1);
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.phase,
        ExecutionPhase::Paused
    );
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .suspended
            .is_some()
    );
    assert!(!state.has_active_destination_intent(BATTALION_A));
    for q in 1..=6 {
        state
            .set_control(
                MicroHexCoord::new(q, 0),
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
    }
    advance_execution_ticks(&mut state, 3);
    assert_eq!(
        state.offensive_plan_status(id),
        Some(crate::OffensivePlanStatus::Ready)
    );
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.phase,
        ExecutionPhase::Paused
    );
    assert_eq!(state.offensive_plan(id).unwrap().objective_cells, fixed);
    execution_command(&mut state, id, ExecutionAction::Resume);
}

#[test]
fn execution_clone_and_disposable_caches_produce_identical_migration_and_completion() {
    let (mut state, _, id) = execution_fixture();
    execution_command(&mut state, id, ExecutionAction::Execute);
    let mut copy = state.clone();
    for _ in 0..90 {
        copy.front_line_sector_partition_cache.clear();
        advance_execution_ticks(&mut state, 1);
        copy.advance_one_tick();
        assert_eq!(state, copy);
    }
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.phase,
        ExecutionPhase::Completed
    );
}

#[test]
fn execution_blocked_lane_stalls_without_detouring_or_idle_search_churn() {
    let (mut state, _, id) = execution_fixture();
    // Add a bypass to prove the unrestricted pathfinder could route around.
    for q in 0..=8 {
        state
            .map
            .insert(MicroHexTile::new(
                MicroHexCoord::new(q, 1),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
    }
    for id in 90..94 {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                FactionId::SideA,
                "Lane blocker",
                MicroHexCoord::new(2, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    assert!(matches!(
        crate::plan_advance_route(
            &state,
            BATTALION_A,
            MicroHexCoord::new(7, 0),
            crate::UNBOUNDED_ROUTE_HORIZON
        ),
        Ok(crate::AdvanceRoutePlan::Found(_))
    ));
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 3);
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .all(|p| p.status == OffensiveParticipantStatus::Stalled)
    );
    let searches = *state.destination_intent_route_search_count;
    let revision = state.offensive_plan_revision();
    advance_execution_ticks(&mut state, 25);
    assert_eq!(*state.destination_intent_route_search_count, searches);
    assert_eq!(state.offensive_plan_revision(), revision);
    assert!(state.destination_intents.is_empty());
}

#[test]
fn execution_combat_requires_activation_and_resumes_after_actual_victory() {
    let (mut state, _, id) = execution_fixture();
    let enemy = UnitId::new(99);
    state
        .insert_unit(Unit::new(
            enemy,
            FactionId::SideB,
            "Blocker",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    advance_execution_ticks(&mut state, 3);
    assert!(state.combats.is_empty());
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    let combat = state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap();
    assert!(matches!(
        state.destination_intent(BATTALION_A).unwrap().status(),
        DestinationIntentStatus::WaitingForCombat { .. }
    ));
    state
        .units
        .get_mut(&enemy)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(1),
            crate::UnitDisposition::Active,
        );
    advance_execution_ticks(&mut state, 8);
    assert_ne!(
        state.combat(combat).unwrap().status(),
        crate::CombatStatus::Active
    );
    assert!(state.unit(BATTALION_A).unwrap().position().q() >= 1);
    assert!(matches!(
        state.destination_intent(BATTALION_A).unwrap().source(),
        DestinationIntentSource::OffensivePlan { .. }
    ));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn execution_pause_withdraws_only_owned_attackers_from_shared_combat() {
    let (mut state, _, id) = execution_fixture();
    state.combat_rules.maximum_attackers = crate::ParticipationCapacity::new(3);
    state.combat_rules.maximum_active_attackers = crate::ParticipationCapacity::new(3);
    state.combat_rules.maximum_active_attackers_per_axis = crate::ParticipationCapacity::new(3);
    state
        .insert_unit(Unit::new(
            UnitId::new(99),
            FactionId::SideB,
            "Blocker",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let manual = UnitId::new(98);
    state
        .insert_unit(Unit::new(
            manual,
            FactionId::SideA,
            "Manual attacker",
            MicroHexCoord::new(0, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    let combat = state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap();
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![manual],
        target: MicroHexCoord::new(1, 0),
    });
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert_eq!(state.engagement_for_unit(manual), Some(combat));
    assert_eq!(state.engagement_for_unit(BATTALION_A), None);
    assert_eq!(state.engagement_for_unit(BATTALION_B), None);
    assert_eq!(
        state.combat(combat).unwrap().status(),
        crate::CombatStatus::Active
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    assert!(
        state
            .combat(combat)
            .unwrap()
            .attackers()
            .filter(|p| p.unit_id() != manual)
            .all(|p| p.state() == crate::ParticipantState::Withdrawn)
    );
    execution_command(&mut state, id, ExecutionAction::Resume);
    advance_execution_ticks(&mut state, 1);
    assert_eq!(state.engagement_for_unit(BATTALION_A), Some(combat));
    let admissions = state
        .combat(combat)
        .unwrap()
        .attackers()
        .map(|p| p.unit_id())
        .collect::<Vec<_>>();
    assert_eq!(
        admissions.len(),
        admissions.iter().collect::<BTreeSet<_>>().len()
    );
    state
        .units
        .get_mut(&UnitId::new(99))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(1),
            crate::UnitDisposition::Active,
        );
    advance_execution_ticks(&mut state, 8);
    // Rejoining must not fail eligibility against the old Withdrawn admission.
    // A newly encountered routed-only blocker may still reject further contact.
    assert!(
        !matches!(state.destination_intent(BATTALION_A).unwrap().status(),
        DestinationIntentStatus::Failed { reason: crate::DestinationIntentFailureReason::CombatFailed { combat_id } } if combat_id == combat)
    );
    assert!(state.unit(BATTALION_A).unwrap().position().q() >= 1);
}

#[test]
fn execution_corps_allocation_is_ordered_weighted_and_membership_removal_is_permanent() {
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    advance_execution_ticks(&mut state, 100);
    let id = match state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(4, r)).collect(),
    }) {
        CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) => id,
        other => panic!("{other:?}"),
    };
    let mut twin = state.clone();
    execution_command(&mut state, id, ExecutionAction::Execute);
    execution_command(&mut twin, id, ExecutionAction::Execute);
    assert_eq!(state, twin);
    let participants = &state.offensive_plan(id).unwrap().execution.participants;
    assert_eq!(
        participants
            .iter()
            .filter(|p| DIVISION_BATTALIONS.contains(&p.unit_id))
            .count(),
        2
    );
    assert_eq!(
        participants
            .iter()
            .filter(|p| BRIGADE_BATTALIONS.contains(&p.unit_id))
            .count(),
        4
    );
    let all = participants
        .iter()
        .flat_map(|p| p.objectives.iter())
        .copied()
        .collect::<BTreeSet<_>>();
    assert_eq!(all.len(), 7);
    assert!(
        participants
            .windows(2)
            .all(|pair| pair[0].objectives.last().unwrap().r()
                <= pair[1].objectives.first().unwrap().r())
    );
    state.apply_command(&GameCommand::SetFrontLineParticipation {
        issuing_faction: FactionId::SideA,
        order_id: source,
        formation: BRIGADE,
        participating: false,
    });
    advance_execution_ticks(&mut state, 1);
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .filter(|p| BRIGADE_BATTALIONS.contains(&p.unit_id))
            .all(|p| p.status == OffensiveParticipantStatus::Removed)
    );
    assert_eq!(state.offensive_plans().len(), 1);
    state.apply_command(&GameCommand::SetFrontLineParticipation {
        issuing_faction: FactionId::SideA,
        order_id: source,
        formation: BRIGADE,
        participating: true,
    });
    advance_execution_ticks(&mut state, 1);
    assert!(
        BRIGADE_BATTALIONS
            .iter()
            .all(|unit| !state.offensive.controllers.contains_key(unit))
    );
}

#[test]
fn execution_capability_loss_suspends_and_invalid_commands_are_transactional() {
    let (mut state, _, id) = execution_fixture();
    let before = state.clone();
    for (faction, action) in [
        (FactionId::SideB, ExecutionAction::Execute),
        (FactionId::SideA, ExecutionAction::Resume),
    ] {
        assert!(matches!(
            state.apply_command(&GameCommand::SetOffensiveExecution {
                issuing_faction: faction,
                plan_id: id,
                action
            }),
            CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(_))
        ));
        assert_eq!(state, before);
    }
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    let mut definition = state.oob().definition().clone();
    for record in &mut definition.formations {
        if record.id() == OWNER {
            *record = record
                .clone()
                .with_capabilities(FormationCapabilities::ORGANIC);
        }
    }
    state.install_order_of_battle(definition).unwrap();
    advance_execution_ticks(&mut state, 1);
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.phase,
        ExecutionPhase::Paused
    );
    assert!(state.offensive.controllers.is_empty());
    assert_eq!(state.offensive_plan(id).unwrap().owner, OWNER);
}

#[test]
fn execution_local_retry_does_not_replan_an_unrelated_offensive() {
    let mut state = corps_line_state();
    let mut plans = Vec::new();
    for (owner, edges, rows) in [
        (DIVISION, straight_front(0)[..6].to_vec(), [-2, -1]),
        (BRIGADE, straight_front(0)[8..].to_vec(), [2, 3]),
    ] {
        let source = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: owner,
            edges,
        }) {
            CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => {
                order_id
            }
            other => panic!("{other:?}"),
        };
        let objective_cells = rows.map(|r| MicroHexCoord::new(4, r)).to_vec();
        let id = match state.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: objective_cells.clone(),
        }) {
            CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) => id,
            other => panic!("{other:?}"),
        };
        for cell in objective_cells {
            for slot in 0..4 {
                let unit_id = UnitId::new(60_000 + ((cell.r() + 3) as u32) * 4 + slot);
                state
                    .insert_unit(Unit::new(
                        unit_id,
                        FactionId::SideA,
                        "Local blocker",
                        cell,
                        MovementProfile::ProvisionalGround,
                    ))
                    .unwrap();
            }
        }
        plans.push(id);
    }
    advance_execution_ticks(&mut state, 100);
    for &id in &plans {
        execution_command(&mut state, id, ExecutionAction::Execute);
    }
    advance_execution_ticks(&mut state, 3);
    let other = state.offensive_plan(plans[1]).unwrap().clone();
    let searches = *state.destination_intent_route_search_count;
    // A local occupancy event wakes only the lane that contains this cell.
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(60_004),
        destination: MicroHexCoord::new(5, -2),
    });
    advance_execution_ticks(&mut state, 8);
    assert!(*state.destination_intent_route_search_count > searches);
    assert_eq!(state.offensive_plan(plans[1]), Some(&other));
    assert_eq!(state.offensive_plans().len(), 2);
}

#[test]
fn execution_defeated_participant_is_released_without_absorbing_replacements() {
    let (mut state, _, id) = execution_fixture();
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    state.defeat_unit(BATTALION_A);
    advance_execution_ticks(&mut state, 1);
    assert!(!state.offensive.controllers.contains_key(&BATTALION_A));
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == BATTALION_A)
            .unwrap()
            .status,
        OffensiveParticipantStatus::Removed
    );
    assert!(state.offensive.controllers.contains_key(&BATTALION_B));
    assert!(!state.has_active_destination_intent(BATTALION_A));
}

#[test]
fn execution_cancelled_contact_never_repeats_without_explicit_reactivation() {
    let (mut state, _, id) = execution_fixture();
    state
        .insert_unit(Unit::new(
            UnitId::new(99),
            FactionId::SideB,
            "Blocker",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    let combat_id = state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap();
    state.apply_command(&GameCommand::CancelCombat { combat_id });
    advance_execution_ticks(&mut state, 1);
    let searches = *state.destination_intent_route_search_count;
    advance_execution_ticks(&mut state, 20);
    assert_eq!(state.combats.len(), 1);
    assert_eq!(*state.destination_intent_route_search_count, searches);
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .all(|p| p.status == OffensiveParticipantStatus::Failed)
    );
    execution_command(&mut state, id, ExecutionAction::Pause);
    advance_execution_ticks(&mut state, 3);
    assert_eq!(state.combats.len(), 1);
    execution_command(&mut state, id, ExecutionAction::Resume);
    advance_execution_ticks(&mut state, 1);
    assert!(state.active_combat_at(MicroHexCoord::new(1, 0)).is_some());
}

#[test]
fn execution_manual_contact_queue_survives_resume_and_pause_of_shared_attackers() {
    let (mut state, _, id) = execution_fixture();
    state
        .insert_unit(Unit::new(
            UnitId::new(99),
            FactionId::SideB,
            "Blocker",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    execution_command(&mut state, id, ExecutionAction::Execute);
    advance_execution_ticks(&mut state, 1);
    let before = state.clone();
    assert!(matches!(
        state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: BATTALION_A,
            destination: MicroHexCoord::new(8, 0),
            append: true
        }),
        CommandResult::UnitEngaged { .. }
    ));
    assert_eq!(state, before);
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert!(state.active_combat_at(MicroHexCoord::new(1, 0)).is_none());
    for (destination, append) in [
        (MicroHexCoord::new(1, 0), false),
        (MicroHexCoord::new(8, 0), true),
    ] {
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: BATTALION_A,
                destination,
                append
            }),
            CommandResult::DestinationIntentSet { .. }
                | CommandResult::DestinationIntentAppended { .. }
        ));
    }
    let manual = state.destination_intent(BATTALION_A).unwrap().clone();
    let combat = state.engagement_for_unit(BATTALION_A).unwrap();
    execution_command(&mut state, id, ExecutionAction::Resume);
    advance_execution_ticks(&mut state, 1);
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert_eq!(state.destination_intent(BATTALION_A), Some(&manual));
    assert_eq!(state.engagement_for_unit(BATTALION_A), Some(combat));
    assert_eq!(state.engagement_for_unit(BATTALION_B), None);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

/// Six operationally participating Battalions, several simultaneous contacts,
/// plus a manual attacker sharing one contact. No fixture-specific AI policy.
fn corps_contacts_fixture() -> (
    GameState,
    FrontLineOrderId,
    OffensivePlanId,
    UnitId,
    crate::CombatId,
) {
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    advance_execution_ticks(&mut state, 100);
    let id = match state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(4, r)).collect(),
    }) {
        CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) => id,
        other => panic!("{other:?}"),
    };
    for r in -8..=8 {
        state
            .insert_unit(Unit::new(
                UnitId::new((60000 + r) as u32),
                FactionId::SideB,
                "Blocking frontage",
                MicroHexCoord::new(1, r),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    execution_command(&mut state, id, ExecutionAction::Execute);
    for _ in 0..3 {
        advance_execution_ticks(&mut state, 1);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert!(state.active_combat_ids.len() >= 2);
    let participant = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|p| state.engagement_for_unit(p.unit_id).is_some())
        .unwrap()
        .unit_id;
    let combat = state.engagement_for_unit(participant).unwrap();
    let origin = state.unit(participant).unwrap().position();
    state
        .insert_unit(Unit::new(
            UnitId::new(61000),
            FactionId::SideA,
            "Shared manual attacker",
            origin,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(61000)],
        target: state.combat(combat).unwrap().target(),
    });
    assert_eq!(state.engagement_for_unit(UnitId::new(61000)), Some(combat));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    for (uid, faction, q) in [(62000, FactionId::SideA, 10), (62001, FactionId::SideB, 11)] {
        state
            .insert_unit(Unit::new(
                UnitId::new(uid),
                faction,
                "Unrelated combat",
                MicroHexCoord::new(q, 8),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(62000)],
        target: MicroHexCoord::new(11, 8),
    });
    assert!(state.engagement_for_unit(UnitId::new(62000)).is_some());
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    (state, source, id, participant, combat)
}

#[test]
fn execution_corps_multiple_contacts_partial_failure_and_continued_ticks_preserve_indexes() {
    let (mut state, _, id, participant, shared) = corps_contacts_fixture();
    state
        .units
        .get_mut(&participant)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(1000),
            crate::UnitDisposition::Active,
        );
    let mut twin = state.clone();
    for _ in 0..180 {
        advance_execution_ticks(&mut state, 1);
        twin.front_line_sector_partition_cache.clear();
        twin.advance_one_tick();
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        assert_eq!(twin.validate_combat_indexes(), Ok(()));
        assert_eq!(state, twin);
    }
    assert!(
        state
            .combat(shared)
            .unwrap()
            .attackers()
            .any(|p| p.unit_id() == participant && p.state() == crate::ParticipantState::Routed)
    );
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == participant)
            .unwrap()
            .status,
        OffensiveParticipantStatus::Failed
    );
    // Recovery does not initiate an unrequested repeat of the failed attack.
    assert_eq!(state.engagement_for_unit(participant), None);
}

#[test]
fn execution_engaged_lifecycle_membership_and_source_transitions_preserve_other_combats() {
    let (baseline, source, id, participant, shared) = corps_contacts_fixture();
    for transition in 0..7 {
        let mut state = baseline.clone();
        let unrelated = state.engagement_for_unit(UnitId::new(62000)).unwrap();
        match transition {
            0 => execution_command(&mut state, id, ExecutionAction::Pause),
            1 => execution_command(&mut state, id, ExecutionAction::Cancel),
            2 => {
                // An engaged manual replacement is rejected without dismantling its contact.
                let before = state.clone();
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id: participant,
                    destination: MicroHexCoord::new(-2, 0),
                    append: false,
                });
                assert_eq!(state, before);
            }
            3 => {
                let formation = if DIVISION_BATTALIONS.contains(&participant) {
                    DIVISION
                } else {
                    BRIGADE
                };
                state.apply_command(&GameCommand::SetFrontLineParticipation {
                    issuing_faction: FactionId::SideA,
                    order_id: source,
                    formation,
                    participating: false,
                });
            }
            4 => {
                capture_column(&mut state, 1);
            }
            5 => {
                for q in 1..=8 {
                    capture_column(&mut state, q);
                }
            }
            _ => {
                state.defeat_unit(participant);
            }
        }
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        // Lifecycle cleanup must retain the unrelated active combat and the manual admission.
        assert_eq!(
            state.combat(unrelated).unwrap().status(),
            crate::CombatStatus::Active
        );
        assert_eq!(state.engagement_for_unit(UnitId::new(61000)), Some(shared));
        for _ in 0..24 {
            advance_execution_ticks(&mut state, 1);
            assert_eq!(state.validate_combat_indexes(), Ok(()));
        }
    }
}
