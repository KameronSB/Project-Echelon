#[test]
fn progress_planned_and_active_army_counts_only_actual_executors() {
    let (mut state, army, source) = command_v13_front();
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) = state
        .apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: (-3..=3).map(|r| MicroHexCoord::new(3, r)).collect(),
        })
    else {
        panic!("Army plan rejected")
    };
    let report = state.operational_progress(id).unwrap();
    assert_eq!(report.reason, crate::ProgressReason::Planned);
    assert_eq!((report.participants, report.delegated), (0, 2));
    assert_eq!(
        state.offensive_execution_affected_units(id).len(),
        report.authorised
    );
    execution_command(&mut state, id, ExecutionAction::Execute);
    let report = state.operational_progress(id).unwrap();
    assert_eq!(report.active_lanes, 2);
    assert!(report.lanes.iter().all(|l| l.owner != army));
    assert_eq!(report.participants, state.offensive.controllers.len());
    assert_eq!(report.participants, 34);
    assert_eq!(
        state.offensive_execution_affected_units(id).len(),
        report.participants
    );
    let corps = report.lanes.first().unwrap().owner;
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(local)) = state
        .apply_command(&GameCommand::SetCorpsObjective {
            issuing_faction: FactionId::SideA,
            corps,
            objective_cells: vec![MicroHexCoord::new(1, -2), MicroHexCoord::new(1, -1)],
        })
    else {
        panic!("Corps override rejected")
    };
    let current = state.operational_progress(id).unwrap();
    assert_eq!(current.participants, report.participants);
    assert_eq!(current.lanes.first().unwrap().plan, local);
    assert_eq!(state.offensive_plan(id).unwrap().owner, army);
}

#[test]
fn progress_waits_for_repeated_observations_and_never_drives_execution() {
    use crate::ProgressReason as R;
    let (mut state, _, id) = execution_fixture();
    for n in 90..94 {
        state
            .insert_unit(Unit::new(
                UnitId::new(n),
                FactionId::SideA,
                "Lane blocker",
                MicroHexCoord::new(2, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    execution_command(&mut state, id, ExecutionAction::Execute);
    state.advance_ticks(45);
    let early = state.operational_progress(id).unwrap();
    assert_eq!(early.reason, R::Waiting, "{early:?}");
    assert!(early.observations > 1 && early.quiet_ticks < 48);
    let mut cold = state.clone();
    cold.progress = Default::default();
    for _ in 0..10 {
        assert_eq!(
            state.advance_one_tick_detailed(),
            cold.advance_one_tick_detailed()
        );
        assert_eq!(state, cold);
    }
    let current = state.operational_progress(id).unwrap();
    assert_eq!(current.reason, R::Stalled, "{current:?}");
    assert_eq!(current.no_approach, 2);
    assert_eq!(current.quiet_ticks, 48);
    assert_eq!(cold.operational_progress(id).unwrap().reason, R::Waiting);
    assert_eq!(cold.operational_facts(id), state.operational_facts(id));
    assert_eq!(state.operational_facts(id).unwrap().reason, R::Waiting);
    let bytes = |game: &GameState| {
        crate::FrozenSimulation::capture(game)
            .unwrap()
            .canonical_bytes()
            .unwrap()
    };
    assert_eq!(bytes(&cold), bytes(&state));
    let work = state.work_diagnostics();
    for _ in 0..64 {
        assert_eq!(current, state.operational_progress(id).unwrap());
    }
    assert_eq!(work, state.work_diagnostics());
    assert_eq!(cold, state);
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert_eq!(state.operational_progress(id).unwrap().reason, R::Paused);
    execution_command(&mut state, id, ExecutionAction::Resume);
    assert_eq!(state.operational_progress(id).unwrap().observations, 0);
}

#[test]
fn progress_distinguishes_motion_combat_power_recovery_and_completion() {
    use crate::ProgressReason as R;
    let (mut state, _, id) = execution_fixture();
    execution_command(&mut state, id, ExecutionAction::Execute);
    state.advance_one_tick();
    let report = state.operational_progress(id).unwrap();
    assert_eq!(report.reason, R::Advancing, "{report:?}");
    assert!(report.moving > 0 && report.distance.is_some());
    state.advance_ticks(100);
    assert_eq!(state.operational_progress(id).unwrap().reason, R::Completed);

    let (mut battle, id) = v2_fixture(1);
    v2_activate(&mut battle, id);
    let report = battle.operational_progress(id).unwrap();
    assert_eq!(report.reason, R::Combat);
    assert_eq!(report.engaged, 3);
    assert_eq!(report.attack + report.support, report.engaged);
    let (mut held, id) = v2_fixture(4);
    v2_activate(&mut held, id);
    held.advance_ticks(64);
    assert_eq!(
        held.operational_progress(id).unwrap().reason,
        R::StrongerDefence
    );

    let (mut depleted, id) = v2_fixture(0);
    execution_command(&mut depleted, id, ExecutionAction::Execute);
    for p in depleted
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .clone()
    {
        depleted
            .units
            .get_mut(&p.unit_id)
            .unwrap()
            .apply_combat_losses(99, 0);
        depleted.refresh_recovery_candidate(p.unit_id);
    }
    depleted.advance_ticks(2);
    let recovery = depleted.operational_progress(id).unwrap();
    assert_eq!(recovery.reason, R::Recovering);
    assert_eq!(recovery.recovering, recovery.participants);
}
