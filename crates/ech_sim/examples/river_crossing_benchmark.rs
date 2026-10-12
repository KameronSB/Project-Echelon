//! Indexed river cost and ordinary sandbox measurements. Assets are read only.
use ech_core::{MicroHexCoord, imported_map::ImportedMap, imported_rivers::RiverPresence};
use ech_sim::{
    FactionId, FrozenSimulation, RiverCrossingRules, RiverCrossings, RoutePlan, TravelTicks,
    UnitRole, build_northern_italy_river_scenario, build_northern_italy_scenario, plan_route,
};
use serde_json::{Value, json};
use std::{path::PathBuf, process::ExitCode, time::Instant};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon river measurement: {error}");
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
        || PathBuf::from("target/river-crossing-v1/river-measurements.json"),
        PathBuf::from,
    );
    let imported = ImportedMap::load(&assets)?;
    let start = Instant::now();
    let crossings =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())?;
    let build_ns = start.elapsed().as_nanos();
    let off = build_northern_italy_scenario(imported.map.clone())?;
    let on = build_northern_italy_river_scenario(imported.map.clone(), crossings.clone())?;
    let roster: Vec<_> = on.units().filter(|unit|unit.faction()==FactionId::SideA).map(|unit|json!({"id":unit.id().value(),"role":format!("{:?}",unit.role()),"label":unit.technical_label(),"position":[unit.position().q(),unit.position().r()]})).collect();
    let mut pairs = Vec::new();
    for (pair, _) in crossings.resolved_sides() {
        if pair.into_iter().any(|c| {
            imported
                .map
                .get(c)
                .is_none_or(|tile| !tile.is_traversable())
        }) {
            continue;
        }
        for destination in pair {
            for unit in on.units().filter(|unit| {
                unit.faction() == FactionId::SideA && unit.role() == UnitRole::Battalion
            }) {
                pairs.push((
                    unit.position().distance_to(destination),
                    unit.id(),
                    destination,
                ));
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    let witness = pairs.into_iter().take(128).find_map(|(_,unit,destination)| {
        let RoutePlan::Found(route) = plan_route(&on,unit,destination,TravelTicks::new(96)).ok()? else { return None; };
        let river_edges:Vec<_> = route.path().windows(2).filter(|pair|matches!(crossings.presence(pair[0],pair[1]),RiverPresence::Present { .. })).map(coordinates).collect();
        (!river_edges.is_empty()).then(||json!({"unit":unit.value(),"destination":coordinates(&[destination]),"path":coordinates(route.path()),"ticks":route.total_duration().value(),"river_edges":river_edges}))
    });
    let mut samples = Vec::new();
    for (name, initial) in [("river-off", off), ("river-on-v1", on)] {
        for repeat in 0..3 {
            let mut state = initial.clone();
            state.reset_work_diagnostics();
            let mut tick_ns = Vec::new();
            for _ in 0..600 {
                let start = Instant::now();
                state.advance_one_tick();
                tick_ns.push(start.elapsed().as_nanos());
            }
            tick_ns.sort_unstable();
            let work = state.work_diagnostics();
            samples.push(json!({"case":name,"repeat":repeat,"ticks":600,"median_tick_ns":tick_ns[300],"p95_tick_ns":tick_ns[570],"total_tick_ns":tick_ns.iter().sum::<u128>(),"movement_searches":work.movement_searches,"movement_nodes":work.movement_nodes_visited,"digest":FrozenSimulation::capture(&state).map_err(|e|e.to_string())?.canonical_digest().map_err(|e|e.to_string())?}));
        }
    }
    // Time the same bounded indexed query batch, separately from ticks.
    let edges: Vec<_> = crossings.resolved_sides().collect();
    let start = Instant::now();
    let mut checksum = 0u64;
    for _ in 0..1000 {
        for &(pair, _) in &edges {
            checksum += crossings.crossing_extra_ticks(pair[0], pair[1]).value();
        }
    }
    let lookup_ns = start.elapsed().as_nanos();
    let value = json!({"map_fingerprint":ech_sim::map_fingerprint(&imported.map),"river_fingerprint":crossings.fingerprint(),"rules":crossings.rules(),"map_cells":imported.map.len(),"resolved_sides":edges.len(),"unknown_sides":crossings.unresolved_sides(),"index_payload_bytes":crossings.indexed_payload_bytes(),"index_build_ns":build_ns,"indexed_lookup_count":edges.len()*1000,"indexed_lookup_total_ns":lookup_ns,"lookup_checksum":checksum,"friendly_roster":roster,"route_witness":witness,"samples":samples});
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        &output,
        serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?
    );
    Ok(())
}

fn coordinates(cells: &[MicroHexCoord]) -> Value {
    json!(cells.iter().map(|c| [c.q(), c.r()]).collect::<Vec<_>>())
}
