//! Comparable headless measurements on the existing immutable V3 package.
//! Injected ordinary commands are explicit; no positions or outcomes are forced.
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use ech_core::imported_map::ImportedMap;
use ech_sim::{
    CombatStatus, CommandResult, FactionId, FrontLineObjectiveCommandResult,
    FrontLineObjectiveMode, FrontLineObjectiveRequest, FrontLineObjectiveSpec, FrozenSimulation,
    GameCommand, GameState, SaveMetadata, SimulationWorkDiagnostics, V3_PLAYABLE_CAPTURE_TARGET,
    V3PlayableEncounter, build_v3_playable_encounter, decode_save, encode_save, map_fingerprint,
    v3_playable_rules,
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug)]
enum Case {
    Uncommanded,
    Hold,
    CaptureAndHold,
}
impl Case {
    const ALL: [Self; 3] = [Self::Uncommanded, Self::Hold, Self::CaptureAndHold];
    fn name(self) -> &'static str {
        match self {
            Self::Uncommanded => "uncommanded",
            Self::Hold => "hold",
            Self::CaptureAndHold => "capture-and-hold",
        }
    }
}

struct Options {
    assets: PathBuf,
    output: PathBuf,
    ticks: u64,
    repeats: usize,
}
impl Options {
    fn read() -> Result<Self, String> {
        let mut options = Self {
            assets: std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
                || {
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../map-generation/output/northern-italy-v3")
                },
                PathBuf::from,
            ),
            output: PathBuf::from("target/v3-playable-integration-v1/benchmark"),
            ticks: 600,
            repeats: 3,
        };
        for argument in std::env::args().skip(1) {
            if let Some(value) = argument.strip_prefix("--assets=") {
                options.assets = value.into();
            } else if let Some(value) = argument.strip_prefix("--output=") {
                options.output = value.into();
            } else if let Some(value) = argument.strip_prefix("--ticks=") {
                options.ticks = value.parse().map_err(|_| "invalid --ticks")?;
            } else if let Some(value) = argument.strip_prefix("--repeats=") {
                options.repeats = value.parse().map_err(|_| "invalid --repeats")?;
            } else {
                return Err(format!("unknown option: {argument}"));
            }
        }
        if !(1..=10_000).contains(&options.ticks) || !(2..=20).contains(&options.repeats) {
            return Err("--ticks must be 1..10000 and --repeats must be 2..20".into());
        }
        Ok(options)
    }
}

struct Run {
    state: GameState,
    trace: Vec<String>,
    work: SimulationWorkDiagnostics,
    summary: Value,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon V3 playable benchmark: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let options = Options::read()?;
    fs::create_dir_all(&options.output).map_err(|error| error.to_string())?;
    // Unmeasured first load warms ordinary filesystem caches. No source assets
    // are written, generated, downloaded or substituted.
    let imported = ImportedMap::load(&options.assets)?;
    let content_fingerprint = benchmark_content_fingerprint(&options.assets)?;
    let mut loading = Vec::new();
    for _ in 0..options.repeats {
        let start = Instant::now();
        let loaded = ImportedMap::load(&options.assets)?;
        loading.push(start.elapsed().as_nanos());
        if map_fingerprint(&loaded.map) != map_fingerprint(&imported.map) {
            return Err("immutable map changed between loads".into());
        }
    }
    let mut cases = Vec::new();
    for case in Case::ALL {
        let mut baseline: Option<Run> = None;
        let mut summaries = Vec::new();
        for _ in 0..options.repeats {
            let start = Instant::now();
            let encounter = build_v3_playable_encounter(&imported, v3_playable_rules())?;
            let build_ns = start.elapsed().as_nanos();
            let measured = measure_case(encounter, case, &options, &content_fingerprint)?;
            if let Some(previous) = &baseline
                && (measured.state != previous.state
                    || measured.trace != previous.trace
                    || measured.work != previous.work)
            {
                return Err(format!("{} repeated authority/work differs", case.name()));
            }
            summaries.push(json!({"build_ns":build_ns,"sample":measured.summary}));
            baseline = Some(measured);
        }
        if let Some(baseline) = &baseline {
            write_json(
                &options
                    .output
                    .join(format!("{}-authority-digests.json", case.name())),
                &json!({"tick_zero_includes_injected_player_command":true,"canonical_authority_digest_by_tick":baseline.trace}),
            )?;
        }
        cases.push(json!({"case":case.name(),"repeated_authority_and_work_equal":true,"samples":summaries}));
    }
    write_json(
        &options.output.join("summary.json"),
        &json!({
            "profile":if cfg!(debug_assertions) { "debug" } else { "release" },
            "map_cells":imported.map.len(),"map_version":3,"repeats":options.repeats,
            "benchmark_content_fingerprint":content_fingerprint,
            "ticks_per_sample":options.ticks,"loading_ns":statistics(&loading),
            "input_provenance":"injected faction-authorised GameCommand via ordinary objective preview/admission; no native or manual gestures",
            "timing_scope":"disk-hot ImportedMap::load; construction; advance_one_tick only. Passive canonical trace, validation, save codec, output and observation are excluded from tick timing",
            "memory_scope":"sample this whole worker externally; authority_bytes/save_bytes are encoding sizes, not resident memory",
            "rendering":"none; no frame/GPU measurement",
            "cases":cases,
        }),
    )?;
    println!(
        "Project Echelon V3 playable benchmark: 3 cases x {} repetitions x {} ticks, exact repeat authority/work and restart; {}",
        options.repeats,
        options.ticks,
        options.output.display()
    );
    Ok(())
}

