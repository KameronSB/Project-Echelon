//! Free Play composes the ordinary Italy roster and versioned simulation policies.
mod artillery;
pub use artillery::{
    build_artillery_northern_italy_free_play, build_support_northern_italy_free_play,
};
mod equipment_review;
pub use equipment_review::EquipmentReview;
mod fire_review;
mod support_review;
pub use fire_review::FireReview;
pub use support_review::SupportReview;
mod frontage_demo;
mod intelligence_demo;
mod march_review;
mod role_review;
mod strength_review;
use crate::{GameState, RiverCrossingRules, RiverCrossings, SupplyConfig};
use ech_core::MicroHexMap;
pub use frontage_demo::*;
pub use intelligence_demo::*;
pub use march_review::MarchReview;
pub use role_review::RoleReview;
pub use strength_review::StrengthReview;

pub const FREE_PLAY_SCENARIO_ID: &str = "italy-free-play-v1";
const COUNTRY_SETUP: &str = include_str!("../../../assets/scenarios/italy-free-play-v1.json");

/// Each depot can serve its starting side at its peak hourly demand of 282.
#[must_use]
pub fn free_play_supply_config() -> SupplyConfig {
    crate::northern_italy_depots(288, 40)
}

/// National templates and starting endowments form part of the save content binding.
#[must_use]
pub fn free_play_content_fingerprint() -> String {
    // Match the repository's LF checkout even in a pre-.gitattributes worktree.
    let setup = COUNTRY_SETUP.replace("\r\n", "\n");
    crate::countries::sandbox_country_fingerprint(b"ech-italy-free-play-v1\0", &setup)
}

/// Earlier Windows builds could embed the same setup with CRLF line endings.
/// Only the setup has an alternate encoding. Templates stay byte-bound.
#[must_use]
pub fn free_play_legacy_crlf_fingerprint() -> String {
    let setup = COUNTRY_SETUP.replace("\r\n", "\n").replace('\n', "\r\n");
    crate::countries::sandbox_country_fingerprint(b"ech-italy-free-play-v1\0", &setup)
}

/// Fresh country-owned formations on the caller's validated V3 river environment.
/// Player orders and scripted encounters are both absent at tick zero.
pub fn build_northern_italy_free_play(
    map: MicroHexMap,
    crossings: RiverCrossings,
) -> Result<GameState, String> {
    let mut state = build_legacy_free_play(map, crossings)?;
    state.initialise_production(crate::FREE_PLAY_SUPPLY_RATE);
    Ok(state)
}

/// Pre-production fixture for historical envelope and digest regressions.
#[doc(hidden)]
pub fn build_legacy_free_play(
    map: MicroHexMap,
    crossings: RiverCrossings,
) -> Result<GameState, String> {
    opening(map, crossings, false)
}

/// Optional mixed-role exercise on the same map, countries and supply rules.
/// The original Northern Italy Free Play opening remains unchanged.
pub fn build_mixed_northern_italy_free_play(
    map: MicroHexMap,
    crossings: RiverCrossings,
) -> Result<GameState, String> {
    let mut state = opening(map, crossings, true)?;
    state.initialise_production(crate::FREE_PLAY_SUPPLY_RATE);
    Ok(state)
}

