use super::*;

fn fixture(output: u32, budget: u32) -> GameState {
    let mut state = super::super::tests::fixture();
    let mut config = crate::SupplyConfig::v1(vec![crate::SupplySource {
        id: SupplySourceId::new(2),
        faction: FactionId::SideB,
        location: MicroHexCoord::new(5, -4),
        output_per_cycle: output,
        range_cost: 40,
    }]);
    config.field_node_budget = budget;
    state.enable_supply(config).unwrap();
    state.enable_logistics_commander().unwrap();
    // Legal authored duration: long enough to observe depleted reserves/recovery.
    state.encounter.as_mut().unwrap().rules.hold_ticks = 300;
    state.encounter.as_mut().unwrap().rules.deadline_ticks = 1_200;
    state
}

fn attach_original_participant(state: &mut GameState, id: UnitId, effective_tick: SimTick) {
    let mut definition = state.oob().definition().clone();
    let leaf = definition
        .formations
        .iter()
        .find(|record| record.unit() == Some(id))
        .unwrap()
        .id();
    let group = FormationId::new(50_000);
    definition.formations.push(
        crate::FormationRecord::new(
            group,
            crate::FormationKind::AdHocGroup,
            FactionId::SideB,
            "Authored independent command",
            None,
            8,
            None,
            None,
            true,
        )
        .with_capabilities(crate::FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
        .with_command_host(FormationId::new(210)),
    );
    definition
        .operational_assignments
        .push(crate::OperationalAssignment {
            assignment_id: 99,
            assignee: leaf,
            operational_parent: group,
            effective_tick,
            expiry_tick: Some(SimTick::new(80)),
            sequence: 99,
        });
    state.install_order_of_battle(definition).unwrap();
}

#[test]
fn logistics_stop_preserves_post_commitment_attached_unit_lease() {
    let mut state = fixture(96, 16_384);
    let id = UnitId::new(2001);
    attach_original_participant(&mut state, id, SimTick::new(10));
    state.advance_ticks(9);
    assert!(state.destination_intent(id).unwrap().status().is_active());
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .contains_key(&id)
    );
    state.advance_one_tick();
    assert!(
        !state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(210))
            .contains(&id)
    );
    let movement = state.order(id).unwrap().clone();
    let intent = state.destination_intent(id).unwrap().clone();
    let mut encounter = state.encounter.take().unwrap();
    let policy = state.logistics_commander.take().unwrap();
    let mut decision = CommanderDecision {
        tick: state.clock().elapsed(),
        intent: CommanderIntent::Regroup,
        reason: CommanderReason::ReadinessInsufficient,
        observation: CommanderObservation::default(),
        commands: Vec::new(),
    };
    state.stop_encounter_commitment(&mut encounter, &mut decision, Some(&policy));
    assert_eq!(state.order(id), Some(&movement));
    assert_eq!(state.destination_intent(id), Some(&intent));
    assert!(encounter.commander.orders.contains_key(&id));
    assert!(
        !decision
            .commands
            .iter()
            .any(|feedback| matches!(feedback.command,
        GameCommand::ClearMovementPlan { unit_id } if unit_id == id))
    );
}

