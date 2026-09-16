// A settled owned line, displaced idle battalions and a still-valid player objective.
fn ownership_fixture() -> (GameState, FrontLineOrderId, OffensivePlanId) {
    let (mut state, source) = cohesion_fixture();
    let plan = create_objective(&mut state, source);
    execution_command(&mut state, plan, ExecutionAction::Execute);
    let units = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .clone();
    for (index, p) in units.iter().enumerate() {
        state.clear_order_for_engagement(p.unit_id);
        let rear = MicroHexCoord::new(-2, index as i32 - 2);
        let origin = state.unit(p.unit_id).unwrap().position();
        for cell in origin.line_to(rear).skip(1) {
            state
                .enter_unit_coordinate(
                    p.unit_id,
                    state.unit(p.unit_id).unwrap().position(),
                    cell,
                    UnitEntryCause::FrontlineDeployment,
                )
                .unwrap();
        }
    }
    for (index, r) in [-2, 0, 2].into_iter().enumerate() {
        state
            .insert_unit(Unit::new(
                UnitId::new(800 + index as u32),
                FactionId::SideB,
                "Frontage threat",
                MicroHexCoord::new(1, r),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state.reconcile_pending_front_lines();
    assert!(
        state
            .frontage_coverage_observation(source)
            .unwrap()
            .count(crate::FrontageCoverageCondition::CriticalGap)
            > 0
    );
    assert!(units.iter().all(|p| {
        !state
            .order(p.unit_id)
            .is_some_and(|o| o.status().is_active())
            && state.engagement_for_unit(p.unit_id).is_none()
    }));
    (state, source, plan)
}

#[test]
fn ownership_native_idle_offensive_repairs_critical_frontage() {
    let (mut state, source, plan) = ownership_fixture();
    let objective = state.offensive_plan(plan).unwrap().objective_cells.clone();
    state.process_offensive_executions();
    assert!(
        state
            .frontage_coverage_observation(source)
            .unwrap()
            .windows
            .iter()
            .any(|w| w.incoming_power > 0),
        "physically idle player-owned participants must receive useful coverage work"
    );
    assert_eq!(
        state.offensive_plan(plan).unwrap().objective_cells,
        objective
    );
}

#[test]
fn ownership_native_reduction_end_and_idle_stack_repair_share_one_controller() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::Balanced, 1);
    state.advance_one_tick();
    let source = state.offensive_plan(plan).unwrap().source;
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
    let combat = state.active_combat_at(target).unwrap();
    state.defeat_unit(UnitId::new(500));
    state.resolve_combat_pulse(combat);
    let participants = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .clone();
    for (index, p) in participants.iter().enumerate() {
        state.complete_offensive_step(p.unit_id);
        let origin = state.unit(p.unit_id).unwrap().position();
        for cell in origin
            .line_to(MicroHexCoord::new(-2, (index % 2) as i32 - 1))
            .skip(1)
        {
            state
                .enter_unit_coordinate(
                    p.unit_id,
                    state.unit(p.unit_id).unwrap().position(),
                    cell,
                    UnitEntryCause::FrontlineDeployment,
                )
                .unwrap();
        }
    }
    state
        .insert_unit(Unit::new(
            UnitId::new(801),
            FactionId::SideB,
            "Critical main frontage contact",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.reconcile_pending_front_lines();
    assert!(
        state
            .frontage_coverage_observation(source)
            .unwrap()
            .count(crate::FrontageCoverageCondition::CriticalGap)
            > 0
    );
    assert!(participants.iter().all(|p| {
        state
            .operational_unit_diagnostic(p.unit_id)
            .unwrap()
            .physical
            == "Idle"
    }));
    let objective = state.offensive_plan(plan).unwrap().objective_cells.clone();
    state.process_offensive_executions();
    let execution = &state.offensive_plan(plan).unwrap().execution;
    assert!(execution.local_tasks.active.is_empty());
    assert!(
        task.participants
            .iter()
            .all(|id| execution.local_tasks.last_completed.get(id) == Some(&task.id))
    );
    assert!(!execution.safety.holds.is_empty());
    assert!(
        execution
            .safety
            .holds
            .keys()
            .all(|id| state.order(*id).is_some_and(|o| o.status().is_active()))
    );
    assert_eq!(
        state.offensive_plan(plan).unwrap().objective_cells,
        objective
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn ownership_covered_front_does_not_divert_objective_participants() {
    let (mut state, plan) = v2_fixture(0);
    execution_command(&mut state, plan, ExecutionAction::Execute);
    let source = state.offensive_plan(plan).unwrap().source;
    let observation = state.frontage_coverage_observation(source).unwrap();
    assert_eq!(
        observation.count(crate::FrontageCoverageCondition::Covered),
        observation.windows.len()
    );
    state.process_offensive_executions();
    let execution = &state.offensive_plan(plan).unwrap().execution;
    assert!(execution.safety.holds.is_empty());
    assert!(
        execution
            .participants
            .iter()
            .any(|p| p.status == OffensiveParticipantStatus::Advancing)
    );
}

#[test]
fn ownership_all_enemy_policies_yield_to_critical_safety_and_keep_intent() {
    for policy in [
        crate::OffensiveEnemyHandling::ObjectivePriority,
        crate::OffensiveEnemyHandling::Balanced,
        crate::OffensiveEnemyHandling::ReductionPriority,
    ] {
        let (mut state, _, plan) = ownership_fixture();
        state.set_offensive_enemy_handling(FactionId::SideA, plan, policy);
        let before = state.offensive_plan(plan).unwrap().clone();
        state.process_offensive_executions();
        let after = state.offensive_plan(plan).unwrap();
        assert!(!after.execution.safety.holds.is_empty());
        assert_eq!(
            (
                after.id,
                after.source,
                after.enemy_handling,
                after.execution.posture,
                &after.objective_cells
            ),
            (
                before.id,
                before.source,
                before.enemy_handling,
                before.execution.posture,
                &before.objective_cells
            )
        );
        assert_eq!(after.execution.phase, ExecutionPhase::Active);
        assert!(
            after
                .execution
                .safety
                .holds
                .keys()
                .all(|id| state.offensive.controllers.get(id) == Some(&plan))
        );
        assert!(after.execution.safety.holds.keys().all(|id| {
            !after
                .execution
                .local_tasks
                .active
                .values()
                .any(|t| t.participants.contains(id))
        }));
    }
}

#[test]
fn ownership_waiting_reserve_repairs_critical_but_thin_does_not_consume_reserve() {
    let (mut state, _, plan) = ownership_fixture();
    let ids = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect();
    state
        .offensive
        .records
        .get_mut(&plan)
        .unwrap()
        .execution
        .reserves
        .selected = ids;
    state.process_offensive_executions();
    let execution = &state.offensive_plan(plan).unwrap().execution;
    assert!(!execution.safety.reserve_donors.is_empty());
    assert!(
        execution
            .safety
            .holds
            .keys()
            .all(|id| !execution.reserves.selected.contains(id))
    );

    let (mut state, source) = cohesion_fixture();
    let plan = create_objective(&mut state, source);
    reserve_policy_command(&mut state, plan, crate::OffensiveReservePolicy::Percent30);
    execution_command(&mut state, plan, ExecutionAction::Execute);
    let source = state.offensive_plan(plan).unwrap().source;
    let record = state.offensive_plan(plan).unwrap().clone();
    for p in &record.execution.participants {
        state
            .units
            .get_mut(&p.unit_id)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(10),
                crate::UnitDisposition::Active,
            );
    }
    assert!(
        state
            .frontage_coverage_observation(source)
            .unwrap()
            .count(crate::FrontageCoverageCondition::Thin)
            > 0
    );
    let record = state.offensive_plan(plan).unwrap().clone();
    let mut execution = record.execution.clone();
    let reserve = execution.participants[0].unit_id;
    execution.reserves.selected.insert(reserve);
    state.coordinate_offensive_safety(&record, &mut execution);
    assert!(execution.safety.holds.is_empty());
    assert!(execution.reserves.selected.contains(&reserve));
}

#[test]
fn ownership_manual_move_shift_and_attack_are_hard() {
    let (mut state, _, plan) = ownership_fixture();
    let ids = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect::<Vec<_>>();
    let unit = ids[0];
    let pos = state.unit(unit).unwrap().position();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: MicroHexCoord::new(-3, pos.r()),
    });
    state.apply_command(&GameCommand::AppendMovementWaypoint {
        unit_id: unit,
        destination: MicroHexCoord::new(-4, pos.r()),
    });
    let manual = state.order(unit).unwrap().clone();
    assert_eq!(manual.source(), MovementPlanSource::Direct);
    state.process_offensive_executions();
    assert_eq!(state.order(unit), Some(&manual));
    assert!(
        !state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .safety
            .holds
            .contains_key(&unit)
    );
    assert!(state.operational_unit_diagnostic(unit).unwrap().hard);

    let (mut state, plan) = v2_fixture(1);
    execution_command(&mut state, plan, ExecutionAction::Execute);
    let attacker = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .find(|id| {
            state
                .attack_eligibility(*id, MicroHexCoord::new(1, 0))
                .is_ok()
        })
        .unwrap();
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![attacker],
        target: MicroHexCoord::new(1, 0),
    });
    let combat = state.engagement_for_unit(attacker).unwrap();
    state.process_offensive_executions();
    assert_eq!(state.engagement_for_unit(attacker), Some(combat));
    assert_eq!(
        state.operational_unit_diagnostic(attacker).unwrap().role,
        "Manual"
    );
}

