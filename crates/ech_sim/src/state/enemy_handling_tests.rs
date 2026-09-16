// Included in the elastic-frontline integration fixture.
fn cohesion_enemy_fixture(
    policy: crate::OffensiveEnemyHandling,
    defenders: usize,
) -> (GameState, OffensivePlanId, MicroHexCoord) {
    let (mut state, plan) = v2_fixture(0);
    let target = MicroHexCoord::new(-1, 1);
    state
        .set_control(target, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    for index in 0..defenders {
        state
            .insert_unit(Unit::new(
                UnitId::new(500 + index as u32),
                FactionId::SideB,
                "Geometrically separated opponent",
                target,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    advance_execution_ticks(&mut state, 1);
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveEnemyHandling {
            issuing_faction: FactionId::SideA,
            plan_id: plan,
            policy,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::PolicyChanged(plan))
    );
    execution_command(&mut state, plan, ExecutionAction::Execute);
    (state, plan, target)
}

#[test]
fn cohesion_enemy_policy_is_plan_owned_serializable_and_idempotent() {
    use crate::OffensiveEnemyHandling as Policy;
    let (mut state, plan, _) = cohesion_enemy_fixture(Policy::Balanced, 1);
    for policy in [
        Policy::ObjectivePriority,
        Policy::Balanced,
        Policy::ReductionPriority,
    ] {
        let command = GameCommand::SetOffensiveEnemyHandling {
            issuing_faction: FactionId::SideA,
            plan_id: plan,
            policy,
        };
        assert_eq!(
            serde_json::from_str::<GameCommand>(&serde_json::to_string(&command).unwrap()).unwrap(),
            command
        );
        state.apply_command(&command);
        let snapshot = state.clone();
        state.apply_command(&command);
        assert_eq!(state, snapshot);
    }
    let before = state.clone();
    assert!(matches!(
        state.apply_command(&GameCommand::SetOffensiveEnemyHandling {
            issuing_faction: FactionId::SideB,
            plan_id: plan,
            policy: Policy::ObjectivePriority,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(
            OffensivePlanRejection::WrongFaction
        ))
    ));
    assert_eq!(state, before);
    advance_execution_ticks(&mut state, 1);
    let plan = state.offensive_plan(plan).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::OffensivePlan>(&serde_json::to_string(plan).unwrap())
            .unwrap(),
        *plan
    );
}

#[test]
fn cohesion_objective_priority_contains_and_keeps_main_progress() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ObjectivePriority, 1);
    let objective = state.offensive_plan(plan).unwrap().objective_cells.clone();
    advance_execution_ticks(&mut state, 1);
    let record = state.offensive_plan(plan).unwrap();
    assert_eq!(record.objective_cells, objective);
    let task = record
        .execution
        .local_tasks
        .active
        .values()
        .next()
        .expect("local separated group");
    assert_eq!(task.kind, crate::OffensiveLocalTaskKind::Contain);
    assert_eq!(task.participants.len(), 1);
    assert!(task.assigned_containment_power >= task.required_containment_power);
    assert_eq!(state.active_combat_at(target), None);
    assert!(
        record
            .execution
            .participants
            .iter()
            .any(|p| !task.participants.contains(&p.unit_id)
                && p.status == OffensiveParticipantStatus::Advancing)
    );
}

#[test]
fn cohesion_balanced_reduces_cheap_group_but_rejects_excessive_diversion() {
    for (defenders, reduces) in [(1, true), (3, false)] {
        let (mut state, plan, target) =
            cohesion_enemy_fixture(crate::OffensiveEnemyHandling::Balanced, defenders);
        advance_execution_ticks(&mut state, 1);
        let record = state.offensive_plan(plan).unwrap();
        let task = record
            .execution
            .local_tasks
            .active
            .values()
            .next()
            .expect("local task");
        assert_eq!(task.kind == crate::OffensiveLocalTaskKind::Reduce, reduces);
        assert_eq!(state.active_combat_at(target).is_some(), reduces);
        assert!(task.participants.len() <= record.execution.participants.len() / 2);
        assert_eq!(
            record.objective_cells,
            vec![MicroHexCoord::new(7, 0), MicroHexCoord::new(8, 0)]
        );
    }
}

#[test]
fn cohesion_reduction_priority_uses_existing_combat_without_distant_hunting() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ReductionPriority, 2);
    let distant = MicroHexCoord::new(-5, 1);
    state
        .set_control(distant, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state
        .insert_unit(Unit::new(
            UnitId::new(600),
            FactionId::SideB,
            "Distant opponent",
            distant,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    advance_execution_ticks(&mut state, 1);
    let record = state.offensive_plan(plan).unwrap();
    let task = record
        .execution
        .local_tasks
        .active
        .values()
        .next()
        .expect("reduction task");
    assert_eq!(task.kind, crate::OffensiveLocalTaskKind::Reduce);
    assert!(task.cells.contains(&target));
    assert!(
        !record
            .execution
            .local_tasks
            .active
            .values()
            .any(|task| task.cells.contains(&distant))
    );
    let combat = state
        .combat(
            state
                .active_combat_at(target)
                .expect("existing attack engine"),
        )
        .unwrap();
    assert!(combat.active_attackers().count() >= 2);
    assert!(
        task.participants.iter().all(|unit| state
            .destination_intent(*unit)
            .is_some_and(|intent| intent.source()
                == (DestinationIntentSource::OffensivePlan { plan_id: plan })))
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn cohesion_reduction_completion_rejoins_the_authored_main_objective() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::Balanced, 1);
    state
        .units
        .get_mut(&UnitId::new(500))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(100),
            crate::UnitDisposition::Active,
        );
    advance_execution_ticks(&mut state, 1);
    let task = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .local_tasks
        .active
        .values()
        .next()
        .unwrap()
        .clone();
    assert_eq!(task.kind, crate::OffensiveLocalTaskKind::Reduce);
    let original = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| (p.unit_id, p.objectives.clone(), p.lane.clone()))
        .collect::<Vec<_>>();
    let mut twin = state.clone();
    for _ in 0..100 {
        advance_execution_ticks(&mut state, 1);
        advance_execution_ticks(&mut twin, 1);
        assert_eq!(state, twin);
    }
    let record = state.offensive_plan(plan).unwrap();
    assert!(record.execution.local_tasks.active.is_empty());
    assert_eq!(
        record.objective_cells,
        vec![MicroHexCoord::new(7, 0), MicroHexCoord::new(8, 0)]
    );
    assert_eq!(
        record
            .execution
            .participants
            .iter()
            .map(|p| (p.unit_id, p.objectives.clone(), p.lane.clone()))
            .collect::<Vec<_>>(),
        original
    );
    assert!(
        task.participants
            .iter()
            .any(|unit| state.unit(*unit).unwrap().position().q() > target.q() + 1)
    );
    assert!(
        task.participants
            .iter()
            .all(|unit| state.operational_reintegration_decision(*unit).is_some())
    );
}

