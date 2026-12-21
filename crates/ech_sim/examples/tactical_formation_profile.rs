//! Matched lower-command tactical execution workload for baseline and candidate.
//! All plans, defensive lines, temporary loans and seeded battles cross public
//! command admission. Physical setup uses a legal synthetic OOB on fixed terrain.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    process::ExitCode,
    time::Instant,
};

use ech_core::{Elevation, MicroHexCoord as Cell, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, CombatId, CombatStatus,
    CommandResult, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    FrontLineCommandResult, FrontLineEdge, FrontLineObjectiveCommandResult, FrontLineOrderId,
    FrozenSimulation, GameCommand, GameState, HexDirection, MovementProfile, OobStructuralPolicy,
    OrderOfBattleDefinition, SimulationWorkDiagnostics, TerritorialControl, Unit, UnitId, UnitRole,
    map_fingerprint,
};
use serde_json::{Value, json};

const COUNTS: [usize; 4] = [1_000, 5_000, 10_000, 20_000];
const IDLE_COLUMNS: usize = 50;
const MEMBERS: usize = 10;

struct Options {
    counts: Vec<usize>,
    ticks: u64,
    repeats: usize,
    active: Option<usize>,
    output: Option<PathBuf>,
}

impl Options {
    fn read() -> Result<Self, String> {
        let mut options = Self {
            counts: COUNTS.to_vec(),
            ticks: 96,
            repeats: 1,
            active: None,
            output: None,
        };
        for arg in std::env::args().skip(1) {
            if arg == "--smoke" {
                options.counts = vec![1_000];
                options.ticks = 48;
                options.active = Some(2);
            } else if let Some(value) = arg.strip_prefix("--count=") {
                options.counts = vec![value.parse().map_err(|_| "invalid --count")?];
            } else if let Some(value) = arg.strip_prefix("--ticks=") {
                options.ticks = value.parse().map_err(|_| "invalid --ticks")?;
            } else if let Some(value) = arg.strip_prefix("--active=") {
                options.active = Some(value.parse().map_err(|_| "invalid --active")?);
            } else if let Some(value) = arg.strip_prefix("--repeats=") {
                options.repeats = value.parse().map_err(|_| "invalid --repeats")?;
            } else if let Some(value) = arg.strip_prefix("--output=") {
                options.output = Some(value.into());
            } else {
                return Err(format!("unknown option {arg}"));
            }
        }
        if options.counts.iter().any(|count| !COUNTS.contains(count))
            || !(24..=600).contains(&options.ticks)
            || !(1..=5).contains(&options.repeats)
            || options
                .active
                .is_some_and(|count| !(2..=32).contains(&count) || !count.is_multiple_of(2))
        {
            return Err("Use --count=1000|5000|10000|20000, --ticks=24..600, an even --active=2..32, --repeats=1..5, or --smoke".into());
        }
        Ok(options)
    }
}

