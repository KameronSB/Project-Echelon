//! Headless fixed-tick profile using the ordinary movement command and a legal
//! two-faction OOB. Four incoming units share each destination. All counts are
//! physical units, including the actual command HQs.
#[path = "support/personnel_fixture.rs"]
mod personnel_fixture;

use ech_core::MicroHexCoord;
use ech_sim::{CommandResult, FrozenSimulation, GameCommand, GameState, UnitId};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};

const TICKS: usize = 64;

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let units = args
        .next()
        .ok_or("provide physical unit count")?
        .to_string_lossy()
        .parse::<usize>()
        .map_err(|e| e.to_string())?;
    let output = PathBuf::from(args.next().ok_or("provide output JSON file")?);
    let repeats = args
        .next()
        .map_or(Ok(3), |value| value.to_string_lossy().parse::<usize>())
        .map_err(|e| e.to_string())?;
    if repeats == 0 {
        return Err("provide at least one repeat".into());
    }
    let initial = personnel_fixture::fixture(units)?;
    let destinations = initial
        .units()
        .map(|unit| {
            let from = unit.position();
            let column = (from.q().abs() - 1) / 4 * 4 + 2;
            (
                unit.id(),
                MicroHexCoord::new(column * from.q().signum(), from.r() + 1),
            )
        })
        .collect::<Vec<_>>();
    // Independent warmup and trace run, never included in the timed samples.
    let warm = run(initial.clone(), &destinations, true)?;
    let mut samples = Vec::with_capacity(repeats);
    for _ in 0..repeats {
        let trial = run(initial.clone(), &destinations, false)?;
        if trial.outcome != warm.outcome {
            return Err("repeated congestion authority or work differed".into());
        }
        samples.push(trial.timing);
    }
    let report = json!({
        "physical_units": units, "ticks": TICKS, "repeats": repeats,
        "warmups": 1, "outcome": warm.outcome, "authority_trace": warm.trace,
        "timing": samples,
    });
    std::fs::write(
        output,
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

struct Trial {
    timing: Value,
    outcome: Value,
    trace: Vec<String>,
}

fn run(
    mut state: GameState,
    destinations: &[(UnitId, MicroHexCoord)],
    trace_authority: bool,
) -> Result<Trial, String> {
    let before = state.work_diagnostics();
    let mut admission = Vec::with_capacity(destinations.len());
    for &(unit_id, destination) in destinations {
        let faction = state
            .unit(unit_id)
            .ok_or("missing physical unit")?
            .faction();
        let start = Instant::now();
        let result = state
            .apply_faction_command(
                faction,
                &GameCommand::ReplaceMovementPlan {
                    unit_id,
                    destination,
                },
            )
            .map_err(|e| format!("admission authority: {e:?}"))?;
        admission.push(start.elapsed().as_nanos());
        if !matches!(result, CommandResult::MovementPlanReplaced { .. }) {
            return Err(format!("move rejected for {unit_id:?}: {result:?}"));
        }
    }
    let planning = state.work_diagnostics().since(before);
    let initial_tick_work = state.work_diagnostics();
    let mut timings = Vec::with_capacity(TICKS);
    let mut active_timings = Vec::with_capacity(TICKS);
    let mut trace = Vec::new();
    let mut backlog = Vec::with_capacity(TICKS + 1);
    if trace_authority {
        trace.push(digest(&state)?);
    }
    let mut restored = None;
    for tick in 0..TICKS {
        let active = state.active_movement_order_ids().len();
        backlog.push(active);
        let start = Instant::now();
        state.advance_one_tick();
        let elapsed = start.elapsed().as_nanos();
        timings.push(elapsed);
        if active > 0 {
            active_timings.push(elapsed);
        }
        if trace_authority {
            trace.push(digest(&state)?);
            state
                .validate_movement_order_index()
                .map_err(|e| format!("movement index: {e:?}"))?;
            state
                .validate_combat_indexes()
                .map_err(|e| format!("combat index: {e:?}"))?;
            if let Some(replay) = &mut restored {
                let replay: &mut GameState = replay;
                replay.advance_one_tick();
                if *replay != state {
                    return Err(format!(
                        "checkpoint continuation differs on tick {}",
                        tick + 1
                    ));
                }
            } else if tick == 3 {
                restored = Some(
                    FrozenSimulation::capture(&state)
                        .and_then(|frozen| frozen.restore(state.map().clone()))
                        .map_err(|e| e.to_string())?,
                );
            }
        }
    }
    backlog.push(state.active_movement_order_ids().len());
    let work = state.work_diagnostics().since(initial_tick_work);
    let mut arrived = 0;
    for &(id, destination) in destinations {
        let unit = state.unit(id).ok_or("unit disappeared")?;
        if unit.position() == destination {
            arrived += 1;
        }
        if state.stack_load(unit.position()).value() > state.stack_capacity(unit.position()).value()
        {
            return Err(format!("illegal stack at {:?}", unit.position()));
        }
    }
    if arrived != destinations.len() || backlog.last() != Some(&0) {
        return Err(format!(
            "only {arrived}/{} arrived in {TICKS} ticks; backlog: {:?}",
            destinations.len(),
            backlog.last()
        ));
    }
    Ok(Trial {
        timing: json!({"admission_ns": statistics(admission), "tick_ns": statistics(timings), "active_tick_ns": statistics(active_timings)}),
        outcome: json!({"arrived": arrived, "backlog": backlog, "route_searches": planning.movement_searches, "route_nodes": planning.movement_nodes_visited,
            "tick_route_searches": work.movement_searches, "tick_route_nodes": work.movement_nodes_visited,
            "summary_units": work.command_summary_units, "summary_children": work.command_summary_children, "final_digest": digest(&state)?}),
        trace,
    })
}

fn digest(state: &GameState) -> Result<String, String> {
    FrozenSimulation::capture(state)
        .and_then(|frozen| frozen.canonical_digest())
        .map_err(|e| e.to_string())
}

fn statistics(mut values: Vec<u128>) -> Value {
    values.sort_unstable();
    let len = values.len();
    let quantile = |percent: usize| values.get((len * percent).div_ceil(100).saturating_sub(1));
    json!({"samples": len, "median": quantile(50), "p95": quantile(95), "p99": quantile(99), "maximum": values.last()})
}