#[test]
fn cohesion_containment_disappearance_releases_ownership_and_keeps_manual_queues() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ObjectivePriority, 1);
    advance_execution_ticks(&mut state, 1);
    let unit = *state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .local_tasks
        .active
        .values()
        .next()
        .unwrap()
        .participants
        .first()
        .unwrap();
    let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: MicroHexCoord::new(-2, 0),
    });
    assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
    state.apply_command(&GameCommand::AppendMovementWaypoint {
        unit_id: unit,
        destination: MicroHexCoord::new(-3, 0),
    });
    let manual = state.order(unit).unwrap().clone();
    state.defeat_unit(UnitId::new(500));
    state
        .set_control(target, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    // Authoritative planning without a movement pulse proves the queue is untouched.
    state.reconcile_pending_front_lines();
    state.process_offensive_executions();
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .local_tasks
            .active
            .is_empty()
    );
    assert_eq!(state.order(unit), Some(&manual));
}

#[test]
fn cohesion_geometric_containment_has_no_combat_or_logistical_side_effects() {
    let (mut state, plan, _) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ObjectivePriority, 1);
    let before = state.unit(UnitId::new(500)).unwrap().clone();
    advance_execution_ticks(&mut state, 5);
    assert_eq!(state.unit(UnitId::new(500)), Some(&before));
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .local_tasks
            .active
            .values()
            .all(|task| task.kind == crate::OffensiveLocalTaskKind::Contain)
    );
}