#[test]
fn logistics_prefilters_ineligible_stocked_candidates_before_commitment_slots() {
    let authored = super::super::tests::fixture();
    let mut state = GameState::new(authored.map().clone());
    for (p, control) in authored.control() {
        state.set_control(p, control).unwrap();
    }
    for unit in authored.units() {
        state
            .insert_unit(Unit::new_with_role(
                unit.id(),
                unit.faction(),
                unit.technical_label(),
                if unit.id() == UnitId::new(2009) {
                    MicroHexCoord::new(1, -3)
                } else {
                    unit.position()
                },
                unit.movement_profile(),
                unit.role(),
            ))
            .unwrap();
    }
    state
        .install_order_of_battle(authored.oob().definition().clone())
        .unwrap();
    state.encounter = authored.encounter;
    state
        .enable_supply(crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: MicroHexCoord::new(5, -4),
            output_per_cycle: 96,
            range_cost: 40,
        }]))
        .unwrap();
    state.enable_logistics_commander().unwrap();
    attach_original_participant(&mut state, UnitId::new(2001), SimTick::ZERO);
    let manual = state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::IssueAttackOrder {
                attacker_ids: vec![UnitId::new(2009)],
                target: EncounterRules::default().objective,
            },
        )
        .unwrap();
    assert!(matches!(manual, CommandResult::AttackOrder(_)));
    assert!(state.engagement_for_unit(UnitId::new(2009)).is_some());
    state.advance_ticks(5);
    let commander = &state.playable_encounter().unwrap().commander;
    assert!(!commander.orders.contains_key(&UnitId::new(2001)));
    assert!(commander.orders.contains_key(&UnitId::new(2002)));
    assert!(commander.orders.contains_key(&UnitId::new(2003)));
    assert!(commander.released.contains(&UnitId::new(2009)));
}

#[test]
fn logistics_local_movement_rejects_far_detours_and_retains_prior_ownership() {
    use ech_core::{Elevation, MicroHexTile, TerrainClass};
    let start = MicroHexCoord::new(0, 0);
    let destination = MicroHexCoord::new(2, 0);
    let mut map = MicroHexMap::new();
    for p in start.checked_within_radius(5).unwrap() {
        map.insert(MicroHexTile::new(
            p,
            TerrainClass::Plains,
            Elevation::new(0),
            !(p.q() == 1 && (-2..=2).contains(&p.r())),
        ))
        .unwrap();
    }
    let mut state = GameState::new(map);
    for p in state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>()
    {
        state
            .set_control(p, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    let id = UnitId::new(1);
    state
        .insert_unit(Unit::new(
            id,
            FactionId::SideB,
            "Local movement test",
            start,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::ReplaceMovementPlan {
                unit_id: id,
                destination: MicroHexCoord::new(-1, 0),
            },
        )
        .unwrap();
    let before = state.clone();
    let work = state.work_diagnostics();
    let command = GameCommand::ReplaceLocalMovementPlan {
        unit_id: id,
        destination,
    };
    assert_eq!(
        state.apply_faction_command(FactionId::SideA, &command),
        Err(crate::CommandAuthorityRejection {
            issuing_faction: FactionId::SideA,
        })
    );
    assert_eq!(
        state.apply_faction_command(FactionId::SideB, &command),
        Ok(CommandResult::UnreachableDestination {
            unit_id: id,
            destination
        })
    );
    assert_eq!(state, before);
    let bounded = state.work_diagnostics().since(work);
    assert_eq!(bounded.movement_searches, 1);
    assert!(
        bounded.movement_nodes_visited <= crate::movement::LOCAL_MOVEMENT_MAX_ROUTE_NODES as u64
    );
    let unrestricted =
        crate::plan_route(&state, id, destination, crate::UNBOUNDED_ROUTE_HORIZON).unwrap();
    let crate::RoutePlan::Found(route) = unrestricted else {
        panic!("authored map must permit the ordinary far detour");
    };
    assert!(route.path().iter().any(|p| p.distance_to(start) > 2));
    let outside = GameCommand::ReplaceLocalMovementPlan {
        unit_id: id,
        destination: MicroHexCoord::new(-3, 0),
    };
    assert!(matches!(
        state.apply_faction_command(FactionId::SideB, &outside),
        Ok(CommandResult::UnreachableDestination { .. })
    ));
    assert_eq!(state, before);
    let accepted = state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::ReplaceLocalMovementPlan {
                unit_id: id,
                destination: MicroHexCoord::new(-2, 0),
            },
        )
        .unwrap();
    assert!(matches!(
        accepted,
        CommandResult::MovementPlanReplaced { .. }
    ));
    assert!(
        state
            .order(id)
            .unwrap()
            .remaining_path()
            .iter()
            .all(|p| p.distance_to(start) <= 2)
    );
    state.advance_ticks(20);
    assert_eq!(
        state.unit(id).unwrap().position(),
        MicroHexCoord::new(-2, 0)
    );
}

#[test]
fn logistics_rejected_local_command_retains_commander_lease_until_admitted_replacement() {
    let mut state = fixture(96, 16_384);
    state.advance_ticks(9);
    let id = UnitId::new(2001);
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .contains_key(&id)
    );
    let before = state.clone();
    let rejected = state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::ReplaceLocalMovementPlan {
                unit_id: id,
                destination: MicroHexCoord::new(9, -4),
            },
        )
        .unwrap();
    assert!(matches!(
        rejected,
        CommandResult::UnreachableDestination { .. }
    ));
    assert_eq!(state, before);
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .contains_key(&id)
    );
    let accepted = state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::ReplaceLocalMovementPlan {
                unit_id: id,
                destination: MicroHexCoord::new(5, -4),
            },
        )
        .unwrap();
    assert!(matches!(
        accepted,
        CommandResult::MovementPlanReplaced { .. }
    ));
    assert!(
        !state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .contains_key(&id)
    );
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .released
            .contains(&id)
    );
    assert!(
        state
            .order(id)
            .unwrap()
            .remaining_path()
            .iter()
            .all(|p| p.distance_to(state.unit(id).unwrap().position()) <= 2)
    );
}

