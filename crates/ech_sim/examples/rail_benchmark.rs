//! Release-only rail stress trace. Use tools/rail_profile.ps1 for process
//! memory observations and the paired native presentation workload.
#[path = "support/personnel_fixture.rs"]
mod personnel;
#[path = "support/rail_fixture.rs"]
mod rail;

use ech_sim::{FrozenSimulation, GameState};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Instant;

fn digest(state: &GameState) -> Result<String, String> {
    FrozenSimulation::capture(state)
        .and_then(|frozen| frozen.canonical_digest())
        .map_err(|e| e.to_string())
}

fn work(state: &GameState) -> Value {
    let route = state.rail_work();
    let ground = state.work_diagnostics();
    json!({
        "searches": route.searches, "cache_hits": route.cache_hits, "settled": route.settled,
        "ground_searches":ground.movement_searches, "ground_nodes":ground.movement_nodes_visited,
    })
}

/// Continue without issuing any more orders. A blocked trial is evidence too,
/// so retain real waits and example IDs at the cutoff instead of hiding them.
fn drain(state: &mut GameState) -> Result<Value, String> {
    let start = state.rail_transport_stats().active;
    let mut previous = start;
    let mut ticks = 0usize;
    let mut last_arrival = 0;
    let mut longest_gap = 0;
    let mut progress = Vec::new();
    let targets: Vec<_> = state
        .rail_transports()
        .map(|t| (t.unit_id, t.target))
        .collect();
    while previous > 0 && ticks < 2_000 {
        state.advance_one_tick();
        ticks += 1;
        let stats = state.rail_transport_stats();
        if stats.active > previous {
            return Err("rail roster grew without an order".into());
        }
        if stats.active < previous {
            longest_gap = longest_gap.max(ticks - last_arrival);
            last_arrival = ticks;
        }
        previous = stats.active;
        if ticks.is_multiple_of(100) || previous == 0 {
            progress.push(json!({"extra_ticks":ticks,"active":previous,"queued":stats.queued,"transit":stats.transit}));
        }
    }
    state
        .validate_combat_indexes()
        .map_err(|e| format!("{e:?}"))?;
    state
        .validate_movement_order_index()
        .map_err(|e| format!("{e:?}"))?;
    let mut waiting = BTreeMap::<String, usize>::new();
    let mut examples = Vec::new();
    for (id, target) in targets {
        let Some(unit) = state.unit(id) else {
            return Err(format!("lost passenger {id}"));
        };
        let at = unit.position();
        if unit.is_in_rail_transit() == state.occupants_at(at).contains(&id)
            || !state.has_player_order(id)
            || unit.strength() != unit.maximum_strength()
            || unit.organisation() != unit.maximum_organisation()
        {
            return Err(format!("invalid passenger after drain {unit:?}"));
        }
        if let Some(ticket) = state.rail_transport(id) {
            let reason = format!("{:?}/{:?}", ticket.phase, ticket.waiting);
            *waiting.entry(reason.clone()).or_default() += 1;
            if examples.len() < 12 {
                examples.push(json!({"id":id.value(),"last_ground":[at.q(),at.r()],
                    "target":[target.q(),target.r()],"status":reason}));
            }
        } else if !unit.is_on_map() || at.distance_to(target) > 7 {
            return Err(format!("unresolved arrival {id} at {at:?} for {target:?}"));
        }
    }
    Ok(json!({
        "active_start":start, "extra_ticks":ticks, "residual":previous,
        "last_arrival":last_arrival, "longest_gap":longest_gap.max(ticks-last_arrival),
        "waiting":waiting, "examples":examples, "progress":progress, "authority":digest(state)?,
    }))
}

