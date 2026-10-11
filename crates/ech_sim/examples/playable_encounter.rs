//! Comparable ordinary-command runs of the playable Northern Italy V2 encounter.
//! Timings cover authoritative ticks only; observations and file writes follow.
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use ech_core::{MicroHexCoord, MicroHexMap, imported_map::ImportedMap};
use ech_sim::{
    CommandResult, EncounterRules, FactionId, GameCommand, GameState, SimulationWorkDiagnostics,
    TerritorialControl, UnitId, UnitRole, build_playable_encounter,
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Case {
    Baseline,
    Reinforced,
    Fortified,
}

impl Case {
    const ALL: [Self; 2] = [Self::Baseline, Self::Reinforced];

    const fn slug(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Reinforced => "reinforced",
            Self::Fortified => "fortified",
        }
    }
}

struct Options {
    map: PathBuf,
    output: PathBuf,
    ticks: u64,
    cases: Vec<Case>,
}

impl Options {
    fn read() -> Result<Self, String> {
        let mut options = Self {
            map: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
            output: PathBuf::from("target/playable-opponent/authoritative"),
            ticks: 600,
            cases: Case::ALL.to_vec(),
        };
        for argument in std::env::args().skip(1) {
            if let Some(value) = argument.strip_prefix("--map=") {
                options.map = PathBuf::from(value);
            } else if let Some(value) = argument.strip_prefix("--output=") {
                options.output = PathBuf::from(value);
            } else if let Some(value) = argument.strip_prefix("--ticks=") {
                options.ticks = value.parse().map_err(|_| "invalid --ticks")?;
                if !(1..=10_000).contains(&options.ticks) {
                    return Err("--ticks must be between 1 and 10000".into());
                }
            } else if let Some(value) = argument.strip_prefix("--case=") {
                options.cases = match value {
                    "all" => Case::ALL.to_vec(),
                    "baseline" => vec![Case::Baseline],
                    "reinforced" => vec![Case::Reinforced],
                    "fortified" => vec![Case::Fortified],
                    _ => return Err("--case must be all, baseline, reinforced or fortified".into()),
                };
            } else {
                return Err(format!("unknown argument: {argument}"));
            }
        }
        Ok(options)
    }
}

struct Run {
    state: GameState,
    snapshots: Vec<Value>,
    work_deltas: Vec<Value>,
    summary: Value,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon playable encounter: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let options = Options::read()?;
    let imported = ImportedMap::load(&options.map)?;
    if imported.metadata["compiler_id"] != "northern-italy-map-v2" {
        return Err("runner requires the checked-in Northern Italy V2 map".into());
    }
    fs::create_dir_all(&options.output).map_err(|error| error.to_string())?;
    let mut reports = Vec::new();
    let mut comparison_runs = Vec::new();
    for case in options.cases.iter().copied() {
        let mut first = run_case(&imported.map, case, &options, false)?;
        let repeat = run_case(&imported.map, case, &options, true)?;
        if first.snapshots != repeat.snapshots
            || first.work_deltas != repeat.work_deltas
            || first.state != repeat.state
        {
            return Err(format!("{} fixed-input repetition diverged", case.slug()));
        }
        first.summary["repeated_trace_and_final_state_equal"] = json!(true);
        first.summary["repeated_work_deltas_equal"] = json!(true);
        write_json(
            &options.output.join(format!("{}-summary.json", case.slug())),
            &first.summary,
        )?;
        eprintln!(
            "Project Echelon {}: tick {}; outcome {}; repeated trace/state equal; fresh restart equal",
            case.slug(),
            first.state.clock().elapsed(),
            first.summary["outcome"]
        );
        reports.push(first.summary.clone());
        comparison_runs.push((case, first));
    }
    let adaptation = compare_cases(&comparison_runs);
    if options.cases.len() == 2
        && options.ticks >= EncounterRules::default().deadline_ticks
        && adaptation["first_changed_observation_and_decision"].is_null()
    {
        return Err("reinforcement produced no later observed change of commander intent".into());
    }
    write_json(
        &options.output.join("comparison.json"),
        &json!({
            "map": options.map,
            "map_version": 2,
            "player_side": "SideA",
            "input_provenance": "headless ordinary faction-authorised commands; not native UI or OS gestures",
            "timing_scope": "advance_one_tick only; passive reads, index validation, external player commands and writing excluded; commander commands within ticks included",
            "work_scope": "ordinary ticks and the declared player command; map construction excluded",
            "runs": reports,
            "adaptation": adaptation,
        }),
    )
}

