// Integration tests use real command, OOB, movement and projection boundaries.
fn fallback_fixture() -> (GameState, FrontLineOrderId, crate::FallbackPlanId) {
    let (mut state, source) = defensive_fixture();
    let owner = state
        .front_line_order(source)
        .unwrap()
        .commanding_formation();
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner,
        source,
        cells: (-1..=1).map(|r| MicroHexCoord::new(-2, r)).collect(),
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    (state, source, id)
}
fn fallback_execute(state: &mut GameState, id: crate::FallbackPlanId) {
    assert_eq!(
        state.apply_command(&GameCommand::SetFallbackExecution {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            action: crate::FallbackAction::Execute
        }),
        CommandResult::Fallback(crate::FallbackCommandResult::Updated(id))
    );
}
#[test]
fn fallback_physical_waves_establish_and_retain_rear_responsibility_deterministically() {
    let (mut state, source, id) = fallback_fixture();
    let positions = state
        .fallback_plan(id)
        .unwrap()
        .segments
        .iter()
        .flat_map(|s| &s.participants)
        .map(|id| (*id, state.unit(*id).unwrap().position()))
        .collect::<BTreeMap<_, _>>();
    let geometry = state.committed_frontage_topology(source).unwrap().clone();
    fallback_execute(&mut state, id);
    let mut twin = state.clone();
    let mut saw_moving = false;
    for tick in 0..100 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
        let plan = state.fallback_plan(id).unwrap();
        assert_ne!(
            plan.phase,
            crate::FallbackPhase::Suspended,
            "tick {tick}: {plan:#?}"
        );
        if tick == 0 {
            assert!(
                plan.segments
                    .iter()
                    .flat_map(|s| &s.participants)
                    .any(|id| state.unit(*id).unwrap().position() == positions[id])
            );
        }
        saw_moving |= plan.segments.iter().any(|s| s.moving.is_some());
        assert_eq!(state.validate_movement_order_index(), Ok(()));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    let plan = state.fallback_plan(id).unwrap();
    assert_eq!(plan.phase, crate::FallbackPhase::Complete, "{plan:#?}");
    assert!(saw_moving);
    assert!(plan.segments.iter().all(|s| s.cells.iter().all(|c| {
        s.established
            .iter()
            .any(|id| state.unit(*id).unwrap().position() == *c)
    })));
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components,
        geometry.components
    );
    state.reset_work_diagnostics();
    state.advance_ticks(30);
    assert_eq!(state.work_diagnostics().fallback_routes, 0);
    assert_eq!(state.work_diagnostics().fallback_reconsiderations, 0);
}
#[test]
fn fallback_manual_shift_queues_are_not_imported_overwritten_or_cancelled() {
    let (mut state, _, id) = fallback_fixture();
    fallback_execute(&mut state, id);
    state.advance_one_tick();
    let units = state.fallback_plan(id).unwrap().segments[0]
        .participants
        .clone();
    for unit in units.iter().take(3) {
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: *unit,
            destination: MicroHexCoord::new(-4, 0),
        });
        state.apply_command(&GameCommand::AppendMovementWaypoint {
            unit_id: *unit,
            destination: MicroHexCoord::new(-5, 0),
        });
    }
    let orders = units
        .iter()
        .take(3)
        .map(|id| (*id, state.order(*id).unwrap().clone()))
        .collect::<Vec<_>>();
    state.process_fallback_plans();
    for (unit, order) in orders {
        assert_eq!(state.order(unit), Some(&order));
    }
    assert_eq!(
        state.fallback_plan(id).unwrap().reason,
        Some(crate::FallbackReason::ManualOrders)
    );
    state.set_fallback_execution(FactionId::SideA, id, crate::FallbackAction::Cancel);
    assert!(
        units
            .iter()
            .take(3)
            .all(|id| state.order(*id).unwrap().source() == MovementPlanSource::Direct)
    );
}
#[test]
fn fallback_player_planned_offensive_suspends_without_destroying_objective() {
    let (mut state, source, id) = fallback_fixture();
    let offensive = create_objective(&mut state, source);
    let objective = state.offensive_plan(offensive).unwrap().clone();
    fallback_execute(&mut state, id);
    state.advance_ticks(10);
    assert_eq!(state.offensive_plan(offensive), Some(&objective));
    assert_eq!(
        state.fallback_plan(id).unwrap().reason,
        Some(crate::FallbackReason::PlayerOffensivePlan)
    );
    assert_eq!(
        state.defensive_operation(source).unwrap().conflict,
        Some(crate::DefensiveConflict::PlayerOffensivePlan)
    );
}
#[test]
fn fallback_commands_validate_authority_and_serialize_snapshots() {
    let (mut state, source, id) = fallback_fixture();
    let before = state.clone();
    let result = state.apply_command(&GameCommand::EditFallbackLine {
        issuing_faction: FactionId::SideB,
        plan_id: id,
        cells: vec![],
    });
    assert_eq!(
        result,
        CommandResult::Fallback(crate::FallbackCommandResult::Rejected(
            crate::FallbackReason::WrongFaction
        ))
    );
    assert_eq!(state, before);
    let plan = state.fallback_plan(id).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::FallbackPlan>(&serde_json::to_string(plan).unwrap()).unwrap(),
        *plan
    );
    let command = GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: FormationId::new(999),
        source,
        cells: plan.cells.clone(),
    };
    assert_eq!(
        serde_json::from_str::<GameCommand>(&serde_json::to_string(&command).unwrap()).unwrap(),
        command
    );
    state.set_fallback_execution(FactionId::SideA, id, crate::FallbackAction::Cancel);
    assert_eq!(
        state.apply_command(&command),
        CommandResult::Fallback(crate::FallbackCommandResult::Rejected(
            crate::FallbackReason::OwnerRequired
        ))
    );
}
#[test]
fn fallback_parent_partitions_three_responsibilities_and_moves_without_crossing() {
    let mut state = corps_line_state();
    let third = FormationId::new(70000);
    let hq = UnitId::new(70000);
    state
        .insert_unit(Unit::new_with_role(
            hq,
            FactionId::SideA,
            "Independent command",
            MicroHexCoord::new(-4, 4),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
    let mut definition = state.oob().definition().clone();
    definition.formations.push(
        FormationRecord::new(
            third,
            FormationKind::Regiment,
            FactionId::SideA,
            "Capable third responsibility",
            Some(CORPS),
            2,
            None,
            Some(hq),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    for index in 1..=2 {
        let unit = UnitId::new(70000 + index);
        state
            .insert_unit(Unit::new(
                unit,
                FactionId::SideA,
                "Third participant",
                MicroHexCoord::new(-1, 4),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        definition.formations.push(FormationRecord::new(
            FormationId::new(70000 + index),
            FormationKind::BattalionFormation,
            FactionId::SideA,
            "Participant",
            Some(third),
            index as u16,
            Some(unit),
            None,
            true,
        ));
    }
    state.install_order_of_battle(definition).unwrap();
    let source = create_corps_front_line(&mut state);
    state.advance_ticks(120);
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: CORPS,
        source,
        cells: (-3..=3).map(|r| MicroHexCoord::new(-2, r)).collect(),
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    let plan = state.fallback_plan(id).unwrap();
    assert_eq!(plan.segments.len(), 3, "{plan:#?}");
    let all = plan
        .segments
        .iter()
        .flat_map(|s| &s.participants)
        .collect::<Vec<_>>();
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
    let segment_cells = plan
        .segments
        .iter()
        .flat_map(|s| s.cells.iter().copied())
        .collect::<Vec<_>>();
    assert!(
        segment_cells
            .windows(2)
            .all(|w| w[0].distance_to(w[1]) == 1)
    );
    let mut twin = state.clone();
    fallback_execute(&mut state, id);
    fallback_execute(&mut twin, id);
    for tick in 0..180 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
        let plan = state.fallback_plan(id).unwrap();
        assert_ne!(
            plan.phase,
            crate::FallbackPhase::Suspended,
            "{tick} {plan:#?}"
        );
        if tick == 0 {
            assert!(
                plan.segments
                    .iter()
                    .all(|s| s.moving.is_some() && s.established.is_empty())
            );
        }
        assert!(
            plan.segments
                .iter()
                .all(|s| s.targets.values().all(|c| s.cells.contains(c)))
        );
    }
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Complete
    );
    assert!(
        state
            .fallback_headquarters_responsibility(source, CORPS)
            .is_some()
    );
}
#[test]
fn fallback_destination_loss_suspends_and_cancel_releases_only_owned_work() {
    let (mut state, source, id) = fallback_fixture();
    fallback_execute(&mut state, id);
    state.advance_ticks(2);
    state
        .set_control(
            MicroHexCoord::new(-2, 1),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    let mut twin = state.clone();
    state.advance_one_tick();
    twin.advance_one_tick();
    assert_eq!(state, twin);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
    state.cancel_source_fallback(source);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Cancelled
    );
    assert!(state.orders.values().all(|o| o.source()
        != MovementPlanSource::Fallback { plan_id: id }
        || !o.status().is_active()));
}
#[test]
fn defensive_standard_default_is_explicit_and_legacy_creation_stays_passive() {
    let mut state = line_state(-2);
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: OWNER,
        edges: vec![edge(0)],
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    assert_eq!(
        state.defensive_operation(order_id).unwrap().intent,
        crate::DefensiveIntent::default()
    );
    assert!(
        !state
            .defensive_operation(order_id)
            .unwrap()
            .participants
            .is_empty()
    );
    let mut legacy = line_state(-2);
    let source = create_front_line(&mut legacy);
    assert!(legacy.defensive_operation(source).is_none());
}

#[test]
fn continuity_narrow_neck_retains_local_risk_without_supply_effects() {
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    state.set_defensive_intent(
        FactionId::SideA,
        source,
        Some(crate::DefensiveIntent::default()),
    );
    state.advance_ticks(80);
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .continuity
            .is_empty()
    );
    let anchor = MicroHexCoord::new(-1, 0);
    for cell in [
        MicroHexCoord::new(-1, -1),
        MicroHexCoord::new(-1, 1),
        MicroHexCoord::new(-2, 1),
        MicroHexCoord::new(0, -1),
    ] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    let (severity, friendly, hostile, rear) =
        state.continuity_observation(FactionId::SideA, anchor, &BTreeMap::new());
    assert_eq!(severity, crate::DefensiveSeverity::Serious);
    assert_eq!(friendly, 2);
    assert_eq!(hostile, 4);
    assert!(rear);
    state.advance_one_tick();
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .continuity
            .contains_key(&anchor)
    );
    state
        .set_control(
            MicroHexCoord::new(-2, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state
        .set_control(
            MicroHexCoord::new(0, 1),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    assert!(state.restores_local_continuity(FactionId::SideA, MicroHexCoord::new(-2, 0)));
    assert_eq!(
        state
            .continuity_observation(FactionId::SideA, anchor, &BTreeMap::new())
            .0,
        crate::DefensiveSeverity::Critical
    );
    let mut twin = state.clone();
    state.advance_one_tick();
    twin.advance_one_tick();
    assert_eq!(state, twin);
    let record = state.defensive_operation(source).unwrap();
    assert!(
        record
            .continuity
            .values()
            .any(|r| r.severity == crate::DefensiveSeverity::Critical)
    );
    for cell in [
        MicroHexCoord::new(-1, -1),
        MicroHexCoord::new(-1, 1),
        MicroHexCoord::new(-2, 1),
        MicroHexCoord::new(0, -1),
        MicroHexCoord::new(-2, 0),
        MicroHexCoord::new(0, 1),
    ] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state.advance_one_tick();
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .continuity
            .is_empty()
    );
    state.advance_ticks(20);
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .continuity
            .is_empty()
    );
    // No enemies/combat: geometry and withdrawal cannot modify combat strength.
    assert!(state.units.values().all(|u| u.strength().value() == 100));
}
#[test]
fn fallback_adhoc_capability_owns_the_same_execution() {
    let (mut state, source, id) = fallback_fixture();
    state.set_fallback_execution(FactionId::SideA, id, crate::FallbackAction::Cancel);
    let mut definition = state.oob().definition().clone();
    for record in &mut definition.formations {
        if record.id() == OWNER {
            *record = FormationRecord::new(
                OWNER,
                FormationKind::AdHocGroup,
                FactionId::SideA,
                "Capable command",
                None,
                0,
                None,
                Some(HEADQUARTERS),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        }
    }
    state.install_order_of_battle(definition).unwrap();
    state.advance_one_tick();
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: OWNER,
        source,
        cells: vec![MicroHexCoord::new(-2, 0), MicroHexCoord::new(-2, 1)],
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    fallback_execute(&mut state, id);
    state.advance_ticks(100);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Complete
    );
}
#[test]
fn fallback_new_player_offensive_wakes_an_already_executing_plan() {
    let (mut state, source, id) = fallback_fixture();
    fallback_execute(&mut state, id);
    state.advance_one_tick();
    let attack = create_objective(&mut state, source);
    state.advance_one_tick();
    assert_eq!(
        state.fallback_plan(id).unwrap().reason,
        Some(crate::FallbackReason::PlayerOffensivePlan)
    );
    assert!(state.offensive_plan(attack).is_some());
}

#[test]
fn fallback_automatic_gate_requires_explicit_local_withdrawal_permission() {
    let mut state = corps_line_state();
    let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: CORPS,
        edges: straight_front(0)
            .into_iter()
            .filter(|e| e.friendly().r().abs() <= 1)
            .collect(),
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}");
    };
    state.set_defensive_intent(
        FactionId::SideA,
        source,
        Some(crate::DefensiveIntent {
            counterattacks: false,
            reserve_policy: crate::OffensiveReservePolicy::None,
            ..Default::default()
        }),
    );
    state.advance_ticks(80);
    let topology = state.committed_frontage_topology(source).unwrap().clone();
    let mut record = state.defensive_operation(source).unwrap().clone();
    // Test the candidate/lifecycle boundary with a retained solver observation;
    // actual neck recognition and hysteresis are exercised by the corridor test.
    record.continuity.insert(
        MicroHexCoord::new(0, 0),
        crate::ContinuityRisk {
            anchor: MicroHexCoord::new(0, 0),
            component: topology.primary.unwrap(),
            severity: crate::DefensiveSeverity::Critical,
            friendly_neighbours: 1,
            hostile_shoulders: 5,
            rear_connection: true,
            started_at: 80,
            quiet_since: None,
        },
    );
    state.consider_automatic_fallback(&record, &topology, 81);
    assert!(state.fallback_for_source(source).is_none());
    record.intent.policy = crate::DefensivePolicy::Hold;
    state.consider_automatic_fallback(&record, &topology, 100);
    assert!(state.fallback_for_source(source).is_none());
    record.intent.policy = crate::DefensivePolicy::PreserveLine;
    state.consider_automatic_fallback(&record, &topology, 100);
    assert!(
        state.fallback_for_source(source).is_none(),
        "PreserveLine does not authorise automatic withdrawal"
    );
    let intent = crate::DefensiveIntent {
        policy: crate::DefensivePolicy::AllowLocalWithdrawal,
        ..record.intent
    };
    let result = state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(intent),
    });
    assert_eq!(
        result,
        CommandResult::Defensive(crate::DefensiveCommandResult::Updated(source))
    );
    record.intent = state.defensive_operation(source).unwrap().intent;
    state.consider_automatic_fallback(&record, &topology, 100);
    let plan = state.fallback_for_source(source).unwrap();
    assert!(plan.automatic);
    assert_eq!(plan.phase, crate::FallbackPhase::Preparing);
    let id = plan.id;
    assert!(plan.cells.iter().all(|c| {
        topology
            .primary_component()
            .unwrap()
            .positions()
            .iter()
            .any(|old| old.distance_to(*c) <= 2)
    }));
    state.consider_automatic_fallback(&record, &topology, 101);
    assert_eq!(state.fallback_for_source(source).unwrap().id, id);
    assert_eq!(state.fallback.records.len(), 1);
    state.advance_ticks(100);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Complete
    );
    assert!(state.work_diagnostics().fallback_candidates <= 12);
}
#[test]
fn fallback_primary_split_suspends_and_merge_does_not_silently_resume() {
    let (mut state, source) = topology_fixture();
    state.advance_ticks(30);
    let owner = state
        .front_line_order(source)
        .unwrap()
        .commanding_formation();
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner,
        source,
        cells: vec![MicroHexCoord::new(-2, -1), MicroHexCoord::new(-2, 0)],
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    fallback_execute(&mut state, id);
    let mut saw_split = false;
    for (q, r, faction) in [
        (1, -1, FactionId::SideA),
        (2, -1, FactionId::SideA),
        (2, 0, FactionId::SideA),
        (2, 1, FactionId::SideA),
        (1, 2, FactionId::SideA),
        (2, 1, FactionId::SideB),
    ] {
        state
            .set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(faction),
            )
            .unwrap();
        let mut twin = state.clone();
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
        if state
            .committed_frontage_topology(source)
            .unwrap()
            .components
            .len()
            > 1
        {
            saw_split = true;
            assert_eq!(
                state.fallback_plan(id).unwrap().phase,
                crate::FallbackPhase::Suspended
            );
        }
        assert_eq!(state.validate_frontage_topology(source), Ok(()));
    }
    assert!(saw_split);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
}
#[test]
fn defensive_legacy_serialized_intent_migrates_to_hold() {
    let intent: crate::DefensiveIntent = serde_json::from_str(
        r#"{"posture":"Balanced","reserve_policy":"Auto","counterattacks":true}"#,
    )
    .unwrap();
    assert_eq!(intent.policy, crate::DefensivePolicy::Hold);
    assert_eq!(
        crate::DefensiveIntent::default().policy,
        crate::DefensivePolicy::PreserveLine
    );
    let explicit = crate::DefensiveIntent {
        policy: crate::DefensivePolicy::AllowLocalWithdrawal,
        ..Default::default()
    };
    let encoded = serde_json::to_string(&explicit).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::DefensiveIntent>(&encoded).unwrap(),
        explicit
    );
    assert_eq!(
        serde_json::from_str::<crate::DefensivePolicy>(r#""PreserveLine""#).unwrap(),
        crate::DefensivePolicy::PreserveLine
    );
}