/// Authored neck workload: no runtime position/control/stock injection. Side A
/// may legally capture the one connecting cell; B's normal local move restores it.
fn neck_fixture() -> GameState {
    let authored = super::super::tests::fixture();
    let mut state = GameState::new(authored.map().clone());
    for tile in authored.map().iter() {
        let p = tile.coordinate();
        let faction = if p.q() <= 0 || (p.q() == 7 && p.r() != -4) {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(p, TerritorialControl::Controlled(faction))
            .unwrap();
    }
    for unit in authored.units() {
        let position = match unit.id().value() {
            1009 => MicroHexCoord::new(7, -3),
            2090 => MicroHexCoord::new(6, -5),
            _ => unit.position(),
        };
        state
            .insert_unit(Unit::new_with_role(
                unit.id(),
                unit.faction(),
                unit.technical_label(),
                position,
                unit.movement_profile(),
                unit.role(),
            ))
            .unwrap();
    }
    state
        .install_order_of_battle(authored.oob().definition().clone())
        .unwrap();
    let mut encounter = authored.encounter.unwrap();
    encounter.rules.hold_ticks = 600;
    encounter.rules.deadline_ticks = 1_200;
    state.encounter = Some(encounter);
    state
        .enable_supply(crate::SupplyConfig::v1(vec![
            crate::SupplySource {
                id: SupplySourceId::new(1),
                faction: FactionId::SideA,
                location: MicroHexCoord::new(-5, -4),
                output_per_cycle: 96,
                range_cost: 40,
            },
            crate::SupplySource {
                id: SupplySourceId::new(2),
                faction: FactionId::SideB,
                location: MicroHexCoord::new(8, -4),
                output_per_cycle: 96,
                range_cost: 40,
            },
        ]))
        .unwrap();
    state.enable_logistics_commander().unwrap();
    state
}

#[test]
fn logistics_legal_player_cutoff_local_reconnection_and_actual_recommitment() {
    let mut state = neck_fixture();
    let gate = MicroHexCoord::new(7, -4);
    let raider = UnitId::new(1009);
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueAdvanceTo {
                unit_id: raider,
                destination: gate,
                append: false,
            },
        )
        .unwrap();
    state.advance_ticks(185);
    assert_eq!(state.unit(raider).unwrap().position(), gate);
    assert_eq!(
        state.control_at(gate),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    assert!(
        state
            .logistics_commander()
            .unwrap()
            .observations
            .values()
            .any(|o| o.stock <= 30 && o.access == SupplyAccessReason::NoConnection)
    );
    assert!(
        state
            .logistics_commander()
            .unwrap()
            .units
            .values()
            .any(|u| u.mode == LogisticsUnitMode::Recovering)
    );
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueAdvanceTo {
                unit_id: raider,
                destination: MicroHexCoord::new(7, -3),
                append: false,
            },
        )
        .unwrap();
    for id in [1002, 1003, 1004] {
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::IssueAdvanceTo {
                    unit_id: UnitId::new(id),
                    destination: EncounterRules::default().objective,
                    append: false,
                },
            )
            .unwrap();
    }
    let mut resupply_at = None;
    let mut restored_at = None;
    let mut refill_witness = None;
    let mut recovered = BTreeMap::<UnitId, u64>::new();
    let mut recommitted = None;
    for _ in 0..500 {
        let protected = state
            .playable_encounter()
            .unwrap()
            .commander
            .participants
            .iter()
            .copied()
            .filter(|id| {
                state.engagement_for_unit(*id).is_some()
                    || state.unit(*id).unwrap().position() == EncounterRules::default().objective
            })
            .collect::<Vec<_>>();
        state.advance_one_tick();
        let tick = state.clock().elapsed().value();
        let policy = state.logistics_commander().unwrap();
        if state.control_at(gate) == Some(TerritorialControl::Controlled(FactionId::SideB)) {
            restored_at.get_or_insert(tick);
        }
        if let Some(witness) = policy.observations.iter().find(|(id, o)| {
            policy.units.get(id).unwrap().mode == LogisticsUnitMode::Recovering
                && o.stock > 0
                && o.stock < 60
                && o.last_refill > o.last_demand
        }) {
            refill_witness.get_or_insert((
                tick,
                witness.0.value(),
                witness.1.stock,
                witness.1.last_refill,
            ));
        }
        if let Some(logistics) = policy
            .decisions
            .last()
            .filter(|decision| decision.tick.value() == tick)
        {
            if !logistics.resupply_orders.is_empty() {
                resupply_at.get_or_insert(tick);
            }
            for id in &logistics.recovered {
                assert!(
                    tick >= policy.units.get(id).unwrap().entered_at
                        + LogisticsCommanderRules::COOLDOWN_TICKS
                );
                recovered.entry(*id).or_insert(tick);
            }
        }
        if let Some(decision) = state
            .playable_encounter()
            .unwrap()
            .commander
            .decisions
            .last()
            .filter(|decision| decision.tick.value() == tick)
        {
            for feedback in &decision.commands {
                if let GameCommand::ClearMovementPlan { unit_id }
                | GameCommand::ReplaceLocalMovementPlan { unit_id, .. } = feedback.command
                {
                    assert!(
                        !protected.contains(&unit_id),
                        "engaged and objective holders retain their duty"
                    );
                }
                if let GameCommand::IssueAdvanceTo { unit_id, .. } = feedback.command
                    && matches!(
                        feedback.result,
                        Ok(CommandResult::DestinationIntentSet { .. })
                    )
                    && let Some(recovered_at) = recovered.get(&unit_id).filter(|at| **at < tick)
                {
                    recommitted.get_or_insert((unit_id.value(), *recovered_at, tick));
                }
            }
        }
    }
    let policy = state.logistics_commander().unwrap();
    assert!(
        policy
            .decisions
            .iter()
            .any(|d| !d.resupply_orders.is_empty())
    );
    assert_eq!(
        state.control_at(gate),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    assert!(policy.decisions.iter().any(|d| !d.recovered.is_empty()));
    assert!(
        recommitted.is_some(),
        "the same actually recovered UnitId must receive an accepted later commitment"
    );
    println!(
        "legal cutoff held through185; resupply={resupply_at:?}, neck restored={restored_at:?}, actual refill={refill_witness:?}, same-UnitId recommit={recommitted:?}"
    );
}

