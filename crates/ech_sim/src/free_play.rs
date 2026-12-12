//! Free Play composes the ordinary Italy roster and versioned simulation policies.
mod intelligence_demo;
use crate::{GameState, RiverCrossingRules, RiverCrossings, SupplyConfig};
use ech_core::MicroHexMap;
pub use intelligence_demo::*;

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
    crate::countries::sandbox_country_fingerprint(b"ech-italy-free-play-v1\0", COUNTRY_SETUP)
}

/// Fresh country-owned formations on the caller's validated V3 river environment.
/// Player orders and scripted encounters are both absent at tick zero.
pub fn build_northern_italy_free_play(
    map: MicroHexMap,
    crossings: RiverCrossings,
) -> Result<GameState, String> {
    if crossings.rules() != Some(RiverCrossingRules::v1()) {
        return Err("Northern Italy Free Play requires canonical V3 river crossing rules".into());
    }
    let mut state = GameState::new(map);
    state.set_river_crossings(crossings)?;
    crate::scenario::deploy_northern_italy_roster(&mut state)?;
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
        game.advance_ticks(3);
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
            COUNTRY_SAVE_FORMAT_VERSION
        );
        let (saved_meta, snapshot) = decode_save(&bytes).unwrap();
        assert_eq!(saved_meta, meta);
        let mut restored = snapshot
            .restore_with_supply_environment(map, crossings, free_play_supply_config())
            .unwrap();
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
    fn free_play_v3_opening_roster_has_three_days_of_connected_peacetime_supply() {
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
        game.advance_ticks(3 * 96);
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
            let national = game.country(country).unwrap();
            assert_eq!(national.national_supply, 32000 - 3 * 24 * 73);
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
