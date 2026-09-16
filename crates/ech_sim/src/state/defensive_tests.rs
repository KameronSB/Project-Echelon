// Uses the existing real OOB/frontline/movement fixture, without Bevy.
fn defensive_fixture() -> (GameState, FrontLineOrderId) {
    let (mut state, offensive) = v2_fixture(0);
    let source = state.offensive_plan(offensive).unwrap().source;
    state.delete_offensive_plan(FactionId::SideA, offensive);
    let result = state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    assert_eq!(
        result,
        CommandResult::Defensive(crate::DefensiveCommandResult::Updated(source))
    );
    state.advance_ticks(30);
    (state, source)
}

#[test]
fn defensive_reserve_is_physical_stable_and_idle_work_is_zero() {
    let (mut state, source) = defensive_fixture();
    let record = state.defensive_operation(source).unwrap().clone();
    assert_eq!(record.reserves.len(), 1, "{record:#?}");
    let id = *record.reserves.keys().next().unwrap();
    assert!(state.unit(id).unwrap().position().q() < 0);
    assert!(!state.order(id).unwrap().status().is_active());
    assert!(record.responses.is_empty());
    state.reset_work_diagnostics();
    state.advance_ticks(80);
    assert_eq!(state.defensive_operation(source), Some(&record));
    assert_eq!(state.work_diagnostics().defensive_reconsiderations, 0);
    assert_eq!(state.work_diagnostics().defensive_routes, 0);
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn defensive_commands_validate_faction_and_serialize_retained_state() {
    let (mut state, source) = defensive_fixture();
    let before = state.clone();
    assert!(matches!(
        state.apply_command(&GameCommand::SetDefensiveIntent {
            issuing_faction: FactionId::SideB,
            source,
            intent: None,
        }),
        CommandResult::Defensive(crate::DefensiveCommandResult::Rejected(_))
    ));
    assert_eq!(state, before);
    let command = GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent {
            counterattacks: true,
            ..Default::default()
        }),
    };
    assert_eq!(
        serde_json::from_str::<GameCommand>(&serde_json::to_string(&command).unwrap()).unwrap(),
        command
    );
    let record = state.defensive_operation(source).unwrap();
    let encoded = serde_json::to_string(record).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::DefensiveOperation>(&encoded).unwrap(),
        *record
    );
}

#[test]
fn defensive_manual_move_and_shift_queue_win_with_completion_retention() {
    let (mut state, source) = defensive_fixture();
    let id = *state
        .defensive_operation(source)
        .unwrap()
        .reserves
        .keys()
        .next()
        .unwrap();
    let first = MicroHexCoord::new(-3, 0);
    let last = MicroHexCoord::new(-4, 0);
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: id,
            destination: first
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    assert!(matches!(
        state.apply_command(&GameCommand::AppendMovementWaypoint {
            unit_id: id,
            destination: last
        }),
        CommandResult::MovementWaypointAppended { .. }
    ));
    assert_eq!(
        state.order(id).unwrap().source(),
        MovementPlanSource::Direct
    );
    state.advance_one_tick();
    assert_eq!(
        state.order(id).unwrap().source(),
        MovementPlanSource::Direct
    );
    assert_eq!(
        state
            .defensive_operation(source)
            .unwrap()
            .reserve_available_power,
        0
    );
    for _ in 0..60 {
        if !state.order(id).unwrap().status().is_active() {
            break;
        }
        state.advance_one_tick();
    }
    assert_eq!(state.unit(id).unwrap().position(), last);
    state.advance_ticks(5);
    assert_eq!(state.unit(id).unwrap().position(), last);
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .retained_until
            .contains_key(&id)
    );
}