#[test]
fn logistics_connected_shortage_uses_actual_refill_and_never_double_penalises_estimates() {
    let mut on = fixture(1, 16_384);
    let mut off = on.clone();
    off.disable_logistics_commander().unwrap();
    // Both start under identical stock/demand/source and shared combat arithmetic.
    assert_eq!(on.supply_state(), off.supply_state());
    assert_eq!(
        on.estimate_friendly_attack(&[UnitId::new(2001)], MicroHexCoord::new(3, -4)),
        off.estimate_friendly_attack(&[UnitId::new(2001)], MicroHexCoord::new(3, -4))
    );
    // Retain reserves through legal player orders rather than injecting stock.
    for id in [2004, 2005, 2006, 2007, 2008, 2009] {
        let command = GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(id),
        };
        on.apply_faction_command(FactionId::SideB, &command)
            .unwrap();
        off.apply_faction_command(FactionId::SideB, &command)
            .unwrap();
    }
    on.advance_ticks(260);
    off.advance_ticks(260);
    let policy = on.logistics_commander().unwrap();
    assert!(
        policy
            .observations
            .values()
            .any(|o| o.access == SupplyAccessReason::Connected
                && o.last_refill < o.last_demand
                && o.stock <= 30)
    );
    assert!(
        policy
            .units
            .values()
            .any(|u| u.mode == LogisticsUnitMode::Recovering)
    );
    assert!(policy.decisions.iter().any(|d| {
        d.forecasts
            .iter()
            .any(|(_, f)| *f == LogisticsForecast::ConnectedShortage)
    }));
    assert_eq!(on.supply_config(), off.supply_config());
    assert_ne!(
        on.playable_encounter().unwrap().commander.decisions,
        off.playable_encounter().unwrap().commander.decisions
    );
}