#[test]
fn defensive_player_edit_takes_ownership_of_a_scoped_counterattack() {
    let (mut state, source) = defensive_shoulder_fixture(10);
    state.advance_one_tick();
    let id = state.offensive_plan_for_source(source).unwrap().id;
    state.set_offensive_execution(
        FactionId::SideA,
        id,
        crate::OffensiveExecutionAction::Cancel,
    );
    assert_eq!(
        state.edit_offensive_plan(
            FactionId::SideA,
            id,
            &[MicroHexCoord::new(2, 0), MicroHexCoord::new(2, 1)]
        ),
        crate::OffensivePlanCommandResult::Edited(id)
    );
    let plan = state.offensive_plan(id).unwrap().clone();
    assert!(plan.participant_scope.is_none());
    state.advance_one_tick();
    state.set_defensive_intent(FactionId::SideA, source, None);
    assert_eq!(state.offensive_plan(id), Some(&plan));
}

#[test]
fn fallback_manual_attack_keeps_shared_combat_ownership_and_engagement_indexes() {
    let (mut state, _, id) = fallback_fixture();
    // Build an actual adjacent multi-unit contact after normal rear deployment.
    // This fixture still exercises the same shared-combat ownership assertions.
    let ready = state
        .fallback_plan(id)
        .unwrap()
        .segments
        .iter()
        .flat_map(|s| s.participants.iter().copied())
        .take(2)
        .collect::<Vec<_>>();
    for unit in ready {
        let target = MicroHexCoord::new(0, 0);
        let crate::RoutePlan::Found(route) =
            crate::movement::plan_front_line_deployment_route(&state, unit, target).unwrap()
        else {
            panic!("contact fixture route");
        };
        for cell in route.path().iter().copied().skip(1) {
            let origin = state.unit(unit).unwrap().position();
            state
                .enter_unit_coordinate(unit, origin, cell, UnitEntryCause::OrdinaryMovement)
                .unwrap();
        }
    }
    let attackers = state
        .fallback_plan(id)
        .unwrap()
        .segments
        .iter()
        .flat_map(|s| s.participants.iter().copied())
        .filter(|id| state.unit(*id).unwrap().position() == MicroHexCoord::new(0, 0))
        .collect::<Vec<_>>();
    assert!(attackers.len() >= 2);
    state
        .insert_unit(Unit::new(
            UnitId::new(97),
            FactionId::SideB,
            "Explicit contact",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: attackers.clone(),
        target: MicroHexCoord::new(1, 0),
    });
    let combat = state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap();
    let before = state.combat(combat).unwrap().clone();
    fallback_execute(&mut state, id);
    state.process_fallback_plans();
    assert_eq!(state.combat(combat), Some(&before));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    assert!(
        attackers
            .iter()
            .all(|unit| state.engagement_for_unit(*unit) == Some(combat))
    );
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
}
#[test]
fn fallback_local_watchers_do_not_replan_for_distant_control_or_diagnostic_reads() {
    let (mut state, source, id) = fallback_fixture();
    fallback_execute(&mut state, id);
    state.advance_ticks(100);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Complete
    );
    state.reset_work_diagnostics();
    let before = state.clone();
    for _ in 0..50 {
        let _ = state.fallback_plan(id);
        let _ = state.defensive_operation(source);
        let _ = state.headquarters_positioning_diagnostic(OWNER);
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics().fallback_routes, 0);
    state
        .set_control(
            MicroHexCoord::new(8, 0),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    state.advance_ticks(20);
    assert_eq!(state.work_diagnostics().fallback_reconsiderations, 0);
    assert_eq!(state.work_diagnostics().fallback_routes, 0);
}

