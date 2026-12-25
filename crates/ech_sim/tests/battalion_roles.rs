//! Independent acceptance through the same public country boundary as Free Play.
use FactionId::{SideA, SideB};
use ech_core::{
    Elevation, MicroHexCoord as Hex, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
    generate_synthetic_map,
};
use ech_sim::*;

fn issue(state: &mut GameState, side: FactionId, command: GameCommand) -> CommandResult {
    let actor = state.unique_country_for_faction(side).unwrap();
    let wire = bincode::serialize(&command).unwrap();
    let decoded: GameCommand = bincode::deserialize(&wire).unwrap();
    assert_eq!(command, decoded);
    state.apply_country_command(actor, &decoded).unwrap()
}

fn check_indexes(state: &GameState) {
    state.validate_movement_order_index().unwrap();
    state.validate_destination_intent_index().unwrap();
    state.validate_combat_indexes().unwrap();
}

#[test]
fn mixed_legs_keep_the_slower_pace_then_release_it_for_a_solo_order() {
    let [slow, fast] = [UnitId::new(1), UnitId::new(2)];
    let start = Hex::new(-8, 0);
    for transport in [false, true] {
        let mut game = corridor(TerrainClass::Plains);
        for (id, kind) in [
            (slow, BattalionType::Infantry),
            (fast, BattalionType::MotorisedRecon),
        ] {
            game.insert_unit(Unit::new_battalion(id, SideA, "Column", start, kind))
                .unwrap();
        }
        let target = Hex::new(-2, 0);
        let command = if transport {
            GameCommand::Redeploy {
                unit_ids: vec![fast, slow],
                target,
                append: false,
            }
        } else {
            GameCommand::PlayerOrder {
                unit_ids: vec![fast, slow],
                target,
                append: false,
            }
        };
        let CommandResult::GroupAreaMove(result) = issue(&mut game, SideA, command) else {
            panic!("movement receipt")
        };
        assert_eq!(result.assigned.len(), 2, "{result:?}");
        let delay = if transport {
            u64::from(game.redeployment_rules().preparation_ticks)
        } else {
            0
        };
        let step = if transport { 2 } else { 6 };
        game.advance_ticks(delay + 1);
        let mut replay = restart(&game);
        for tick in 2..=2 * step {
            assert_eq!(
                game.advance_one_tick_detailed(),
                replay.advance_one_tick_detailed()
            );
            assert!(game == replay);
            for id in [slow, fast] {
                assert_eq!(
                    start.distance_to(game.unit(id).unwrap().position()),
                    tick / step
                );
            }
        }
        let redirect = GameCommand::PlayerOrder {
            unit_ids: vec![fast],
            target: start,
            append: false,
        };
        let response = issue(&mut game, SideA, redirect);
        assert!(matches!(response, CommandResult::GroupAreaMove(ref g) if g.assigned.len() == 1));
        game.advance_ticks(6);
        assert_eq!(game.unit(fast).unwrap().position(), start);
        assert!(game.unit(slow).unwrap().position() != start);
        check_indexes(&game);
    }
}