#[test]
fn logistics_pending_and_budget_exhaustion_are_uncertain_not_cutoff() {
    let mut state = fixture(96, 2);
    assert!(
        state
            .logistics_commander()
            .unwrap()
            .completed_tick
            .is_none()
    );
    state.advance_ticks(9);
    let policy = state.logistics_commander().unwrap();
    assert!(
        policy
            .observations
            .values()
            .all(|o| o.access == SupplyAccessReason::FieldBudgetExceeded
                && o.forecast() == LogisticsForecast::AccessUncertain)
    );
    assert!(
        policy
            .decisions
            .iter()
            .all(|d| d.resupply_orders.is_empty())
    );
    let mut pending = policy.observations.values().next().unwrap().clone();
    pending.access = SupplyAccessReason::Pending;
    assert_eq!(pending.forecast(), LogisticsForecast::AccessUncertain);
}

#[test]
fn logistics_own_manual_supersession_is_retained_while_low_and_reads_are_passive() {
    let mut state = fixture(1, 16_384);
    state.advance_ticks(9);
    let id = UnitId::new(2001);
    let destination = MicroHexCoord::new(8, -4);
    let result = state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::IssueAdvanceTo {
                unit_id: id,
                destination,
                append: false,
            },
        )
        .unwrap();
    assert!(matches!(result, CommandResult::DestinationIntentSet { .. }));
    state.advance_ticks(260);
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .released
            .contains(&id)
    );
    assert_eq!(
        state.destination_intent(id).unwrap().ultimate_destination(),
        Some(destination)
    );
    let before = state.clone();
    let work = state.work_diagnostics();
    for _ in 0..20 {
        let _ = state.logistics_commander();
        let _ = state.logistics_commander_work_diagnostics();
        let _ = state.unit_supply_status(id);
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
    state.reset_logistics_commander_work_diagnostics();
    assert_eq!(state, before);
}