#[test]
fn continuity_relief_can_restore_an_older_corridor_through_scoped_execution() {
    let mut state = corps_line_state();
    let mut definition = state.oob().definition().clone();
    for (index, parent) in [
        DIVISION_REGIMENT,
        BRIGADE_REGIMENT_A,
        BRIGADE_REGIMENT_B,
        DIVISION_REGIMENT,
        BRIGADE_REGIMENT_A,
        BRIGADE_REGIMENT_B,
    ]
    .into_iter()
    .enumerate()
    {
        let unit = UnitId::new(72000 + index as u32);
        state
            .insert_unit(Unit::new(
                unit,
                FactionId::SideA,
                "Local ready surplus",
                MicroHexCoord::new(-2 - (index / 3) as i32, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        definition.formations.push(FormationRecord::new(
            FormationId::new(72000 + index as u32),
            FormationKind::BattalionFormation,
            FactionId::SideA,
            "Local surplus",
            Some(parent),
            2 + (index / 3) as u16,
            Some(unit),
            None,
            true,
        ));
    }
    state.install_order_of_battle(definition).unwrap();
    let bridge = MicroHexCoord::new(-1, 0);
    state
        .set_control(bridge, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    let source = create_corps_front_line(&mut state);
    state.advance_ticks(80);
    state.set_defensive_intent(
        FactionId::SideA,
        source,
        Some(crate::DefensiveIntent {
            reserve_policy: crate::OffensiveReservePolicy::None,
            ..Default::default()
        }),
    );
    state.advance_one_tick();
    let deployment = state.front_line_order(source).unwrap().deployment();
    let surplus = deployment
        .unit_ids()
        .iter()
        .copied()
        .filter(|id| !deployment.assignments().iter().any(|a| a.unit_id() == *id))
        .collect::<Vec<_>>();
    assert!(surplus.len() >= 3);
    for unit in surplus.into_iter().take(3) {
        let origin = state.unit(unit).unwrap().position();
        for cell in origin.line_to(MicroHexCoord::new(-2, 0)).skip(1) {
            let from = state.unit(unit).unwrap().position();
            state
                .enter_unit_coordinate(unit, from, cell, UnitEntryCause::OrdinaryMovement)
                .unwrap();
        }
    }
    state
        .insert_unit(Unit::new(
            UnitId::new(97),
            FactionId::SideB,
            "Old corridor occupation",
            bridge,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state
        .units
        .get_mut(&UnitId::new(97))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(1),
            crate::UnitDisposition::Active,
        );
    for cell in [MicroHexCoord::new(-1, 1), MicroHexCoord::new(0, 1)] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .losses
            .contains_key(&bridge)
    );
    let mut saw_reinforce = false;
    let mut saw_counter = false;
    for _ in 0..24 {
        state.advance_one_tick();
        let record = state.defensive_operation(source).unwrap();
        saw_reinforce |= record.responses.values().any(|r| {
            matches!(
                r.kind,
                crate::DefensiveResponseKind::Reinforce | crate::DefensiveResponseKind::Relief
            )
        });
        if let Some(response) = record
            .responses
            .values()
            .find(|r| r.kind == crate::DefensiveResponseKind::Counterattack && r.target == bridge)
        {
            let plan = state
                .offensive_plan(response.offensive_plan.unwrap())
                .unwrap();
            assert!(plan.participant_scope.is_some());
            saw_counter = true;
            break;
        }
    }
    // A direct continuity-restoring counterattack can now satisfy the emergency immediately.
    assert!(
        saw_reinforce || saw_counter,
        "record={:?} deployment={:?}",
        state.defensive_operation(source),
        state.front_line_order(source).unwrap().deployment()
    );
    assert!(
        saw_counter,
        "{:?}",
        state.defensive_operation(source).map(|r| (
            &r.continuity,
            &r.responses,
            r.counterattack_reason
        ))
    );
    let mut twin = state.clone();
    for _ in 0..60 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert_eq!(
        state.control_at(bridge),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
}

#[test]
fn fallback_one_manual_override_reassigns_only_surplus_inside_its_segment() {
    let (mut state, source, id) = fallback_fixture();
    let unit = *state.fallback_plan(id).unwrap().segments[0]
        .participants
        .last()
        .unwrap();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: MicroHexCoord::new(-5, 0),
    });
    fallback_execute(&mut state, id);
    let mut saw_manual_arrival = false;
    let mut saw_finished_queue = false;
    for _ in 0..100 {
        let active_manual = state.defensive_manual(unit);
        state.advance_one_tick();
        let order = state.order(unit).unwrap();
        if active_manual {
            assert_eq!(order.source(), MovementPlanSource::Direct);
            saw_manual_arrival |= state.unit(unit).unwrap().position() == MicroHexCoord::new(-5, 0);
        }
        if saw_manual_arrival && !state.defensive_manual(unit) {
            saw_finished_queue = true;
        }
        assert_ne!(order.source(), MovementPlanSource::Fallback { plan_id: id });
    }
    assert!(saw_manual_arrival && saw_finished_queue);
    let plan = state.fallback_plan(id).unwrap();
    assert_eq!(plan.phase, crate::FallbackPhase::Complete, "{plan:#?}");
    assert!(plan.released.contains(&unit));
    assert!(!state.defensive_manual(unit));
    assert_eq!(
        state.operational_reintegration_decision(unit),
        Some(crate::OperationalReintegrationDecision::AutomaticMission)
    );
    assert!(state.fallback_holds_unit(source, unit));
    assert!(
        state
            .order(unit)
            .is_none_or(|order| !order.status().is_active())
    );
    assert_eq!(
        state.unit(unit).unwrap().position(),
        MicroHexCoord::new(-5, 0)
    );
    assert!(
        plan.segments[0].cells.iter().all(|c| {
            plan.segments[0]
                .established
                .iter()
                .any(|id| state.unit(*id).unwrap().position() == *c)
        }),
        "segment={:?}; units={:?}",
        plan.segments[0],
        plan.segments[0]
            .participants
            .iter()
            .map(|id| (
                *id,
                state.unit(*id).unwrap().position(),
                state
                    .order(*id)
                    .map(|o| (o.source(), o.status(), o.destination()))
            ))
            .collect::<Vec<_>>(),
    );
}
#[test]
fn fallback_explicit_resume_restarts_cancelled_owned_routes_after_conflict_is_removed() {
    let (mut state, source, id) = fallback_fixture();
    fallback_execute(&mut state, id);
    state.advance_ticks(2);
    let offensive = create_objective(&mut state, source);
    state.advance_one_tick();
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
    state.delete_offensive_plan(FactionId::SideA, offensive);
    state.advance_ticks(5);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
    state.set_fallback_execution(FactionId::SideA, id, crate::FallbackAction::Resume);
    state.advance_ticks(100);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Complete
    );
}

#[test]
fn completed_deep_fallback_watches_the_rear_continuity_search_domain() {
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    state.advance_ticks(80);
    state.set_defensive_intent(
        FactionId::SideA,
        source,
        Some(crate::DefensiveIntent {
            reserve_policy: crate::OffensiveReservePolicy::None,
            ..Default::default()
        }),
    );
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: CORPS,
        source,
        cells: (-2..=1).map(|r| MicroHexCoord::new(-5, r)).collect(),
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    fallback_execute(&mut state, id);
    state.advance_ticks(200);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Complete
    );
    state.reset_work_diagnostics();
    state
        .set_control(
            MicroHexCoord::new(-8, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state.advance_one_tick();
    assert!(state.work_diagnostics().defensive_reconsiderations > 0);
}

#[test]
fn defensive_continuity_watches_include_the_neighbours_of_rear_anchors() {
    let (mut state, source) = defensive_fixture();
    assert!(state.defensive.coordinates[&source].contains(&MicroHexCoord::new(-5, 0)));
    state.reset_work_diagnostics();
    state
        .set_control(
            MicroHexCoord::new(-5, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state.advance_one_tick();
    assert!(state.work_diagnostics().defensive_reconsiderations > 0);
}