#[test]
fn cohesion_enemy_diversion_keeps_an_available_main_participant_with_manual_overrides() {
    let (mut state, plan, _) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ReductionPriority, 2);
    for unit in [BATTALION_A, BATTALION_B] {
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: unit,
                destination: MicroHexCoord::new(-2, 0),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
    }
    let manual = [BATTALION_A, BATTALION_B].map(|unit| (unit, state.order(unit).unwrap().clone()));
    state.reconcile_pending_front_lines();
    state.process_offensive_executions();
    let record = state.offensive_plan(plan).unwrap();
    let tasked = record
        .execution
        .local_tasks
        .active
        .values()
        .flat_map(|task| task.participants.iter().copied())
        .collect::<BTreeSet<_>>();
    assert!(tasked.len() <= 1);
    assert!(record.execution.participants.iter().any(|p| {
        ![BATTALION_A, BATTALION_B].contains(&p.unit_id)
            && !tasked.contains(&p.unit_id)
            && p.status == OffensiveParticipantStatus::Advancing
    }));
    for (unit, order) in manual {
        assert_eq!(state.order(unit), Some(&order));
    }
}

#[test]
fn cohesion_distant_enemy_changes_do_not_reconsider_or_churn_retained_tasks() {
    let (mut state, plan, _) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ObjectivePriority, 1);
    advance_execution_ticks(&mut state, 1);
    let snapshot = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .local_tasks
        .clone();
    let revision = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .planner_revision;
    // Outside participant radius 3 and every authored lane's immediate shell.
    let distant = MicroHexCoord::new(-5, 1);
    state
        .set_control(distant, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.process_offensive_executions();
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.local_tasks,
        snapshot
    );
    assert_eq!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .planner_revision,
        revision
    );
}

#[test]
fn cohesion_failed_reduction_participants_cannot_recycle_through_policy_changes() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::Balanced, 1);
    advance_execution_ticks(&mut state, 1);
    let participants = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .local_tasks
        .active
        .values()
        .next()
        .unwrap()
        .participants
        .clone();
    let combat = state.active_combat_at(target).unwrap();
    state.cancel_combat(combat);
    advance_execution_ticks(&mut state, 2);
    for policy in [
        crate::OffensiveEnemyHandling::ObjectivePriority,
        crate::OffensiveEnemyHandling::ReductionPriority,
    ] {
        state.apply_command(&GameCommand::SetOffensiveEnemyHandling {
            issuing_faction: FactionId::SideA,
            plan_id: plan,
            policy,
        });
        advance_execution_ticks(&mut state, 1);
        let execution = &state.offensive_plan(plan).unwrap().execution;
        assert!(participants.iter().all(|unit| {
            execution
                .participants
                .iter()
                .find(|p| p.unit_id == *unit)
                .is_some_and(|p| p.status == OffensiveParticipantStatus::Failed)
        }));
        assert!(
            participants
                .iter()
                .all(|unit| !state.has_active_destination_intent(*unit))
        );
        assert!(execution.failed_contacts.contains(&target));
    }
}

#[test]
fn cohesion_reduction_pause_releases_only_owned_tasks_and_preserves_identity_allocator() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::Balanced, 1);
    advance_execution_ticks(&mut state, 1);
    let task = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .local_tasks
        .active
        .values()
        .next()
        .unwrap()
        .clone();
    let objective = state.offensive_plan(plan).unwrap().objective_cells.clone();
    execution_command(&mut state, plan, ExecutionAction::Pause);
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .local_tasks
            .active
            .is_empty()
    );
    assert!(
        task.participants
            .iter()
            .all(|unit| !state.has_active_destination_intent(*unit))
    );
    assert_eq!(state.active_combat_at(target), None);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    execution_command(&mut state, plan, ExecutionAction::Resume);
    advance_execution_ticks(&mut state, 1);
    let record = state.offensive_plan(plan).unwrap();
    assert_eq!(record.objective_cells, objective);
    assert!(
        record
            .execution
            .local_tasks
            .active
            .keys()
            .all(|id| id.0 > task.id.0)
    );
}

