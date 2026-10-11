//! Normal-command objective comparisons on the unchanged checked-in V2 map.
//! Every scenario has the same forces and Side B opening Hold command.
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use ech_core::imported_map::ImportedMap;
use ech_sim::{
    CommandResult, FactionId, FrontLineObjectiveCommandResult, FrontLineObjectiveMode,
    FrontLineObjectiveRequest, FrontLineObjectiveSpec, FrontLineObjectiveStatus, GameCommand,
    GameState, ObjectiveEncounter, SimulationWorkDiagnostics, build_objective_encounter,
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Case {
    None,
    Hold,
    Capture,
}
impl Case {
    const ALL: [Self; 3] = [Self::None, Self::Hold, Self::Capture];
    fn slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Hold => "hold",
            Self::Capture => "capture",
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
        let mut result = Self {
            map: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
            output: PathBuf::from("target/objective-frontline/authoritative"),
            ticks: 600,
            cases: Case::ALL.to_vec(),
        };
        for argument in std::env::args().skip(1) {
            if let Some(value) = argument.strip_prefix("--map=") {
                result.map = PathBuf::from(value);
            } else if let Some(value) = argument.strip_prefix("--output=") {
                result.output = PathBuf::from(value);
            } else if let Some(value) = argument.strip_prefix("--ticks=") {
                result.ticks = value.parse().map_err(|_| "invalid --ticks")?;
                if !(1..=10_000).contains(&result.ticks) {
                    return Err("--ticks must be 1..10000".into());
                }
            } else if let Some(value) = argument.strip_prefix("--case=") {
                result.cases = match value {
                    "all" => Case::ALL.to_vec(),
                    "none" => vec![Case::None],
                    "hold" => vec![Case::Hold],
                    "capture" => vec![Case::Capture],
                    _ => return Err("--case must be all, none, hold or capture".into()),
                };
            } else {
                return Err(format!("unknown argument: {argument}"));
            }
        }
        Ok(result)
    }
}
struct Run {
    state: GameState,
    trace: Vec<Value>,
    summary: Value,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon frontline objectives: {error}");
            ExitCode::FAILURE
        }
    }
}
fn run() -> Result<(), String> {
    let options = Options::read()?;
    let imported = ImportedMap::load(&options.map)?;
    if imported.metadata["compiler_id"] != "northern-italy-map-v2" {
        return Err("requires the checked-in Northern Italy V2 map".into());
    }
    fs::create_dir_all(&options.output).map_err(|error| error.to_string())?;
    let mut runs = Vec::new();
    for case in options.cases.iter().copied() {
        let initial = build_objective_encounter(imported.map.clone())?;
        let first = run_case(initial, case, &options, false)?;
        let repeat = run_case(
            build_objective_encounter(imported.map.clone())?,
            case,
            &options,
            true,
        )?;
        if first.state != repeat.state || first.trace != repeat.trace {
            return Err(format!("{} repeat trace/state/work differs", case.slug()));
        }
        write_json(
            &options.output.join(format!("{}-summary.json", case.slug())),
            &first.summary,
        )?;
        eprintln!(
            "Project Echelon {}: contact {}; capture {}; secured {}; final {}; repeated trace/state/work equal; restart equal",
            case.slug(),
            first.summary["first_contact_tick"],
            first.summary["first_capture_tick"],
            first.summary["first_secured_tick"],
            first.summary["objective_status"]
        );
        runs.push((case, first));
    }
    let comparison = match (
        runs.iter().find(|(case, _)| *case == Case::None),
        runs.iter().find(|(case, _)| *case == Case::Hold),
    ) {
        (Some((_, baseline)), Some((_, directed))) => {
            let changed=baseline.state.units().filter_map(|unit|directed.state.unit(unit.id()).and_then(|other|
                (unit.position()!=other.position()).then(||json!({"unit":unit.id(),"no_objective":unit.position(),"hold_objective":other.position()})))).collect::<Vec<_>>();
            json!({"changed_physical_positions":changed,"no_objective_holders":baseline.summary["friendly_target"]["eligible_holders"],"hold_objective_holders":directed.summary["friendly_target"]["eligible_holders"]})
        }
        _ => Value::Null,
    };
    write_json(
        &options.output.join("comparison.json"),
        &json!({
            "map":options.map,"map_version":2,"player_side":"SideA",
            "input_provenance":"headless ordinary preview and faction-authorised commands, not native UI/OS gestures",
            "timing_scope":"advance_one_tick only; admission/observation/index validation/writing excluded",
            "work_scope":"after identical scenario construction; player admission and ordinary ticks included",
            "hold_comparison":comparison,"cases":runs.iter().map(|(_,run)|&run.summary).collect::<Vec<_>>()
        }),
    )
}

