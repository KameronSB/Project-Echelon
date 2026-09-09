// Focused local dependency and frontage regressions using authoritative fixtures.

#[test]
fn v2_recovering_unassigned_neighbour_wakes_held_cohesion_decision() {
    let (mut state, id) = v2_fixture(0);
    execution_command(&mut state, id, ExecutionAction::Execute);
    for unit in [BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state.defeat_unit(unit);
    }
    state
        .enter_unit_coordinate(
            BATTALION_A,
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    let neighbour = UnitId::new(130);
    let mut unit = Unit::new(
        neighbour,
        FactionId::SideA,
        "Unassigned recovering neighbour",
        MicroHexCoord::new(0, 1),
        MovementProfile::ProvisionalGround,
    );
    unit.set_combat_state_for_test(
        crate::Organisation::new(0),
        crate::Strength::new(100),
        crate::UnitDisposition::Routed,
    );
    state.insert_unit(unit).unwrap();
    let quiet_recovery = crate::OrganisationRecoveryRules {
        pulse_interval_ticks: 1,
        active_stationary_per_pulse: 0,
        routed_stationary_per_pulse: 0,
        ..crate::OrganisationRecoveryRules::default()
    };
    state
        .set_organisation_recovery_rules(quiet_recovery)
        .unwrap();
    advance_execution_ticks(&mut state, 3);
    assert!(!state.offensive.controllers.contains_key(&neighbour));
    assert!(!state.front_line_assignment_by_unit.contains_key(&neighbour));
    let before = state.offensive_plan(id).unwrap().execution.clone();
    let participant = before
        .participants
        .iter()
        .find(|p| p.unit_id == BATTALION_A)
        .unwrap();
    assert_eq!(participant.decision.reason, LocalReason::ExposedAdvance);
    assert_eq!(participant.decision.exposure, Exposure::DangerouslyExposed);
    assert!(!state.has_active_destination_intent(BATTALION_A));

    let searches = *state.destination_intent_route_search_count;
    state
        .set_organisation_recovery_rules(crate::OrganisationRecoveryRules {
            routed_stationary_per_pulse: 1,
            ..quiet_recovery
        })
        .unwrap();
    advance_execution_ticks(&mut state, 2);
    assert_eq!(state.unit(neighbour).unwrap().organisation().value(), 2);
    assert_eq!(state.offensive_plan(id).unwrap().execution, before);
    assert_eq!(*state.destination_intent_route_search_count, searches);

    state
        .set_organisation_recovery_rules(crate::OrganisationRecoveryRules {
            routed_stationary_per_pulse: 25,
            ..quiet_recovery
        })
        .unwrap();
    advance_execution_ticks(&mut state, 1);
    assert!(state.unit(neighbour).unwrap().is_organised_combat_unit());
    assert_eq!(
        state.offensive_exposure(FactionId::SideA, participant, MicroHexCoord::new(2, 0)),
        Exposure::Exposed
    );
    advance_execution_ticks(&mut state, 1);
    assert!(state.offensive_plan(id).unwrap().execution.planner_revision > before.planner_revision);
    assert!(state.has_active_destination_intent(BATTALION_A));
    assert_eq!(
        state
            .destination_intent(BATTALION_A)
            .unwrap()
            .current_destination(),
        Some(MicroHexCoord::new(2, 0))
    );
}

#[test]
fn v2_local_shoulders_reconsider_cautious_hold_through_control_events() {
    let (mut state, id) = v2_fixture(0);
    v2_posture(&mut state, id, Posture::Cautious);
    execution_command(&mut state, id, ExecutionAction::Execute);
    for unit in [BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state.defeat_unit(unit);
    }
    state
        .enter_unit_coordinate(
            BATTALION_A,
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    advance_execution_ticks(&mut state, 3);
    assert!(!state.has_active_destination_intent(BATTALION_A));
    let mut revision = state.offensive_plan(id).unwrap().execution.planner_revision;
    for (shoulder, permitted) in [
        (MicroHexCoord::new(2, 1), false),
        (MicroHexCoord::new(2, -1), true),
    ] {
        state
            .set_control(shoulder, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        advance_execution_ticks(&mut state, 1);
        let execution = &state.offensive_plan(id).unwrap().execution;
        assert!(execution.planner_revision > revision);
        revision = execution.planner_revision;
        assert_eq!(state.has_active_destination_intent(BATTALION_A), permitted);
        let participant = execution
            .participants
            .iter()
            .find(|p| p.unit_id == BATTALION_A)
            .unwrap();
        assert_eq!(
            participant.decision.role,
            if permitted {
                LocalRole::Attack
            } else {
                LocalRole::Hold
            }
        );
    }
    assert_eq!(
        state
            .destination_intent(BATTALION_A)
            .unwrap()
            .current_destination(),
        Some(MicroHexCoord::new(2, 0))
    );
}

#[test]
fn v2_separated_frontage_contacts_keep_local_groups_and_ordered_responsibility() {
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    advance_execution_ticks(&mut state, 80);
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(3, r)).collect(),
    });
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) = result else {
        panic!("wide offensive fixture should be valid: {result:?}");
    };
    v2_posture(&mut state, id, Posture::Aggressive);
    execution_command(&mut state, id, ExecutionAction::Execute);
    let allocated = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .clone();
    assert_eq!(allocated.len(), 6);
    let extremes = [allocated.first().unwrap(), allocated.last().unwrap()];
    assert!(
        extremes[0]
            .source_anchor
            .distance_to(extremes[1].source_anchor)
            > 2
    );
    let mut targets = Vec::new();
    for (index, participant) in extremes.into_iter().enumerate() {
        let position = state.unit(participant.unit_id).unwrap().position();
        assert_eq!(position, participant.source_anchor);
        let route = crate::movement::plan_advance_route_in_cells(
            &state,
            participant.unit_id,
            position,
            participant.objectives[0],
            crate::UNBOUNDED_ROUTE_HORIZON,
            Some(&participant.lane),
        )
        .unwrap();
        let crate::AdvanceRoutePlan::Found(route) = route else {
            panic!("separated frontage participant must have a route");
        };
        let target = route.peaceful_route().path()[1];
        targets.push(target);
        state
            .insert_unit(Unit::new(
                UnitId::new(160 + index as u32),
                FactionId::SideB,
                "Separated local defence",
                target,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    assert!(targets[0].distance_to(targets[1]) > 2);
    advance_execution_ticks(&mut state, 1);
    for target in targets {
        let combat = state
            .combat(state.active_combat_at(target).unwrap())
            .unwrap();
        let decisions = &state.offensive_plan(id).unwrap().execution.participants;
        let primary = decisions
            .iter()
            .find(|p| p.decision.role == LocalRole::Attack && p.decision.target == Some(target))
            .unwrap();
        for attacker in combat.active_attackers() {
            let participant = decisions
                .iter()
                .find(|p| p.unit_id == attacker.unit_id())
                .unwrap();
            assert!(participant.source_anchor.distance_to(primary.source_anchor) <= 2);
            assert_eq!(attacker.origin().distance_to(target), 1);
        }
    }
    let decided = &state.offensive_plan(id).unwrap().execution.participants;
    for (before, after) in allocated.iter().zip(decided) {
        assert_eq!(before.unit_id, after.unit_id);
        assert_eq!(before.source_anchor, after.source_anchor);
        assert_eq!(before.objectives, after.objectives);
        assert_eq!(before.lane, after.lane);
    }
    assert!(decided.windows(2).all(|pair| {
        pair[0].objectives.last().unwrap().r() <= pair[1].objectives.first().unwrap().r()
    }));
    let forward_targets = decided
        .iter()
        .filter(|p| p.decision.role == LocalRole::Attack)
        .map(|p| {
            let target = p.decision.target.unwrap();
            assert!(p.lane.contains(&target));
            target.r()
        })
        .collect::<Vec<_>>();
    assert!(forward_targets.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}
