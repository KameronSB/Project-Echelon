//! Paired policy on/off measurements with identical Basic Supply v1 inputs.
//! Larger workload is authored legal Rust setup, never an imported-map change.
use std::{fs, path::PathBuf, process::ExitCode, time::Instant};

use ech_core::{
    Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass, imported_map::ImportedMap,
};
use ech_sim::{
    CommandResult, EncounterRules, FactionId, FrozenSimulation, GameCommand, GameState,
    LogisticsCommanderState, MovementProfile, SupplyConfig, SupplySource, SupplySourceId,
    SupplyState, Unit, UnitId, V3_LOGISTICS_OPPONENT_SOURCE, build_playable_encounter,
    build_v3_logistics_encounter,
};
use serde_json::{Value, json};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon logistics benchmark: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let output = std::env::args().nth(1).map_or_else(
        || PathBuf::from("target/logistics-encounter-v1/evidence/logistics-measurements.json"),
        PathBuf::from,
    );
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../map-generation/output/northern-italy-v3");
    let imported = ImportedMap::load(&assets)?;
    let ordinary = build_v3_logistics_encounter(&imported)?.state;
    let mut cut_source = ordinary.clone();
    let cutoff_command = GameCommand::IssueAdvanceTo {
        unit_id: UnitId::new(1009),
        destination: V3_LOGISTICS_OPPONENT_SOURCE,
        append: false,
    };
    let cutoff_result = cut_source
        .apply_faction_command(FactionId::SideA, &cutoff_command)
        .map_err(|e| format!("{e:?}"))?;
    if !matches!(cutoff_result, CommandResult::DestinationIntentSet { .. }) {
        return Err(format!(
            "ordinary source cutoff command rejected: {cutoff_result:?}"
        ));
    }
    let large = larger()?;
    let mut workloads = Vec::new();
    for (name, initial, ticks) in [
        ("ordinary-v3", ordinary, 768),
        ("ordinary-v3-player-cut-source", cut_source, 768),
        ("larger-legal", large, 1200),
    ] {
        let mut off = initial.clone();
        off.disable_logistics_commander()?;
        if off.supply_config() != initial.supply_config()
            || off.supply_state() != initial.supply_state()
            || off.units().cloned().collect::<Vec<_>>()
                != initial.units().cloned().collect::<Vec<_>>()
        {
            return Err("paired policy toggle changed supply inputs or physical units".into());
        }
        workloads.push(measure(&format!("{name}-policy-off"), &off, ticks)?);
        workloads.push(measure(&format!("{name}-policy-on"), &initial, ticks)?);
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&output, serde_json::to_vec_pretty(&json!({
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "input_provenance":"scenario-authored initial setup; cut-source pair has the same faction-validated A1009 advance to (5,-4) at tick zero; normal recurring commander commands; no stock/control/position/result injection after construction; no framework or OS input",
        "paired_inputs":"same initial physical units, controls, rivers, supply rules/sources/stock/demand; only opt-in logistics policy differs",
        "timing_scope":"advance_one_tick only; passive digests and output excluded; total encounter work includes existing commander execution; supply phase excludes attack/recovery lookups",
        "memory_scope":"external whole-worker peak includes loaded map; feature estimate includes supply ordered nodes, excludes transient allocations and renderer",
        "compiled_layout_bytes":{
            "game_state":std::mem::size_of::<GameState>(),
            "logistics_state":std::mem::size_of::<LogisticsCommanderState>(),
            "logistics_option":std::mem::size_of::<Option<LogisticsCommanderState>>(),
            "supply_state":std::mem::size_of::<SupplyState>(),
        },
        "workloads":workloads,
    })).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("Project Echelon logistics benchmark: {}", output.display());
    Ok(())
}

