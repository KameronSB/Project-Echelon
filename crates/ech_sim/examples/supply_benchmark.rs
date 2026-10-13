//! Read-only assets, authored legal workloads, ordinary movement commands.
//! Timings are disposable observations and never game-rule inputs.
use std::{fs, path::PathBuf, process::ExitCode, time::Instant};

use ech_core::{
    Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass, imported_map::ImportedMap,
};
use ech_sim::{
    FactionId, FrozenSimulation, GameCommand, GameState, MovementProfile, RiverCrossingRules,
    RiverCrossings, SupplyConfig, SupplySource, SupplySourceId, TerritorialControl, Unit, UnitId,
    UnitRole, build_northern_italy_river_scenario, build_northern_italy_supply_scenario,
};
use serde_json::{Value, json};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon supply measurement: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let assets = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let output = std::env::args().nth(1).map_or_else(
        || PathBuf::from("target/basic-supply-v1/evidence/supply-measurements.json"),
        PathBuf::from,
    );
    let imported = ImportedMap::load(&assets)?;
    let crossings =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())?;
    let mut ordinary = build_northern_italy_supply_scenario(imported.map, crossings)?;
    let mut workloads = Vec::new();
    // Construct the paired supply-off workload independently, without changing
    // a session's execution policy or mutating its stock.
    let imported_off = ImportedMap::load(&assets)?;
    let crossings_off = RiverCrossings::from_imported(
        &imported_off.rivers,
        &imported_off.map,
        RiverCrossingRules::v1(),
    )?;
    let mut ordinary_off = build_northern_italy_river_scenario(imported_off.map, crossings_off)?;
    for state in [&mut ordinary, &mut ordinary_off] {
        let result = state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ReplaceMovementPlan {
                    unit_id: UnitId::new(1010),
                    destination: MicroHexCoord::new(0, 20),
                },
            )
            .map_err(|error| format!("{error:?}"))?;
        if !matches!(result, ech_sim::CommandResult::MovementPlanReplaced { .. }) {
            return Err(format!("ordinary benchmark movement rejected: {result:?}"));
        }
    }
    workloads.push(measure("ordinary-v3-off", ordinary_off, 600)?);
    workloads.push(measure("ordinary-v3-supply", ordinary, 600)?);
    workloads.push(measure("larger-legal-off", larger(false)?, 600)?);
    workloads.push(measure("larger-legal-supply", larger(true)?, 600)?);
    workloads.push(measure("empty-idle-off", idle(false)?, 20_000)?);
    workloads.push(measure("empty-idle-supply", idle(true)?, 20_000)?);
    let value = json!({
        "profile":if cfg!(debug_assertions) {"debug"} else {"release"},
        "conditions":"Windows x64, Rust 1.98.0; one headless worker; unpinned scheduling/frequency; player's separate game may be running. Run after Cargo/native probe work. Three repeats, timings are observations, never test limits.",
        "input_provenance":"authored synthetic setup and faction-authorised ordinary movement; no forced results, no native or OS input",
        "timing_scope":"advance_one_tick only; supply elapsed timer covers supply phase, not derived attack/recovery lookups. Capture/digests/output excluded. Empty idle is running tick overhead, not paused rendering.",
        "memory_scope":"conservative feature resident allocation estimate; allocator overhead estimated, imported assets/renderer excluded. External worker working set is whole-process, not feature delta.",
        "workloads":workloads,
    });
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        &output,
        serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "Project Echelon supply benchmark complete: {}",
        output.display()
    );
    Ok(())
}

