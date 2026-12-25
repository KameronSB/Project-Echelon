//! Player-facing combat commands through public simulation and save boundaries.
use ech_core::{MicroHexCoord as Cell, imported_map::ImportedMap};
use ech_sim::*;
use std::{env, path::PathBuf};

const GUN: UnitId = UnitId::new(1061);
const INFANTRY: UnitId = UnitId::new(1001);
const TARGET: Cell = Cell::new(1, 2);

fn opening(review: FireReview) -> GameState {
    let root = env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&root).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let mut state = build_artillery_northern_italy_free_play(data.map, rivers).unwrap();
    state.prepare_fire_review(review).unwrap();
    state
}

fn policy(game: &mut GameState, unit_id: UnitId, policy: FireSupportPolicy) {
    let owner = game.unit_country(unit_id).unwrap();
    assert!(matches!(
        game.apply_country_command(
            owner,
            &GameCommand::SetFireSupportPolicy { unit_id, policy }
        ),
        Ok(CommandResult::FireSupportPolicySet { .. })
    ));
}

fn assign(unit_id: UnitId, combat_id: CombatId) -> GameCommand {
    GameCommand::AssignArtillery { unit_id, combat_id }
}

fn checkpoint(game: &GameState, version: u32) -> GameState {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Targeted support".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        version
    );
    let (metadata, decoded) = decode_save(&bytes).unwrap();
    let restored = decoded
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    restored.validate_combat_indexes().unwrap();
    restored.validate_movement_order_index().unwrap();
    restored.validate_destination_intent_index().unwrap();
    let replay = FrozenSimulation::capture(&restored).unwrap();
    assert_eq!(encode_save(&metadata, &replay).unwrap(), bytes);
    assert_eq!(
        replay.canonical_digest().unwrap(),
        frozen.canonical_digest().unwrap()
    );
    restored
}