#[test]
fn ownership_insufficient_force_retains_deficit_and_settles() {
    let (mut state, _, plan) = ownership_fixture();
    let ids = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect::<Vec<_>>();
    for id in ids.iter().skip(1) {
        state.defeat_unit(*id);
    }
    state.advance_ticks(100);
    let execution = state.offensive_plan(plan).unwrap().execution.clone();
    assert!(execution.safety.critical_deficit > 0);
    assert!(execution.safety.missing_power > 0);
    assert!(execution.safety.holds.len() <= 1);
    assert_eq!(execution.phase, ExecutionPhase::Active);
    state.reset_work_diagnostics();
    state.advance_ticks(100);
    assert_eq!(state.offensive_plan(plan).unwrap().execution, execution);
    assert_eq!(state.work_diagnostics().coverage_repairs, 0);
    assert_eq!(state.work_diagnostics().operational_reintegrations, 0);
    assert_eq!(state.work_diagnostics().offensive_planner_revisions, 0);
}

#[test]
fn ownership_stable_holds_clone_progression_and_passive_diagnostics() {
    let (mut state, _, plan) = ownership_fixture();
    let mut twin = state.clone();
    for _ in 0..120 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
    }
    let before = state.clone();
    let work = state.work_diagnostics();
    for p in &state.offensive_plan(plan).unwrap().execution.participants {
        let d = state.operational_unit_diagnostic(p.unit_id).unwrap();
        assert!(!d.next.is_empty() && !d.reason.is_empty());
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
    let duties = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .safety
        .holds
        .clone();
    assert!(!duties.is_empty());
    state.reset_work_diagnostics();
    state.advance_ticks(100);
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.safety.holds,
        duties
    );
    assert_eq!(state.work_diagnostics().coverage_repairs, 0);
    let record = state.offensive_plan(plan).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::OffensivePlan>(&serde_json::to_string(record).unwrap())
            .unwrap(),
        *record
    );
}