fn nanos(start: Instant) -> u64 {
    start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn timings(samples: &[u64]) -> Value {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let percentile = |p: usize| {
        sorted
            .get((sorted.len() * p).div_ceil(100).saturating_sub(1))
            .copied()
            .unwrap_or(0)
    };
    let median = if sorted.is_empty() {
        0
    } else {
        sorted[sorted.len() / 2].midpoint(sorted[(sorted.len() - 1) / 2])
    };
    json!({"samples":samples.len(), "median_ns":median, "p95_ns":percentile(95), "p99_ns":percentile(99), "max_ns":sorted.last().copied().unwrap_or(0), "raw_ns":samples})
}

fn faction(group: usize) -> FactionId {
    if group.is_multiple_of(2) {
        FactionId::SideA
    } else {
        FactionId::SideB
    }
}
fn group_for(pair: usize, side: FactionId) -> usize {
    pair * 2 + usize::from(side == FactionId::SideB)
}
fn division(group: usize) -> FormationId {
    FormationId::new(group as u32 * 20 + 1)
}
fn unit(group: usize, offset: usize) -> UnitId {
    UnitId::new((group * MEMBERS + offset + 1) as u32)
}
fn attacking_side(pair: usize) -> FactionId {
    faction(pair)
}
fn row(pair: usize) -> i32 {
    6 + pair as i32 * 10
}
fn column(side: FactionId, depth: i32) -> i32 {
    if side == FactionId::SideA {
        -depth
    } else {
        1 + depth
    }
}
fn target(pair: usize, side: FactionId) -> Cell {
    Cell::new(column(side.opposite(), 0), row(pair))
}

fn position(group: usize, offset: usize, objectives: usize) -> Cell {
    let pair = group / 2;
    let side = faction(group);
    let centre = row(pair);
    if pair > objectives + 3 {
        let ordinal = (pair - objectives - 4) * MEMBERS + offset;
        return Cell::new(
            column(side, 16 + (ordinal % IDLE_COLUMNS) as i32),
            (ordinal / IDLE_COLUMNS) as i32 + 1,
        );
    }
    if pair == objectives + 3 && offset == 0 {
        // One loan source per faction starts close to the receiving command.
        return Cell::new(column(side, 1), row(usize::from(side == FactionId::SideB)));
    }
    if offset == 9 {
        return Cell::new(column(side, 4), centre);
    }
    if pair == objectives
        || (pair != objectives + 3
            && attacking_side(if pair > objectives {
                pair - objectives - 1
            } else {
                pair
            }) == side)
    {
        // Three groups of three at separate frontage cells. A sparse frontier
        // needs the usual physical holders, leaving genuine manoeuvre surplus.
        return Cell::new(column(side, 0), centre + (offset / 3) as i32 - 1);
    }
    if pair != objectives + 3 && offset == 0 {
        // A single real opponent at the capture target, not a projected battle.
        return Cell::new(column(side, 0), centre);
    }
    Cell::new(
        column(side, 7 + (offset % 4) as i32),
        centre + (offset / 4) as i32 - 1,
    )
}

/// Full physical scale with mixed active and idle legal commands. Idle units
/// occupy their own rear cells and remain available to normal indexed systems.
fn fixture(count: usize, objectives: usize) -> Result<GameState, String> {
    let pairs = count / (MEMBERS * 2);
    let rows = row(objectives + 3)
        .max(((pairs - objectives - 4) * MEMBERS).div_ceil(IDLE_COLUMNS) as i32 + 2)
        + 5;
    let mut map = MicroHexMap::new();
    for q in -67_i32..=68 {
        for r in 0..=rows {
            // Mild terrain diversity away from the known traversable contact.
            let terrain = if q.abs() > 3 && (q + r).rem_euclid(7) == 0 {
                TerrainClass::Hills
            } else {
                TerrainClass::Plains
            };
            map.insert(MicroHexTile::new(
                Cell::new(q, r),
                terrain,
                Elevation::new(0),
                true,
            ))
            .map_err(|error| error.to_string())?;
        }
    }
    let mut state = GameState::new(map);
    let coordinates = state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    for coordinate in coordinates {
        let side = if coordinate.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(coordinate, TerritorialControl::Controlled(side))
            .map_err(|error| format!("control: {error:?}"))?;
    }
    let mut formations = Vec::with_capacity(count / MEMBERS * 13);
    for group in 0..count / MEMBERS {
        let side = faction(group);
        let parent = division(group);
        formations.push(
            FormationRecord::new(
                parent,
                FormationKind::Division,
                side,
                format!("Profile Division {group}"),
                None,
                group as u16,
                None,
                Some(unit(group, 9)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for regiment in 0..3u32 {
            let id = FormationId::new(parent.value() + 1 + regiment * 4);
            formations.push(FormationRecord::new(
                id,
                FormationKind::Regiment,
                side,
                format!("Profile Regiment {group}-{regiment}"),
                Some(parent),
                regiment as u16,
                None,
                None,
                true,
            ));
            for leaf in 0..3u32 {
                let physical = unit(group, (regiment * 3 + leaf) as usize);
                formations.push(FormationRecord::new(
                    FormationId::new(id.value() + 1 + leaf),
                    FormationKind::BattalionFormation,
                    side,
                    format!("Profile Battalion {physical}"),
                    Some(id),
                    leaf as u16,
                    Some(physical),
                    None,
                    true,
                ));
            }
        }
        for offset in 0..MEMBERS {
            let id = unit(group, offset);
            state
                .insert_unit(Unit::new_with_role(
                    id,
                    side,
                    format!("Profile {id}"),
                    position(group, offset, objectives),
                    MovementProfile::ProvisionalGround,
                    if offset == 9 {
                        UnitRole::Headquarters
                    } else {
                        UnitRole::Battalion
                    },
                ))
                .map_err(|error| error.to_string())?;
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(|error| error.to_string())?;
    Ok(state)
}

fn submit(
    state: &mut GameState,
    side: FactionId,
    command: &GameCommand,
) -> Result<CommandResult, String> {
    state
        .apply_faction_command(side, command)
        .map_err(|error| format!("authority: {error:?}"))
}

fn defence_edges(centre: i32, side: FactionId) -> Vec<FrontLineEdge> {
    (centre - 1..=centre + 1)
        .flat_map(|r| {
            if side == FactionId::SideA {
                [
                    FrontLineEdge::new(
                        Cell::new(0, r),
                        Cell::new(1, r - 1),
                        HexDirection::NorthEast,
                    ),
                    FrontLineEdge::new(Cell::new(0, r), Cell::new(1, r), HexDirection::East),
                ]
            } else {
                [
                    FrontLineEdge::new(Cell::new(1, r), Cell::new(0, r), HexDirection::West),
                    FrontLineEdge::new(
                        Cell::new(1, r),
                        Cell::new(0, r + 1),
                        HexDirection::SouthWest,
                    ),
                ]
            }
        })
        .collect()
}

struct Objective {
    source: FrontLineOrderId,
    side: FactionId,
    target: Cell,
    members: Vec<UnitId>,
}

struct Opening {
    objectives: Vec<Objective>,
    preview_ns: Vec<u64>,
    admission_ns: Vec<u64>,
    other_ns: u64,
}

fn admit_opening(state: &mut GameState, objectives: usize, ticks: u64) -> Result<Opening, String> {
    let other = Instant::now();
    // Set up legal temporary loans before the point snapshots, then allow
    // ordinary expiry to remove those exact loans during the measured ticks.
    for side in [FactionId::SideA, FactionId::SideB] {
        let host = division(group_for(usize::from(side == FactionId::SideB), side));
        let loan = unit(group_for(objectives + 3, side), 0);
        let preview = state
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: side,
                action: BattleGroupAction::Create {
                    host,
                    name: format!("Profile loan {side}"),
                    loan_units: vec![loan],
                    duration_ticks: Some(ticks / 2),
                },
            })
            .map_err(|error| error.to_string())?;
        let result = submit(
            state,
            side,
            &GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            },
        )?;
        if !matches!(
            result,
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ) {
            return Err(format!("loan admission: {result:?}"));
        }
        let result = submit(
            state,
            side,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: side,
                commanding_formation: division(group_for(objectives, side)),
                edges: defence_edges(row(objectives), side),
            },
        )?;
        if !matches!(
            result,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
        ) {
            return Err(format!("defensive line: {result:?}"));
        }
    }
    // Two actual, separately owned adjacent battles guarantee an active-combat
    // measurement even if a point operation later lacks safe attack strength.
    for (offset, side) in [FactionId::SideA, FactionId::SideB].into_iter().enumerate() {
        let pair = objectives + 1 + offset;
        let group = group_for(pair, side);
        let result = submit(
            state,
            side,
            &GameCommand::IssueAttackOrder {
                attacker_ids: vec![unit(group, 3), unit(group, 4)],
                target: target(pair, side),
            },
        )?;
        let CommandResult::AttackOrder(result) = result else {
            return Err(format!("explicit combat: {result:?}"));
        };
        if result.combat_id.is_none() || result.accepted_attackers().count() == 0 {
            return Err(format!("explicit combat rejected: {result:?}"));
        }
    }
    let mut opening = Opening {
        objectives: Vec::new(),
        preview_ns: Vec::new(),
        admission_ns: Vec::new(),
        other_ns: nanos(other),
    };
    for pair in 0..objectives {
        let side = attacking_side(pair);
        let owner = division(group_for(pair, side));
        let destination = target(pair, side);
        let start = Instant::now();
        let review = state
            .preview_formation_advance(owner, side, destination, false)
            .map_err(|error| format!("{side} {owner} preview: {error}"))?;
        opening.preview_ns.push(nanos(start));
        let start = Instant::now();
        let result = submit(state, side, &review.command())?;
        opening.admission_ns.push(nanos(start));
        let CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
            source,
            ..
        }) = result
        else {
            return Err(format!("{side} {owner} objective admission: {result:?}"));
        };
        let objective = state
            .objective_for_source(source)
            .ok_or("missing admitted point objective")?;
        if objective.offensive_plan.is_none() {
            return Err("point admission did not create offensive execution".into());
        }
        opening.objectives.push(Objective {
            source,
            side,
            target: destination,
            members: objective.participants.iter().copied().collect(),
        });
    }
    Ok(opening)
}