fn measure(name: &str, initial: GameState, ticks: u64) -> Result<Value, String> {
    let mut samples = Vec::new();
    let mut previous: Option<(String, u64, u64, u64, u64)> = None;
    for repeat in 0..3 {
        let mut state = initial.clone();
        state.reset_work_diagnostics();
        state.reset_supply_work_diagnostics();
        let initial_stock: u64 = state
            .units()
            .filter_map(|u| state.unit_supply_status(u.id()))
            .map(|s| u64::from(s.stock))
            .sum();
        let mut tick_ns = Vec::new();
        for _ in 0..ticks {
            let start = Instant::now();
            state.advance_one_tick();
            tick_ns.push(start.elapsed().as_nanos());
        }
        let supply = state.supply_work_diagnostics();
        let work = state.work_diagnostics();
        let final_stock: u64 = state
            .units()
            .filter_map(|u| state.unit_supply_status(u.id()))
            .map(|s| u64::from(s.stock))
            .sum();
        if initial_stock + supply.delivered != final_stock + supply.consumed {
            return Err(format!("{name} stock conservation differs"));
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
        );
        if previous.as_ref().is_some_and(|value| *value != comparable) {
            return Err(format!("{name} repeated authority/work differs"));
        }
        previous = Some(comparable);
        tick_ns.sort_unstable();
        let median = tick_ns.get(tick_ns.len() / 2).ok_or("empty measurement")?;
        let p95 = tick_ns
            .get(tick_ns.len() * 95 / 100)
            .ok_or("empty measurement")?;
        samples.push(json!({
            "repeat":repeat,"median_tick_ns":median,
            "p95_tick_ns":p95,
            "total_tick_ns":tick_ns.iter().sum::<u128>(),
            "supply_phase_ns":supply.elapsed_nanoseconds,
            "visited_nodes":supply.visited_nodes,"field_rebuilds":supply.field_rebuilds,
            "cycle_unit_visits":supply.cycle_unit_visits,"cache_input_checks":supply.cache_input_checks,
            "cycles":supply.cycles,"delivered":supply.delivered,"consumed":supply.consumed,
            "pending_sources":supply.pending_sources,"budget_limited_sources":supply.budget_limited_sources,
            "estimated_supply_resident_bytes":supply.estimated_resident_bytes,
            "movement_searches":work.movement_searches,"movement_nodes":work.movement_nodes_visited,
            "initial_stock":initial_stock,"final_stock":final_stock,"authority_digest":digest,
        }));
    }
    Ok(
        json!({"case":name,"map_cells":initial.map().len(),"units":initial.units().count(),
        "sources":initial.supply_config().map_or(0,|c| c.sources.len()),
        "ticks":ticks,"samples":samples,"exact_repetition_and_conservation":true}),
    )
}

fn larger(enabled: bool) -> Result<GameState, String> {
    let mut map = MicroHexMap::new();
    let cells = MicroHexCoord::new(0, 0)
        .checked_within_radius(48)
        .ok_or("larger legal coordinate domain")?;
    for cell in cells {
        let terrain = match (cell.q() + cell.r()).rem_euclid(7) {
            0 => TerrainClass::Mountains,
            1 | 2 => TerrainClass::Hills,
            _ => TerrainClass::Plains,
        };
        map.insert(MicroHexTile::new(cell, terrain, Elevation::new(0), true))
            .map_err(|e| e.to_string())?;
    }
    let mut state = GameState::new(map);
    let coordinates: Vec<_> = state.map().iter().map(|tile| tile.coordinate()).collect();
    for &cell in &coordinates {
        let side = if cell.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(cell, TerritorialControl::Controlled(side))
            .map_err(|e| format!("{e:?}"))?;
    }
    // Uniform sampling across the full legal footprint, one physical unit per cell.
    for index in 0..1024 {
        let cell = *coordinates
            .get(index * coordinates.len() / 1024)
            .ok_or("larger measurement sampling domain")?;
        let side = if cell.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(index as u32 + 1),
                side,
                format!("measurement {index}"),
                cell,
                MovementProfile::ProvisionalGround,
                if index % 16 == 0 {
                    UnitRole::Headquarters
                } else {
                    UnitRole::Battalion
                },
            ))
            .map_err(|e| e.to_string())?;
    }
    if enabled {
        let locations = [
            (-24, 0),
            (-12, -12),
            (-12, 12),
            (-1, 0),
            (24, 0),
            (12, -12),
            (12, 12),
            (1, 0),
        ];
        let sources = locations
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
    }
    Ok(state)
}

fn idle(enabled: bool) -> Result<GameState, String> {
    let cell = MicroHexCoord::new(0, 0);
    let mut map = MicroHexMap::new();
    map.insert(MicroHexTile::new(
        cell,
        TerrainClass::Plains,
        Elevation::new(0),
        true,
    ))
    .map_err(|e| e.to_string())?;
    let mut state = GameState::new(map);
    state
        .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
        .map_err(|e| format!("{e:?}"))?;
    if enabled {
        state.enable_supply(SupplyConfig::v1(vec![SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: cell,
            output_per_cycle: 32,
            range_cost: 1,
        }]))?;
    }
    Ok(state)
}