fn run_case(map: &MicroHexMap, case: Case, options: &Options, repeat: bool) -> Result<Run, String> {
    let built = build_playable_encounter(map.clone(), EncounterRules::default())?;
    let initial = built.state.clone();
    let objective = built.focus;
    let mut state = built.state;
    let suffix = if repeat { "-repeat" } else { "" };
    let file = File::create(
        options
            .output
            .join(format!("{}{suffix}.jsonl", case.slug())),
    )
    .map_err(|error| error.to_string())?;
    let mut writer = BufWriter::new(file);
    let mut snapshots = Vec::new();
    let mut work_deltas = Vec::new();
    let mut timing = Vec::new();
    let mut player_action = None;
    let mut first_contact = None;
    let mut first_capture = None;
    let starting_work = state.work_diagnostics();
    let mut last_work = starting_work;
    let mut tick_us = 0;
    loop {
        let tick = state.clock().elapsed().value();
        if case == Case::Reinforced && tick == 8 {
            player_action = Some(reinforce(&mut state, objective, 1002..=1004)?);
        } else if case == Case::Fortified && tick == 0 {
            player_action = Some(reinforce(&mut state, objective, 1002..=1009)?);
        }
        state
            .validate_combat_indexes()
            .map_err(|error| format!("combat index at tick {tick}: {error:?}"))?;
        state
            .validate_movement_order_index()
            .map_err(|error| format!("movement index at tick {tick}: {error:?}"))?;
        state
            .validate_destination_intent_index()
            .map_err(|error| format!("destination index at tick {tick}: {error:?}"))?;
        if state.combats().len() > 0 {
            first_contact.get_or_insert(tick);
        }
        if state.control_at(objective) == Some(TerritorialControl::Controlled(FactionId::SideB))
            && state.occupants_at(objective).iter().any(|id| {
                state.unit(*id).is_some_and(|unit| {
                    unit.faction() == FactionId::SideB && unit.role() == UnitRole::Battalion
                })
            })
        {
            first_capture.get_or_insert(tick);
        }
        let work = state.work_diagnostics();
        let snapshot = snapshot(&state, objective)?;
        if state.work_diagnostics() != work {
            return Err("passive trace reads unexpectedly ran planning work".into());
        }
        let terminal = !snapshot["encounter"]["outcome"].is_null();
        let row = json!({
            "tick_us": tick_us,
            "work_delta": work_json(work.since(last_work)),
            "snapshot": snapshot,
        });
        serde_json::to_writer(&mut writer, &row).map_err(|error| error.to_string())?;
        writeln!(writer).map_err(|error| error.to_string())?;
        snapshots.push(row["snapshot"].clone());
        work_deltas.push(row["work_delta"].clone());
        last_work = work;
        if terminal || tick >= options.ticks {
            break;
        }
        let started = Instant::now();
        state.advance_one_tick();
        tick_us = started.elapsed().as_micros();
        timing.push(tick_us);
        if state.clock().elapsed().value() == tick {
            return Err("clock stopped without an observed terminal state".into());
        }
    }
    writer.flush().map_err(|error| error.to_string())?;
    if state.map() != map {
        return Err("encounter changed loaded map data".into());
    }
    let restarted = build_playable_encounter(map.clone(), EncounterRules::default())?;
    if restarted.state != initial {
        return Err("fresh restart does not match exact initial authoritative state".into());
    }
    let encounter =
        serde_json::to_value(state.playable_encounter()).map_err(|error| error.to_string())?;
    timing.sort_unstable();
    let percentile = |numerator: usize| {
        timing
            .get((timing.len() * numerator).div_ceil(100).saturating_sub(1))
            .copied()
            .unwrap_or(0)
    };
    let median = timing
        .get(timing.len().saturating_sub(1) / 2)
        .zip(timing.get(timing.len() / 2))
        .map_or(0.0, |(low, high)| (*low as f64 + *high as f64) / 2.0);
    let max_commands_per_decision = encounter["commander"]["decisions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|decision| decision["commands"].as_array().map(Vec::len))
        .max()
        .unwrap_or(0);
    let summary = json!({
        "case": case.slug(),
        "tick": state.clock().elapsed(),
        "outcome": encounter["outcome"],
        "first_contact_tick": first_contact,
        "first_capture_tick": first_capture,
        "player_action": player_action,
        "tick_us_median": median,
        "tick_us_p95": percentile(95),
        "tick_us_max": timing.last().copied().unwrap_or(0),
        "work": work_json(state.work_diagnostics().since(starting_work)),
        "max_commands_per_decision": max_commands_per_decision,
        "encounter": encounter,
        "map_unchanged": true,
        "combat_movement_destination_indexes_valid_each_tick": true,
        "fresh_restart_exact_authoritative_initial_state": true,
    });
    Ok(Run {
        state,
        snapshots,
        work_deltas,
        summary,
    })
}

fn reinforce(
    state: &mut GameState,
    objective: MicroHexCoord,
    ids: std::ops::RangeInclusive<u32>,
) -> Result<Value, String> {
    let unit_ids = ids.map(UnitId::new).collect::<Vec<_>>();
    let expected = unit_ids.len();
    let command = GameCommand::IssueGroupAreaAdvance {
        unit_ids,
        target: objective,
        append: false,
    };
    let result = state
        .apply_faction_command(FactionId::SideA, &command)
        .map_err(|error| format!("player reinforcement authority: {error:?}"))?;
    let CommandResult::GroupAreaAdvance(group) = &result else {
        return Err(format!(
            "reinforcement did not admit ordinary advance: {result:?}"
        ));
    };
    if group.assigned.len() != expected || !group.unassigned.is_empty() {
        return Err(format!(
            "reinforcement must admit all {expected} units: {result:?}"
        ));
    }
    Ok(json!({
        "tick": state.clock().elapsed(),
        "command": command,
        "result": result,
    }))
}

fn snapshot(state: &GameState, objective: MicroHexCoord) -> Result<Value, String> {
    let encounter = state
        .playable_encounter()
        .ok_or("playable encounter state missing")?;
    Ok(json!({
        "tick": state.clock().elapsed(),
        "encounter": encounter,
        "objective_control": state.control_at(objective),
        "objective_occupants": state.occupants_at(objective),
        "units": state.units().map(|unit| json!({
            "id": unit.id(),
            "faction": unit.faction(),
            "role": unit.role(),
            "position": unit.position(),
            "strength": unit.strength(),
            "organisation": unit.organisation(),
            "disposition": unit.disposition(),
        })).collect::<Vec<_>>(),
        "orders": state.orders().collect::<Vec<_>>(),
        "destination_intents": state.destination_intents().collect::<Vec<_>>(),
        "combats": state.combats().collect::<Vec<_>>(),
    }))
}

fn work_json(work: SimulationWorkDiagnostics) -> Value {
    json!({
        "encounter_observations": work.encounter_observations,
        "encounter_decisions": work.encounter_decisions,
        "encounter_candidates": work.encounter_candidates,
        "encounter_commands": work.encounter_commands,
        "encounter_retained_orders": work.encounter_retained_orders,
        "movement_searches": work.movement_searches,
        "movement_nodes_visited": work.movement_nodes_visited,
        "offensive_plans_reconsidered": work.offensive_plans_reconsidered,
        "offensive_candidate_groups": work.offensive_candidate_groups,
        "offensive_path_requests": work.offensive_path_requests,
        "offensive_intent_writes": work.offensive_intent_writes,
        "offensive_identical_intents_avoided": work.offensive_identical_intents_avoided,
        "defensive_reconsiderations": work.defensive_reconsiderations,
        "defensive_routes": work.defensive_routes,
        "front_line_routes": work.front_line_routes,
        "headquarters_routes": work.headquarters_routes,
    })
}

fn compare_cases(runs: &[(Case, Run)]) -> Value {
    let baseline = runs.iter().find(|(case, _)| *case == Case::Baseline);
    let reinforced = runs.iter().find(|(case, _)| *case == Case::Reinforced);
    match (baseline, reinforced) {
        (Some((_, baseline)), Some((_, reinforced))) => {
            let first_changed_encounter = baseline
                .snapshots
                .iter()
                .zip(&reinforced.snapshots)
                .find(|(left, right)| left["encounter"] != right["encounter"])
                .map(|(left, right)| {
                    json!({
                        "tick": left["tick"],
                        "baseline": left["encounter"],
                        "reinforced": right["encounter"],
                    })
                });
            let first_changed_decision = baseline
                .snapshots
                .iter()
                .zip(&reinforced.snapshots)
                .filter(|(left, _)| left["tick"].as_u64().is_some_and(|tick| tick > 8))
                .find_map(|(left, right)| {
                    let comparison_tick = left["tick"].clone();
                    let left = left["encounter"]["commander"]["decisions"]
                        .as_array()?
                        .last()?;
                    let right = right["encounter"]["commander"]["decisions"]
                        .as_array()?
                        .last()?;
                    (left["intent"] != right["intent"]
                        && left["observation"] != right["observation"])
                        .then(|| {
                            json!({
                                "comparison_tick": comparison_tick,
                                "baseline_last_decision": left,
                                "reinforced_last_decision": right,
                            })
                        })
                });
            json!({
                "player_action": reinforced.summary["player_action"],
                "first_changed_encounter": first_changed_encounter,
                "first_changed_observation_and_decision": first_changed_decision,
                "baseline_final_encounter": baseline.summary["encounter"],
                "reinforced_final_encounter": reinforced.summary["encounter"],
            })
        }
        _ => Value::Null,
    }
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let file = File::create(path).map_err(|error| error.to_string())?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, value).map_err(|error| error.to_string())?;
    writeln!(writer).map_err(|error| error.to_string())
}