fn run_case(
    mut demo: ObjectiveEncounter,
    case: Case,
    options: &Options,
    repeat: bool,
) -> Result<Run, String> {
    let initial = demo.state.clone();
    let initial_oob = initial.oob().definition().clone();
    let work_before = demo.state.work_diagnostics();
    let player_command = if case == Case::None {
        Value::Null
    } else {
        let mode = if case == Case::Hold {
            FrontLineObjectiveMode::Hold
        } else {
            FrontLineObjectiveMode::CaptureAndHold
        };
        let target = if case == Case::Hold {
            demo.hold_target
        } else {
            demo.capture_target
        };
        let preview = demo
            .state
            .preview_frontline_objective(FrontLineObjectiveRequest {
                issuing_faction: FactionId::SideA,
                source: demo.player_source,
                execution_source: None,
                objective: FrontLineObjectiveSpec {
                    target,
                    mode,
                    minimum_holders: 1,
                    secure_ticks: 0,
                },
                relocation_handoffs: Vec::new(),
                offensive_handoff: None,
            })
            .map_err(|error| format!("{} preview: {error}", case.slug()))?;
        let command = GameCommand::SetFrontLineObjective {
            preview: Box::new(preview),
        };
        let result = demo
            .state
            .apply_faction_command(FactionId::SideA, &command)
            .map_err(|error| format!("authority: {error:?}"))?;
        if !matches!(
            result,
            CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated { .. })
        ) {
            return Err(format!("{} rejected: {result:?}", case.slug()));
        }
        json!({"tick":0,"command":command,"result":result})
    };
    let suffix = if repeat { "-repeat" } else { "" };
    let mut writer = BufWriter::new(
        File::create(
            options
                .output
                .join(format!("{}{suffix}.jsonl", case.slug())),
        )
        .map_err(|error| error.to_string())?,
    );
    let mut trace = Vec::new();
    let mut timing = Vec::new();
    let mut first_contact = None;
    let mut first_capture = None;
    let mut first_secured = None;
    let mut tick_us = 0;
    let mut previous_work = work_before;
    for tick in 0..=options.ticks {
        demo.state
            .validate_combat_indexes()
            .map_err(|error| format!("combat: {error:?}"))?;
        demo.state
            .validate_movement_order_index()
            .map_err(|error| format!("movement: {error:?}"))?;
        demo.state
            .validate_destination_intent_index()
            .map_err(|error| format!("destination: {error:?}"))?;
        if demo.state.active_combat_at(demo.capture_target).is_some() {
            first_contact.get_or_insert(tick);
        }
        if demo
            .state
            .observe_objective_cell(FactionId::SideA, demo.capture_target)
            .is_held()
        {
            first_capture.get_or_insert(tick);
        }
        if demo
            .state
            .objective_for_source(demo.player_source)
            .is_some_and(|objective| objective.status == FrontLineObjectiveStatus::Secured)
        {
            first_secured.get_or_insert(tick);
        }
        let work = demo.state.work_diagnostics();
        let observation = snapshot(&demo);
        if work != demo.state.work_diagnostics() {
            return Err("passive observation ran planning work".into());
        }
        let deterministic =
            json!({"observation":observation,"work_delta":work_json(work.since(previous_work))});
        serde_json::to_writer(
            &mut writer,
            &json!({"tick_us":tick_us,"deterministic":deterministic}),
        )
        .map_err(|error| error.to_string())?;
        writeln!(writer).map_err(|error| error.to_string())?;
        trace.push(deterministic);
        previous_work = work;
        if tick == options.ticks {
            break;
        }
        let start = Instant::now();
        demo.state.advance_one_tick();
        tick_us = start.elapsed().as_micros();
        timing.push(tick_us);
    }
    writer.flush().map_err(|error| error.to_string())?;
    if demo.state.map() != initial.map() || demo.state.oob().definition() != &initial_oob {
        return Err("objective execution changed map/OOB data".into());
    }
    let restart = build_objective_encounter(initial.map().clone())?;
    if restart.state != initial {
        return Err("fresh restart differs from exact original authority".into());
    }
    timing.sort_unstable();
    let median = timing
        .get(timing.len().saturating_sub(1) / 2)
        .zip(timing.get(timing.len() / 2))
        .map_or(0.0, |(lo, hi)| (*lo as f64 + *hi as f64) / 2.0);
    let p95 = timing
        .get((timing.len() * 95).div_ceil(100).saturating_sub(1))
        .copied()
        .unwrap_or(0);
    let final_observation = snapshot(&demo);
    let summary = json!({"case":case.slug(),"ticks":options.ticks,"player_command":player_command,
        "opponent_commands":demo.opponent_opening_commands,"opponent_results":demo.opponent_opening_results,
        "first_contact_tick":first_contact,"first_capture_tick":first_capture,"first_secured_tick":first_secured,
        "ticks_after_secured":first_secured.map(|tick|options.ticks.saturating_sub(tick)),
        "objective_status":demo.state.objective_for_source(demo.player_source).map(|objective|objective.status),
        "objective":demo.state.objective_for_source(demo.player_source),
        "friendly_target":final_observation["friendly_target"],"hostile_target":final_observation["hostile_target"],
        "physical_frontage":final_observation["physical_frontage"],"tick_us_median":median,"tick_us_p95":p95,
        "tick_us_max":timing.last().copied().unwrap_or(0),"work":work_json(demo.state.work_diagnostics().since(work_before)),
        "map_and_oob_unchanged":true,"fresh_restart_exact":true,"repeated_trace_state_work_equal":true});
    Ok(Run {
        state: demo.state,
        trace,
        summary,
    })
}