fn frozen_bytes(state: &GameState) -> Vec<u8> {
    let frozen = FrozenSimulation::capture(state).unwrap();
    let metadata = SaveMetadata {
        name: "Role replay".into(),
        scenario: "role-corridor".into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: state.supply_config().map_or_else(
            || frozen.map_fingerprint().into(),
            SupplyConfig::fingerprint,
        ),
        player_faction: Some(SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if state
        .units()
        .any(|u| u.battalion_type().is_some_and(|k| k.support().is_some()))
    {
        assert_eq!(version, COMBAT_SUPPORT_SAVE_FORMAT_VERSION);
    } else if state
        .units()
        .any(|u| u.battalion_type().is_some_and(|k| k.artillery().is_some()))
    {
        assert_eq!(version, ARTILLERY_SAVE_FORMAT_VERSION);
    } else if state.units().any(|u| {
        u.battalion_type()
            .is_some_and(|kind| kind != BattalionType::Infantry)
    }) {
        assert_eq!(version, BATTALION_SAVE_FORMAT_VERSION);
    } else if state.redeploying_units().next().is_some() {
        assert_eq!(version, REDEPLOYMENT_SAVE_FORMAT_VERSION);
    } else {
        assert!(version < BATTALION_SAVE_FORMAT_VERSION);
    }
    bytes
}

fn restart(state: &GameState) -> GameState {
    let bytes = frozen_bytes(state);
    let (metadata, frozen) = decode_save(&bytes).unwrap();
    assert_eq!(encode_save(&metadata, &frozen).unwrap(), bytes);
    let game = match state.supply_config() {
        None => frozen.restore(state.map().clone()),
        Some(config) => frozen.restore_with_supply_environment(
            state.map().clone(),
            state.river_crossings().clone(),
            config.clone(),
        ),
    }
    .unwrap();
    assert!(game == *state);
    game
}

fn corridor(terrain: TerrainClass) -> GameState {
    let mut map = MicroHexMap::new();
    for q in -8..=7 {
        map.insert(MicroHexTile::new(
            Hex::new(q, 0),
            terrain,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut game = GameState::new(map);
    for q in -8..=7 {
        game.set_control(
            Hex::new(q, 0),
            TerritorialControl::Controlled(if q < 0 { SideA } else { SideB }),
        )
        .unwrap();
    }
    game
}

fn balance(state: &GameState, side: FactionId) -> u64 {
    let country = state.unique_country_for_faction(side).unwrap();
    let pools = state.country_personnel_pools(country).unwrap();
    let physical: u64 = state
        .units()
        .filter(|u| u.faction() == side)
        .map(|u| state.unit_personnel_status(u.id()).unwrap().actual.total())
        .sum();
    assert_eq!(
        physical,
        state.country_personnel_summary(country).actual.total()
    );
    physical
        + state.country_personnel_losses(country)
        + pools.raw
        + pools.regular
        + pools.ncos
        + pools.officers
}

#[test]
fn mixed_battles_draw_supply_take_casualties_and_replace_from_finite_pools() {
    let sides = [SideA, SideB];
    for side in sides {
        for kind in BattalionType::ALL {
            let mut game = corridor(TerrainClass::Plains);
            let [attacker, defender] = [1, 2].map(UnitId::new);
            let (origin, target) = if side == SideA { (-1, 0) } else { (0, -1) };
            let target = Hex::new(target, 0);
            game.insert_unit(Unit::new_battalion(
                attacker,
                side,
                "Attacker",
                Hex::new(origin, 0),
                kind,
            ))
            .unwrap();
            game.insert_unit(Unit::new_battalion(
                defender,
                side.opposite(),
                "Holder",
                target,
                BattalionType::Infantry,
            ))
            .unwrap();
            let sources = [(SideA, -8, 1), (SideB, 7, 2)].map(|(faction, q, id)| SupplySource {
                id: SupplySourceId::new(id),
                faction,
                location: Hex::new(q, 0),
                output_per_cycle: 48,
                range_cost: 24,
            });
            let config = SupplyConfig::v1(sources.to_vec());
            game.enable_supply(config.clone()).unwrap();
            game.enable_personnel(PersonnelConfig::v1(
                [PersonnelPools::new(0, 600, 60, 10); 2],
                SupplyOffReplacementPolicy::Blocked,
            ))
            .unwrap();
            let initial = sides.map(|s| balance(&game, s));
            let establishment = kind.definition().personnel;
            assert_eq!(
                game.unit_personnel_status(attacker).unwrap().authorised,
                establishment
            );
            game.set_initial_unit_personnel(
                attacker,
                PersonnelCounts {
                    regular: establishment.regular - 10,
                    ..establishment
                },
            )
            .unwrap();
            let reduced = game.unit_personnel_status(attacker).unwrap().actual.total();
            game.advance_ticks(12);
            assert!(game.unit_personnel_status(attacker).unwrap().actual.total() > reduced);
            assert!(game.personnel_pools(side).unwrap().regular < 600);
            let command = GameCommand::PlayerAttack {
                attacker_ids: vec![attacker],
                target,
            };
            let receipt = issue(&mut game, side, command);
            assert!(
                matches!(&receipt, CommandResult::AttackOrder(accepted) if accepted.accepted_active == [attacker]),
                "{receipt:?}"
            );
            let expected =
                (config.engaged_demand * u32::from(kind.definition().supply_percent)).div_ceil(100);
            assert_eq!(
                game.unit_supply_status(attacker).unwrap().demand_per_cycle,
                expected
            );
            assert_eq!(
                game.unit_personnel_status(attacker).unwrap().reason,
                ReplacementReason::InCombat
            );
            let mut replay = restart(&game);
            for _ in 0..96 {
                assert_eq!(
                    game.advance_one_tick_detailed(),
                    replay.advance_one_tick_detailed()
                );
                assert!(game == replay);
                check_indexes(&game);
                assert_eq!(sides.map(|s| balance(&game, s)), initial);
            }
            assert!(game.unit_personnel_status(attacker).unwrap().losses.total() > 10);
            assert!(game.unit_personnel_status(defender).unwrap().losses.total() > 0);
            assert_eq!(frozen_bytes(&game), frozen_bytes(&replay));
        }
    }
}

#[test]
fn every_role_obeys_its_terrain_cost_and_reassembles_under_manual_control() {
    let id = UnitId::new(1);
    for side in [SideA, SideB] {
        let (from, to) = if side == SideA { (-8, -2) } else { (7, 1) };
        let origin = Hex::new(from, 0);
        let target = Hex::new(to, 0);
        for terrain in [
            TerrainClass::Plains,
            TerrainClass::Hills,
            TerrainClass::Mountains,
        ] {
            for role in BattalionType::ALL {
                let mut initial = corridor(terrain);
                let unit = Unit::new_battalion(id, side, "Test", origin, role);
                if role == BattalionType::Infantry {
                    let mut legacy = initial.clone();
                    legacy
                        .insert_unit(Unit::new(
                            id,
                            side,
                            "Test",
                            origin,
                            MovementProfile::ProvisionalGround,
                        ))
                        .unwrap();
                    initial.insert_unit(unit).unwrap();
                    assert_eq!(frozen_bytes(&legacy), frozen_bytes(&initial));
                } else {
                    initial.insert_unit(unit).unwrap();
                }
                let edge = role.definition().terrain_ticks(terrain);
                for transport in [false, true] {
                    let mut state = initial.clone();
                    let target = if !transport
                        && role == BattalionType::SuperHeavyArtillery
                        && terrain == TerrainClass::Mountains
                    {
                        // Six mountain edges cost 216 ticks. The ordinary group order
                        // cannot admit a trip beyond its existing 192-tick horizon.
                        let command = GameCommand::PlayerOrder {
                            unit_ids: vec![id],
                            target,
                            append: false,
                        };
                        let CommandResult::GroupAreaMove(rejected) =
                            issue(&mut state, side, command)
                        else {
                            panic!("expected movement receipt")
                        };
                        assert!(rejected.assigned.is_empty());
                        assert_eq!(
                            rejected.unassigned.first().unwrap().reason,
                            GroupUnitFailureReason::NoRoute
                        );
                        assert!(!state.has_player_order(id));
                        Hex::new(to + (from - to).signum(), 0)
                    } else {
                        target
                    };
                    let command = if transport {
                        GameCommand::Redeploy {
                            unit_ids: vec![id],
                            target,
                            append: false,
                        }
                    } else {
                        GameCommand::PlayerOrder {
                            unit_ids: vec![id],
                            target,
                            append: false,
                        }
                    };
                    let CommandResult::GroupAreaMove(result) = issue(&mut state, side, command)
                    else {
                        panic!("expected movement receipt")
                    };
                    assert_eq!(result.assigned.len(), 1, "{role:?} {terrain:?} {result:?}");
                    let duration = if transport {
                        let eta = state.redeployment(id).unwrap().eta.value();
                        assert_eq!(
                            Some(TravelTicks::new(eta)),
                            result.assigned[0].estimated_arrival
                        );
                        eta
                    } else {
                        edge * origin.distance_to(target)
                    };
                    state.advance_ticks(2);
                    let mut replay = restart(&state);
                    for tick in 3..=duration {
                        assert_eq!(
                            state.advance_one_tick_detailed(),
                            replay.advance_one_tick_detailed()
                        );
                        assert!(state == replay);
                        assert_eq!(
                            state.active_movement_order_ids().len(),
                            usize::from(tick < duration),
                            "{side:?} {role:?} {terrain:?} transport={transport} tick {tick}/{duration}"
                        );
                    }
                    check_indexes(&state);
                    assert_eq!(state.unit(id).unwrap().position(), target);
                    assert!(state.has_player_order(id));
                    if transport {
                        assert_eq!(
                            state.redeployment(id).unwrap().phase,
                            RedeploymentPhase::Arrived
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn countdown_publishes_progress_without_recomputing_unchanged_strength() {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let mut state = build_provisional_scenario(map).unwrap();
    let id = UnitId::new(1002);
    let leaf = FormationId::new(10002);
    let target = Hex::new(-4, 1);
    let receipt = issue(
        &mut state,
        SideA,
        GameCommand::PlayerOrder {
            unit_ids: vec![id],
            target,
            append: false,
        },
    );
    assert!(
        matches!(receipt, CommandResult::GroupAreaMove(ref group) if group.assigned.len() == 1),
        "{receipt:?}"
    );
    state.advance_one_tick();
    let initial = state.operational_summary(leaf).unwrap().clone();
    let work = state.work_diagnostics();
    let outcome = state.advance_one_tick_detailed();
    assert!(outcome.changed_units().contains(&id));
    assert_eq!(
        state.work_diagnostics().since(work).command_summary_units,
        0
    );
    assert_eq!(state.operational_summary(leaf), Some(&initial));
    let mut twin = FrozenSimulation::capture(&state)
        .unwrap()
        .restore(state.map().clone())
        .unwrap();
    for _ in 0..24 {
        assert_eq!(
            state.advance_one_tick_detailed(),
            twin.advance_one_tick_detailed()
        );
        assert!(state == twin);
        check_indexes(&state);
        let at = state.unit(id).unwrap().position();
        assert_eq!(state.operational_summary(leaf).unwrap().anchor, Some(at));
    }
    assert_eq!(state.unit(id).unwrap().position(), target);
    assert!(state.has_player_order(id));
}
