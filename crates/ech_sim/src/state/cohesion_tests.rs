fn cohesion_fixture() -> (GameState, FrontLineOrderId) {
    let (mut state, plan) = v2_fixture(0);
    let source = state.offensive_plan(plan).unwrap().source;
    state.delete_offensive_plan(FactionId::SideA, plan);
    for q in -5..=8 {
        for r in -4..=4 {
            let cell = MicroHexCoord::new(q, r);
            if state.map.get(cell).is_none() {
                state
                    .map
                    .insert(MicroHexTile::new(
                        cell,
                        TerrainClass::Plains,
                        Elevation::new(0),
                        true,
                    ))
                    .unwrap();
                state.control.insert(
                    cell,
                    TerritorialControl::Controlled(if q <= 0 {
                        FactionId::SideA
                    } else {
                        FactionId::SideB
                    }),
                );
            }
        }
    }
    let result = state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
        issuing_faction: FactionId::SideA,
        order_id: source,
        edges: straight_front(0),
    });
    assert!(
        matches!(
            result,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
        ),
        "{result:?}"
    );
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent {
            counterattacks: false,
            policy: crate::DefensivePolicy::Hold,
            ..Default::default()
        }),
    });
    state.advance_ticks(180);
    (state, source)
}

#[test]
fn cohesion_sufficient_front_spans_multiple_edges_and_settles_without_churn() {
    use crate::FrontageCoverageCondition as C;
    let (mut state, source) = cohesion_fixture();
    let observation = state.frontage_coverage_observation(source).unwrap();
    assert!(observation.resolved);
    assert_eq!(observation.windows.len(), 7, "{observation:#?}");
    assert_eq!(observation.count(C::Covered), 7, "{observation:#?}");
    assert!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components[0]
            .edges
            .len()
            > observation.windows.len()
    );
    assert!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .len()
            < observation.windows.len()
    );
    let before = state.clone();
    let work = state.work_diagnostics();
    for _ in 0..8 {
        assert_eq!(
            state.frontage_coverage_observation(source),
            Some(observation.clone())
        );
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
    let assignments = state
        .defensive_operation(source)
        .unwrap()
        .coverage_assignments
        .clone();
    state.reset_work_diagnostics();
    state.advance_ticks(80);
    assert_eq!(
        state
            .defensive_operation(source)
            .unwrap()
            .coverage_assignments,
        assignments
    );
    assert_eq!(state.work_diagnostics().coverage_repairs, 0);
    assert_eq!(state.work_diagnostics().coverage_evaluations, 0);
    assert_eq!(state.work_diagnostics().operational_reintegrations, 0);
}

#[test]
fn cohesion_thin_front_reports_real_gaps_and_reserve_deficit() {
    use crate::FrontageCoverageCondition as C;
    let (mut state, source) = cohesion_fixture();
    let units: Vec<_> = state
        .defensive_operation(source)
        .unwrap()
        .participants
        .iter()
        .copied()
        .collect();
    for unit in units.into_iter().skip(1) {
        state.defeat_unit(unit);
    }
    state.advance_ticks(120);
    let observation = state.frontage_coverage_observation(source).unwrap();
    assert!(
        observation.count(C::Gap) + observation.count(C::CriticalGap) > 0,
        "{observation:#?}"
    );
    let record = state.defensive_operation(source).unwrap();
    assert!(record.reserves.is_empty(), "{record:#?}");
    assert!(record.reserve_target_power > record.reserve_available_power);
}

