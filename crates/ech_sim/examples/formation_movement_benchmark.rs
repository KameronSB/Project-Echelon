//! Paired headless workload for coordinated formation movement.
//! Runs production preview, faction admission and fixed ticks with a legal OOB.
use std::{fs, path::PathBuf, process::ExitCode, time::Instant};

use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    CommandResult, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    FrozenSimulation, GameState, HexDirection, MovementProfile, OobStructuralPolicy,
    OrderOfBattleDefinition, RelocationCommandResult, RelocationPlanId, RelocationPlanningWork,
    RelocationRequest, RelocationStatus, SaveMetadata, TerritorialControl, Unit, UnitId, UnitRole,
    decode_save, encode_save, map_fingerprint,
};
use serde_json::{Value, json};

#[path = "support/formation_movement_routing.rs"]
mod routing;

const SCALES: [u32; 5] = [1, 10, 50, 100, 200];
const CHECKPOINT_TICK: u64 = 24;
const MEMBERS_PER_DIVISION: u32 = 10;

struct Options {
    divisions: Vec<u32>,
    repeats: usize,
    ticks: u64,
    output: PathBuf,
    exact: bool,
    write_checkpoint: Option<PathBuf>,
    read_checkpoint: Option<PathBuf>,
}

impl Options {
    fn read() -> Result<Self, String> {
        let mut options = Self {
            divisions: SCALES.to_vec(),
            repeats: 3,
            ticks: 280,
            output: "target/formation-movement-v1/benchmark.json".into(),
            exact: false,
            write_checkpoint: None,
            read_checkpoint: None,
        };
        for argument in std::env::args().skip(1) {
            if let Some(value) = argument.strip_prefix("--divisions=") {
                let count = value.parse().map_err(|_| "invalid --divisions")?;
                if !SCALES.contains(&count) {
                    return Err("divisions must be 1, 10, 50, 100 or 200".into());
                }
                options.divisions = vec![count];
            } else if let Some(value) = argument.strip_prefix("--repeats=") {
                options.repeats = value.parse().map_err(|_| "invalid --repeats")?;
            } else if let Some(value) = argument.strip_prefix("--ticks=") {
                options.ticks = value.parse().map_err(|_| "invalid --ticks")?;
            } else if let Some(value) = argument.strip_prefix("--output=") {
                options.output = value.into();
            } else if let Some(value) = argument.strip_prefix("--write-checkpoint=") {
                options.write_checkpoint = Some(value.into());
            } else if let Some(value) = argument.strip_prefix("--read-checkpoint=") {
                options.read_checkpoint = Some(value.into());
            } else if argument == "--exact" {
                options.exact = true;
            } else {
                return Err(format!("unknown option: {argument}"));
            }
        }
        if !(1..=20).contains(&options.repeats) || !(120..=1200).contains(&options.ticks) {
            return Err("use 1..20 repeats and 120..1200 ticks".into());
        }
        if (options.read_checkpoint.is_some() || options.write_checkpoint.is_some())
            && options.divisions.len() != 1
        {
            return Err("choose one division count when specifying a checkpoint path".into());
        }
        Ok(options)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon formation movement benchmark: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let options = Options::read()?;
    let mut cases = Vec::new();
    for &count in &options.divisions {
        let (initial, requests) = fixture(count)?;
        let signature = map_fingerprint(initial.map());
        let warm = measure(initial.clone(), &requests, &options)?;
        let mut timings = Vec::new();
        for _ in 0..options.repeats {
            let trial = measure(initial.clone(), &requests, &options)?;
            if trial.outcome != warm.outcome || trial.state != warm.state {
                return Err(format!("{count} Divisions repeated authority/work differs"));
            }
            timings.push(trial.timing);
        }
        let checkpoint = verify_restart(initial.clone(), &requests, &options, &warm.state)?;
        cases.push(json!({
            "divisions":count, "members":initial.units().len(), "map_cells":initial.map().len(),
            "map_fingerprint":signature, "outcome":warm.outcome, "timing":timings,
            "restart":checkpoint, "exact_repeated_authority_and_work":true
        }));
        println!("Project Echelon formation movement benchmark: {count} Divisions verified");
    }
    if let Some(parent) = options
        .output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(message)?;
    }
    let report = json!({
        "profile":if cfg!(debug_assertions) { "debug" } else { "release" },
        "route_mode":if options.exact { "exact relocation" } else { "shared march" },
        "ticks":options.ticks, "timed_repeats":options.repeats, "unmeasured_warmups":1,
        "scopes":"explicit production preview, faction admission, and advance_one_tick measured separately; scenario setup, evidence collection, rendering and save handling excluded",
        "memory_scope":"canonical state and codec lengths are exact; sample process resident peak externally",
        "fixture":"fixed 24-hex march through alternating obstruction and rough-terrain lanes; two factions at scales above one, with nine Battalions and one actual HQ per Division",
        "cases":cases
    });
    fs::write(
        &options.output,
        serde_json::to_vec_pretty(&report).map_err(message)?,
    )
    .map_err(message)
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn fixture(divisions: u32) -> Result<(GameState, Vec<RelocationRequest>), String> {
    let mut map = MicroHexMap::new();
    let mut cells = Vec::new();
    let mut formations = Vec::new();
    let mut units = Vec::new();
    let mut requests = Vec::new();
    for group in 0..divisions {
        let faction = if group % 2 == 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        let slot = (group / 2) as i32;
        let q = (8 + (slot % 10) * 12) * if faction == FactionId::SideA { -1 } else { 1 };
        let r = (slot / 10) * 40;
        for dq in -5i32..=5 {
            for dr in -4..=34 {
                let position = MicroHexCoord::new(q + dq, r + dr);
                let traversable = slot % 2 == 0 || dr != 12 || (1..=2).contains(&dq);
                let terrain = if (11..=15).contains(&dr) {
                    TerrainClass::Hills
                } else {
                    TerrainClass::Plains
                };
                map.insert(MicroHexTile::new(
                    position,
                    terrain,
                    Elevation::new(if terrain == TerrainClass::Hills {
                        100
                    } else {
                        0
                    }),
                    traversable,
                ))
                .map_err(message)?;
                cells.push((position, faction));
            }
        }
        let base = group * 20 + 1;
        let division = FormationId::new(base);
        let hq = UnitId::new(group * MEMBERS_PER_DIVISION + 10);
        formations.push(
            FormationRecord::new(
                division,
                FormationKind::Division,
                faction,
                format!("Division {group}"),
                None,
                group as u16,
                None,
                Some(hq),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        units.push(Unit::new_with_role(
            hq,
            faction,
            "Division HQ",
            MicroHexCoord::new(q, r + 1),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ));
        for cohort in 0..3 {
            let regiment = FormationId::new(base + 1 + cohort * 4);
            formations.push(FormationRecord::new(
                regiment,
                FormationKind::Regiment,
                faction,
                "Regiment",
                Some(division),
                cohort as u16,
                None,
                None,
                true,
            ));
            for member in 0..3 {
                let id = UnitId::new(group * MEMBERS_PER_DIVISION + 1 + cohort * 3 + member);
                formations.push(FormationRecord::new(
                    FormationId::new(regiment.value() + 1 + member),
                    FormationKind::BattalionFormation,
                    faction,
                    "Battalion",
                    Some(regiment),
                    member as u16,
                    Some(id),
                    None,
                    true,
                ));
                units.push(Unit::new(
                    id,
                    faction,
                    "Battalion",
                    MicroHexCoord::new(q + cohort as i32 - 1, r + member as i32 - 2),
                    MovementProfile::ProvisionalGround,
                ));
            }
        }
        requests.push(RelocationRequest {
            issuing_faction: faction,
            formation: division,
            hq_destination: MicroHexCoord::new(q, r + 25),
            facing: HexDirection::SouthEast,
        });
    }
    let mut state = GameState::new(map);
    for (position, faction) in cells {
        state
            .set_control(position, TerritorialControl::Controlled(faction))
            .map_err(|error| format!("control {position:?}: {error:?}"))?;
    }
    for unit in units {
        state.insert_unit(unit).map_err(message)?;
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(message)?;
    Ok((state, requests))
}

struct Planning {
    preview_ns: Vec<u128>,
    admission_ns: Vec<u128>,
    work: Vec<RelocationPlanningWork>,
    routing: RoutingWork,
    ids: Vec<RelocationPlanId>,
}

#[derive(serde::Serialize, Default)]
struct RoutingWork {
    shared_searches: usize,
    shared_nodes: usize,
    shared_routes: usize,
    local_searches: usize,
    local_nodes: usize,
    fallback_searches: usize,
    fallback_nodes: usize,
    inbound_orders_examined: usize,
}

impl RoutingWork {
    fn add(&mut self, work: Self) {
        self.shared_searches += work.shared_searches;
        self.shared_nodes += work.shared_nodes;
        self.shared_routes += work.shared_routes;
        self.local_searches += work.local_searches;
        self.local_nodes += work.local_nodes;
        self.fallback_searches += work.fallback_searches;
        self.fallback_nodes += work.fallback_nodes;
        self.inbound_orders_examined += work.inbound_orders_examined;
    }
}

fn issue(
    state: &mut GameState,
    requests: &[RelocationRequest],
    exact: bool,
) -> Result<Planning, String> {
    let mut planning = Planning {
        preview_ns: Vec::new(),
        admission_ns: Vec::new(),
        work: Vec::new(),
        routing: RoutingWork::default(),
        ids: Vec::new(),
    };
    for request in requests {
        let started = Instant::now();
        let (command, routing_work) = routing::review(state, *request, exact)
            .map_err(|error| format!("preview {:?}: {error:?}", request.formation))?;
        planning.preview_ns.push(started.elapsed().as_nanos());
        planning.routing.add(routing_work);
        let started = Instant::now();
        let result = state
            .apply_faction_command(request.issuing_faction, &command)
            .map_err(|error| format!("command authority: {error:?}"))?;
        planning.admission_ns.push(started.elapsed().as_nanos());
        let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
            result
        else {
            return Err(format!("admission {:?}: {result:?}", request.formation));
        };
        let plan = state
            .relocation_plan(plan_id)
            .ok_or("missing admitted plan")?;
        planning.work.push(plan.preview.work);
        planning.ids.push(plan_id);
    }
    Ok(planning)
}

struct Trial {
    state: GameState,
    timing: Value,
    outcome: Value,
}

fn measure(
    mut state: GameState,
    requests: &[RelocationRequest],
    options: &Options,
) -> Result<Trial, String> {
    let ticks = options.ticks;
    let planning = issue(&mut state, requests, options.exact)?;
    let mut ticks_ns = Vec::new();
    let mut active_ticks_ns = Vec::new();
    let mut maximum_backlog = 0;
    let mut first_idle_tick = None;
    let tick_work_before = state.work_diagnostics();
    for tick in 0..ticks {
        let backlog = state.active_movement_order_ids().len();
        maximum_backlog = maximum_backlog.max(backlog);
        let started = Instant::now();
        state.advance_one_tick();
        let elapsed = started.elapsed().as_nanos();
        ticks_ns.push(elapsed);
        if backlog > 0 {
            active_ticks_ns.push(elapsed);
        } else {
            first_idle_tick.get_or_insert(tick);
        }
    }
    let tick_work = state.work_diagnostics().since(tick_work_before);
    if tick_work.movement_searches != 0 || tick_work.movement_nodes_visited != 0 {
        return Err("uninterrupted march triggered routing during fixed ticks".into());
    }
    if !options.exact && planning.routing.shared_searches > requests.len() {
        return Err(
            "uninterrupted march requested more than one shared search per formation".into(),
        );
    }
    state
        .validate_movement_order_index()
        .map_err(|error| format!("{error:?}"))?;
    state
        .validate_combat_indexes()
        .map_err(|error| format!("{error:?}"))?;
    let mut arrived = Vec::new();
    let mut total_travel_ticks = 0;
    for id in &planning.ids {
        let plan = state.relocation_plan(*id).ok_or("plan disappeared")?;
        if plan.status != RelocationStatus::Completed {
            return Err(format!(
                "plan {id:?} did not complete by tick {ticks}: {:?}",
                plan.status
            ));
        }
        for assignment in &plan.preview.participants {
            let unit = state
                .unit(assignment.unit_id)
                .ok_or("missing deployed unit")?;
            if unit.position() != assignment.destination
                || state.relocation_owner(unit.id()) != Some(plan.id)
                || state.control_at(unit.position())
                    != Some(TerritorialControl::Controlled(unit.faction()))
            {
                return Err(format!("invalid physical arrival for {:?}", unit.id()));
            }
            arrived.push((unit.id(), unit.position(), assignment.formation));
            total_travel_ticks += assignment.route.total_duration().value();
        }
    }
    if arrived.len() != requests.len() * MEMBERS_PER_DIVISION as usize {
        return Err("complete workload did not preserve every physical member".into());
    }
    let work = json!({
        "proposal_candidates":planning.work.iter().map(|work| work.candidates).sum::<usize>(),
        "proposal_route_searches":planning.work.iter().map(|work| work.route_searches).sum::<usize>(),
        "proposal_route_nodes":planning.work.iter().map(|work| work.route_nodes).sum::<usize>(),
        "largest_proposal_route_nodes":planning.work.iter().map(|work| work.route_nodes).max(),
        "tick_route_searches":tick_work.movement_searches, "tick_route_nodes":tick_work.movement_nodes_visited,
        "shared_routing":planning.routing,
    });
    let arrival_bytes = serde_json::to_vec(&arrived).map_err(message)?;
    let outcome = json!({
        "arrived_members":arrived.len(), "arrivals_digest":blake3::hash(&arrival_bytes).to_hex().as_str(),
        "maximum_movement_backlog":maximum_backlog, "first_empty_movement_tick":first_idle_tick,
        "ending_movement_backlog":state.active_movement_order_ids().len(),
        "total_planned_travel_ticks":total_travel_ticks, "planning_and_tick_work":work,
    });
    let timing = json!({
        "preview_ns":statistics(planning.preview_ns), "admission_ns":statistics(planning.admission_ns),
        "tick_ns":statistics(ticks_ns), "active_tick_ns":statistics(active_ticks_ns),
    });
    Ok(Trial {
        state,
        timing,
        outcome,
    })
}

fn verify_restart(
    mut uninterrupted: GameState,
    requests: &[RelocationRequest],
    options: &Options,
    expected: &GameState,
) -> Result<Value, String> {
    issue(&mut uninterrupted, requests, options.exact)?;
    let mut positions = uninterrupted
        .units()
        .map(|unit| (unit.id(), unit.position()))
        .collect::<Vec<_>>();
    for _ in 0..CHECKPOINT_TICK {
        advance_with_physical_checks(&mut uninterrupted, &mut positions)?;
    }
    let frozen = FrozenSimulation::capture(&uninterrupted).map_err(message)?;
    let fingerprint = frozen.map_fingerprint().to_owned();
    let metadata = SaveMetadata {
        name: "Formation movement benchmark".into(),
        scenario: "formation-movement-benchmark".into(),
        map_fingerprint: fingerprint.clone(),
        content_fingerprint: fingerprint,
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let canonical_bytes = frozen.canonical_bytes().map_err(message)?.len();
    let bytes = match &options.read_checkpoint {
        Some(path) => fs::read(path).map_err(message)?,
        None => encode_save(&metadata, &frozen).map_err(message)?,
    };
    if let Some(path) = &options.write_checkpoint {
        fs::write(path, &bytes).map_err(message)?;
    }
    let (decoded_metadata, decoded) = decode_save(&bytes).map_err(message)?;
    if decoded_metadata != metadata
        || decoded.canonical_digest().map_err(message)?
            != frozen.canonical_digest().map_err(message)?
    {
        return Err("checkpoint metadata or canonical digest mismatch".into());
    }
    let mut restored = decoded
        .restore(uninterrupted.map().clone())
        .map_err(message)?;
    if restored != uninterrupted {
        return Err("restored checkpoint authority differs".into());
    }
    for tick in CHECKPOINT_TICK..options.ticks {
        advance_with_physical_checks(&mut uninterrupted, &mut positions)?;
        restored.advance_one_tick();
        if uninterrupted != restored {
            return Err(format!(
                "uninterrupted and restored authority differs at tick {}",
                tick + 1
            ));
        }
    }
    if restored != *expected {
        return Err("restored final authority differs from measured final authority".into());
    }
    let final_digest = FrozenSimulation::capture(&restored)
        .map_err(message)?
        .canonical_digest()
        .map_err(message)?;
    Ok(json!({
        "tick":CHECKPOINT_TICK, "exact_continuation_ticks":options.ticks-CHECKPOINT_TICK,
        "checkpoint_authority_bytes":canonical_bytes, "checkpoint_save_bytes":bytes.len(),
        "checkpoint_read_from_existing_file":options.read_checkpoint.is_some(),
        "final_authority_digest":final_digest, "friendly_adjacent_movement_and_capacity_checked":true,
    }))
}

fn advance_with_physical_checks(
    state: &mut GameState,
    positions: &mut [(UnitId, MicroHexCoord)],
) -> Result<(), String> {
    state.advance_one_tick();
    for (id, previous) in positions {
        let unit = state.unit(*id).ok_or("marching unit disappeared")?;
        let position = unit.position();
        if previous.distance_to(position) > 1
            || state.control_at(position) != Some(TerritorialControl::Controlled(unit.faction()))
            || state.stack_load(position).value() > state.stack_capacity(position).value()
        {
            return Err(format!(
                "illegal movement step for {id:?} into {position:?}"
            ));
        }
        *previous = position;
    }
    Ok(())
}

fn statistics(mut values: Vec<u128>) -> Value {
    values.sort_unstable();
    let count = values.len();
    let quantile = |percent: usize| values.get((count * percent).div_ceil(100).saturating_sub(1));
    let median = values
        .get(count.saturating_sub(1) / 2)
        .zip(values.get(count / 2))
        .map(|(lo, hi)| (*lo as f64 + *hi as f64) / 2.0);
    json!({
        "samples":count, "median":median, "p95":quantile(95), "p99":quantile(99),
        "maximum":values.last()
    })
}
