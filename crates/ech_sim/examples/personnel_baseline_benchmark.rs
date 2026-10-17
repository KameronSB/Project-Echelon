//! Same feature-off workload can be compiled against the exact pre-feature base.
#[path = "support/personnel_fixture.rs"]
mod personnel_fixture;

use serde_json::json;
use std::{fs, process::ExitCode, time::Instant};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon baseline: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut results = Vec::new();
    for count in [1_000, 10_000, 20_000] {
        let initial = personnel_fixture::fixture(count)?;
        for repeat in 0..3 {
            let mut state = initial.clone();
            let mut timings = Vec::new();
            for _ in 0..120 {
                let start = Instant::now();
                state.advance_one_tick();
                timings.push(start.elapsed().as_nanos());
            }
            timings.sort_unstable();
            results.push(json!({"units":count,"repeat":repeat,"ticks":120,
                "median_tick_ns":timings[60],"p95_tick_ns":timings[114],"max_tick_ns":timings[119],
                "authority_digest":ech_sim::FrozenSimulation::capture(&state).map_err(|e|e.to_string())?
                    .canonical_digest().map_err(|e|e.to_string())?}));
        }
    }
    let output = std::env::args().nth(1).ok_or("provide output JSON path")?;
    fs::write(output, serde_json::to_vec_pretty(&json!({"profile":if cfg!(debug_assertions){"debug"}else{"release"},
        "scope":"headless fixed ticks; 3 repeats x120 ticks; legal 9-battalion divisions plus own HQ; no rendering", "samples":results}))
        .map_err(|error|error.to_string())?).map_err(|error|error.to_string())?;
    Ok(())
}