#[test]
#[ignore = "requires Northern Italy V3 assets"]
fn selected_nonadjacent_fire_survives_reload_and_halt_releases_both_sides() {
    let mut game = opening(FireReview::Compare);
    let battle = game.active_combat_at(TARGET).unwrap();
    let enemy_gun = UnitId::new(2063);
    let owner = game.unit_country(GUN).unwrap();
    let defender = game.unit_country(enemy_gun).unwrap();
    let gun_cell = game.unit(GUN).unwrap().position();
    assert!(gun_cell.distance_to(TARGET) > 1);
    assert!(game.artillery_in_range(TARGET).contains(&GUN));
    assert_eq!(game.clock().elapsed().value(), 164);
    assert!(game.fire_support_report(battle).is_none());
    policy(&mut game, GUN, FireSupportPolicy::Priority);
    policy(&mut game, enemy_gun, FireSupportPolicy::Defensive);
    let empty = FrozenSimulation::capture(&game)
        .unwrap()
        .canonical_digest()
        .unwrap();
    for (gun, country) in [(GUN, owner), (enemy_gun, defender)] {
        assert_eq!(game.artillery_target_eligibility(gun, battle), Ok(()));
        let before = game.artillery_status(gun).unwrap();
        assert_eq!(before.combat, None);
        assert_eq!(before.pulses, 0);
        for _ in 0..2 {
            let result = game
                .apply_country_command(country, &assign(gun, battle))
                .unwrap();
            assert!(
                matches!(result, CommandResult::FireSupportAssigned { unit_id, combat_id }
                if unit_id == gun && combat_id == battle),
                "{result:?}"
            );
        }
        assert_eq!(game.artillery_status(gun).unwrap(), before);
        assert_eq!(game.artillery_target(gun), Some(battle));
        assert_eq!(game.engagement_for_unit(gun), None);
    }
    assert_ne!(
        FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_digest()
            .unwrap(),
        empty
    );
    let mut restored = checkpoint(&game, FORMATION_DESIGNER_SAVE_FORMAT_VERSION);
    for state in [&mut game, &mut restored] {
        state.advance_ticks(3);
        assert!(state.fire_support_report(battle).is_none());
        state.advance_one_tick();
        let report = state.fire_support_report(battle).unwrap();
        assert_eq!(report.tick, 168);
        assert!(report.attack > 0 && report.defence > 0);
        for gun in [GUN, enemy_gun] {
            let status = state.artillery_status(gun).unwrap();
            assert_eq!(status.combat, Some(battle));
            assert_eq!(status.pulses, 1);
            // Two points spent and one point delivered at the ordinary supply boundary.
            assert_eq!(status.ammunition, 19);
            assert_eq!(state.artillery_target(gun), Some(battle));
            assert_eq!(state.engagement_for_unit(gun), None);
        }
        assert_eq!(state.unit(GUN).unwrap().position(), gun_cell);
        state.validate_combat_indexes().unwrap();
    }
    assert!(game == restored);
    let mut restored = checkpoint(&game, FORMATION_DESIGNER_SAVE_FORMAT_VERSION);
    for state in [&mut game, &mut restored] {
        let here = state.unit(INFANTRY).unwrap().position();
        let halt = GameCommand::ClearMovementPlan { unit_id: INFANTRY };
        assert!(matches!(
            state.apply_command(&halt),
            CommandResult::HierarchyRejected(_)
        ));
        assert!(
            state
                .apply_faction_command(FactionId::SideA, &halt)
                .is_err()
        );
        assert!(state.apply_country_command(defender, &halt).is_err());
        assert_eq!(state.attacking_battle(INFANTRY), Some(battle));
        assert!(matches!(state.apply_country_command(owner, &halt),
            Ok(CommandResult::MovementPlanCleared { unit_id, coordinate, .. })
                if unit_id == INFANTRY && coordinate == here));
        assert_eq!(state.unit(INFANTRY).unwrap().position(), here);
        assert_eq!(state.active_combat_at(TARGET), None);
        assert_eq!(state.engagement_for_unit(INFANTRY), None);
        assert!(state.has_player_order(INFANTRY));
        for gun in [GUN, enemy_gun] {
            assert_eq!(state.artillery_target(gun), None);
            assert_eq!(
                state.artillery_status(gun).unwrap().phase,
                ArtilleryPhase::Recovering
            );
        }
        state.validate_combat_indexes().unwrap();
    }
    let mut resumed = checkpoint(&game, ARTILLERY_SAVE_FORMAT_VERSION);
    for state in [&mut game, &mut restored, &mut resumed] {
        state.advance_ticks(48);
        assert!(state.has_player_order(INFANTRY));
        assert_eq!(state.active_combat_at(TARGET), None);
        assert_eq!(state.artillery_status(GUN).unwrap().pulses, 1);
    }
    assert!(game == restored && game == resumed);
}

#[test]
#[ignore = "requires Northern Italy V3 assets"]
fn last_affordable_pulse_releases_target_and_refuses_unfunded_reassignment() {
    let mut game = opening(FireReview::Ammo);
    let owner = game.unit_country(GUN).unwrap();
    let battle = game.active_combat_at(TARGET).unwrap();
    let request = assign(GUN, battle);
    assert_eq!(game.artillery_status(GUN).unwrap().ammunition, 2);
    // Resupply restores the second point after the gun begins recovery.
    assert_eq!(
        game.artillery_status(GUN).unwrap().phase,
        ArtilleryPhase::Recovering
    );
    assert!(game.artillery_target_eligibility(GUN, battle).is_err());
    game.advance_one_tick();
    assert!(matches!(
        game.apply_country_command(owner, &request),
        Ok(CommandResult::FireSupportAssigned { .. })
    ));
    game.advance_ticks(3);
    let status = game.artillery_status(GUN).unwrap();
    assert_eq!((status.ammunition, status.pulses), (1, 2));
    assert_eq!(game.artillery_target(GUN), None);
    assert_eq!(status.combat, None);
    game.advance_one_tick();
    assert_eq!(
        game.artillery_status(GUN).unwrap().phase,
        ArtilleryPhase::Ready
    );
    assert_eq!(game.active_combat_at(TARGET), Some(battle));
    assert!(matches!(
        game.apply_country_command(owner, &request),
        Ok(CommandResult::FireSupportRejected(_))
    ));
    game.advance_ticks(3);
    assert_eq!(game.artillery_status(GUN).unwrap().pulses, 2);
}