fn main() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("use cargo run --release -p ech_sim --example rail_benchmark -- <count> clear|interrupted".into());
    }
    let mut args = std::env::args().skip(1);
    let count = match args.next().and_then(|n| n.parse::<usize>().ok()) {
        Some(n @ (1_000 | 5_000 | 10_000 | 20_000)) => n,
        _ => return Err("expected 1000, 5000, 10000 or 20000 physical units".into()),
    };
    let interrupted = match args.next().as_deref() {
        Some("clear") => false,
        Some("interrupted") => true,
        _ => return Err("expected clear or interrupted".into()),
    };
    let mut state = personnel::fixture(count)?;
    rail::install(&mut state)?;
    let start = digest(&state)?;
    // Match the first 600 frames of the native script, four running views.
    let mut idle_ns = Vec::with_capacity(240);
    for _ in 0..240 {
        let begin = Instant::now();
        state.advance_one_tick();
        idle_ns.push(begin.elapsed().as_nanos());
    }
    let begin = Instant::now();
    rail::dispatch(count, |actor, cmd| state.apply_faction_command(actor, cmd))?;
    let admission_ns = begin.elapsed().as_nanos();
    let admitted = state.rail_transport_stats().active;
    let initial_work = work(&state);
    if admitted != count * 4 / 5 {
        return Err(format!("unexpected active rail count {admitted}"));
    }
    let mut samples = Vec::with_capacity(rail::WINDOW);
    let mut concurrent = false;
    let mut congested = false;
    let mut control_ns = Vec::new();
    for step in 0..rail::WINDOW {
        if step == rail::CLOSE || step == rail::REOPEN {
            let begin = Instant::now();
            if interrupted {
                rail::switch(&mut state, step == rail::REOPEN)?;
            }
            if step == rail::CLOSE {
                rail::attack(count, |actor, cmd| state.apply_faction_command(actor, cmd))?;
            }
            control_ns.push(begin.elapsed().as_nanos());
        }
        // Keep counters, snapshots, validation and JSON work outside this stopwatch.
        let begin = Instant::now();
        state.advance_one_tick();
        let tick_ns = begin.elapsed().as_nanos();
        let stats = state.rail_transport_stats();
        let battles = state.combats().len();
        concurrent |= battles == count / 200 && stats.transit > 0;
        congested |= stats.queued > 0;
        samples.push(json!({
            "tick":state.clock().elapsed().value(), "tick_ns":tick_ns,
            "active":stats.active, "queued":stats.queued, "transit":stats.transit,
            "batches":stats.batches, "due":stats.due, "battles":battles,
            "marching":state.active_movement_order_ids().len(), "work":work(&state),
        }));
    }
    if !concurrent || !congested {
        return Err(format!(
            "missing stress condition, concurrent={concurrent}, congested={congested}"
        ));
    }
    state
        .validate_combat_indexes()
        .map_err(|e| format!("{e:?}"))?;
    state
        .validate_movement_order_index()
        .map_err(|e| format!("{e:?}"))?;
    let mut passengers = 0;
    let mut off_ground = 0;
    let mut arrived = 0;
    for unit in state
        .units()
        .filter(|u| (20..180).contains(&((u.id().value() - 1) % 200)))
    {
        passengers += 1;
        let present = state.occupants_at(unit.position()).contains(&unit.id());
        if unit.strength() != unit.maximum_strength()
            || unit.organisation() != unit.maximum_organisation()
            || unit.is_in_rail_transit() == present
        {
            return Err(format!("invalid passenger state {unit:?}"));
        }
        off_ground += usize::from(unit.is_in_rail_transit());
        if state.rail_transport(unit.id()).is_none() {
            if !present || !state.has_player_order(unit.id()) {
                return Err(format!("missing passenger or arrival hold {unit:?}"));
            }
            arrived += 1;
        }
    }
    if passengers != admitted || passengers != arrived + state.rail_transport_stats().active {
        return Err("passenger conservation failed".into());
    }
    // The native comparison ends here. Drain time is outside every sample.
    let end = digest(&state)?;
    let drain = drain(&mut state)?;
    println!(
        "{}",
        json!({
            "units": count, "interrupted":interrupted, "debug":cfg!(debug_assertions),
            "authority":[start,end], "drain":drain, "admitted":admitted, "admission_ns":admission_ns,
            "admission_work":initial_work, "control_ns":control_ns, "idle_ns":idle_ns, "samples":samples,
            "off_ground_end":off_ground, "arrived_end":arrived,
        })
    );
    Ok(())
}