#[test]
fn defensive_ordinary_pressure_does_not_commit_and_disadvantage_reinforces() {
    let (mut state, source) = defensive_fixture();
    state
        .insert_unit(Unit::new(
            UnitId::new(99),
            FactionId::SideB,
            "Pressure",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.advance_one_tick();
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .responses
            .is_empty()
    );
    let line_units = state
        .defensive_operation(source)
        .unwrap()
        .participants
        .iter()
        .copied()
        .filter(|id| {
            !state
                .defensive_operation(source)
                .unwrap()
                .reserves
                .contains_key(id)
        })
        .collect::<Vec<_>>();
    for id in line_units {
        state.units.get_mut(&id).unwrap().set_combat_state_for_test(
            crate::Organisation::new(10),
            crate::Strength::new(15),
            crate::UnitDisposition::Active,
        );
        state.mark_assigned_front_line_pending(id);
    }
    state.advance_one_tick();
    let record = state.defensive_operation(source).unwrap();
    assert!(
        record
            .threats
            .values()
            .any(|t| t.severity >= crate::DefensiveSeverity::Serious),
        "{record:#?}"
    );
    assert_eq!(record.responses.len(), 1, "{record:#?}");
    let response = record.responses.values().next().unwrap();
    assert_eq!(response.kind, crate::DefensiveResponseKind::Reinforce);
    assert_eq!(
        state
            .order(*response.units.first().unwrap())
            .unwrap()
            .source(),
        MovementPlanSource::DefensiveResponse { source }
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn defensive_clone_progress_and_disable_preserve_manual_orders() {
    let (mut state, source) = defensive_fixture();
    let mut replay = state.clone();
    for _ in 0..40 {
        state.advance_one_tick();
        replay.advance_one_tick();
        assert_eq!(state, replay);
    }
    let id = *state
        .defensive_operation(source)
        .unwrap()
        .reserves
        .keys()
        .next()
        .unwrap();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: id,
        destination: MicroHexCoord::new(-4, 0),
    });
    let manual = state.order(id).unwrap().clone();
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: None,
    });
    assert!(state.defensive_operation(source).is_none());
    assert_eq!(state.order(id), Some(&manual));
}

#[test]
fn defensive_recent_losses_survive_migration_and_deescalate_after_quiet_time() {
    let (mut state, source) = defensive_fixture();
    // Existing control boundary publishes the losses, including a recapture
    // before the planner wakes. Only still-hostile recent gains count.
    for cell in [MicroHexCoord::new(0, -1), MicroHexCoord::new(0, 1)] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    state.advance_one_tick();
    let record = state.defensive_operation(source).unwrap();
    assert!(
        record
            .threats
            .values()
            .any(|t| t.severity == crate::DefensiveSeverity::Critical),
        "{record:#?}"
    );
    assert_eq!(record.losses.len(), 2);
    let first_crisis = record.threats.values().map(|t| t.started_at).min().unwrap();
    let encoded = serde_json::to_string(&state.defensive).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::defensive::DefensiveOperations>(&encoded).unwrap(),
        state.defensive
    );
    for cell in [MicroHexCoord::new(0, -1), MicroHexCoord::new(0, 1)] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state.advance_one_tick();
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .threats
            .values()
            .any(|t| t.severity == crate::DefensiveSeverity::Critical)
    );
    state.advance_ticks(20);
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .threats
            .values()
            .all(|t| t.severity == crate::DefensiveSeverity::Watch)
    );
    state
        .set_control(
            MicroHexCoord::new(0, -1),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state.advance_one_tick();
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .threats
            .values()
            .filter(|t| t.severity > crate::DefensiveSeverity::Watch)
            .all(|t| t.started_at > first_crisis)
    );
}