#[test]
#[ignore = "requires Northern Italy V3 assets"]
fn refused_fire_and_attacks_preserve_orders_but_an_admitted_march_releases_the_target() {
    let mut game = opening(FireReview::Compare);
    let battle = game.active_combat_at(TARGET).unwrap();
    let owner = game.unit_country(GUN).unwrap();
    let adversary = game.unique_country_for_faction(FactionId::SideB).unwrap();
    let far = UnitId::new(1063);
    policy(&mut game, far, FireSupportPolicy::Priority);
    assert!(!game.artillery_in_range(TARGET).contains(&far));
    let saved = game.clone();
    for gun in [GUN, far, INFANTRY] {
        assert!(game.artillery_target_eligibility(gun, battle).is_err());
        assert!(matches!(
            game.apply_country_command(owner, &assign(gun, battle)),
            Ok(CommandResult::FireSupportRejected(_))
        ));
    }
    assert!(game == saved);
    for mode in [FireSupportPolicy::Defensive, FireSupportPolicy::Preparation] {
        policy(&mut game, GUN, mode);
        assert!(matches!(
            game.apply_country_command(owner, &assign(GUN, battle)),
            Ok(CommandResult::FireSupportRejected(_))
        ));
    }
    policy(&mut game, GUN, FireSupportPolicy::Priority);
    let command = assign(GUN, battle);
    let saved = game.clone();
    assert!(game.apply_country_command(adversary, &command).is_err());
    assert!(
        game.apply_faction_command(FactionId::SideA, &command)
            .is_err()
    );
    assert!(matches!(
        game.apply_command(&command),
        CommandResult::HierarchyRejected(_)
    ));
    assert!(game == saved);
    game.apply_country_command(owner, &command).unwrap();
    let saved = game.clone();
    assert!(matches!(
        game.apply_country_command(owner, &assign(GUN, CombatId::new(u64::MAX))),
        Ok(CommandResult::FireSupportRejected(_))
    ));
    assert!(game == saved);
    game.apply_country_command(
        owner,
        &GameCommand::PlayerAttack {
            attacker_ids: vec![GUN],
            target: TARGET,
        },
    )
    .unwrap();
    assert_eq!(game.engagement_for_unit(GUN), None);
    assert_eq!(game.artillery_target(GUN), Some(battle));
    game.apply_country_command(
        owner,
        &GameCommand::PlayerMove {
            unit_ids: vec![GUN],
            target: Cell::new(-1, 1),
            append: false,
        },
    )
    .unwrap();
    assert_eq!(game.artillery_target(GUN), None);
    assert_eq!(
        game.artillery_status(GUN).unwrap().phase,
        ArtilleryPhase::Moving
    );
    assert!(game.artillery_target_eligibility(GUN, battle).is_err());
    game.advance_ticks(4);
    assert_eq!(game.artillery_status(GUN).unwrap().pulses, 0);
    game.validate_combat_indexes().unwrap();
}