fn observe(state: &GameState, objectives: &[Objective]) -> Result<Value, String> {
    let mut roles = BTreeMap::<String, usize>::new();
    let mut plans = Vec::new();
    for record in state.offensive_plans() {
        for participant in &record.execution.participants {
            *roles
                .entry(format!("{:?}", participant.decision.role))
                .or_default() += 1;
        }
    }
    for objective in objectives {
        let retained = state
            .objective_for_source(objective.source)
            .ok_or("missing retained objective")?;
        let members = objective.members.iter().map(|&id| {
            state.unit(id).map_or_else(|| json!({"id":id.value(), "removed":true}), |unit| json!({"id":id.value(), "q":unit.position().q(), "r":unit.position().r(), "strength":unit.strength().value(), "organisation":unit.organisation().value()}))
        }).collect::<Vec<_>>();
        plans.push(json!({"source":objective.source, "side":objective.side, "target":objective.target, "phase":retained.phase, "status":retained.status, "holders":retained.holders, "released":retained.released, "target_control":state.control_at(objective.target), "members":members}));
    }
    let digest = FrozenSimulation::capture(state)
        .and_then(|snapshot| snapshot.canonical_digest())
        .map_err(|error| error.to_string())?;
    Ok(
        json!({"tick":state.clock().elapsed().value(), "digest":digest, "objectives":plans,"roles":roles, "active_combats":state.combats().filter(|combat| combat.status() == CombatStatus::Active).count(), "active_frontlines":state.front_line_orders().filter(|line| line.is_active()).count(), "live_groups":state.battle_groups().count()}),
    )
}