#[test]
fn logistics_completed_inputs_survive_cold_supply_cache_and_host_validation() {
    let mut warm = fixture(1, 16_384);
    warm.advance_ticks(257);
    let mut cold = warm.clone();
    cold.restore_supply(warm.supply_state().clone()).unwrap();
    assert!(
        cold.supply_sources_status()
            .all(|s| s.reason == SupplyAccessReason::Pending)
    );
    let json = serde_json::to_string(warm.logistics_commander().unwrap()).unwrap();
    let retained: LogisticsCommanderState = serde_json::from_str(&json).unwrap();
    assert_eq!(&retained, warm.logistics_commander().unwrap());
    cold.restore_logistics_commander(retained.clone()).unwrap();
    for _ in 0..100 {
        warm.advance_one_tick();
        cold.advance_one_tick();
        assert_eq!(warm, cold);
    }
    let mut invalid = retained;
    invalid.version = 99;
    assert!(cold.restore_logistics_commander(invalid).is_err());
}

#[test]
fn logistics_work_and_recovery_orders_are_bounded_and_restart_exact() {
    let initial = fixture(1, 16_384);
    assert_eq!(initial, fixture(1, 16_384));
    let mut state = initial;
    state.advance_ticks(280);
    let work = state.logistics_commander_work_diagnostics();
    assert!(work.decisions > 0);
    assert!(work.command_requests <= work.decisions * CommanderRules::MAX_COMMANDS as u64);
    assert!(
        work.candidate_cells <= work.observations * LogisticsCommanderRules::MAX_CANDIDATES as u64
    );
    assert!(work.resupply_routes <= work.command_requests);
    assert!(
        state
            .validate_logistics_commander_snapshot(state.logistics_commander().unwrap())
            .is_ok()
    );
}

#[test]
fn logistics_foreign_frontage_and_retained_relocation_holds_are_never_borrowed() {
    let mut line = fixture(1, 16_384);
    let result = line
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: FactionId::SideB,
                commanding_formation: FormationId::new(210),
                edges: vec![crate::FrontLineEdge::new(
                    MicroHexCoord::new(1, -3),
                    MicroHexCoord::new(0, -3),
                    crate::HexDirection::West,
                )],
            },
        )
        .unwrap();
    assert!(matches!(
        result,
        CommandResult::FrontLineOrder(crate::FrontLineCommandResult::Created { .. })
    ));
    line.advance_ticks(5);
    let protected = line
        .playable_encounter()
        .unwrap()
        .commander
        .participants
        .iter()
        .copied()
        .filter(|id| line.unit_duty(*id).unwrap().source.is_some())
        .collect::<Vec<_>>();
    assert!(!protected.is_empty());
    line.advance_ticks(280);
    assert!(protected.iter().all(|id| {
        !line
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .contains_key(id)
    }));

    let mut relocation = fixture(1, 16_384);
    relocation.advance_ticks(9);
    let preview = relocation
        .preview_formation_relocation(crate::RelocationRequest {
            issuing_faction: FactionId::SideB,
            formation: FormationId::new(210),
            hq_destination: MicroHexCoord::new(7, -2),
            facing: crate::HexDirection::West,
        })
        .unwrap();
    let result = relocation
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::RepositionFormation {
                preview: Box::new(preview),
            },
        )
        .unwrap();
    let CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted { plan_id }) =
        result
    else {
        panic!("ordinary opponent relocation should be admitted: {result:?}");
    };
    relocation.advance_ticks(280);
    let plan = relocation.relocation_plan(plan_id).unwrap();
    assert!(
        plan.participants
            .iter()
            .all(|participant| relocation.relocation_owner(participant.unit_id) == Some(plan_id))
    );
    assert!(
        relocation
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .is_empty()
    );
    assert!(
        relocation
            .logistics_commander()
            .unwrap()
            .units
            .values()
            .any(|u| u.mode == LogisticsUnitMode::Recovering)
    );
}

