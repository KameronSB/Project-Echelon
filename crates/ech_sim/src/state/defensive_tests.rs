// Uses the existing real OOB/frontline/movement fixture, without Bevy.
#[test]
fn defensive_v2_approach_releases_only_a_local_reserve_and_cools_after_departure() {
    let (mut game, source) = defensive_fixture();
    let op = game.defensive_operation(source).unwrap();
    let reserve = *op.reserves.keys().next().unwrap();
    let ordered = op
        .participants
        .iter()
        .copied()
        .filter(|id| *id != reserve)
        .take(2)
        .collect::<Vec<_>>();
    for &unit_id in &ordered {
        assert!(matches!(
            game.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination: MicroHexCoord::new(-4, 0)
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
    }
    let rival = (400..404).map(UnitId::new).collect::<Vec<_>>();
    for &unit_id in &rival {
        game.insert_unit(Unit::new(
            unit_id,
            FactionId::SideB,
            "Concentrating",
            MicroHexCoord::new(3, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
        assert!(matches!(
            game.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination: MicroHexCoord::new(2, 0)
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
    }
    game.advance_one_tick();
    assert!(
        game.defensive_operation(source)
            .unwrap()
            .priority_threat()
            .is_none()
    );
    for _ in 0..15 {
        game.advance_one_tick();
        if game
            .defensive_operation(source)
            .unwrap()
            .priority_threat()
            .is_some()
        {
            break;
        }
    }
    let op = game.defensive_operation(source).unwrap();
    let t = op.priority_threat().unwrap();
    assert_eq!(t.kind, crate::DefensiveThreatKind::Approach);
    assert_eq!(t.severity, crate::DefensiveSeverity::Serious);
    assert_eq!(t.recent_losses, 0);
    assert_eq!(op.active_reinforcements(), 1, "{op:#?}");
    assert_eq!(op.unmet_threats(), 0);
    assert_eq!(op.responses.len(), 1);
    assert_eq!(
        op.responses.values().next().unwrap().units,
        BTreeSet::from([reserve])
    );
    for id in ordered {
        assert_eq!(game.order(id).unwrap().source(), MovementPlanSource::Direct);
    }
    for unit_id in rival {
        assert!(matches!(
            game.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination: MicroHexCoord::new(4, 0)
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
    }
    game.advance_ticks(45);
    let op = game.defensive_operation(source).unwrap();
    assert_eq!(op.responses.len(), 1);
    assert!(op.priority_threat().is_none());
    assert_eq!(op.active_reinforcements(), 0);
    assert_eq!(op.unmet_threats(), 0);
    assert!(game.fallback_for_source(source).is_none());
    assert!(game.combats().next().is_none());
    assert_eq!(game.validate_movement_order_index(), Ok(()));
}

#[test]
#[ignore = "requires existing Northern Italy V3 package"]
fn defensive_v2_free_play_tracks_real_advance_and_breach() {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    let crossings = crate::RiverCrossings::from_imported(
        &imported.rivers,
        &imported.map,
        crate::RiverCrossingRules::v1(),
    )
    .unwrap();
    let base = crate::build_northern_italy_free_play(imported.map, crossings).unwrap();
    for reserve_policy in [
        crate::OffensiveReservePolicy::Auto,
        crate::OffensiveReservePolicy::None,
    ] {
        defensive_v2_exercise_real_advance_and_breach(base.clone(), reserve_policy);
    }
}

fn defensive_v2_exercise_real_advance_and_breach(
    mut game: GameState,
    reserve_policy: crate::OffensiveReservePolicy,
) {
    use crate::{
        DefensiveResponseKind, DefensiveResponseStatus as Status, DefensiveSeverity,
        DefensiveThreatKind as Threat,
    };
    let a = game.unique_country_for_faction(FactionId::SideA).unwrap();
    let b = game.unique_country_for_faction(FactionId::SideB).unwrap();
    let edges = (-3..=0)
        .flat_map(|r| {
            let c = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(c, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(c, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = game
        .apply_country_command(
            a,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: FormationId::new(110),
                edges,
            },
        )
        .unwrap();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    if reserve_policy == crate::OffensiveReservePolicy::None {
        assert_eq!(
            game.apply_country_command(
                a,
                &GameCommand::SetDefensiveIntent {
                    issuing_faction: FactionId::SideA,
                    source,
                    intent: Some(crate::DefensiveIntent {
                        reserve_policy,
                        ..Default::default()
                    }),
                }
            )
            .unwrap(),
            CommandResult::Defensive(crate::DefensiveCommandResult::Updated(source))
        );
    }
    game.advance_ticks(96);
    let initially_reserved = game
        .defensive_operation(source)
        .unwrap()
        .reserves
        .keys()
        .copied()
        .collect::<BTreeSet<_>>();
    assert_eq!(
        initially_reserved.is_empty(),
        reserve_policy == crate::OffensiveReservePolicy::None
    );
    let target = MicroHexCoord::new(0, -2);
    let ids = game.effective_operational_manoeuvre_battalion_ids(FormationId::new(210));
    assert_eq!(ids.len(), 9);
    for &unit_id in &ids {
        let result = game
            .apply_country_command(
                b,
                &GameCommand::IssueAdvanceTo {
                    unit_id,
                    destination: target,
                    append: false,
                },
            )
            .unwrap();
        assert!(
            matches!(result, CommandResult::DestinationIntentSet { .. }),
            "{result:?}"
        );
    }

    let mut twin = game.clone();
    let mut warning = None;
    let mut unmet = false;
    let mut covered_by_reserve = false;
    let mut capture = None;
    let mut redirected = None;
    let mut arrived = None;
    for tick in 97..=216 {
        game.advance_one_tick();
        game.validate_movement_order_index().unwrap();
        game.validate_combat_indexes().unwrap();
        assert!(game.fallback_for_source(source).is_none());
        let work = game.work_diagnostics();
        let op = game.defensive_operation(source).unwrap();
        let threat = op.priority_threat();
        if threat.is_some_and(|t| t.kind == Threat::Approach)
            && ids
                .iter()
                .all(|id| game.unit(*id).unwrap().position().q() >= 2)
        {
            warning.get_or_insert(tick);
            unmet |= threat.is_some_and(|t| t.severity >= DefensiveSeverity::Serious)
                && op.unmet_threats() > 0;
            covered_by_reserve |= threat.is_some_and(|t| {
                t.severity >= DefensiveSeverity::Serious
                    && op.responses.values().any(|response| {
                        matches!(response.status, Status::Moving | Status::Committed)
                            && response.threat_started_at == t.started_at
                            && response.threat.distance_to(t.anchor) <= 2
                            && response
                                .units
                                .iter()
                                .any(|unit| initially_reserved.contains(unit))
                    })
            });
        }
        if game.control_at(target) == Some(TerritorialControl::Controlled(FactionId::SideB)) {
            capture.get_or_insert(tick);
        }
        if let Some(lost) = capture {
            for response in op.responses.values().filter(|r| {
                r.threat_started_at >= lost && r.kind == DefensiveResponseKind::Reinforce
            }) {
                if response.status == Status::Moving
                    && threat.is_some_and(|t| t.kind == Threat::Penetration && t.recent_losses > 0)
                {
                    assert!(op.active_reinforcements() > 0);
                    assert!(response.units.iter().all(|id| {
                        op.participants.contains(id) && !op.reserves.contains_key(id)
                    }));
                    redirected.get_or_insert((tick, response.id));
                }
                if response.status == Status::Satisfied
                    && redirected.is_some_and(|(_, id)| response.id == id)
                {
                    assert_eq!(
                        game.control_at(response.target),
                        Some(TerritorialControl::Controlled(FactionId::SideA))
                    );
                    assert!(
                        response
                            .units
                            .iter()
                            .all(|id| game.unit(*id).unwrap().position() == response.target)
                    );
                    arrived.get_or_insert(tick);
                }
            }
        }
        assert_eq!(work, game.work_diagnostics());
    }
    twin.advance_ticks(120);
    assert!(game == twin);
    assert!(
        game.combats()
            .any(|c| c.target() == target
                && c.advanced_attackers().iter().any(|id| ids.contains(id)))
    );
    println!(
        "{reserve_policy:?}: approach {warning:?}, covered by reserve {covered_by_reserve}, unmet {unmet}, capture {capture:?}, reinforcement {redirected:?}, arrival {arrived:?}"
    );
    if reserve_policy == crate::OffensiveReservePolicy::None {
        // A deliberate all-forward order has no precautionary reserve, even
        // though it can still redirect a safe donor after an actual loss.
        assert!(unmet);
        assert!(!covered_by_reserve);
    } else {
        // A correctly placed local reserve covers the warning in ordinary
        // Free Play. The actual breach and reinforcement must still occur.
        assert!(covered_by_reserve);
        assert!(!unmet);
    }
    assert!(warning.unwrap() < capture.unwrap());
    assert!(capture.unwrap() < redirected.unwrap().0);
    assert!(redirected.unwrap().0 < arrived.unwrap());
}

#[test]
fn deployment_long_local_reserve_route_retries_an_intermediate_control_change() {
    let (mut state, offensive) = v2_fixture(0);
    let source = state.offensive_plan(offensive).unwrap().source;
    state.delete_offensive_plan(FactionId::SideA, offensive);
    for q in -12..=-6 {
        for r in -1..=1 {
            let cell = MicroHexCoord::new(q, r);
            state
                .map
                .insert(MicroHexTile::new(
                    cell,
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            state
                .control
                .insert(cell, TerritorialControl::Controlled(FactionId::SideA));
        }
    }
    for unit_id in [BATTALION_A, BATTALION_B] {
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination: MicroHexCoord::new(-12, 0),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
    }
    state.advance_ticks(100);
    for r in -1..=1 {
        state
            .set_control(MicroHexCoord::new(-7, r), TerritorialControl::Neutral)
            .unwrap();
    }
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    state.advance_ticks(30);
    let gap = MicroHexCoord::new(-7, 0);
    let record = state.defensive_operation(source).unwrap();
    assert!(state.defensive_available(record, BATTALION_A));
    assert_eq!(record.reserves[&BATTALION_A].destination, None);
    assert!(
        record.participants.iter().all(|unit| state
            .unit(*unit)
            .unwrap()
            .position()
            .distance_to(gap)
            > 1)
    );
    assert!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components
            .iter()
            .flat_map(|component| component.positions())
            .all(|cell| cell.distance_to(gap) > 5)
    );
    assert!(
        state
            .defensive
            .watched
            .get(&gap)
            .is_some_and(|sources| sources.contains(&source))
    );
    assert!(
        record
            .last_inputs
            .as_ref()
            .unwrap()
            .cells
            .iter()
            .any(|(cell, _)| *cell == gap)
    );
    state.reset_work_diagnostics();
    state.advance_ticks(50);
    assert_eq!(state.work_diagnostics().defensive_reconsiderations, 0);
    state
        .set_control(gap, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    assert!(state.defensive.pending.contains(&source));
    let mut previous = state.unit(BATTALION_A).unwrap().position();
    for _ in 0..150 {
        state.advance_one_tick();
        let position = state.unit(BATTALION_A).unwrap().position();
        assert!(previous.distance_to(position) <= 1);
        previous = position;
    }
    let duty = state.unit_duty(BATTALION_A).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
    assert_eq!(
        duty.execution,
        crate::UnitDutyExecution::AtAssignedPosition,
        "{duty:?}"
    );
    assert_eq!(duty.destination, Some(previous));
    assert!(previous.distance_to(MicroHexCoord::new(0, 0)) <= 4);
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn deployment_native_synthetic_rear_surplus_arrives_beyond_response_horizon() {
    let mut state = crate::build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = state
        .apply_command(&GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
        })
    else {
        panic!("native scenario army");
    };
    // Author the exact complete boundary used by the native verification probe.
    // Reconstruct the ordered chain using physical graph identity, not coordinates.
    let boundary = state.territorial_boundary(FactionId::SideA);
    let mut incident = BTreeMap::<crate::BoundaryEndpoint, Vec<usize>>::new();
    for (index, edge) in boundary.edges().iter().enumerate() {
        if let Some(physical) = edge.physical_edge() {
            for end in physical.endpoints() {
                incident.entry(end).or_default().push(index);
            }
        }
    }
    let mut longest = Vec::new();
    for start in incident
        .iter()
        .filter(|(_, edges)| edges.len() == 1)
        .map(|(end, _)| *end)
    {
        let mut point = start;
        let mut seen = BTreeSet::new();
        let mut path = Vec::new();
        while let Some(index) = incident
            .get(&point)
            .and_then(|ids| ids.iter().find(|id| !seen.contains(*id)))
            .copied()
        {
            seen.insert(index);
            let edge = boundary.edges()[index];
            let Some(physical) = edge.physical_edge() else {
                break;
            };
            let ends = physical.endpoints();
            point = if ends[0] == point { ends[1] } else { ends[0] };
            path.push(edge);
        }
        if path.len() > longest.len()
            && crate::validate_front_line_edges(&state, FactionId::SideA, &path).is_ok()
        {
            longest = path;
        }
    }
    assert!(!longest.is_empty());
    assert!(matches!(
        state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: army,
            edges: longest,
        }),
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
    ));
    // Formation selection now keeps 1026 on the front. These two remote
    // battalions are actual surplus, outside the selected reserve-power target.
    let reserves = [1027, 1028].map(UnitId::new);
    let mut previous = reserves.map(|unit| state.unit(unit).unwrap().position());
    let mut saw_staging = BTreeSet::new();
    for _ in 0..400 {
        state.advance_one_tick();
        for (index, unit) in reserves.into_iter().enumerate() {
            let position = state.unit(unit).unwrap().position();
            assert!(previous[index].distance_to(position) <= 1);
            previous[index] = position;
            if state.order(unit).is_some_and(|order| {
                order.status().is_active()
                    && matches!(order.source(), MovementPlanSource::DefensiveResponse { .. })
            }) {
                saw_staging.insert(unit);
            }
        }
    }
    assert_eq!(saw_staging, reserves.into());
    let mut destinations = BTreeMap::new();
    for unit in reserves {
        let duty = state.unit_duty(unit).unwrap();
        assert_eq!(duty.role, crate::UnitDutyRole::RearSupport);
        assert_eq!(
            duty.execution,
            crate::UnitDutyExecution::AtAssignedPosition,
            "{duty:?}"
        );
        assert_eq!(duty.destination, state.unit(unit).map(Unit::position));
        assert!(duty.controller.is_some());
        assert_eq!(duty.reserve_owner, None);
        assert_ne!(duty.controller, Some(army));
        assert!(!duty.committed);
        destinations.insert(unit, duty.destination);
    }
    state.advance_ticks(100);
    for unit in reserves {
        assert_eq!(
            state.unit_duty(unit).unwrap().destination,
            destinations[&unit]
        );
    }
    assert_eq!(state.validate_movement_order_index(), Ok(()));
    assert_eq!(
        crate::DefensivePosture::Balanced
            .rules()
            .route_horizon_ticks,
        32
    );
}

#[test]
fn deployment_remote_local_reserve_arrives_behind_current_responsibility() {
    let (mut state, source, distant) = deployment_remote_reserve_fixture(false);
    state.advance_ticks(20);
    let reserve = state
        .defensive_operation(source)
        .unwrap()
        .reserves
        .get(&distant)
        .unwrap_or_else(|| {
            panic!(
                "actual surplus remote battalion should be selected as reserve: {:?}",
                state.defensive_operation(source)
            )
        });
    assert!(
        reserve.destination.is_some(),
        "remote reserve has no staging destination: {reserve:?}"
    );
    let destination = reserve.destination.unwrap();
    assert!(destination.distance_to(MicroHexCoord::new(0, 0)) <= 3);
    assert!(
        matches!(state.order(distant).unwrap().source(), MovementPlanSource::DefensiveResponse { source: id } if id == source)
    );
    let mut previous = state.unit(distant).unwrap().position();
    for _ in 0..100 {
        state.advance_one_tick();
        let position = state.unit(distant).unwrap().position();
        assert!(
            previous.distance_to(position) <= 1,
            "movement must execute every edge"
        );
        previous = position;
    }
    assert_eq!(previous, destination);
    let duty = state.unit_duty(distant).unwrap();
    assert_eq!(duty.destination, Some(destination));
    assert_eq!(duty.execution, crate::UnitDutyExecution::AtAssignedPosition);
    assert_eq!(duty.reserve_owner, Some(OWNER));
    assert!(!state.order(distant).unwrap().status().is_active());
    let settled = state.order(distant).unwrap().clone();
    state.advance_ticks(100);
    assert_eq!(state.order(distant), Some(&settled));
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

fn deployment_remote_reserve_fixture(blocked: bool) -> (GameState, FrontLineOrderId, UnitId) {
    let (mut state, offensive) = v2_fixture(0);
    let source = state.offensive_plan(offensive).unwrap().source;
    state.delete_offensive_plan(FactionId::SideA, offensive);
    let distant = BATTALION_A;
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: distant,
        destination: MicroHexCoord::new(-5, 0),
    });
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: BATTALION_B,
        destination: MicroHexCoord::new(-5, 0),
    });
    state.advance_ticks(50);
    assert_eq!(
        state.unit(distant).unwrap().position(),
        MicroHexCoord::new(-5, 0)
    );
    if blocked {
        for r in -1..=1 {
            state
                .set_control(MicroHexCoord::new(-3, r), TerritorialControl::Neutral)
                .unwrap();
        }
    }
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    (state, source, distant)
}

#[test]
fn deployment_blocked_reserve_retries_then_follows_material_front_change() {
    let (mut state, source, distant) = deployment_remote_reserve_fixture(true);
    state.advance_ticks(40);
    assert_eq!(
        state.unit(distant).unwrap().position(),
        MicroHexCoord::new(-5, 0)
    );
    assert_eq!(
        state.defensive_operation(source).unwrap().reserves[&distant].destination,
        None
    );
    for r in -1..=1 {
        state
            .set_control(
                MicroHexCoord::new(-3, r),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
    }
    state.advance_ticks(100);
    let first = state.unit(distant).unwrap().position();
    assert_eq!(
        Some(first),
        state.defensive_operation(source).unwrap().reserves[&distant].destination
    );
    for q in 1..=5 {
        for r in -1..=1 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
        state.advance_ticks(30);
    }
    state.advance_ticks(120);
    let final_position = state.unit(distant).unwrap().position();
    assert_ne!(
        first,
        final_position,
        "reserve {:?}; topology {:?}; order {:?}",
        state.defensive_operation(source).unwrap().reserves,
        state.committed_effective_front_line_result(source),
        state.order(distant)
    );
    assert_eq!(
        Some(final_position),
        state.defensive_operation(source).unwrap().reserves[&distant].destination
    );
    assert!(final_position.distance_to(MicroHexCoord::new(5, 0)) <= 4);
}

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
    let (mut state, source) = defensive_shoulder_setup();
    breach_shoulder(&mut state, strength);
    (state, source)
}

fn defensive_shoulder_setup() -> (GameState, FrontLineOrderId) {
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
        // Rear support now stages before this combat fixture is constructed.
        // Walk a legal path instead of assuming its old position is adjacent.
        let crate::RoutePlan::Found(route) =
            crate::movement::plan_front_line_deployment_route(&state, id, target).unwrap()
        else {
            panic!("fixture route");
        };
        for cell in route.path().iter().copied().skip(1) {
            let origin = state.unit(id).unwrap().position();
            state
                .enter_unit_coordinate(id, origin, cell, UnitEntryCause::OrdinaryMovement)
                .unwrap();
        }
    }
    (state, source)
}

fn breach_shoulder(state: &mut GameState, strength: u16) {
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
}

#[test]
fn defensive_same_severity_reinforces_local_power_deficit_first() {
    let (mut state, source) = defensive_shoulder_fixture(10);
    state.set_defensive_intent(
        FactionId::SideA,
        source,
        Some(crate::DefensiveIntent {
            counterattacks: false,
            ..Default::default()
        }),
    );
    let exposed = MicroHexCoord::new(0, 1);
    for id in 900..903 {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                FactionId::SideB,
                "Local pressure",
                MicroHexCoord::new(1, 1),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state.advance_one_tick();
    let record = state.defensive_operation(source).unwrap();
    let threatened = &record.threats[&exposed];
    let supported = &record.threats[&MicroHexCoord::new(-1, 0)];
    assert_eq!(threatened.severity, supported.severity);
    assert_eq!(threatened.recent_losses, supported.recent_losses);
    assert!(threatened.enemy_power > threatened.friendly_power);
    assert!(supported.enemy_power < supported.friendly_power);
    let response = record.responses.values().next().unwrap();
    assert_eq!(response.target, exposed, "{response:?}");
}

#[test]
fn defensive_counterattack_preserves_a_shared_stack_holder() {
    let (mut state, source) = defensive_shoulder_setup();
    let shoulder = MicroHexCoord::new(0, -1);
    let pair = BTreeSet::from([UnitId::new(2), UnitId::new(700)]);
    state
        .enter_unit_coordinate(
            UnitId::new(700),
            MicroHexCoord::new(-1, 0),
            shoulder,
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    // Take an explicit new defensive snapshot to admit the extra Battalion.
    state.set_defensive_intent(FactionId::SideA, source, None);
    state.set_defensive_intent(
        FactionId::SideA,
        source,
        Some(crate::DefensiveIntent {
            reserve_policy: crate::OffensiveReservePolicy::None,
            ..Default::default()
        }),
    );
    state.process_defensive_operations();
    breach_shoulder(&mut state, 10);
    state.reconcile_pending_front_lines();
    let record = state.defensive_operation(source).unwrap();
    let topo = state.committed_frontage_topology(source).unwrap();
    for &id in &pair {
        assert!(state.defensive_available(record, id));
        assert!(state.defensive_safe_donor(record, id, topo));
    }
    assert!(!state.coverage_removal_safe(source, Some(record), &pair));
    state.advance_one_tick();
    let record = state.defensive_operation(source).unwrap();
    let attack = record
        .responses
        .values()
        .find(|response| response.kind == crate::DefensiveResponseKind::Counterattack)
        .unwrap_or_else(|| panic!("no attack: {record:?}"));
    assert_eq!(pair.intersection(&attack.units).count(), 1, "{attack:?}");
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
    // Surplus now has rear duties; exhaust the actual frontage holder.
    let tired = state
        .front_line_order(source)
        .unwrap()
        .deployment()
        .assignments()[0]
        .unit_id();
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

#[test]
fn defensive_distant_rear_staging_progresses_in_bounded_legs_and_restores() {
    let (mut state, source) = defensive_fixture();
    let distant = *state
        .defensive_operation(source)
        .unwrap()
        .reserves
        .keys()
        .next()
        .unwrap();
    // Extend the ordinary friendly corridor far beyond one 128-tick route.
    // Unit placement is still reached by the normal player movement command.
    for q in -36..=-6 {
        for r in -1..=1 {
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
            }
            state
                .control
                .insert(cell, TerritorialControl::Controlled(FactionId::SideA));
        }
    }
    let front = state
        .committed_frontage_topology(source)
        .unwrap()
        .primary_component()
        .unwrap()
        .positions();
    let distance = |cell: MicroHexCoord| {
        front
            .iter()
            .map(|position| cell.distance_to(*position))
            .min()
            .unwrap()
    };
    let departure = MicroHexCoord::new(-32, 0);
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: distant,
            destination: departure
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    for _ in 0..400 {
        state.advance_one_tick();
        if state.unit(distant).unwrap().position() == departure {
            break;
        }
    }
    assert_eq!(state.unit(distant).unwrap().position(), departure);
    let rules = crate::DefensivePosture::Balanced.rules();
    assert!(distance(departure) > rules.reserve_acceptable_distance);
    assert!(matches!(
        crate::movement::plan_friendly_route_from(
            &state,
            distant,
            departure,
            MicroHexCoord::new(-3, 0),
            crate::TravelTicks::new(u64::from(rules.reserve_staging_route_ticks))
        )
        .unwrap(),
        crate::RoutePlan::Unreachable { .. }
    ));
    // Normal manual-order retention precedes any new automated movement.
    for _ in 0..40 {
        state.advance_one_tick();
        if state.order(distant).is_some_and(|order| order.status().is_active() && matches!(order.source(), MovementPlanSource::DefensiveResponse { source: order_source } if order_source == source)) {
            break;
        }
    }
    let first_leg = state.order(distant).unwrap();
    assert_eq!(
        first_leg.source(),
        MovementPlanSource::DefensiveResponse { source }
    );
    assert!(first_leg.status().is_active());
    assert!(
        distance(first_leg.destination().unwrap()) > rules.reserve_acceptable_distance,
        "expected an intermediate leg"
    );
    let mut restored = crate::FrozenSimulation::capture(&state)
        .unwrap()
        .restore(state.map.clone())
        .unwrap();
    assert_eq!(state, restored);
    let mut previous = state.unit(distant).unwrap().position();
    let mut revision = None;
    let mut legs = 0;
    state.reset_work_diagnostics();
    for _ in 0..500 {
        if let Some(order) = state
            .order(distant)
            .filter(|order| order.status().is_active())
        {
            assert_eq!(
                order.source(),
                MovementPlanSource::DefensiveResponse { source }
            );
            if revision != Some(order.revision()) {
                let route = order.active_route().unwrap().route();
                let path = route.path();
                assert!(
                    route.total_duration().value() <= u64::from(rules.reserve_staging_route_ticks)
                );
                assert!(distance(*path.last().unwrap()) < distance(path[0]));
                assert!(path.iter().all(|&cell| state.control_at(cell)
                    == Some(TerritorialControl::Controlled(FactionId::SideA))));
                revision = Some(order.revision());
                legs += 1;
            }
        }
        state.advance_one_tick();
        restored.advance_one_tick();
        assert_eq!(state, restored);
        let current = state.unit(distant).unwrap().position();
        assert!(previous.distance_to(current) <= 1);
        previous = current;
        if distance(current) <= rules.reserve_acceptable_distance
            && state
                .order(distant)
                .is_none_or(|order| !order.status().is_active())
        {
            break;
        }
    }
    assert!(legs >= 2, "distant reserve must make multiple bounded legs");
    assert!(distance(previous) > 0 && distance(previous) <= rules.reserve_acceptable_distance);
    assert_eq!(
        state.unit_duty(distant).unwrap().destination,
        Some(previous)
    );
    let work = state.work_diagnostics();
    // Each successful leg requires at most the four original attempts plus
    // a single bounded reachability query and one ordinary route admission.
    // Allow one extra batch for each other participant's ordinary staging.
    let bound = (legs + 4) * (rules.candidate_limit as u64 + 2);
    assert!(
        work.defensive_routes <= bound,
        "{legs} legs, {} route searches (bound {bound})",
        work.defensive_routes
    );
    state.reset_work_diagnostics();
    state.advance_ticks(80);
    assert_eq!(state.unit(distant).unwrap().position(), previous);
    assert_eq!(state.work_diagnostics().defensive_routes, 0);
    state.validate_movement_order_index().unwrap();
    state.validate_combat_indexes().unwrap();
}