#[test]
fn cohesion_destroyed_defender_releases_nearest_reserve_for_gap_and_preserves_topology() {
    let (mut state, army_source) = physical_fixture(34);
    state.advance_ticks(300);
    let source = *state
        .army_delegation(army_source)
        .unwrap()
        .children
        .values()
        .next()
        .unwrap();
    let geometry = state
        .committed_frontage_topology(source)
        .unwrap()
        .components
        .clone();
    let before = state.physical_frontage_observation(source).unwrap();
    assert_eq!(before.occupied(), before.required());
    let defender = before.positions[0].primary.unwrap();
    state.defeat_unit(defender);
    assert!(state.physical_frontage_observation(source).unwrap().empty() > 0);
    state.advance_ticks(200);
    let after = state.physical_frontage_observation(source).unwrap();
    assert_eq!(after.occupied(), after.required());
    assert!(!after.positions.iter().any(|p| p.primary == Some(defender)));
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components,
        geometry
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn cohesion_donor_removal_checks_every_supported_window_and_joint_power() {
    let (state, source) = cohesion_fixture();
    let record = state.defensive_operation(source).unwrap();
    for &unit in record.coverage_assignments.keys() {
        assert!(!state.coverage_donors_are_safe(source, &BTreeSet::from([unit])));
    }
    assert!(!state.coverage_donors_are_safe(source, &record.participants));
    assert!(state.coverage_donors_are_safe(source, &record.reserves.keys().copied().collect()));
}

#[test]
fn cohesion_reintegration_respects_manual_queue_and_serializes_pending_release() {
    let (mut state, source) = defensive_fixture();
    let unit = *state
        .defensive_operation(source)
        .unwrap()
        .reserves
        .keys()
        .next()
        .unwrap();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: MicroHexCoord::new(-4, 0),
    });
    state.apply_command(&GameCommand::AppendMovementWaypoint {
        unit_id: unit,
        destination: MicroHexCoord::new(-5, 0),
    });
    let order = state.order(unit).unwrap().clone();
    state.request_operational_reintegration(unit);
    let encoded = serde_json::to_string(&state.reintegration).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::cohesion::OperationalReintegration>(&encoded).unwrap(),
        state.reintegration
    );
    state.process_operational_reintegration();
    assert_eq!(state.order(unit), Some(&order));
    assert_eq!(
        state.operational_reintegration_decision(unit),
        Some(crate::OperationalReintegrationDecision::Manual)
    );
}

#[test]
fn cohesion_temporary_response_retention_expiry_reenters_current_need() {
    let (mut state, source) = defensive_fixture();
    let unit = *state
        .defensive_operation(source)
        .unwrap()
        .participants
        .iter()
        .next()
        .unwrap();
    let due = state.clock.elapsed().value() + 2;
    state
        .defensive
        .records
        .get_mut(&source)
        .unwrap()
        .retained_until
        .insert(unit, due);
    state.defensive.due.entry(due).or_default().insert(source);
    state.advance_ticks(4);
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .retained_until
            .contains_key(&unit)
    );
    assert!(state.operational_reintegration_decision(unit).is_some());
    assert_eq!(
        state.front_line_assignment_by_unit.get(&unit),
        Some(&source)
    );
}