#[test]
fn logistics_ad_hoc_attachment_expiry_preserves_unit_stock_and_frozen_participants() {
    let mut state = fixture(1, 16_384);
    let id = UnitId::new(2001);
    let leaf = state
        .oob()
        .definition()
        .formations
        .iter()
        .find(|record| record.unit() == Some(id))
        .unwrap()
        .id();
    let group = FormationId::new(50_000);
    let mut definition = state.oob().definition().clone();
    definition.formations.push(
        crate::FormationRecord::new(
            group,
            crate::FormationKind::AdHocGroup,
            FactionId::SideB,
            "Authored independent command",
            None,
            8,
            None,
            None,
            true,
        )
        .with_capabilities(crate::FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
        .with_command_host(FormationId::new(210)),
    );
    definition
        .operational_assignments
        .push(crate::OperationalAssignment {
            assignment_id: 99,
            assignee: leaf,
            operational_parent: group,
            effective_tick: SimTick::ZERO,
            expiry_tick: Some(SimTick::new(13)),
            sequence: 99,
        });
    let stock = state.supply_state().clone();
    let roster = state
        .playable_encounter()
        .unwrap()
        .commander
        .participants
        .clone();
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(state.supply_state(), &stock);
    state.advance_ticks(9);
    assert!(
        !state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .contains_key(&id)
    );
    assert!(
        state
            .effective_operational_manoeuvre_battalion_ids(group)
            .contains(&id)
    );
    state.advance_ticks(8);
    assert!(
        !state
            .effective_operational_manoeuvre_battalion_ids(group)
            .contains(&id)
    );
    assert_eq!(
        state.playable_encounter().unwrap().commander.participants,
        roster
    );
    assert!(state.unit_supply_status(id).unwrap().stock < 120);
    assert!(state.unit_supply_status(id).unwrap().last_consumed <= 4);
    assert_eq!(state.supply.stocks.len(), stock.stocks.len());
}

#[test]
fn logistics_frozen_host_bounds_reject_forged_observations_and_recovery_leases() {
    let mut state = fixture(1, 16_384);
    state.advance_ticks(20);
    let policy = state.logistics_commander().unwrap().clone();
    assert!(state.validate_logistics_commander_snapshot(&policy).is_ok());
    for alteration in 0..6 {
        let mut invalid = policy.clone();
        let id = *invalid.observations.keys().next().unwrap();
        let observation = invalid.observations.get_mut(&id).unwrap();
        match alteration {
            0 => observation.position = MicroHexCoord::new(999, 999),
            1 => observation.last_refill += 1,
            2 => observation.source = Some(SupplySourceId::new(99)),
            3 => observation.stock += 1,
            4 => invalid.units.get_mut(&id).unwrap().resupply_attempts = 4,
            5 => invalid.completed_tick = Some(SimTick::ZERO),
            _ => unreachable!(),
        }
        assert!(
            state
                .validate_logistics_commander_snapshot(&invalid)
                .is_err()
        );
    }
}

fn legal_neck_mid_recovery() -> GameState {
    let mut state = neck_fixture();
    for (ticks, destination) in [
        (185, MicroHexCoord::new(7, -4)),
        (0, MicroHexCoord::new(7, -3)),
    ] {
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::IssueAdvanceTo {
                    unit_id: UnitId::new(1009),
                    destination,
                    append: false,
                },
            )
            .unwrap();
        state.advance_ticks(ticks);
    }
    for _ in 0..500 {
        state.advance_one_tick();
        let policy = state.logistics_commander().unwrap();
        if policy.units.iter().any(|(id, unit)| {
            unit.mode == LogisticsUnitMode::Recovering
                && policy
                    .observations
                    .get(id)
                    .is_some_and(|o| o.last_refill > 0 && o.stock > 0 && o.stock < 60)
        }) {
            return state;
        }
    }
    panic!("legal neck recapture must permit actual AI mid-recovery");
}