fn measure(name: &str, initial: &GameState, ticks: u64) -> Result<Value, String> {
    let mut samples = Vec::new();
    let mut previous = None;
    for repeat in 0..3 {
        let mut state = initial.clone();
        state.reset_work_diagnostics();
        state.reset_supply_work_diagnostics();
        state.reset_logistics_commander_work_diagnostics();
        let initial_stock: u64 = state
            .units()
            .filter_map(|u| state.unit_supply_status(u.id()))
            .map(|s| u64::from(s.stock))
            .sum();
        let mut elapsed = Vec::new();
        for _ in 0..ticks {
            if state.playable_encounter().is_some_and(|e| e.terminal()) {
                break;
            }
            let start = Instant::now();
            state.advance_one_tick();
            elapsed.push(start.elapsed().as_nanos());
        }
        state
            .validate_combat_indexes()
            .map_err(|e| format!("{e:?}"))?;
        let supply = state.supply_work_diagnostics();
        let work = state.work_diagnostics();
        let policy_work = state.logistics_commander_work_diagnostics();
        let final_stock: u64 = state
            .units()
            .filter_map(|u| state.unit_supply_status(u.id()))
            .map(|s| u64::from(s.stock))
            .sum();
        if initial_stock + supply.delivered != final_stock + supply.consumed {
            return Err(format!("{name} does not conserve stock"));
        }
        let digest = FrozenSimulation::capture(&state)
            .map_err(|e| e.to_string())?
            .canonical_digest()
            .map_err(|e| e.to_string())?;
        let comparable = (
            digest.clone(),
            supply.visited_nodes,
            supply.field_rebuilds,
            supply.delivered,
            supply.consumed,
            work.encounter_decisions,
            work.encounter_commands,
        );
        if previous.as_ref().is_some_and(|p| p != &comparable) {
            return Err(format!("{name} repeated authority/work differs"));
        }
        previous = Some(comparable);
        elapsed.sort_unstable();
        samples.push(json!({
            "repeat":repeat,"ticks_requested":ticks,"ticks_advanced":state.clock().elapsed().value(),
            "median_tick_ns":elapsed[elapsed.len()/2],"p95_tick_ns":elapsed[elapsed.len()*95/100],
            "total_tick_ns":elapsed.iter().sum::<u128>(),"supply_phase_ns":supply.elapsed_nanoseconds,
            "visited_nodes":supply.visited_nodes,"field_rebuilds":supply.field_rebuilds,
            "cache_input_checks":supply.cache_input_checks,"estimated_supply_resident_bytes":supply.estimated_resident_bytes,
            "movement_searches":work.movement_searches,"movement_nodes":work.movement_nodes_visited,
            "encounter_decisions":work.encounter_decisions,"encounter_commands":work.encounter_commands,
            "encounter_retained_orders":work.encounter_retained_orders,"encounter_candidates":work.encounter_candidates,
            "delivered":supply.delivered,"consumed":supply.consumed,"initial_stock":initial_stock,"final_stock":final_stock,
            "authority_digest":digest,"outcome":state.playable_encounter().map(|e| e.outcome),
            "logistics_observations":policy_work.observations,"logistics_candidate_cells":policy_work.candidate_cells,
            "logistics_decisions":policy_work.decisions,"logistics_commands":policy_work.command_requests,
            "logistics_resupply_routes":policy_work.resupply_routes,"logistics_retained_orders":policy_work.retained_orders,
            "logistics_route_nodes":policy_work.route_nodes,"logistics_decision_ns":policy_work.decision_nanoseconds,
            "logistics_observation_ns":policy_work.observation_nanoseconds,
            "estimated_logistics_resident_bytes":policy_work.estimated_resident_bytes,
        }));
    }
    Ok(json!({"name":name,"samples":samples}))
}

fn larger() -> Result<GameState, String> {
    let mut map = MicroHexMap::new();
    for coordinate in MicroHexCoord::new(0, 0)
        .checked_within_radius(48)
        .ok_or("radius overflow")?
    {
        let terrain = match coordinate.q().abs_diff(coordinate.r()) % 9 {
            0 => TerrainClass::Mountains,
            1..=2 => TerrainClass::Hills,
            _ => TerrainClass::Plains,
        };
        map.insert(MicroHexTile::new(
            coordinate,
            terrain,
            Elevation::new(0),
            true,
        ))
        .map_err(|e| format!("{e:?}"))?;
    }
    let mut state = build_playable_encounter(
        map,
        EncounterRules {
            hold_ticks: 400,
            deadline_ticks: 1200,
            ..EncounterRules::default()
        },
    )?
    .state;
    // Preserve all ordinary encounter participants. Extra independent physical
    // consumers occupy distinct legal cells well outside objective intelligence.
    let occupied: std::collections::BTreeSet<_> = state.units().map(|u| u.position()).collect();
    let coordinates: Vec<_> = state
        .map()
        .iter()
        .map(|t| t.coordinate())
        .filter(|c| !occupied.contains(c) && c.distance_to(EncounterRules::default().objective) > 8)
        .collect();
    let side_a = coordinates.iter().copied().filter(|c| c.q() <= 0).take(502);
    let side_b = coordinates.iter().copied().filter(|c| c.q() > 0).take(502);
    for (index, coordinate) in side_a.chain(side_b).enumerate() {
        let faction = if coordinate.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .insert_unit(Unit::new(
                UnitId::new(100_000 + index as u32),
                faction,
                "Logistics workload consumer",
                coordinate,
                MovementProfile::ProvisionalGround,
            ))
            .map_err(|e| e.to_string())?;
    }
    let sources: Vec<_> = [
        (-20, -10),
        (-20, 0),
        (-20, 10),
        (-10, 20),
        (10, -20),
        (20, -10),
        (20, 0),
        (20, 10),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (q, r))| SupplySource {
        id: SupplySourceId::new(index as u32 + 1),
        faction: if q <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        },
        location: MicroHexCoord::new(q, r),
        output_per_cycle: 128,
        range_cost: 60,
    })
    .collect();
    state.enable_supply(SupplyConfig::v1(sources))?;
    state.enable_logistics_commander()?;
    Ok(state)
}