#[test]
fn cohesion_displaced_gap_duty_releases_stale_ownership_and_redeploys() {
    let (mut state, source) = cohesion_fixture();
    let unit = *state
        .defensive_operation(source)
        .unwrap()
        .coverage_assignments
        .keys()
        .next()
        .unwrap();
    let original = state.unit(unit).unwrap().position();
    let rear = MicroHexCoord::new(-5, 3);
    for cell in original.line_to(rear).skip(1) {
        let origin = state.unit(unit).unwrap().position();
        state
            .enter_unit_coordinate(unit, origin, cell, UnitEntryCause::FrontlineDeployment)
            .unwrap();
    }
    state.advance_ticks(3);
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .coverage_assignments
            .contains_key(&unit)
    );
    assert!(state.operational_reintegration_decision(unit).is_some());
    state.advance_ticks(120);
    assert_ne!(
        state.unit(unit).unwrap().position(),
        rear,
        "stale duty must not orphan a displaced participant"
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn cohesion_blocked_reinforcement_is_not_reported_as_reachable_coverage() {
    let (mut state, source) = cohesion_fixture();
    let record = state.defensive_operation(source).unwrap().clone();
    let (&unit, duty) = record.coverage_assignments.iter().next().unwrap();
    let target = duty.target;
    let rear = MicroHexCoord::new(target.q() - 1, target.r());
    state
        .enter_unit_coordinate(
            unit,
            state.unit(unit).unwrap().position(),
            rear,
            UnitEntryCause::FrontlineDeployment,
        )
        .unwrap();
    assert!(state.defensive_move(&record, unit, target));
    let incoming = |state: &GameState| {
        state
            .frontage_coverage_observation(source)
            .unwrap()
            .windows
            .iter()
            .map(|w| w.incoming_power)
            .sum::<u64>()
    };
    assert!(incoming(&state) > 0);
    state
        .orders
        .get_mut(&unit)
        .unwrap()
        .set_status(crate::OrderStatus::Blocked);
    assert_eq!(incoming(&state), 0);
    let physical = state.physical_frontage_observation(source).unwrap();
    let position = physical
        .positions
        .iter()
        .find(|p| p.coordinate == target)
        .unwrap();
    assert_eq!(
        position.incoming, None,
        "blocked reinforcement is not physically incoming: {position:?}"
    );
    assert_eq!(
        position.reason,
        Some(crate::PhysicalFrontageReason::BlockedIncoming)
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn cohesion_bounded_response_failure_does_not_prove_no_route() {
    let (mut state, source) = cohesion_fixture();
    let record = state.defensive_operation(source).unwrap().clone();
    let (&unit, duty) = record.coverage_assignments.iter().next().unwrap();
    let target = duty.target;
    let rear = MicroHexCoord::new(-5, 4);
    let origin = state.unit(unit).unwrap().position();
    for cell in origin.line_to(rear).skip(1) {
        let from = state.unit(unit).unwrap().position();
        state
            .enter_unit_coordinate(unit, from, cell, UnitEntryCause::FrontlineDeployment)
            .unwrap();
    }
    let budget = record.intent.posture.rules().route_horizon_ticks;
    assert_eq!(budget, 32);
    assert!(matches!(
        crate::movement::plan_friendly_route_from(
            &state,
            unit,
            rear,
            target,
            crate::TravelTicks::new(u64::from(budget))
        ),
        Ok(crate::RoutePlan::Unreachable { .. })
    ));
    let Ok(crate::RoutePlan::Found(route)) = crate::movement::plan_friendly_route_from(
        &state,
        unit,
        rear,
        target,
        crate::TravelTicks::new(160),
    ) else {
        panic!("larger finite horizon proves a route exists");
    };
    assert!(route.total_duration().value() > u64::from(budget));
    let before = state.clone();
    assert!(!state.defensive_move(&record, unit, target));
    assert_eq!(
        state, before,
        "failed bounded search does not change orders or authority"
    );
}

#[test]
fn cohesion_ordinary_combat_completion_reintegrates_and_retains_objective_history() {
    let (mut state, plan) = v2_fixture(1);
    let source = state.offensive_plan(plan).unwrap().source;
    let objective = state.offensive_plan(plan).unwrap().objective_cells.clone();
    state
        .units
        .get_mut(&UnitId::new(90))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(1),
            crate::UnitDisposition::Active,
        );
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent {
            counterattacks: false,
            ..Default::default()
        }),
    });
    execution_command(&mut state, plan, ExecutionAction::Execute);
    let mut copy = state.clone();
    for _ in 0..240 {
        state.advance_one_tick();
        copy.advance_one_tick();
        assert_eq!(state, copy);
    }
    assert!(
        !state.combats.is_empty(),
        "ordinary offensive must resolve real combat"
    );
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.phase,
        crate::OffensiveExecutionPhase::Completed
    );
    assert_eq!(
        state.offensive_plan(plan).unwrap().objective_cells,
        objective
    );
    assert!(!state.player_offensive_reserves(source));
    assert!(state.offensive.controllers.values().all(|id| *id != plan));
    let record = state.defensive_operation(source).unwrap();
    assert_eq!(record.conflict, None);
    assert!(
        !record.coverage_assignments.is_empty(),
        "completed participants should repair expanded responsibility: {record:#?}"
    );
    assert!(
        record.reserves.is_empty(),
        "the expanded thin frontage takes priority over reserve target"
    );
    assert!(
        record
            .participants
            .iter()
            .any(|id| state.operational_reintegration_decision(*id).is_some())
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn cohesion_finished_relief_replenishes_reserve_when_frontage_is_adequate() {
    let (mut state, source) = defensive_fixture();
    let line_unit = state
        .front_line_order(source)
        .unwrap()
        .deployment()
        .assignments()[0]
        .unit_id();
    state
        .units
        .get_mut(&line_unit)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(20),
            crate::Strength::new(100),
            crate::UnitDisposition::Active,
        );
    state.mark_assigned_front_line_pending(line_unit);
    state
        .insert_unit(Unit::new(
            UnitId::new(99),
            FactionId::SideB,
            "Temporary pressure",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.advance_ticks(32);
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .responses
            .is_empty()
    );
    state.defeat_unit(UnitId::new(99));
    state.advance_ticks(140);
    let record = state.defensive_operation(source).unwrap();
    assert!(record.active_responses.is_empty());
    assert!(
        !record.reserves.is_empty(),
        "adequate frontage allows released response power to replenish reserve: {record:#?}"
    );
    assert!(
        record
            .participants
            .iter()
            .any(|id| state.operational_reintegration_decision(*id).is_some())
    );
}

#[test]
fn cohesion_critical_repair_can_use_quiet_donor_without_opening_another_critical_gap() {
    use crate::FrontageCoverageCondition as C;
    let (mut state, source) = cohesion_fixture();
    let record = state.defensive_operation(source).unwrap().clone();
    let donor = *record
        .coverage_assignments
        .keys()
        .min_by_key(|id| state.unit(**id).unwrap().position().r())
        .unwrap();
    for unit in record
        .participants
        .iter()
        .copied()
        .filter(|id| *id != donor)
    {
        state.defeat_unit(unit);
    }
    state
        .insert_unit(Unit::new(
            UnitId::new(800),
            FactionId::SideB,
            "Local pressure",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let before = state.frontage_coverage_observation(source).unwrap();
    assert!(before.count(C::CriticalGap) > 0, "{before:#?}");
    assert!(!state.coverage_donors_are_safe(source, &BTreeSet::from([donor])));
    let mut record = state.defensive.records.remove(&source).unwrap();
    state.repair_frontage_coverage(&mut record, state.clock.elapsed().value());
    assert!(record.missions.contains_key(&donor), "{record:#?}");
    assert_eq!(
        state.order(donor).unwrap().source(),
        MovementPlanSource::DefensiveResponse { source }
    );
    state.defensive.records.insert(source, record);
    let after = state.frontage_coverage_observation(source).unwrap();
    assert!(
        after.count(C::CriticalGap) < before.count(C::CriticalGap),
        "{before:#?} -> {after:#?}"
    );
    for window in &after.windows {
        if window.condition == C::CriticalGap {
            assert!(
                before
                    .windows
                    .iter()
                    .any(|w| w.anchor == window.anchor && w.condition == C::CriticalGap)
            );
        }
    }
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn cohesion_army_delegation_repairs_locally_with_single_corps_ownership() {
    use crate::FrontageCoverageCondition as C;
    let (mut state, army, source) = command_v13_front();
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent {
            counterattacks: false,
            policy: crate::DefensivePolicy::Hold,
            ..Default::default()
        }),
    });
    let children = state.army_delegation(source).unwrap().children.clone();
    assert!(children.len() >= 2);
    state.advance_ticks(240);
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .participants
            .is_empty()
    );
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .responses
            .is_empty()
    );
    let mut owners = BTreeMap::new();
    for (&corps, &child) in &children {
        let observation = state.frontage_coverage_observation(child).unwrap();
        assert!(observation.resolved);
        assert_eq!(
            observation.count(C::Gap) + observation.count(C::CriticalGap),
            0,
            "Corps {corps:?}: {observation:#?}"
        );
        let record = state.defensive_operation(child).unwrap();
        assert_eq!(record.owner, corps);
        assert_ne!(record.owner, army);
        for &unit in &record.participants {
            assert!(owners.insert(unit, corps).is_none());
        }
        for response in record.responses.values() {
            assert!(
                response
                    .units
                    .iter()
                    .all(|unit| record.participants.contains(unit))
            );
        }
    }
    let before = state.clone();
    let counters = state.work_diagnostics();
    for &child in children.values() {
        state.frontage_coverage_observation(child).unwrap();
        state.critical_gap_diagnostics(child);
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), counters);
}