fn work_json(work: SimulationWorkDiagnostics) -> Value {
    json!({
        "offensive_plans_reconsidered":work.offensive_plans_reconsidered,
        "offensive_planner_revisions":work.offensive_planner_revisions,
        "offensive_participants_reconsidered":work.offensive_participants_reconsidered,
        "offensive_local_targets":work.offensive_local_targets,
        "offensive_candidate_groups":work.offensive_candidate_groups,
        "offensive_friendly_estimates":work.offensive_friendly_estimates,
        "offensive_enemy_estimates":work.offensive_enemy_estimates,
        "offensive_exposure_evaluations":work.offensive_exposure_evaluations,
        "offensive_path_requests":work.offensive_path_requests,
        "offensive_intent_writes":work.offensive_intent_writes,
        "offensive_route_proposals_reused":work.offensive_route_proposals_reused,
        "offensive_inputs_unchanged":work.offensive_inputs_unchanged,
        "offensive_reserve_selections":work.offensive_reserve_selections,
        "defensive_reconsiderations":work.defensive_reconsiderations,
        "defensive_routes":work.defensive_routes,
        "movement_searches":work.movement_searches,
        "movement_nodes_visited":work.movement_nodes_visited,
        "front_line_routes":work.front_line_routes,
        "front_line_reconciliations":work.front_line_reconciliations,
        "front_line_projections":work.front_line_projections,
        "front_line_partitions":work.front_line_partitions,
        "coverage_evaluations":work.coverage_evaluations,
        "coverage_repairs":work.coverage_repairs,
        "headquarters_solves":work.headquarters_solves,
        "headquarters_routes":work.headquarters_routes,
        "headquarters_reservation_visits":work.headquarters_reservation_visits,
        "command_summary_units":work.command_summary_units,
        "command_summary_children":work.command_summary_children,
        "destination_intent_passes":work.destination_intent_passes,
        "objective_capture_reconsiderations":work.objective_capture_reconsiderations,
        "objective_hold_reconsiderations":work.objective_hold_reconsiderations,
        "operational_reintegrations":work.operational_reintegrations,
        "front_topology_rebuilds":work.front_topology_rebuilds,
        "front_topology_boundary_edges":work.front_topology_boundary_edges,
    })
}