fn measure_case(
    mut encounter: V3PlayableEncounter,
    case: Case,
    options: &Options,
    content_fingerprint: &str,
) -> Result<Run, String> {
    let initial = encounter.state.clone();
    let work_before = initial.work_diagnostics();
    let command = issue_objective(&mut encounter, case)?;
    let mut trace = Vec::new();
    let mut ticks_ns = Vec::new();
    let mut ongoing_ticks_ns = Vec::new();
    let mut terminal_ticks_ns = Vec::new();
    let mut maximum_tick_movement_searches = 0;
    let mut maximum_tick_movement_nodes = 0;
    let mut first_combat = None;
    let mut first_movement = None;
    let mut checkpoint = None;
    for tick in 0..=options.ticks {
        let state = &encounter.state;
        state
            .validate_combat_indexes()
            .map_err(|error| format!("combat index: {error:?}"))?;
        state
            .validate_movement_order_index()
            .map_err(|error| format!("movement index: {error:?}"))?;
        state
            .validate_destination_intent_index()
            .map_err(|error| format!("destination index: {error:?}"))?;
        if state
            .combats()
            .any(|combat| combat.status() == CombatStatus::Active)
        {
            first_combat.get_or_insert(tick);
        }
        if state.orders().any(|order| order.active_route().is_some()) {
            first_movement.get_or_insert(tick);
        }
        let before_read = state.work_diagnostics();
        let frozen = FrozenSimulation::capture(state).map_err(|error| error.to_string())?;
        trace.push(
            frozen
                .canonical_digest()
                .map_err(|error| error.to_string())?,
        );
        if state.work_diagnostics() != before_read {
            return Err("passive canonical diagnostic ran simulation work".into());
        }
        if tick == 20.min(options.ticks) {
            checkpoint = Some(measure_save(state, &frozen, content_fingerprint)?);
        }
        if tick == options.ticks {
            break;
        }
        let terminal = state
            .playable_encounter()
            .is_some_and(|encounter| encounter.terminal());
        let tick_work_before = state.work_diagnostics();
        let start = Instant::now();
        encounter.state.advance_one_tick();
        let elapsed = start.elapsed().as_nanos();
        ticks_ns.push(elapsed);
        if terminal {
            terminal_ticks_ns.push(elapsed);
        } else {
            ongoing_ticks_ns.push(elapsed);
        }
        let tick_work = encounter.state.work_diagnostics().since(tick_work_before);
        maximum_tick_movement_searches =
            maximum_tick_movement_searches.max(tick_work.movement_searches);
        maximum_tick_movement_nodes =
            maximum_tick_movement_nodes.max(tick_work.movement_nodes_visited);
    }
    let restart =
        build_v3_playable_encounter(&ImportedMap::load(&options.assets)?, v3_playable_rules())?;
    if restart.state != initial {
        return Err("fresh constructor differs from exact initial authority".into());
    }
    let work = encounter.state.work_diagnostics().since(work_before);
    let summary = json!({
        "command":command,"units":encounter.state.units().count(),"tick_ns":statistics(&ticks_ns),
        "ongoing_tick_ns":statistics(&ongoing_ticks_ns),"terminal_tick_ns":statistics(&terminal_ticks_ns),
        "maximum_tick_movement_searches":maximum_tick_movement_searches,"maximum_tick_movement_nodes":maximum_tick_movement_nodes,
        "first_combat_tick":first_combat,"first_movement_tick":first_movement,"checkpoint":checkpoint,
        "terminal":encounter.state.playable_encounter().map(|state| state.outcome),
        "objective":encounter.state.objective_for_source(encounter.player_source),
        "work":work_json(work),"exact_restart":true,
    });
    Ok(Run {
        state: encounter.state,
        trace,
        work,
        summary,
    })
}

