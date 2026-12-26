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

#[path = "support/equipment.rs"]
mod equipment;
#[path = "support/battalion_roles.rs"]
mod roles;
#[path = "support/formation_movement_routing.rs"]
mod routing;
#[path = "support/strategic_redeployment.rs"]
mod strategic;

const SCALES: [u32; 5] = [1, 10, 50, 100, 200];
const CHECKPOINT_TICK: u64 = 24;
const MEMBERS_PER_DIVISION: u32 = 10;

struct Options {
    divisions: Vec<u32>,
    total_divisions: Option<u32>,
    repeats: usize,
    ticks: u64,
    output: PathBuf,
    exact: bool,
    player: bool,
    write_checkpoint: Option<PathBuf>,
    read_checkpoint: Option<PathBuf>,
    shared_choke: bool,
    replacement: Option<Replacement>,
    mass_transfers: bool,
    active_transfers: bool,
    trace: bool,
    strategic: Option<strategic::Case>,
    roles: bool,
    artillery: bool,
    support: bool,
    templates: bool,
    equipment: bool,
}

#[derive(Clone, Copy)]
enum Replacement {
    Legacy,
    Direct,
}

impl Options {
    fn read() -> Result<Self, String> {
        let mut options = Self {
            divisions: SCALES.to_vec(),
            total_divisions: None,
            repeats: 3,
            ticks: 280,
            output: "target/formation-movement-v1/benchmark.json".into(),
            exact: false,
            player: false,
            write_checkpoint: None,
            read_checkpoint: None,
            shared_choke: false,
            replacement: None,
            mass_transfers: false,
            active_transfers: false,
            trace: false,
            strategic: None,
            roles: false,
            artillery: false,
            support: false,
            templates: false,
            equipment: false,
        };
        for argument in std::env::args().skip(1) {
            if let Some(value) = argument.strip_prefix("--divisions=") {
                let count = value.parse().map_err(|_| "invalid --divisions")?;
                if !(1..=2000).contains(&count) {
                    return Err("divisions must be between 1 and 2000".into());
                }
                options.divisions = vec![count];
            } else if let Some(value) = argument.strip_prefix("--strategic=") {
                options.strategic = Some(strategic::Case::parse(value)?);
            } else if argument == "--templates" {
                options.templates = true;
            } else if argument == "--equipment" {
                options.equipment = true;
            } else if argument == "--roles" {
                options.roles = true;
            } else if argument == "--artillery" || argument == "--support" {
                options.roles = true;
                options.artillery = true;
                options.support |= argument == "--support";
            } else if let Some(value) = argument.strip_prefix("--total-divisions=") {
                let count = value.parse().map_err(|_| "invalid --total-divisions")?;
                if !(1..=2000).contains(&count) {
                    return Err("total divisions must be between 1 and 2000".into());
                }
                options.total_divisions = Some(count);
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
            } else if argument == "--trace" {
                options.trace = true;
            } else if argument == "--shared-choke" {
                options.shared_choke = true;
            } else if argument == "--replace-legacy" {
                options.replacement = Some(Replacement::Legacy);
            } else if argument == "--replace-direct" {
                options.replacement = Some(Replacement::Direct);
            } else if argument == "--mass-transfers" {
                options.mass_transfers = true;
            } else if argument == "--active-transfers" {
                options.mass_transfers = true;
                options.active_transfers = true;
            } else if argument == "--player" {
                options.player = true;
            } else if argument == "--exact" {
                options.exact = true;
            } else {
                return Err(format!("unknown option: {argument}"));
            }
        }
        if !(1..=20).contains(&options.repeats) || !(120..=1200).contains(&options.ticks) {
            return Err("use 1..20 repeats and 120..1200 ticks".into());
        }
        if options.templates && !options.support {
            return Err("--templates requires --support and --strategic".into());
        }
        if options.equipment
            && (!options.support
                || !matches!(
                    options.strategic,
                    Some(
                        strategic::Case::Mixed
                            | strategic::Case::Combat
                            | strategic::Case::Shortage
                            | strategic::Case::Burst
                    )
                ))
            || !options.equipment && options.strategic.is_some_and(strategic::Case::stationary)
        {
            return Err("use --equipment --support --strategic=mixed|combat|shortage|burst".into());
        }
        if options.strategic.is_some() {
            if options.divisions.len() != 1
                || options.total_divisions.is_some()
                || options.mass_transfers
                || options.shared_choke
                || options.exact
                || options.player
                || options.trace
                || options.replacement.is_some()
                || options.write_checkpoint.is_some()
                || options.read_checkpoint.is_some()
            {
                return Err(
                    "use --strategic with --divisions, --repeats, --ticks, --roles, --artillery, --support, --templates and --output only".into(),
                );
            }
        } else if options.roles {
            return Err("--roles, --artillery and --support require --strategic".into());
        } else if options.divisions.iter().any(|&count| count > 400) {
            return Err("legacy workloads support up to 400 active Divisions".into());
        }
        if (options.read_checkpoint.is_some() || options.write_checkpoint.is_some())
            && options.divisions.len() != 1
        {
            return Err("choose one division count when specifying a checkpoint path".into());
        }
        if options.mass_transfers
            && (options.shared_choke
                || options.replacement.is_some()
                || options.exact
                || options.player
                || options.read_checkpoint.is_some()
                || options.write_checkpoint.is_some())
        {
            return Err("mass transfers use their own measurement workload".into());
        }
        if options.exact && options.player {
            return Err(
                "exact relocation and player march use different command boundaries".into(),
            );
        }
        if options.total_divisions.is_some_and(|total| {
            options.divisions.len() != 1
                || total < options.divisions[0]
                || options.shared_choke
                || (options.mass_transfers && !options.active_transfers)
        }) {
            return Err("choose one active division count no larger than the total for mixed lane workloads".into());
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
    if let Some(case) = options.strategic {
        return strategic::run(&options, case);
    }
    let mut cases = Vec::new();
    for &count in &options.divisions {
        let total = options.total_divisions.unwrap_or(count);
        let (initial, requests) = fixture(count, total, &options)?;
        let signature = map_fingerprint(initial.map());
        if options.mass_transfers {
            cases.push(measure_transfers(initial, &requests, &options)?);
            continue;
        }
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
            "divisions":count, "total_divisions":total,
            "members":initial.units().len(), "marching_members":count * MEMBERS_PER_DIVISION,
            "map_cells":initial.map().len(),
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
        "route_mode":if options.active_transfers { "active mass transfers" } else if options.mass_transfers { "mass transfers" } else if options.exact { "exact relocation" } else if options.player { "player march" } else { "shared march" },
        "ticks":options.ticks, "timed_repeats":options.repeats, "unmeasured_warmups":1,
        "scopes":"explicit production preview, faction admission, and advance_one_tick measured separately; scenario setup, evidence collection, rendering and save handling excluded",
        "memory_scope":"canonical state and codec lengths are exact; sample process resident peak externally",
        "fixture":if options.active_transfers { "marching Divisions with real HQs and staffing grouped into batches of up to 32 per faction and transferred to physical Corps headquarters, then returned to independence and marched to physical arrival" } else if options.mass_transfers { "idle Divisions with real HQs and staffing grouped into batches of up to 32 per faction and transferred to physical Corps headquarters" } else if options.shared_choke { "paired same-faction Divisions traverse the same two-cell mountain passage, then assemble at separate anchors" } else { "fixed 24-hex march through alternating obstruction and rough-terrain lanes; two factions at scales above one, with nine Battalions and one actual HQ per Division" },
        "mixed_load_scope":options.total_divisions.map(|_| "active marching Divisions on standard lanes; background idle Divisions in compact, separate territory, with unchanged physical position checked at each restart tick"),
        "replacement":options.replacement.map(|mode| match mode { Replacement::Direct => "transactional", Replacement::Legacy => "cancel then replace" }),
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

fn transfer_corps(faction: FactionId) -> FormationId {
    FormationId::new(match faction {
        FactionId::SideA => 1_000_000,
        FactionId::SideB => 1_000_001,
    })
}

fn measure_transfers(
    initial: GameState,
    requests: &[RelocationRequest],
    options: &Options,
) -> Result<Value, String> {
    let mut initial = initial;
    let plans = if options.active_transfers {
        let planning = issue(&mut initial, requests, options)?;
        initial.advance_one_tick();
        if initial.active_movement_order_ids().next().is_none() {
            return Err("active transfer fixture has no moving members".into());
        }
        planning.ids
    } else {
        Vec::new()
    };
    let warm = transfer_trial(initial.clone(), requests, &plans, options.ticks)?;
    let mut timings = Vec::new();
    for _ in 0..options.repeats {
        let trial = transfer_trial(initial.clone(), requests, &plans, options.ticks)?;
        if trial.state != warm.state || trial.outcome != warm.outcome {
            return Err("mass transfer repetition changed authority or work".into());
        }
        timings.push(trial.timing);
    }
    let frozen = FrozenSimulation::capture(&warm.state).map_err(message)?;
    let complete_digest = frozen.canonical_digest().map_err(message)?;
    let restored = frozen.restore(warm.state.map().clone()).map_err(message)?;
    if restored != warm.state {
        return Err("mass transfer checkpoint authority differs".into());
    }
    Ok(json!({
        "divisions":requests.len(),
        "members":initial.units().len(),
        "map_cells":initial.map().len(),
        "map_fingerprint":map_fingerprint(initial.map()),
        "initial_authority_digest":FrozenSimulation::capture(&initial).map_err(message)?.canonical_digest().map_err(message)?,
        "outcome":warm.outcome,
        "timing":timings,
        "final_authority_digest":complete_digest,
        "exact_repeated_authority_and_work":true,
    }))
}

fn transfer_trial(
    mut state: GameState,
    requests: &[RelocationRequest],
    plans: &[RelocationPlanId],
    ticks: u64,
) -> Result<Trial, String> {
    use ech_sim::{HandoffAction, HandoffResult};
    let original_units = state.units().cloned().collect::<Vec<_>>();
    let before = state.clone();
    let original_structure = state.oob().definition().formations.clone();
    let initial_oob = state.oob_structure_revision();
    let initial_membership = state.operational_membership_revision();
    let mut preview_ns = Vec::new();
    let mut admission_ns = Vec::new();
    let mut completed = 0;
    let mut commands = 0;
    let transfer_work_before = state.work_diagnostics();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let ids = requests
            .iter()
            .filter(|request| request.issuing_faction == faction)
            .map(|request| request.formation)
            .collect::<Vec<_>>();
        let country = state
            .unique_country_for_faction(faction)
            .ok_or("missing faction actor")?;
        let corps = transfer_corps(faction);
        for action in [HandoffAction::ReportTo(corps), HandoffAction::Independent] {
            for batch in ids.chunks(32) {
                let started = Instant::now();
                let preview = state
                    .preview_handoff(country, batch, action)
                    .map_err(|error| format!("handoff review {error:?}"))?;
                preview_ns.push(started.elapsed().as_nanos());
                if preview.waiting.is_some() {
                    return Err("idle transfer required delayed execution".into());
                }
                let started = Instant::now();
                let result = state
                    .apply_country_command(country, &preview.command())
                    .map_err(|error| format!("country authority {error:?}"))?;
                admission_ns.push(started.elapsed().as_nanos());
                if !matches!(result, CommandResult::Handoff(HandoffResult::Completed(_))) {
                    return Err(format!("transfer result {result:?}"));
                }
                let expected = match action {
                    HandoffAction::ReportTo(parent) => Some(parent),
                    _ => None,
                };
                for &id in batch {
                    let actual = state
                        .oob()
                        .effective_parent(id, state.clock().elapsed())
                        .map(FormationRecord::id);
                    if actual != expected {
                        return Err(format!(
                            "transfer left incorrect reporting parent for {id:?}"
                        ));
                    }
                }
                commands += 1;
                completed += batch.len();
            }
        }
    }
    if state.units().cloned().collect::<Vec<_>>() != original_units
        || state.oob().definition().formations != original_structure
        || state.pending_handoffs().next().is_some()
        || original_units.iter().any(|unit| {
            let id = unit.id();
            state.order(id) != before.order(id)
                || state.destination_intent(id) != before.destination_intent(id)
                || state.relocation_owner(id) != before.relocation_owner(id)
                || state.engagement_for_unit(id) != before.engagement_for_unit(id)
        })
    {
        return Err("transfer modified physical roster, administration or execution".into());
    }
    state
        .validate_movement_order_index()
        .map_err(|error| format!("{error:?}"))?;
    state
        .validate_combat_indexes()
        .map_err(|error| format!("{error:?}"))?;
    let transfer_work = state.work_diagnostics().since(transfer_work_before);
    let transfers_digest = FrozenSimulation::capture(&state)
        .map_err(message)?
        .canonical_digest()
        .map_err(message)?;
    let mut tick_ns = Vec::new();
    let mut trace = Vec::new();
    let mut arrived = 0;
    let tick_work_before = state.work_diagnostics();
    if !plans.is_empty() {
        for id in plans {
            if state.relocation_plan(*id) != before.relocation_plan(*id) {
                return Err(format!("transfer changed active relocation {id:?}"));
            }
        }
        for tick in 1..=ticks {
            let started = Instant::now();
            state.advance_one_tick();
            tick_ns.push(started.elapsed().as_nanos());
            if tick % 40 == 0 || tick == ticks {
                state
                    .validate_movement_order_index()
                    .map_err(|e| format!("{e:?}"))?;
                state
                    .validate_destination_intent_index()
                    .map_err(|e| format!("{e:?}"))?;
                state
                    .validate_combat_indexes()
                    .map_err(|e| format!("{e:?}"))?;
                trace.push((
                    tick,
                    FrozenSimulation::capture(&state)
                        .map_err(message)?
                        .canonical_digest()
                        .map_err(message)?,
                ));
            }
        }
        for &id in plans {
            let plan = state
                .relocation_plan(id)
                .ok_or("active transfer lost relocation")?;
            if plan.status != RelocationStatus::Completed {
                return Err(format!(
                    "transferred march {id:?} failed to arrive: {:?}",
                    plan.status
                ));
            }
            for assignment in &plan.preview.participants {
                if state
                    .unit(assignment.unit_id)
                    .is_none_or(|unit| unit.position() != assignment.destination)
                    || state.relocation_owner(assignment.unit_id) != Some(id)
                {
                    return Err(format!(
                        "transferred member {:?} failed physical arrival",
                        assignment.unit_id
                    ));
                }
                arrived += 1;
            }
        }
    }
    let tick_work = state.work_diagnostics().since(tick_work_before);
    let outcome = json!({
        "transferred_roots":completed,
        "completed_commands":commands,
        "oob_revision_delta":state.oob_structure_revision()-initial_oob,
        "membership_revision_delta":state.operational_membership_revision()-initial_membership,
        "pending_handoffs":state.pending_handoffs().count(),
        "ending_movement_backlog":state.active_movement_order_ids().count(),
        "transfer_digest":transfers_digest,
        "active_plans":plans.len(), "arrived_members":arrived,
        "trace":trace,
        "work": {
            "transfer_route_searches": transfer_work.movement_searches,
            "transfer_route_nodes": transfer_work.movement_nodes_visited,
            "transfer_summary_units": transfer_work.command_summary_units,
            "transfer_frontline_reconciliations": transfer_work.front_line_reconciliations,
            "tick_route_searches": tick_work.movement_searches,
            "tick_route_nodes": tick_work.movement_nodes_visited,
            "tick_summary_units": tick_work.command_summary_units,
            "tick_hq_reservation_visits": tick_work.headquarters_reservation_visits
        }
    });
    let timing = json!({
        "preview_ns":statistics(preview_ns.clone()),
        "admission_ns":statistics(admission_ns.clone()),
        "tick_ns":statistics(tick_ns.clone()),
        "raw_preview_ns":preview_ns, "raw_admission_ns":admission_ns, "raw_tick_ns":tick_ns,
    });
    Ok(Trial {
        state,
        timing,
        outcome,
    })
}

fn fixture(
    divisions: u32,
    total_divisions: u32,
    options: &Options,
) -> Result<(GameState, Vec<RelocationRequest>), String> {
    use strategic::Case;
    let shared_choke =
        options.shared_choke || matches!(options.strategic, Some(Case::Choke | Case::Interrupted));
    let contact = matches!(options.strategic, Some(Case::Combat | Case::Loans));
    let stationary = options.strategic.is_some_and(Case::stationary);
    let mass_transfers = options.mass_transfers;
    let mut map = MicroHexMap::new();
    let mut cells = Vec::new();
    let mut formations = Vec::new();
    let mut units = Vec::new();
    let mut requests = Vec::new();
    for group in 0..total_divisions {
        let faction = if group % 2 == 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        let slot = (group / 2) as i32;
        let sign = if faction == FactionId::SideA { -1 } else { 1 };
        let (lane_q, lane_r, span, q) = if stationary {
            let (q, r) = equipment::centre(slot, sign);
            (q, r, 1, q)
        } else if contact {
            // Two three-wide formations meet between q=0 and q=1.
            let q = if faction == FactionId::SideA { -1 } else { 2 };
            (q, slot * 12, 1, q)
        } else if shared_choke {
            let lane = slot / 2;
            let lane_q = (12 + (lane % 10) * 22) * sign;
            let lane_r = (lane / 10) * 40;
            (
                lane_q,
                lane_r,
                9,
                lane_q + if slot % 2 == 0 { -4 } else { 4 },
            )
        } else {
            let q = (8 + (slot % 10) * 12) * sign;
            let r = (slot / 10) * 40;
            (q, r, 5, q)
        };
        let r = lane_r;
        let background = group >= divisions;
        let span = if background { 2 } else { span };
        let last_row = if background || contact || stationary {
            4
        } else {
            34
        };
        if !shared_choke || slot % 2 == 0 {
            for dq in -span..=span {
                for dr in -4..=last_row {
                    let position = MicroHexCoord::new(lane_q + dq, r + dr);
                    let traversable = if shared_choke {
                        dr != 12 || (0..=1).contains(&dq)
                    } else {
                        slot % 2 == 0 || dr != 12 || (1..=2).contains(&dq)
                    };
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
        }
        if mass_transfers && slot == 0 {
            let corps = transfer_corps(faction);
            let corps_hq = UnitId::new(total_divisions * MEMBERS_PER_DIVISION + group + 1);
            formations.push(
                FormationRecord::new(
                    corps,
                    FormationKind::ArmyCorps,
                    faction,
                    "Transfer Corps",
                    None,
                    u16::MAX - group as u16,
                    None,
                    Some(corps_hq),
                    true,
                )
                .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
            );
            units.push(Unit::new_with_role(
                corps_hq,
                faction,
                "Corps HQ",
                MicroHexCoord::new(q, r + 3),
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ));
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
                let position = MicroHexCoord::new(q + cohort as i32 - 1, r + member as i32 - 2);
                let front = if faction == FactionId::SideA { 2 } else { 0 };
                if options.support && (cohort == front || (cohort == 1 && member == 2)) {
                    use ech_sim::BattalionType::*;
                    // Keep all specialists out of the direct engagement. The
                    // defender's AT and engineer share an adjacent stack.
                    let heavy = slot / 2 % 2 == 1;
                    let attacker = (slot % 2 == 0) == (faction == FactionId::SideA);
                    let kind = match (cohort, member) {
                        (1, _) if heavy => HeavyAntiAir,
                        (1, _) => LightAntiAir,
                        (_, 0) if attacker => LightArmour,
                        (_, 0) => Infantry,
                        (_, 1) if heavy => HeavyAntiTank,
                        (_, 1) => LightAntiTank,
                        _ => CombatEngineer,
                    };
                    let position = if contact && kind == CombatEngineer {
                        MicroHexCoord::new(position.q(), r - 1)
                    } else {
                        position
                    };
                    units.push(Unit::new_battalion(
                        id,
                        faction,
                        "Battalion",
                        position,
                        kind,
                    ));
                    continue;
                }
                units.push(if options.artillery && cohort == 1 && member < 2 {
                    use ech_sim::BattalionType::*;
                    // Keep the original direct participants (+7 and +11)
                    // and rotate a support pair in the middle Regiment.
                    let classes = [
                        LightArtillery,
                        MediumArtillery,
                        HeavyArtillery,
                        SuperHeavyArtillery,
                    ];
                    let index = (slot as usize + group as usize + member as usize) % classes.len();
                    let class = classes.get(index).ok_or("invalid support index")?;
                    Unit::new_battalion(id, faction, "Artillery", position, *class)
                } else if options.roles {
                    let kinds = ech_sim::BattalionType::MANOEUVRE;
                    // Rotate the six types between Divisions. Offset one
                    // side so adjacent battles exercise different matchups.
                    let index = (slot as usize / 2
                        + (group % 2) as usize
                        + cohort as usize * 3
                        + member as usize)
                        % kinds.len();
                    let kind = kinds.get(index).ok_or("invalid role index")?;
                    Unit::new_battalion(id, faction, "Battalion", position, *kind)
                } else {
                    Unit::new(
                        id,
                        faction,
                        "Battalion",
                        position,
                        MovementProfile::ProvisionalGround,
                    )
                });
            }
        }
        if !background {
            // The group admission horizon is 192 ticks per recipient.
            // A 12-row ordinary march reaches the near hill through an open
            // lane even for super-heavy units. Transport keeps the full route.
            let short_march = options.artillery
                && (options.strategic == Some(Case::March)
                    || (options.strategic == Some(Case::Mixed) && slot % 2 == 1));
            requests.push(RelocationRequest {
                issuing_faction: faction,
                formation: division,
                hq_destination: if short_march {
                    MicroHexCoord::new(q + 1, r + 12)
                } else {
                    MicroHexCoord::new(q, r + 25)
                },
                facing: HexDirection::SouthEast,
            });
        }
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
    if mass_transfers {
        state.enable_personnel(ech_sim::PersonnelConfig::v1(
            [ech_sim::PersonnelPools::default(); 2],
            ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
        ))?;
        state.enable_named_commanders(1)?;
    }
    Ok((state, requests))
}

struct Planning {
    preview_ns: Vec<u128>,
    admission_ns: Vec<u128>,
    replacement_ns: Vec<u128>,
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
    options: &Options,
) -> Result<Planning, String> {
    let mut planning = Planning {
        preview_ns: Vec::new(),
        admission_ns: Vec::new(),
        replacement_ns: Vec::new(),
        work: Vec::new(),
        routing: RoutingWork::default(),
        ids: Vec::new(),
    };
    for request in requests {
        issue_one(state, *request, options, &mut planning)?;
    }
    if let Some(mode) = options.replacement {
        let previous = std::mem::take(&mut planning.ids);
        for (request, plan_id) in requests.iter().zip(previous) {
            let started = Instant::now();
            if matches!(mode, Replacement::Legacy) {
                let result = state
                    .apply_faction_command(
                        request.issuing_faction,
                        &ech_sim::GameCommand::CancelFormationRelocation {
                            issuing_faction: request.issuing_faction,
                            plan_id,
                        },
                    )
                    .map_err(|error| format!("cancel authority: {error:?}"))?;
                if !matches!(
                    result,
                    CommandResult::FormationRelocation(RelocationCommandResult::Cancelled { .. })
                ) {
                    return Err(format!("replacement cancellation: {result:?}"));
                }
            }
            let mut replacement = *request;
            replacement.hq_destination =
                MicroHexCoord::new(request.hq_destination.q(), request.hq_destination.r() + 2);
            issue_one(state, replacement, options, &mut planning)?;
            planning.replacement_ns.push(started.elapsed().as_nanos());
        }
    }
    Ok(planning)
}

fn issue_one(
    state: &mut GameState,
    request: RelocationRequest,
    options: &Options,
    planning: &mut Planning,
) -> Result<(), String> {
    let started = Instant::now();
    let (command, routing_work) = routing::review(state, request, options.exact, options.player)
        .map_err(|error| format!("preview {:?}: {error:?}", request.formation))?;
    planning.preview_ns.push(started.elapsed().as_nanos());
    planning.routing.add(routing_work);
    let started = Instant::now();
    let result = state
        .apply_faction_command(request.issuing_faction, &command)
        .map_err(|error| format!("command authority: {error:?}"))?;
    planning.admission_ns.push(started.elapsed().as_nanos());
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = result
    else {
        return Err(format!("admission {:?}: {result:?}", request.formation));
    };
    let plan = state
        .relocation_plan(plan_id)
        .ok_or("missing admitted plan")?;
    planning.work.push(plan.preview.work);
    planning.ids.push(plan_id);
    Ok(())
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
    let active_members = requests.len() as u32 * MEMBERS_PER_DIVISION;
    let background_positions = state
        .units()
        .filter(|unit| unit.id().value() > active_members)
        .map(|unit| (unit.id(), unit.position()))
        .collect::<Vec<_>>();
    let planning = issue(&mut state, requests, options)?;
    let mut ticks_ns = Vec::new();
    let mut active_ticks_ns = Vec::new();
    let mut maximum_backlog = 0;
    let mut first_idle_tick = None;
    let mut tail_samples = Vec::with_capacity(ticks as usize);
    let tick_work_before = state.work_diagnostics();
    for tick in 0..ticks {
        let backlog = state.active_movement_order_ids().len();
        maximum_backlog = maximum_backlog.max(backlog);
        let work_before = state.work_diagnostics();
        let started = Instant::now();
        state.advance_one_tick();
        let elapsed = started.elapsed().as_nanos();
        ticks_ns.push(elapsed);
        let work = state.work_diagnostics().since(work_before);
        tail_samples.push((elapsed, tick, backlog, work));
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
    if !options.exact
        && !options.player
        && planning.routing.shared_searches
            > requests.len() * if options.replacement.is_some() { 2 } else { 1 }
    {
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
    if background_positions.iter().any(|(id, position)| {
        state
            .unit(*id)
            .is_none_or(|unit| unit.position() != *position)
    }) {
        return Err("background idle unit was moved during unrelated march".into());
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
    tail_samples.sort_unstable_by_key(|(ns, tick, _, _)| (std::cmp::Reverse(*ns), *tick));
    let largest_ticks = tail_samples.iter().take(8).map(|&(elapsed_ns, tick, backlog, work)| json!({"tick":tick, "elapsed_ns":elapsed_ns, "backlog":backlog,"movement_searches":work.movement_searches,"movement_nodes":work.movement_nodes_visited,"command_summary_units":work.command_summary_units,"front_reconciliations":work.front_line_reconciliations,"hq_reservation_visits":work.headquarters_reservation_visits})).collect::<Vec<_>>();
    let timing = json!({
        "largest_ticks":largest_ticks,
        "preview_ns":statistics(planning.preview_ns), "admission_ns":statistics(planning.admission_ns),
        "replacement_ns":statistics(planning.replacement_ns),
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
    issue(&mut uninterrupted, requests, options)?;
    let mut trace = Vec::new();
    if options.trace {
        trace.push(
            FrozenSimulation::capture(&uninterrupted)
                .and_then(|f| f.canonical_digest())
                .map_err(message)?,
        );
    }
    let mut positions = uninterrupted
        .units()
        .map(|unit| (unit.id(), unit.position()))
        .collect::<Vec<_>>();
    for _ in 0..CHECKPOINT_TICK {
        advance_with_physical_checks(
            &mut uninterrupted,
            &mut positions,
            requests.len() as u32 * MEMBERS_PER_DIVISION,
        )?;
        if options.trace {
            trace.push(
                FrozenSimulation::capture(&uninterrupted)
                    .and_then(|f| f.canonical_digest())
                    .map_err(message)?,
            );
        }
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
        advance_with_physical_checks(
            &mut uninterrupted,
            &mut positions,
            requests.len() as u32 * MEMBERS_PER_DIVISION,
        )?;
        if options.trace {
            trace.push(
                FrozenSimulation::capture(&uninterrupted)
                    .and_then(|f| f.canonical_digest())
                    .map_err(message)?,
            );
        }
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
        "final_authority_digest":final_digest, "friendly_adjacent_movement_and_capacity_checked":true, "authority_trace": trace,
    }))
}

fn advance_with_physical_checks(
    state: &mut GameState,
    positions: &mut [(UnitId, MicroHexCoord)],
    active_members: u32,
) -> Result<(), String> {
    state.advance_one_tick();
    for (id, previous) in positions {
        let unit = state.unit(*id).ok_or("marching unit disappeared")?;
        let position = unit.position();
        if id.value() > active_members && *previous != position {
            return Err(format!("unrelated march moved idle unit {id:?}"));
        }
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