#[test]
fn cohesion_army_insufficient_corps_exposes_critical_deficit_and_bounded_reason() {
    use crate::FrontageCoverageCondition as C;
    let (mut state, _, source) = command_v13_front();
    state.advance_ticks(160);
    let (&corps, &child) = state
        .army_delegation(source)
        .unwrap()
        .children
        .iter()
        .next()
        .unwrap();
    let participants = state
        .defensive_operation(child)
        .unwrap()
        .participants
        .clone();
    for unit in participants {
        state.defeat_unit(unit);
    }
    let anchor = state.frontage_coverage_observation(child).unwrap().windows[0].anchor;
    state
        .insert_unit(Unit::new(
            UnitId::new(8800),
            FactionId::SideB,
            "Gap pressure",
            MicroHexCoord::new(1, anchor.r()),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.advance_ticks(4);
    let observation = state.frontage_coverage_observation(child).unwrap();
    assert!(
        observation.count(C::CriticalGap) > 0,
        "{corps:?}: {observation:#?}"
    );
    let reasons = state.critical_gap_diagnostics(child);
    for window in observation
        .windows
        .iter()
        .filter(|w| w.condition == C::CriticalGap)
    {
        assert!(window.required_power > window.present_power + window.incoming_power);
        let reason = reasons
            .iter()
            .find(|d| d.anchor == Some(window.anchor))
            .unwrap();
        assert!(
            reason
                .reasons
                .contains(&crate::GapRepairReason::NoCandidateWithinResponseRadius),
            "{reason:?}"
        );
        assert!(
            !reason
                .reasons
                .contains(&crate::GapRepairReason::AwaitingLocalEvaluation),
            "{reason:?}"
        );
    }
}

#[test]
fn cohesion_army_completed_fallback_does_not_repair_relinquished_front_windows() {
    let (mut state, army, source) = command_v13_front();
    state.advance_ticks(200);
    let old_windows = state
        .army_delegation(source)
        .unwrap()
        .children
        .values()
        .flat_map(|child| {
            state
                .frontage_coverage_observation(*child)
                .unwrap()
                .windows
                .into_iter()
                .map(|w| w.anchor)
        })
        .collect::<BTreeSet<_>>();
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: army,
        source,
        cells: (-3..=3)
            .flat_map(|r| [MicroHexCoord::new(-3, r), MicroHexCoord::new(-2, r)])
            .collect(),
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    state.apply_command(&GameCommand::SetFallbackExecution {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        action: crate::FallbackAction::Execute,
    });
    state.advance_ticks(800);
    let delegation = state.army_delegation(source).unwrap();
    for (&corps, &child) in &delegation.children {
        let fallback = state.fallback_plan(delegation.fallback[&corps]).unwrap();
        assert_eq!(
            fallback.phase,
            crate::FallbackPhase::Complete,
            "phase {:?}: {:?}",
            fallback.phase,
            fallback.reason
        );
        let coverage = state.frontage_coverage_observation(child).unwrap();
        assert!(
            coverage
                .windows
                .iter()
                .all(|w| (-3..=-2).contains(&w.anchor.q()) && !old_windows.contains(&w.anchor)),
            "{coverage:#?}"
        );
        let record = state.defensive_operation(child).unwrap();
        assert!(
            record
                .coverage_assignments
                .values()
                .all(|d| !old_windows.contains(&d.target))
        );
        assert!(
            record
                .active_responses
                .iter()
                .all(|id| !old_windows.contains(&record.responses[id].target))
        );
    }
}

#[test]
fn cohesion_critical_transfer_refuses_new_or_deeper_critical_gap() {
    use crate::{
        FrontageCoverageCondition as C, FrontageCoverageObservation, FrontageCoverageWindow,
    };
    let observation = |present, incoming, condition| FrontageCoverageObservation {
        source: FrontLineOrderId::new(1),
        generation: 1,
        resolved: true,
        windows: vec![FrontageCoverageWindow {
            component: crate::FrontComponentId::new(1),
            formation: FormationId::new(1),
            anchor: MicroHexCoord::new(0, 0),
            required_power: 3,
            assigned_power: present + incoming,
            present_power: present,
            incoming_power: incoming,
            condition,
        }],
        closing_units: BTreeSet::new(),
        reserve_gap_units: BTreeSet::new(),
    };
    let thin = observation(1, 0, C::Thin);
    let critical = observation(0, 0, C::CriticalGap);
    assert!(!super::cohesion::preserves_critical_coverage(
        &thin, &critical
    ));
    let incoming = observation(0, 2, C::CriticalGap);
    assert!(!super::cohesion::preserves_critical_coverage(
        &incoming, &critical
    ));
    let quiet_gap = observation(0, 0, C::Gap);
    assert!(super::cohesion::preserves_critical_coverage(
        &thin, &quiet_gap
    ));
}