fn defensive_shoulder_fixture(strength: u16) -> (GameState, FrontLineOrderId) {
    let (mut state, source) = defensive_fixture();
    // Physical coverage now keeps one primary per cell. Supply actual test-only
    // surplus for this optional counterattack, instead of borrowing a sole holder.
    let mut definition = state.oob().definition().clone();
    for n in 0..2 {
        let id = UnitId::new(700 + n);
        state
            .insert_unit(Unit::new(
                id,
                FactionId::SideA,
                "Counterattack fixture surplus",
                MicroHexCoord::new(-1, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        definition.formations.push(FormationRecord::new(
            FormationId::new(700 + n),
            FormationKind::BattalionFormation,
            FactionId::SideA,
            "Counterattack fixture surplus",
            Some(OWNER),
            10 + n as u16,
            Some(id),
            None,
            true,
        ));
    }
    state.install_order_of_battle(definition).unwrap();
    state.advance_ticks(30);
    let line = state
        .defensive_operation(source)
        .unwrap()
        .participants
        .iter()
        .copied()
        .filter(|id| {
            !state
                .defensive_operation(source)
                .unwrap()
                .reserves
                .contains_key(id)
        })
        .collect::<Vec<_>>();
    for (id, target) in line.into_iter().zip([
        MicroHexCoord::new(0, -1),
        MicroHexCoord::new(0, 1),
        MicroHexCoord::new(-1, 1),
    ]) {
        let origin = state.unit(id).unwrap().position();
        state
            .enter_unit_coordinate(id, origin, target, UnitEntryCause::OrdinaryMovement)
            .unwrap();
    }
    let enemy = UnitId::new(99);
    state
        .insert_unit(Unit::new(
            enemy,
            FactionId::SideB,
            "Shallow breach",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state
        .units
        .get_mut(&enemy)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(strength),
            crate::UnitDisposition::Active,
        );
    state
        .enter_unit_coordinate(
            enemy,
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(0, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    (state, source)
}

#[test]
fn defensive_counterattack_uses_scoped_offensive_execution_on_recent_shoulder() {
    let (mut state, source) = defensive_shoulder_fixture(10);
    state.advance_one_tick();
    let record = state.defensive_operation(source).unwrap();
    let response = record
        .responses
        .values()
        .find(|r| r.kind == crate::DefensiveResponseKind::Counterattack)
        .unwrap_or_else(|| {
            panic!(
                "weak shoulder must create a scoped offensive: {record:#?}, topology {:?}",
                state.committed_frontage_topology(source)
            )
        });
    let plan_id = response.offensive_plan.unwrap();
    let plan = state.offensive_plan(plan_id).unwrap();
    assert_eq!(
        plan.participant_scope.as_ref().unwrap().len(),
        response.units.len()
    );
    assert!(
        plan.execution
            .participants
            .iter()
            .all(|p| response.units.contains(&p.unit_id))
    );
    assert_eq!(
        plan.execution.exploitation_policy,
        crate::OffensiveExploitationPolicy::None
    );
    assert_eq!(plan.objective_cells.len(), 2);
    assert!(
        plan.execution
            .participants
            .iter()
            .all(|p| p.objectives == vec![MicroHexCoord::new(0, 0)])
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    let mut replay = state.clone();
    for _ in 0..40 {
        state.advance_one_tick();
        replay.advance_one_tick();
        assert_eq!(state, replay);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert!(
        state
            .combats
            .values()
            .any(|c| c.target() == MicroHexCoord::new(0, 0))
    );
}

#[test]
fn defensive_counterattack_permission_and_player_objective_are_respected() {
    for existing_plan in [false, true] {
        let (mut state, source) = defensive_shoulder_fixture(10);
        let plan = if existing_plan {
            Some(create_objective(&mut state, source))
        } else {
            None
        };
        if !existing_plan {
            state.apply_command(&GameCommand::SetDefensiveIntent {
                issuing_faction: FactionId::SideA,
                source,
                intent: Some(crate::DefensiveIntent {
                    counterattacks: false,
                    ..Default::default()
                }),
            });
        }
        state.advance_one_tick();
        assert!(
            state
                .defensive_operation(source)
                .unwrap()
                .responses
                .values()
                .all(|r| r.offensive_plan.is_none())
        );
        if let Some(id) = plan {
            assert_eq!(
                state.offensive_plan(id).unwrap().objective_cells,
                vec![MicroHexCoord::new(7, 0), MicroHexCoord::new(8, 0)]
            );
            assert_eq!(
                state.offensive_plan(id).unwrap().execution.phase,
                crate::OffensiveExecutionPhase::Planned
            );
        }
    }
}

#[test]
fn defensive_insufficient_odds_reject_counterattack() {
    let (mut state, source) = defensive_shoulder_fixture(100);
    for id in state
        .defensive_operation(source)
        .unwrap()
        .participants
        .clone()
    {
        state.units.get_mut(&id).unwrap().set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(5),
            crate::UnitDisposition::Active,
        );
        state.mark_assigned_front_line_pending(id);
    }
    state.advance_one_tick();
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .responses
            .values()
            .all(|r| r.offensive_plan.is_none())
    );
    assert_eq!(
        state
            .defensive_operation(source)
            .unwrap()
            .counterattack_reason,
        crate::DefensiveCounterattackReason::InsufficientOdds
    );
}

#[test]
fn defensive_manual_attack_is_never_cancelled_by_disable() {
    let (mut state, source) = defensive_shoulder_fixture(10);
    let manual = state
        .defensive_operation(source)
        .unwrap()
        .participants
        .iter()
        .copied()
        .find(|id| {
            state
                .unit(*id)
                .unwrap()
                .position()
                .distance_to(MicroHexCoord::new(0, 0))
                == 1
        })
        .unwrap();
    let result = state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![manual],
        target: MicroHexCoord::new(0, 0),
    });
    assert!(
        matches!(result, CommandResult::AttackOrder(ref r) if r.accepted_active.contains(&manual))
    );
    let combat = state.engagement_for_unit(manual).unwrap();
    state.advance_one_tick();
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: None,
    });
    assert_eq!(state.engagement_for_unit(manual), Some(combat));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn defensive_unrelated_events_and_repeated_wakeups_do_no_planning() {
    let (mut state, source) = defensive_fixture();
    let record = state.defensive_operation(source).unwrap().clone();
    state.reset_work_diagnostics();
    state
        .insert_unit(Unit::new(
            UnitId::new(500),
            FactionId::SideB,
            "Distant",
            MicroHexCoord::new(8, 1),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.defensive.pending.insert(source);
    state.advance_one_tick();
    assert_eq!(state.defensive_operation(source), Some(&record));
    assert_eq!(state.work_diagnostics().defensive_reconsiderations, 0);
    assert_eq!(state.work_diagnostics().defensive_routes, 0);
}

#[test]
fn defensive_thin_front_does_not_create_reserve_by_stripping_coverage() {
    let mut state = line_state(-2);
    let source = create_front_line(&mut state);
    state.advance_ticks(30);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    state.advance_one_tick();
    assert!(
        state
            .defensive_operation(source)
            .unwrap()
            .reserves
            .is_empty()
    );
    assert_eq!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .assignments()
            .len(),
        1
    );
}

#[test]
fn defensive_split_merge_keeps_snapshot_and_does_not_claim_quiet_pockets() {
    let (mut state, source) = topology_fixture();
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    state.advance_ticks(40);
    let participants = state
        .defensive_operation(source)
        .unwrap()
        .participants
        .clone();
    let mut saw_closed = false;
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
        state.advance_one_tick();
        let topology = state.committed_frontage_topology(source).unwrap();
        saw_closed |= topology
            .components
            .iter()
            .any(|c| c.kind == crate::FrontComponentKind::Closed);
        assert_eq!(
            state.defensive_operation(source).unwrap().participants,
            participants
        );
        assert_eq!(state.validate_frontage_topology(source), Ok(()));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert!(saw_closed);
}

#[test]
fn defensive_shift_move_replaces_an_active_automatic_reserve_destination() {
    let (mut state, plan) = v2_fixture(0);
    let source = state.offensive_plan(plan).unwrap().source;
    state.delete_offensive_plan(FactionId::SideA, plan);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    state.advance_one_tick();
    let id = *state
        .defensive_operation(source)
        .unwrap()
        .reserves
        .keys()
        .next()
        .unwrap();
    let result = state.apply_command(&GameCommand::AppendMovementWaypoint {
        unit_id: id,
        destination: MicroHexCoord::new(-4, 0),
    });
    assert!(
        matches!(
            result,
            CommandResult::MovementWaypointAppended {
                waypoint_count: 1,
                ..
            }
        ),
        "{result:?}"
    );
    assert_eq!(
        state.order(id).unwrap().source(),
        MovementPlanSource::Direct
    );
    assert_eq!(state.order(id).unwrap().waypoints().count(), 1);
}

#[test]
fn defensive_replacement_arrives_before_depleted_unit_becomes_reserve() {
    let (mut state, source) = defensive_fixture();
    let original = *state
        .defensive_operation(source)
        .unwrap()
        .reserves
        .keys()
        .next()
        .unwrap();
    let tired = *state
        .defensive_operation(source)
        .unwrap()
        .participants
        .iter()
        .find(|id| **id != original)
        .unwrap();
    state
        .units
        .get_mut(&tired)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(5),
            crate::Strength::new(80),
            crate::UnitDisposition::Active,
        );
    state
        .insert_unit(Unit::new(
            UnitId::new(99),
            FactionId::SideB,
            "Pressure",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.mark_assigned_front_line_pending(tired);
    state.advance_one_tick();
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .reserves
            .contains_key(&tired)
    );
    state.advance_ticks(40);
    let record = state.defensive_operation(source).unwrap();
    assert!(
        record
            .responses
            .values()
            .any(|r| r.relieved_unit == Some(tired)),
        "responses {:?}; replacement {:?}; order {:?}; target occupants {:?}",
        record.responses,
        state.unit(original),
        state.order(original),
        state.occupants_at(MicroHexCoord::new(0, 0))
    );
    assert!(record.reserves.contains_key(&tired));
    assert!(!record.reserves.contains_key(&original));
    assert!(state.unit(tired).unwrap().position().q() < 0);
}

#[test]
fn defensive_planner_does_not_mutate_topology_and_source_deletion_releases_work() {
    let (mut state, source) = defensive_shoulder_fixture(10);
    state.reconcile_pending_front_lines();
    let topology = state.front_line_topologies.clone();
    let control = state.control.clone();
    state.process_defensive_operations();
    assert_eq!(state.front_line_topologies, topology);
    assert_eq!(state.control, control);
    state.apply_command(&GameCommand::DeleteFrontLineOrder {
        issuing_faction: FactionId::SideA,
        order_id: source,
    });
    assert!(state.defensive_operation(source).is_none());
    assert!(
        state
            .defensive
            .watched
            .values()
            .all(|ids| !ids.contains(&source))
    );
    assert!(state.offensive_plan_for_source(source).is_none());
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn defensive_new_attachments_do_not_enter_the_active_snapshot() {
    let (mut state, source) = defensive_fixture();
    let participants = state
        .defensive_operation(source)
        .unwrap()
        .participants
        .clone();
    let id = UnitId::new(6);
    state
        .insert_unit(Unit::new(
            id,
            FactionId::SideA,
            "Later attachment",
            MicroHexCoord::new(-4, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let mut definition = state.oob().definition().clone();
    definition.formations.push(FormationRecord::new(
        FormationId::new(16),
        FormationKind::BattalionFormation,
        FactionId::SideA,
        "Later attachment",
        Some(OWNER),
        4,
        Some(id),
        None,
        true,
    ));
    state.install_order_of_battle(definition).unwrap();
    state.advance_one_tick();
    assert_eq!(
        state.defensive_operation(source).unwrap().participants,
        participants
    );
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .reserves
            .contains_key(&id)
    );
}
