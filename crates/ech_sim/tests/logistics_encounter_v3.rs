//! Explicit real-package checks: the existing V3 package is never substituted.
use std::path::PathBuf;

use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::{
    CommandResult, EncounterOutcome, FactionId, GameCommand, SupplyAccessReason,
    TerritorialControl, UnitId, V3_LOGISTICS_OPPONENT_SOURCE, V3_LOGISTICS_PLAYER_SOURCE,
    V3_PLAYABLE_TARGET, build_v3_logistics_encounter, v3_logistics_rules,
    v3_logistics_supply_config,
};

fn imported() -> ImportedMap {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../map-generation/output/northern-italy-v3");
    ImportedMap::load(&directory).expect("unchanged V3 package is required")
}

fn reinforce(state: &mut ech_sim::GameState, excluded: Option<u32>) {
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueGroupAreaAdvance {
                unit_ids: (1002..=1009)
                    .filter(|id| Some(*id) != excluded)
                    .map(UnitId::new)
                    .collect(),
                target: V3_PLAYABLE_TARGET,
                append: false,
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::GroupAreaAdvance(_)),
        "{result:?}"
    );
}

#[test]
fn logistics_encounter_source_budget_and_duration_allow_shortage_and_recovery() {
    let config = v3_logistics_supply_config();
    let rules = v3_logistics_rules();
    let isolated_stock_duration =
        u64::from(config.battalion_capacity / config.stationary_demand) * config.cycle_ticks;
    assert!(isolated_stock_duration < rules.hold_ticks);
    assert!(rules.hold_ticks < rules.deadline_ticks);
    let opponent = config
        .sources
        .iter()
        .find(|source| source.faction == FactionId::SideB)
        .unwrap();
    let stationary_demand = 9 * config.stationary_demand + config.headquarters_demand;
    let first_wave_demand =
        3 * config.engaged_demand + 6 * config.stationary_demand + config.headquarters_demand;
    assert!(
        opponent.output_per_cycle >= stationary_demand,
        "ordinary idle force can recover"
    );
    assert!(
        opponent.output_per_cycle < first_wave_demand,
        "connected combat wave faces finite output shortage"
    );
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn logistics_v3_fresh_restart_sources_routes_and_both_outcomes_are_ordinary() {
    let map = imported();
    let encounter = build_v3_logistics_encounter(&map).unwrap();
    assert_eq!(encounter.objective.name, "Piacenza");
    assert_eq!(encounter.focus, V3_PLAYABLE_TARGET);
    assert_eq!(encounter.state.units().len(), 20);
    assert!(encounter.state.river_crossings().enabled());
    let initial = encounter.state;
    assert_eq!(
        initial.unit_supply_status(UnitId::new(1001)).unwrap().stock,
        120
    );
    assert_eq!(
        initial
            .unit_supply_status(UnitId::new(1001))
            .unwrap()
            .reason,
        SupplyAccessReason::Pending
    );
    for (coordinate, faction) in [
        (V3_LOGISTICS_PLAYER_SOURCE, FactionId::SideA),
        (V3_LOGISTICS_OPPONENT_SOURCE, FactionId::SideB),
    ] {
        assert_eq!(
            initial.control_at(coordinate),
            Some(TerritorialControl::Controlled(faction))
        );
    }
    let mut idle = initial.clone();
    idle.advance_ticks(768);
    assert!(matches!(
        idle.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::AttackerVictory { .. })
    ));
    let mut defended = initial.clone();
    reinforce(&mut defended, None);
    defended.advance_ticks(768);
    assert!(matches!(
        defended.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::DefenderVictory { .. })
    ));
    assert_eq!(build_v3_logistics_encounter(&map).unwrap().state, initial);
    assert_eq!(idle.map(), initial.map());
    let terminal = idle.clone();
    idle.advance_ticks(50);
    assert_eq!(idle, terminal);
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn logistics_v3_player_legal_cutoff_restoration_retains_manual_orders() {
    let map = imported();
    let mut state = build_v3_logistics_encounter(&map).unwrap().state;
    reinforce(&mut state, Some(1004));
    let id = UnitId::new(1004);
    let away = MicroHexCoord::new(0, 20);
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ReplaceMovementPlan {
                unit_id: id,
                destination: away,
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
    let mut observed_cutoff = false;
    for _ in 0..380 {
        state.advance_one_tick();
        let supply = state.unit_supply_status(id).unwrap();
        if supply.stock <= 24 && supply.reason == SupplyAccessReason::NoConnection {
            observed_cutoff = true;
            assert_eq!(supply.last_refill, 0);
            break;
        }
    }
    assert!(
        observed_cutoff,
        "legal outbound movement must visibly consume stock without refill"
    );
    let cutoff_stock = state.unit_supply_status(id).unwrap().stock;
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ReplaceMovementPlan {
                unit_id: id,
                destination: V3_LOGISTICS_PLAYER_SOURCE,
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
    let mut restored = false;
    for _ in 0..380 {
        state.advance_one_tick();
        state.validate_combat_indexes().unwrap();
        let supply = state.unit_supply_status(id).unwrap();
        if supply.reason == SupplyAccessReason::Connected
            && supply.last_refill > 0
            && supply.stock > cutoff_stock
        {
            restored = true;
            assert!(supply.last_refill <= 8);
            break;
        }
    }
    assert!(
        restored,
        "stock must recover only after actual limited refill"
    );
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .participants
            .iter()
            .all(|id| id.value() >= 2001)
    );
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn logistics_v3_connected_shortage_and_player_source_capture_disable_production() {
    let map = imported();
    let mut state = build_v3_logistics_encounter(&map).unwrap().state;
    let mut shortage = false;
    for _ in 0..160 {
        state.advance_one_tick();
        shortage |= state
            .units()
            .filter(|unit| unit.faction() == FactionId::SideB)
            .filter_map(|unit| state.unit_supply_status(unit.id()))
            .any(|supply| {
                supply.reason == SupplyAccessReason::Connected
                    && supply.last_refill < supply.last_consumed
                    && supply.stock < supply.capacity
            });
    }
    assert!(
        shortage,
        "connected access must not promise a full demand refill"
    );
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(1009),
                destination: V3_LOGISTICS_OPPONENT_SOURCE,
                append: false,
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::DestinationIntentSet { .. }),
        "{result:?}"
    );
    state.advance_ticks(200);
    assert_eq!(
        state.control_at(V3_LOGISTICS_OPPONENT_SOURCE),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    let source = state
        .supply_sources_status()
        .find(|s| s.id.value() == 2)
        .unwrap();
    assert!(!source.active);
    assert_eq!(
        source.faction,
        FactionId::SideB,
        "capture grants no enemy production"
    );
}