fn trial(count: usize, active: usize, ticks: u64) -> Result<Value, String> {
    let start = Instant::now();
    let mut state = fixture(count, active)?;
    let setup_ns = nanos(start);
    let initial_digest = FrozenSimulation::capture(&state)
        .and_then(|snapshot| snapshot.canonical_digest())
        .map_err(|error| error.to_string())?;
    let signature = map_fingerprint(state.map());
    let opening = admit_opening(&mut state, active, ticks)?;
    let members = opening
        .objectives
        .iter()
        .flat_map(|objective| objective.members.iter().copied())
        .collect::<BTreeSet<_>>();
    let starts = members
        .iter()
        .filter_map(|&id| Some((id, state.unit(id)?.position())))
        .collect::<BTreeMap<_, _>>();
    let mut moved = BTreeSet::new();
    let mut combat_seen = BTreeSet::<CombatId>::new();
    let mut tactical_combat_seen = BTreeSet::<CombatId>::new();
    let mut active_combat_ticks = 0u64;
    let mut tactical_combat_ticks = 0u64;
    let mut peak_combats = 0usize;
    let mut samples = Vec::with_capacity(ticks as usize);
    let mut trace = vec![observe(&state, &opening.objectives)?];
    state.reset_work_diagnostics();
    state.reset_battle_group_work_diagnostics();
    for step in 1..=ticks {
        let start = Instant::now();
        state.advance_one_tick();
        samples.push(nanos(start));
        let mut ongoing = 0usize;
        let mut tactical = false;
        for combat in state
            .combats()
            .filter(|combat| combat.status() == CombatStatus::Active)
        {
            ongoing += 1;
            combat_seen.insert(combat.id());
            if combat.attackers().any(|p| members.contains(&p.unit_id())) {
                tactical_combat_seen.insert(combat.id());
                tactical = true;
            }
        }
        peak_combats = peak_combats.max(ongoing);
        active_combat_ticks += u64::from(ongoing != 0);
        tactical_combat_ticks += u64::from(tactical);
        moved.extend(starts.iter().filter_map(|(&id, &start)| {
            state
                .unit(id)
                .filter(|unit| unit.position() != start)
                .map(|_| id)
        }));
        if step.is_multiple_of(24) || step == ticks {
            // Expensive authority export is outside the measured fixed tick.
            let work = state.work_diagnostics();
            trace.push(observe(&state, &opening.objectives)?);
            if state.work_diagnostics() != work {
                return Err("diagnostic export performed simulation work".into());
            }
        }
    }
    state
        .validate_movement_order_index()
        .map_err(|error| format!("movement index: {error:?}"))?;
    state
        .validate_combat_indexes()
        .map_err(|error| format!("combat index: {error:?}"))?;
    if active_combat_ticks == 0 || moved.is_empty() {
        return Err("workload never reached physical combat or actual tactical movement".into());
    }
    let counts = json!({"physical_units":count, "offensive_commands":active, "defensive_commands":2, "initial_loan_groups":2, "point_participants":members.len(), "point_members_moved":moved.len(), "combat_ids":combat_seen.len(), "point_combat_ids":tactical_combat_seen.len(), "combat_ticks":active_combat_ticks, "point_combat_ticks":tactical_combat_ticks, "peak_simultaneous_combats":peak_combats, "final_loan_groups":state.battle_groups().count()});
    Ok(
        json!({"map_fingerprint":signature, "map_cells":state.map().len(), "initial_digest":initial_digest, "counts":counts, "setup_ns":setup_ns, "other_admission_ns":opening.other_ns, "preview":timings(&opening.preview_ns), "admission":timings(&opening.admission_ns), "ticks":timings(&samples), "work":work_json(state.work_diagnostics()), "battle_group_work":state.battle_group_work_diagnostics(), "trace":trace}),
    )
}

fn run() -> Result<(), String> {
    let options = Options::read()?;
    let mut cases = Vec::new();
    for count in options.counts {
        let active = options.active.unwrap_or(match count {
            1_000 => 4,
            5_000 => 8,
            10_000 => 12,
            _ => 16,
        });
        let mut repeats = Vec::<Value>::new();
        for repeat in 0..options.repeats {
            eprintln!(
                "Project Echelon tactical profile {count} physical units, {active} point commands, repetition {}",
                repeat + 1
            );
            let result = trial(count, active, options.ticks)?;
            if let Some(previous) = repeats.first()
                && (result["trace"] != previous["trace"]
                    || result["counts"] != previous["counts"]
                    || result["work"] != previous["work"])
            {
                return Err(format!(
                    "{count} repeated authoritative observations differ"
                ));
            }
            repeats.push(result);
        }
        cases.push(json!({"physical_units":count, "offensive_commands":active, "measured_ticks":options.ticks, "repeats":repeats}));
    }
    let report = json!({"workload":"synthetic manual two-faction, ordinary public commands, 9 Battalion Division OOB, real point snapshots, two seeded battles, temporary loans, idle rear commands; no supply", "units":"nanoseconds", "cases":cases});
    let encoded = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    if let Some(path) = options.output {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(path, encoded).map_err(|error| error.to_string())?;
    } else {
        println!(
            "{}",
            String::from_utf8(encoded).map_err(|error| error.to_string())?
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon tactical profile: {error}");
            ExitCode::FAILURE
        }
    }
}