#[test]
fn ownership_capable_ad_hoc_source_uses_identical_safety_allocation() {
    let (mut state, source, plan) = ownership_fixture();
    let mut twin = state.clone();
    let owner = state.offensive_plan(plan).unwrap().owner;
    let mut definition = twin.oob().definition().clone();
    let record = definition
        .formations
        .iter_mut()
        .find(|f| f.id() == owner)
        .unwrap();
    *record = FormationRecord::new(
        owner,
        FormationKind::AdHocGroup,
        FactionId::SideA,
        "Capable task force",
        record.administrative_parent(),
        0,
        None,
        record.hq_unit(),
        true,
    )
    .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
    twin.install_order_of_battle(definition).unwrap();
    state.process_offensive_executions();
    twin.reconcile_pending_front_lines();
    twin.process_offensive_executions();
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.safety,
        twin.offensive_plan(plan).unwrap().execution.safety
    );
    assert_eq!(
        state.frontage_coverage_observation(source),
        twin.frontage_coverage_observation(source)
    );
}

#[test]
fn ownership_completed_reduction_rejoins_even_if_its_allocated_objective_is_captured() {
    let (mut state, plan, target) =
        cohesion_enemy_fixture(crate::OffensiveEnemyHandling::Balanced, 1);
    state.advance_one_tick();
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
    let unit = *task.participants.first().unwrap();
    let combat = state.active_combat_at(target).unwrap();
    state.defeat_unit(UnitId::new(500));
    state.resolve_combat_pulse(combat);
    state
        .set_control(target, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    state.complete_offensive_step(unit);
    // Model a supporter ending off its lane while another lane still owns work.
    let p = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|p| p.unit_id == unit)
        .unwrap()
        .clone();
    for cell in p.objectives {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    let other = MicroHexCoord::new(8, 0);
    state
        .set_control(other, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    let position = state.unit(unit).unwrap().position();
    if p.lane.contains(&position) {
        let away = position
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|c| !p.lane.contains(c) && state.coverage_friendly_cell(FactionId::SideA, *c))
            .unwrap();
        state
            .enter_unit_coordinate(unit, position, away, UnitEntryCause::FrontlineDeployment)
            .unwrap();
    }
    state.reconcile_pending_front_lines();
    state.process_offensive_executions();
    let record = state.offensive_plan(plan).unwrap();
    assert!(record.execution.local_tasks.active.is_empty());
    assert_eq!(
        record.execution.local_tasks.last_completed.get(&unit),
        Some(&task.id)
    );
    assert!(
        state.order(unit).is_some_and(|o| o.status().is_active()),
        "{:?}",
        state.operational_unit_diagnostic(unit)
    );
    assert_eq!(
        state.order(unit).unwrap().source(),
        MovementPlanSource::OffensivePlan { plan_id: plan }
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}