fn snapshot(demo: &ObjectiveEncounter) -> Value {
    let state = &demo.state;
    let physical=state.physical_frontage_observation(demo.player_source).map(|physical|json!({
        "resolved":physical.resolved,"required":physical.required(),"occupied":physical.occupied(),"incoming":physical.incoming(),"empty":physical.empty(),
        "positions":physical.positions.iter().map(|position|json!({"coordinate":position.coordinate,"primary":position.primary,"incoming":position.incoming,"reason":format!("{:?}",position.reason)})).collect::<Vec<_>>()
    }));
    let offensive = state
        .objective_for_source(demo.player_source)
        .and_then(|objective| objective.offensive_plan)
        .and_then(|id| state.offensive_plan(id));
    json!({"tick":state.clock().elapsed(),"player_objective":state.objective_for_source(demo.player_source),
        "opponent_objective":state.objective_for_source(demo.opponent_source),"offensive":offensive,
        "friendly_target":state.observe_objective_cell(FactionId::SideA,demo.hold_target),
        "hostile_target":state.observe_objective_cell(FactionId::SideA,demo.capture_target),
        "physical_frontage":physical,"coverage":state.frontage_coverage_observation(demo.player_source),
        "units":state.units().map(|unit|json!({"id":unit.id(),"faction":unit.faction(),"role":unit.role(),"position":unit.position(),"strength":unit.strength(),"organisation":unit.organisation(),"disposition":unit.disposition()})).collect::<Vec<_>>(),
        "orders":state.orders().collect::<Vec<_>>(),"destination_intents":state.destination_intents().collect::<Vec<_>>(),"combats":state.combats().collect::<Vec<_>>()})
}
fn work_json(work: SimulationWorkDiagnostics) -> Value {
    json!({
    "objective_hold_reconsiderations":work.objective_hold_reconsiderations,"objective_hold_candidates":work.objective_hold_candidates,
    "objective_hold_commands":work.objective_hold_commands,"objective_hold_retained":work.objective_hold_retained,
    "objective_capture_reconsiderations":work.objective_capture_reconsiderations,
    "movement_searches":work.movement_searches,"movement_nodes_visited":work.movement_nodes_visited,
    "defensive_reconsiderations":work.defensive_reconsiderations,"defensive_routes":work.defensive_routes,"front_line_routes":work.front_line_routes,
    "offensive_plans_reconsidered":work.offensive_plans_reconsidered,"offensive_participants_reconsidered":work.offensive_participants_reconsidered,
    "offensive_local_targets":work.offensive_local_targets,"offensive_candidate_groups":work.offensive_candidate_groups,
    "offensive_path_requests":work.offensive_path_requests,"offensive_intent_writes":work.offensive_intent_writes,
    "offensive_identical_intents_avoided":work.offensive_identical_intents_avoided,"offensive_inputs_unchanged":work.offensive_inputs_unchanged,
    "offensive_route_proposals_reused":work.offensive_route_proposals_reused,
    "headquarters_routes":work.headquarters_routes})
}
fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let mut writer = BufWriter::new(File::create(path).map_err(|error| error.to_string())?);
    serde_json::to_writer_pretty(&mut writer, value).map_err(|error| error.to_string())?;
    writeln!(writer).map_err(|error| error.to_string())
}
