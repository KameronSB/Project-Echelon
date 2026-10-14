//! An opt-in logistics encounter over the unchanged Northern Italy V3 package.
//! Sources are authored abstractions, independent of the named victory point.

use ech_core::{MicroHexCoord, imported_map::ImportedMap};

use crate::{
    AdvanceRoutePlan, DEFAULT_PLANNING_HORIZON, EncounterRules, FactionId, RiverCrossingRules,
    RiverCrossings, SupplyConfig, SupplySource, SupplySourceId, TerritorialControl, UnitId,
    V3_PLAYABLE_TARGET, V3PlayableEncounter,
};

pub const V3_LOGISTICS_SCENARIO_ID: &str = "italy-v3-logistics-v1";
pub const V3_LOGISTICS_SCENARIO_VERSION: u32 = 1;
pub const V3_LOGISTICS_PLAYER_SOURCE: MicroHexCoord = MicroHexCoord::new(-2, -5);
pub const V3_LOGISTICS_OPPONENT_SOURCE: MicroHexCoord = MicroHexCoord::new(5, -4);

/// A 64-hour continuous hold inside an eight-day deadline leaves room for the
/// unchanged initial stock and hourly demand/refill cycles to affect decisions.
#[must_use]
pub const fn v3_logistics_rules() -> EncounterRules {
    EncounterRules {
        objective: V3_PLAYABLE_TARGET,
        hold_ticks: 256,
        deadline_ticks: 768,
    }
}

/// Only new scenario source output/range differ; every consumption, capacity,
/// rationing, source choice and canonical river weight remains Basic Supply v1.
#[must_use]
pub fn v3_logistics_supply_config() -> SupplyConfig {
    SupplyConfig::v1(vec![
        SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: V3_LOGISTICS_PLAYER_SOURCE,
            output_per_cycle: 64,
            range_cost: 24,
        },
        SupplySource {
            id: SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: V3_LOGISTICS_OPPONENT_SOURCE,
            output_per_cycle: 24,
            range_cost: 16,
        },
    ])
}

/// Construct fresh authority with the existing commander and operations. No
/// opening player command, forced outcome or runtime stock/position edit occurs.
pub fn build_v3_logistics_encounter(imported: &ImportedMap) -> Result<V3PlayableEncounter, String> {
    let crossings =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())?;
    let config = v3_logistics_supply_config();
    let mut encounter = crate::v3_playable::build_v3_playable_encounter_with_environment(
        imported,
        v3_logistics_rules(),
        Some((crossings, config.clone())),
    )?;
    for source in &config.sources {
        if encounter.state.control_at(source.location)
            != Some(TerritorialControl::Controlled(source.faction))
        {
            return Err(format!(
                "Logistics V3 source {} has no authored friendly control",
                source.id.value()
            ));
        }
    }
    // Prove the existing three local approaches with actual canonical river
    // travel enabled, and prove a legal player flanking route to the abstraction.
    let approaches = crate::playable_encounter::encounter_approaches(V3_PLAYABLE_TARGET)
        .ok_or("Logistics V3 approach overflow")?;
    for id in (2001..=2006).map(UnitId::new) {
        for target in approaches {
            if !matches!(
                crate::plan_advance_route(&encounter.state, id, target, DEFAULT_PLANNING_HORIZON),
                Ok(AdvanceRoutePlan::Found(_))
            ) {
                return Err(format!(
                    "Logistics V3 approach {target:?} is unreachable by {id}"
                ));
            }
        }
    }
    if !matches!(
        crate::plan_advance_route(
            &encounter.state,
            UnitId::new(1009),
            V3_LOGISTICS_OPPONENT_SOURCE,
            DEFAULT_PLANNING_HORIZON
        ),
        Ok(AdvanceRoutePlan::Found(_))
    ) {
        return Err(
            "Logistics V3 has no legal player flanking route to the opponent source".into(),
        );
    }
    encounter.state.enable_logistics_commander()?;
    Ok(encounter)
}