#[test]
fn logistics_ai_mid_recovery_fresh_process_continuation_retains_hysteresis_and_leases() {
    use std::{fs, path::PathBuf, process::Command};
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/logistics-encounter-v1/process")
        .join(format!("ai-recovery-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    for (index, phase) in ["write", "read", "read"].into_iter().enumerate() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "playable_encounter::logistics_policy::tests::logistics_ai_recovery_process_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("ECH_LOGISTICS_AI_PROCESS_PHASE", phase)
            .env("ECH_LOGISTICS_AI_PROCESS_DIRECTORY", &directory)
            .output()
            .unwrap();
        fs::write(
            directory.join(format!("{phase}-{index}.stdout.log")),
            &output.stdout,
        )
        .unwrap();
        fs::write(
            directory.join(format!("{phase}-{index}.stderr.log")),
            &output.stderr,
        )
        .unwrap();
        assert!(
            output.status.success(),
            "{phase}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
#[ignore = "child worker for logistics_ai_mid_recovery_fresh_process_continuation_retains_hysteresis_and_leases"]
fn logistics_ai_recovery_process_worker() {
    use std::{fs, path::PathBuf};
    let Ok(phase) = std::env::var("ECH_LOGISTICS_AI_PROCESS_PHASE") else {
        return;
    };
    let directory = PathBuf::from(std::env::var_os("ECH_LOGISTICS_AI_PROCESS_DIRECTORY").unwrap());
    let authored = neck_fixture();
    let metadata = crate::SaveMetadata {
        name: "AI actual replenishment".into(),
        scenario: "synthetic-logistics-test-v1".into(),
        map_fingerprint: crate::map_fingerprint(authored.map()),
        content_fingerprint: authored.supply_config().unwrap().fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let save = directory.join("ai-recovery.echsave");
    let boundary = directory.join("boundary.bin");
    let trace = directory.join("trace.json");
    let mut state = if phase == "write" {
        let state = legal_neck_mid_recovery();
        let snapshot = crate::FrozenSimulation::capture(&state).unwrap();
        fs::write(&save, crate::encode_save(&metadata, &snapshot).unwrap()).unwrap();
        fs::write(&boundary, snapshot.canonical_bytes().unwrap()).unwrap();
        state
    } else {
        let (loaded_metadata, snapshot) = crate::decode_save(&fs::read(&save).unwrap()).unwrap();
        assert_eq!(loaded_metadata, metadata);
        let state = snapshot
            .restore_with_logistics_environment(
                authored.map().clone(),
                crate::RiverCrossings::default(),
                authored.supply_config().unwrap().clone(),
            )
            .unwrap();
        assert_eq!(
            crate::FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            fs::read(&boundary).unwrap()
        );
        state
    };
    eprintln!(
        "AI {phase} actual recovery at tick {}: {:?}",
        state.clock().elapsed().value(),
        state
            .logistics_commander()
            .unwrap()
            .observations
            .iter()
            .filter_map(
                |(id, o)| (o.last_refill > 0 && o.stock > 0 && o.stock < 60).then_some((
                    id.value(),
                    o.stock,
                    o.last_refill
                ))
            )
            .collect::<Vec<_>>()
    );
    let mut digests = Vec::new();
    let mut recovered = false;
    for _ in 0..200 {
        state.advance_one_tick();
        state.validate_combat_indexes().unwrap();
        recovered |= state
            .logistics_commander()
            .unwrap()
            .decisions
            .iter()
            .any(|d| !d.recovered.is_empty());
        digests.push(
            crate::FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    assert!(
        recovered,
        "actual refill must exit the retained recovery mode"
    );
    if phase == "write" {
        fs::write(&trace, serde_json::to_vec(&digests).unwrap()).unwrap();
    } else {
        assert_eq!(
            digests,
            serde_json::from_slice::<Vec<String>>(&fs::read(&trace).unwrap()).unwrap()
        );
    }
}