fn opening(map: MicroHexMap, crossings: RiverCrossings, mixed: bool) -> Result<GameState, String> {
    if crossings.rules() != Some(RiverCrossingRules::v1()) {
        return Err("Northern Italy Free Play requires canonical V3 river crossing rules".into());
    }
    let mut state = GameState::new(map);
    state.set_river_crossings(crossings)?;
    crate::scenario::deploy_italy_roster(&mut state, mixed)?;
    state.enable_supply(free_play_supply_config())?;
    crate::countries::install_sandbox_countries(&mut state, COUNTRY_SETUP)?;
    state.enable_named_commanders(0x4543_4820_4650)?;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;
    use ech_core::{SyntheticMapConfig, generate_synthetic_map, imported_map::ImportedMap};

    #[test]
    fn free_play_setup_matches_both_original_checkout_encodings() {
        assert_eq!(
            free_play_content_fingerprint(),
            "9f3c12219659959797340a91a5144ef91d29bf2151a69e2b2416716de49d00df"
        );
        assert_eq!(
            free_play_legacy_crlf_fingerprint(),
            "e2d64a99228293b69f73881065f3a8e4a52639e72cc19caf5b9b0ad077d60521"
        );
    }

    #[test]
    fn free_play_requires_enabled_rivers_and_preserves_national_ownership_in_runtime_hierarchies() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        assert!(build_northern_italy_free_play(map.clone(), RiverCrossings::default()).is_err());
        let crossings = RiverCrossings::test_environment(&map, &[]);
        let mut game = build_northern_italy_free_play(map.clone(), crossings.clone()).unwrap();
        let side = FactionId::SideA;
        let country = game.unique_country_for_faction(side).unwrap();
        let before = game.country_personnel_summary(country);
        let pools = game.country_personnel_pools(country);
        let result = game
            .apply_country_command(
                country,
                &GameCommand::CreateCorps {
                    issuing_faction: side,
                    subordinate_formations: [112, 115, 130].map(FormationId::new).to_vec(),
                },
            )
            .unwrap();
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("Free Play Corps creation failed: {result:?}");
        };
        let result = game
            .apply_country_command(
                country,
                &GameCommand::FormArmy {
                    issuing_faction: side,
                    subordinate_formations: vec![corps_id, FormationId::new(140)],
                },
            )
            .unwrap();
        assert!(
            matches!(
                result,
                CommandResult::ArmyFormation(ArmyFormationResult::Created { .. })
            ),
            "{result:?}"
        );
        assert_eq!(game.country_personnel_pools(country), pools);
        assert_eq!(
            game.country_personnel_summary(country).actual,
            before.actual
        );
        game.validate_countries().unwrap();
        assert!(
            game.units()
                .all(|u| game.unit_country(u.id()) == game.unique_country_for_faction(u.faction()))
        );
        let allocate = |assigned| GameCommand::SetSupplyFactories {
            issuing_faction: side,
            assigned,
        };
        let other = game.unique_country_for_faction(FactionId::SideB).unwrap();
        let original = game.clone();
        assert!(game.apply_country_command(other, &allocate(1)).is_err());
        assert_eq!(
            game.apply_command(&allocate(1)),
            CommandResult::SupplyFactories(AllocationResult::CountryRequired)
        );
        assert_eq!(
            game.apply_country_command(country, &allocate(5)).unwrap(),
            CommandResult::SupplyFactories(AllocationResult::AboveCapacity)
        );
        assert!(game == original);
        for count in [1, 0, 0] {
            assert_eq!(
                game.apply_country_command(country, &allocate(count))
                    .unwrap(),
                CommandResult::SupplyFactories(AllocationResult::Applied(count))
            );
            game.advance_one_tick();
        }
        assert_eq!(game.production_report(country).unwrap().total_produced, 6);
        assert_eq!(game.production_report(other).unwrap().total_produced, 75);
        let meta = SaveMetadata {
            name: "Free Play".into(),
            scenario: FREE_PLAY_SCENARIO_ID.into(),
            map_fingerprint: map_fingerprint(&map),
            content_fingerprint: free_play_content_fingerprint(),
            player_faction: Some(FactionId::SideB),
            objective_demo: None,
        };
        let bytes = encode_save(&meta, &FrozenSimulation::capture(&game).unwrap()).unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            PRODUCTION_SAVE_FORMAT_VERSION
        );
        let (saved_meta, snapshot) = decode_save(&bytes).unwrap();
        assert_eq!(saved_meta, meta);
        let mut restored = snapshot
            .restore_with_supply_environment(map, crossings, free_play_supply_config())
            .unwrap();
        for state in [&mut game, &mut restored] {
            assert_eq!(state.production_report(country).unwrap().unassigned(), 4);
            state.apply_country_command(country, &allocate(3)).unwrap();
            state.advance_one_tick();
            // One quarter point from tick one plus 18.75 on tick four.
            assert_eq!(state.production_report(country).unwrap().total_produced, 25);
        }
        for _ in 0..9 {
            assert_eq!(
                game.advance_one_tick_detailed(),
                restored.advance_one_tick_detailed()
            );
        }
        assert_eq!(restored, game);
        restored.validate_personnel().unwrap();
        restored.validate_named_commanders().unwrap();
    }

    #[test]
    #[ignore = "requires the Northern Italy V3 package"]
    fn free_play_v3_opening_roster_has_thirty_days_of_connected_peacetime_supply() {
        let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let data = ImportedMap::load(&directory).unwrap();
        assert_eq!(data.metadata["candidate"]["scenario_version"], 3);
        let crossings =
            RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1())
                .unwrap();
        assert!(crossings.indexed_sides() > 0);
        let mut game = build_northern_italy_free_play(data.map, crossings).unwrap();
        assert_eq!(game.clock().elapsed(), SimTick::ZERO);
        assert!(game.playable_encounter().is_none());
        assert!(game.front_line_orders().next().is_none());
        assert!(game.orders().next().is_none());
        assert!(game.named_commanders_enabled());
        let country_a = game.unique_country_for_faction(FactionId::SideA).unwrap();
        let country_b = game.unique_country_for_faction(FactionId::SideB).unwrap();
        let roster = |state: &GameState| {
            state
                .units()
                .map(|u| (u.id(), u.position()))
                .collect::<Vec<_>>()
        };
        let positions = roster(&game);
        let config = free_play_supply_config();
        assert_eq!(config.cycle_ticks, 4);
        let daily = |idle, moving, engaged, hq, active| {
            24u32
                * (idle * config.stationary_demand
                    + moving * config.moving_demand
                    + engaged * config.engaged_demand
                    + hq * config.headquarters_demand
                    + active * config.headquarters_active_demand)
        };
        assert_eq!(daily(34u32, 0u32, 0u32, 5u32, 0u32), 1752);
        assert_eq!(daily(0, 34, 0, 0, 5), 3504);
        assert_eq!(daily(10, 12, 12, 3, 2), 4104);
        assert_eq!(daily(0, 0, 34, 0, 5), 6768);
        game.advance_ticks(30 * 96);
        assert_eq!(roster(&game), positions);
        assert_eq!(game.supply_work_diagnostics().budget_limited_sources, 0);
        for (side, country) in [(FactionId::SideA, country_a), (FactionId::SideB, country_b)] {
            let mut battalions = 0;
            let mut hqs = 0;
            let mut demand = 0;
            for unit in game.units().filter(|u| u.faction() == side) {
                match unit.role() {
                    UnitRole::Headquarters => hqs += 1,
                    UnitRole::Battalion => battalions += 1,
                }
                let supply = game.unit_supply_status(unit.id()).unwrap();
                assert_eq!(
                    supply.reason,
                    SupplyAccessReason::Connected,
                    "{}",
                    unit.id()
                );
                assert_eq!(supply.stock, supply.capacity);
                assert_eq!(game.source_country(supply.source.unwrap()), Some(country));
                assert_eq!(game.unit_country(unit.id()), Some(country));
                demand += supply.demand_per_cycle;
            }
            assert_eq!((battalions, hqs, demand), (34, 5, 73));
            let report = game.production_report(country).unwrap();
            assert_eq!(report.total_produced, 72_000);
            assert_eq!(
                report.recent,
                SupplyFlow {
                    produced: 2400,
                    delivered: 1752
                }
            );
            assert_eq!(game.country(country).unwrap().delivered_supply(), 52_560);
            let national = game.country(country).unwrap();
            assert_eq!(national.national_supply, 32000 + 30 * (2400 - 24 * 73));
            assert_eq!(
                (national.civilian_factories, national.military_factories),
                (6, 4)
            );
            assert_eq!(
                game.country_personnel_pools(country),
                Some(PersonnelPools::new(4000, 2400, 240, 60))
            );
        }
    }
}