fn issue_objective(encounter: &mut V3PlayableEncounter, case: Case) -> Result<Value, String> {
    let mode = match case {
        Case::Uncommanded => return Ok(Value::Null),
        Case::Hold => FrontLineObjectiveMode::Hold,
        Case::CaptureAndHold => FrontLineObjectiveMode::CaptureAndHold,
    };
    let preview = encounter
        .state
        .preview_frontline_objective(FrontLineObjectiveRequest {
            issuing_faction: FactionId::SideA,
            source: encounter.player_source,
            execution_source: None,
            objective: FrontLineObjectiveSpec {
                target: match case {
                    Case::CaptureAndHold => V3_PLAYABLE_CAPTURE_TARGET,
                    Case::Hold | Case::Uncommanded => v3_playable_rules().objective,
                },
                mode,
                minimum_holders: 1,
                secure_ticks: 0,
            },
            relocation_handoffs: Vec::new(),
            offensive_handoff: None,
        })
        .map_err(|error| format!("{} preview: {error}", case.name()))?;
    let command = GameCommand::SetFrontLineObjective {
        preview: Box::new(preview),
    };
    let result = encounter
        .state
        .apply_faction_command(FactionId::SideA, &command)
        .map_err(|error| format!("objective authority: {error:?}"))?;
    if !matches!(
        result,
        CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated { .. })
    ) {
        return Err(format!("{} admission: {result:?}", case.name()));
    }
    Ok(json!({"command":command,"result":result}))
}

fn measure_save(
    state: &GameState,
    frozen: &FrozenSimulation,
    content_fingerprint: &str,
) -> Result<Value, String> {
    let metadata = SaveMetadata {
        name: "V3 Benchmark".into(),
        scenario: ech_sim::V3_PLAYABLE_SCENARIO_ID.into(),
        map_fingerprint: map_fingerprint(state.map()),
        // This local codec measurement writes no app-loadable file. Its content
        // hash covers the actual immutable files under a benchmark-only domain.
        content_fingerprint: content_fingerprint.into(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let start = Instant::now();
    let copied = FrozenSimulation::capture(state).map_err(|error| error.to_string())?;
    let snapshot_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let bytes = encode_save(&metadata, &copied).map_err(|error| error.to_string())?;
    let encode_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let (restored_metadata, saved) = decode_save(&bytes).map_err(|error| error.to_string())?;
    let decode_ns = start.elapsed().as_nanos();
    let map = state.map().clone();
    let start = Instant::now();
    let mut restored = saved.restore(map).map_err(|error| error.to_string())?;
    let restore_ns = start.elapsed().as_nanos();
    if restored != *state || restored_metadata != metadata {
        return Err("codec roundtrip differs from checkpoint authority".into());
    }
    let mut uninterrupted = state.clone();
    for _ in 0..32 {
        uninterrupted.advance_one_tick();
        restored.advance_one_tick();
        if uninterrupted != restored {
            return Err(
                "restored checkpoint continuation differs from uninterrupted authority".into(),
            );
        }
    }
    Ok(
        json!({"tick":state.clock().elapsed(),"snapshot_ns":snapshot_ns,"encode_ns":encode_ns,
        "decode_ns":decode_ns,"restore_ns":restore_ns,"save_bytes":bytes.len(),
        "authority_bytes":frozen.canonical_bytes().map_err(|error| error.to_string())?.len(),"exact_roundtrip":true,
        "same_input_continuation_ticks":32,"same_input_continuation_exact":true}),
    )
}

fn benchmark_content_fingerprint(directory: &Path) -> Result<String, String> {
    let mut hash = blake3::Hasher::new();
    hash.update(b"ech-v3-playable-benchmark-content-v1\0");
    for name in [
        "northern_italy.echmap",
        "northern_italy_metadata.json",
        "northern_italy_macrohexes.geojson",
        "macro_membership.json",
        "terrain_catalogue.json",
        "terrain_rules_used.json",
        "candidate-data.json",
        "candidate-places.json",
        "urban-observations.json",
        "candidate-rivers.json",
    ] {
        let bytes = fs::read(directory.join(name)).map_err(|error| format!("{name}: {error}"))?;
        hash.update(&(name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
    }
    Ok(hash.finalize().to_hex().to_string())
}

fn work_json(work: SimulationWorkDiagnostics) -> Value {
    json!({"movement_searches":work.movement_searches,"movement_nodes_visited":work.movement_nodes_visited,
        "front_line_routes":work.front_line_routes,"headquarters_routes":work.headquarters_routes,
        "offensive_path_requests":work.offensive_path_requests,"defensive_routes":work.defensive_routes,
        "encounter_decisions":work.encounter_decisions,"encounter_candidates":work.encounter_candidates,
        "encounter_commands":work.encounter_commands,"encounter_retained_orders":work.encounter_retained_orders,
        "objective_hold_reconsiderations":work.objective_hold_reconsiderations,
        "objective_capture_reconsiderations":work.objective_capture_reconsiderations})
}

fn statistics(values: &[u128]) -> Value {
    let mut ordered = values.to_vec();
    ordered.sort_unstable();
    let median = ordered
        .get(ordered.len().saturating_sub(1) / 2)
        .zip(ordered.get(ordered.len() / 2))
        .map_or(0.0, |(lo, hi)| (*lo as f64 + *hi as f64) / 2.0);
    json!({"samples":ordered.len(),"median":median,
        "p95":ordered.get((ordered.len()*95).div_ceil(100).saturating_sub(1)).copied().unwrap_or(0),
        "maximum":ordered.last().copied().unwrap_or(0)})
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}