/// Two simultaneous assaults covered by all three guns. The lower combat
/// ID gets first choice of automatic gunners, so explicit targeting matters.
fn two_battles(side: FactionId) -> (GameState, CombatId, CombatId) {
    use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};
    let mut map = MicroHexMap::new();
    for q in -3..=1 {
        for r in 0..=1 {
            map.insert(MicroHexTile::new(
                Cell::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut game = GameState::new(map);
    let mut formations = Vec::new();
    for (first, faction, column, count) in [(1, side, -1, 5), (6, side.opposite(), 0, 2)] {
        let root = FormationId::new(100 + first);
        let hq = UnitId::new(20 + first);
        game.insert_unit(Unit::new_with_role(
            hq,
            faction,
            "HQ",
            Cell::new(if faction == side { -3 } else { 1 }, 0),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
        formations.push(
            FormationRecord::new(
                root,
                FormationKind::Regiment,
                faction,
                "Field",
                None,
                first as u16,
                None,
                Some(hq),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for slot in 0..count {
            let id = UnitId::new(first + slot);
            let (kind, position) = if slot < 2 {
                (BattalionType::Infantry, Cell::new(column, slot as i32))
            } else {
                (BattalionType::LightArtillery, Cell::new(-2, 1))
            };
            game.insert_unit(Unit::new_battalion(
                id,
                faction,
                kind.definition().label,
                position,
                kind,
            ))
            .unwrap();
            formations.push(FormationRecord::new(
                FormationId::new(id.value()),
                FormationKind::BattalionFormation,
                faction,
                "Field Battalion",
                Some(root),
                slot as u16,
                Some(id),
                None,
                true,
            ));
        }
    }
    game.install_order_of_battle(OrderOfBattleDefinition {
        policy: OobStructuralPolicy::provisional(),
        formations,
        operational_assignments: vec![],
    })
    .unwrap();
    for (id, row) in [(1, 0), (2, 1)] {
        game.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(id)],
            target: Cell::new(0, row),
        });
    }
    let first = game.active_combat_at(Cell::new(0, 0)).unwrap();
    let second = game.active_combat_at(Cell::new(0, 1)).unwrap();
    (game, first, second)
}

#[test]
fn targeted_guns_skip_earlier_fights_and_rejected_retarget_preserves_prior_battle() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let (mut game, first, second) = two_battles(side);
        let [a, b, c] = [3, 4, 5].map(UnitId::new);
        for (gun, combat) in [(a, first), (a, second), (b, second), (c, first)] {
            let result = game
                .apply_faction_command(side, &assign(gun, combat))
                .unwrap();
            assert!(
                matches!(result, CommandResult::FireSupportAssigned { .. }),
                "{result:?}"
            );
        }
        let before = game.clone();
        assert!(matches!(
            game.apply_faction_command(side, &assign(c, second)),
            Ok(CommandResult::FireSupportRejected(_))
        ));
        assert!(game == before);
        game.advance_ticks(4);
        for (gun, combat) in [(a, second), (b, second), (c, first)] {
            let status = game.artillery_status(gun).unwrap();
            assert_eq!(game.artillery_target(gun), Some(combat));
            assert_eq!(status.combat, Some(combat));
            assert_eq!((status.ammunition, status.pulses), (18, 1));
            assert_eq!(game.engagement_for_unit(gun), None);
        }
        assert_eq!(game.fire_support_report(first).unwrap().attack, 6);
        assert_eq!(game.fire_support_report(second).unwrap().attack, 12);
        let defender = UnitId::new(6);
        game.apply_command(&GameCommand::ClearMovementPlan { unit_id: defender });
        assert_eq!(game.engagement_for_unit(defender), Some(first));
        let attacker = UnitId::new(1);
        assert!(!game.has_player_order(attacker));
        game.apply_command(&GameCommand::ClearMovementPlan { unit_id: attacker });
        assert!(game.has_player_order(attacker));
        assert_eq!(game.engagement_for_unit(defender), None);
        assert_eq!(game.artillery_target(c), None);
        assert_eq!(game.artillery_target(a), Some(second));
        assert_eq!(game.artillery_target(b), Some(second));
        game.validate_combat_indexes().unwrap();
        assert!(matches!(
            game.apply_faction_command(side, &assign(a, first)),
            Ok(CommandResult::FireSupportRejected(_))
        ));
        assert_eq!(game.artillery_target(a), Some(second));
    }
}

#[test]
fn preparation_fires_once_and_a_policy_change_releases_a_pending_reservation() {
    let (mut game, first, second) = two_battles(FactionId::SideA);
    let gun = UnitId::new(3);
    let set = |policy| GameCommand::SetFireSupportPolicy {
        unit_id: gun,
        policy,
    };
    game.apply_command(&set(FireSupportPolicy::Preparation));
    game.apply_command(&assign(gun, first));
    assert_eq!(game.artillery_target(gun), Some(first));
    game.apply_command(&set(FireSupportPolicy::HoldFire));
    assert_eq!(game.artillery_target(gun), None);
    assert_eq!(game.artillery_status(gun).unwrap().ammunition, 20);
    game.apply_command(&set(FireSupportPolicy::Preparation));
    game.apply_command(&assign(gun, second));
    assert_eq!(game.artillery_target(gun), Some(second));
    game.advance_ticks(4);
    assert_eq!(game.fire_support_report(second).unwrap().attack, 8);
    assert_eq!(game.artillery_target(gun), None);
    assert_eq!(
        game.artillery_status(gun).unwrap().phase,
        ArtilleryPhase::Recovering
    );
    game.advance_ticks(4);
    assert_eq!(game.artillery_status(gun).unwrap().pulses, 1);
    assert!(game.artillery_target_eligibility(gun, second).is_err());
}