#[test]
fn cohesion_friendly_objective_rejoin_revokes_a_compromised_automatic_bridge() {
    let (mut state, plan, _) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ObjectivePriority, 0);
    execution_command(&mut state, plan, ExecutionAction::Pause);
    let position = state.unit(BATTALION_A).unwrap().position();
    state
        .enter_unit_coordinate(
            BATTALION_A,
            position,
            MicroHexCoord::new(-1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    state
        .enter_unit_coordinate(
            BATTALION_A,
            MicroHexCoord::new(-1, 0),
            MicroHexCoord::new(-2, 1),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    execution_command(&mut state, plan, ExecutionAction::Resume);
    advance_execution_ticks(&mut state, 1);
    let destination = state
        .destination_intent(BATTALION_A)
        .unwrap()
        .current_destination()
        .expect("bounded friendly rejoin");
    let participant = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|p| p.unit_id == BATTALION_A)
        .unwrap();
    assert!(!participant.lane.contains(&destination));
    state
        .set_control(
            destination,
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state.reconcile_pending_front_lines();
    state.process_offensive_executions();
    assert!(
        !state
            .destination_intent(BATTALION_A)
            .is_some_and(|intent| intent.status().is_active()
                && intent.current_destination() == Some(destination))
    );
    assert_eq!(
        state.control_at(destination),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    assert_eq!(state.active_combat_at(destination), None);
}

#[test]
fn cohesion_enemy_wake_predicate_matches_complete_observation_domain_after_movement() {
    let (mut state, plan, _) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ObjectivePriority, 1);
    advance_execution_ticks(&mut state, 1);
    let mut execution = state.offensive_plan(plan).unwrap().execution.clone();
    // A retained bridge may extend beyond the current participant's immediate shell.
    execution.local_tasks.rejoin_cells.insert(
        BATTALION_A,
        BTreeSet::from([MicroHexCoord::new(-4, -1), MicroHexCoord::new(-4, 0)]),
    );
    for position in [
        MicroHexCoord::new(0, 0),
        MicroHexCoord::new(-1, 0),
        MicroHexCoord::new(-2, 0),
    ] {
        let previous = state.unit(BATTALION_A).unwrap().position();
        if previous != position {
            state
                .enter_unit_coordinate(
                    BATTALION_A,
                    previous,
                    position,
                    UnitEntryCause::OrdinaryMovement,
                )
                .unwrap();
        }
        let watched = state.enemy_handling_watched_cells(&execution);
        for q in -7..=10 {
            for r in -4..=4 {
                let cell = MicroHexCoord::new(q, r);
                assert_eq!(
                    state.enemy_handling_wakes_at(&execution, &[cell]),
                    watched.contains(&cell),
                    "{position:?}/{cell:?}"
                );
            }
        }
        assert!(!state.enemy_handling_wakes_at(&execution, &[]));
        assert!(
            !state.enemy_handling_wakes_at(&execution, &[MicroHexCoord::new(i32::MIN, i32::MAX)])
        );
    }
}

#[test]
fn cohesion_last_hostile_combat_unit_disappearing_releases_task_despite_noncombat_remnant() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::ObjectivePriority, 1);
    let headquarters = UnitId::new(700);
    state
        .insert_unit(Unit::new_with_role(
            headquarters,
            FactionId::SideB,
            "Noncombat remnant",
            target,
            MovementProfile::ProvisionalGround,
            crate::UnitRole::Headquarters,
        ))
        .unwrap();
    advance_execution_ticks(&mut state, 1);
    let task = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .local_tasks
        .active
        .values()
        .next()
        .expect("combat threat needs containment")
        .clone();
    assert!(!task.participants.is_empty());
    let headquarters_before = state.unit(headquarters).unwrap().clone();
    state.defeat_unit(UnitId::new(500));
    advance_execution_ticks(&mut state, 2);
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .local_tasks
            .active
            .is_empty()
    );
    assert!(
        task.participants
            .iter()
            .all(|unit| state.operational_reintegration_decision(*unit).is_some())
    );
    assert_eq!(state.unit(headquarters), Some(&headquarters_before));
    assert_eq!(
        state.offensive_plan(plan).unwrap().objective_cells,
        vec![MicroHexCoord::new(7, 0), MicroHexCoord::new(8, 0)]
    );
}
