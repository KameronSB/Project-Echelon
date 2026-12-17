//! Shared headless inputs and measurement boundaries for both revisions.
mod personnel_fixture;

use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::{
    ArmyFormationResult, CommandResult, FactionId, FormationId, FrontLineCommandResult,
    FrontLineEdge, FrozenSimulation, GameCommand, GameState, HexDirection,
    OffensiveExecutionAction, OffensiveExecutionPhase, OffensivePlanCommandResult,
    RiverCrossingRules, RiverCrossings, UnitId, build_northern_italy_free_play,
};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf, time::Instant};

/// Instrumentation called outside the timed interval. The pre-feature revision
/// has no intelligence counters, so the manual probe reports no such data.
pub trait Probe: Default {
    fn configure(_game: &mut GameState) -> Result<(), String> {
        Ok(())
    }
    fn begin(&mut self, _game: &mut GameState) {}
    fn observe(&mut self, _game: &GameState) {}
    fn report(self, _game: &GameState) -> Result<Value, String> {
        Ok(Value::Null)
    }
}

pub fn run<P: Probe>(mode: &str) -> Result<(), String> {
    let output = env::args_os().nth(1).ok_or("provide output JSON path")?;
    let dir = env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&dir).map_err(|error| error.to_string())?;
    let rivers = RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1())
        .map_err(|error| format!("{error:?}"))?;
    let mut game = build_northern_italy_free_play(data.map, rivers)?;
    let mut cases = vec![measure::<P>("free_play", &game)?];
    start_army_attack(&mut game)?;
    cases.push(measure::<P>("army_attack", &game)?);
    for size in [1_000, 5_000, 10_000, 20_000] {
        cases.push(measure::<P>(
            "synthetic",
            &personnel_fixture::fixture(size)?,
        )?);
    }
    let data = json!({
        "mode": mode,
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "scope": "Headless advance_one_tick only. Setup, cloning, player commands, diagnostics and canonical encoding excluded.",
        "memory": "Exact final canonical snapshot length. Excludes caches and allocator overhead.",
        "cases": cases,
    });
    fs::write(
        output,
        serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn measure<P: Probe>(case: &str, initial: &GameState) -> Result<Value, String> {
    let mut samples = Vec::new();
    let mut previous = None;
    for _ in 0..3 {
        let mut game = initial.clone();
        let start = Instant::now();
        P::configure(&mut game)?;
        let configure_ns = start.elapsed().as_nanos();
        let mut phases = Vec::new();
        if case == "army_attack" {
            // Include the initial wave of execution, before the army settles.
            phases.push(window::<P>(&mut game, "active", 384)?);
        } else {
            phases.push(window::<P>(&mut game, "initial", 160)?);
            phases.push(window::<P>(&mut game, "settled", 384)?);
        }
        if case == "synthetic" {
            // Same review deadlines, first with no intervention and then
            // with a single player order. Cloning is outside both intervals.
            phases.push(window::<P>(&mut game.clone(), "control", 8)?);
            phases.push(window::<P>(&mut game, "one_move", 8)?);
        }
        game.validate_combat_indexes()
            .map_err(|e| format!("{e:?}"))?;
        let bytes = FrozenSimulation::capture(&game)
            .and_then(|f| f.canonical_bytes())
            .map_err(|e| e.to_string())?;
        let digest = blake3::hash(&bytes).to_hex().to_string();
        if previous.as_ref().is_some_and(|prior| *prior != digest) {
            return Err(format!("{case}: repeated final authority differed"));
        }
        previous = Some(digest.clone());
        samples.push(json!({
            "configure_ns": configure_ns, "phases": phases,
            "authority_digest": digest, "authority_serialized_bytes": bytes.len(),
        }));
    }
    Ok(json!({
        "case": case, "physical_units": initial.units().len(),
        "commandable_formations": initial.oob().formations()
            .filter(|record| record.capabilities().is_independently_commandable()).count(),
        "samples": samples,
    }))
}

fn window<P: Probe>(game: &mut GameState, name: &str, ticks: usize) -> Result<Value, String> {
    let mut probe = P::default();
    probe.begin(game);
    let before = game.work_diagnostics();
    if name == "one_move" {
        let result = country_order(
            game,
            GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(-2, 0),
            },
        )?;
        if !matches!(result, CommandResult::MovementPlanReplaced { .. }) {
            return Err(format!("single local order failed: {result:?}"));
        }
    }
    let mut timings = Vec::with_capacity(ticks);
    let mut change_ticks = 0;
    for _ in 0..ticks {
        let start = Instant::now();
        let changed = game.advance_one_tick();
        timings.push(start.elapsed().as_nanos());
        change_ticks += usize::from(changed);
        probe.observe(game);
    }
    let work = game.work_diagnostics().since(before);
    let intelligence = probe.report(game)?;
    timings.sort_unstable();
    let quantile = |percent: usize| timings.get((ticks * percent).div_ceil(100) - 1);
    Ok(json!({
        "phase": name, "ticks": ticks, "change_ticks": change_ticks,
        "median_tick_ns": quantile(50), "p95_tick_ns": quantile(95),
        "p99_tick_ns": quantile(99), "max_tick_ns": timings.last(),
        "total_tick_ns": timings.iter().sum::<u128>(),
        "summary_units": work.command_summary_units, "summary_children": work.command_summary_children,
        "offensive_plans_reconsidered": work.offensive_plans_reconsidered,
        "intelligence": intelligence,
    }))
}

fn country_order(game: &mut GameState, command: GameCommand) -> Result<CommandResult, String> {
    let actor = game
        .unique_country_for_faction(FactionId::SideA)
        .ok_or("missing country A")?;
    game.apply_country_command(actor, &command)
        .map_err(|e| format!("{e:?}"))
}

/// Same real operation as tests/command_reinforcement.rs, no modified stats.
fn start_army_attack(game: &mut GameState) -> Result<(), String> {
    let issuing_faction = FactionId::SideA;
    let actor = game
        .unique_country_for_faction(issuing_faction)
        .ok_or("missing country A")?;
    let subordinate_formations = game
        .independent_commands(actor)
        .iter()
        .map(|r| r.formation)
        // Hold back Country A's third Division, as in the reinforcement fixture.
        .filter(|id| *id != FormationId::new(140))
        .collect();
    let result = country_order(
        game,
        GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations,
        },
    )?;
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = result
    else {
        return Err(format!("form Army: {result:?}"));
    };
    if corps.len() != 2
        || game
            .effective_operational_manoeuvre_battalion_ids(army)
            .len()
            != 25
    {
        return Err("unexpected Free Play Army composition".into());
    }
    let edges = (-3..=0)
        .flat_map(|r| {
            let friendly = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(
                    friendly,
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(friendly, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = country_order(
        game,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction,
            commanding_formation: army,
            edges,
        },
    )?;
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        return Err(format!("Army source: {result:?}"));
    };
    let result = country_order(
        game,
        GameCommand::CreateOffensivePlan {
            issuing_faction,
            source,
            objective_cells: (-3..=0).map(|r| MicroHexCoord::new(2, r)).collect(),
        },
    )?;
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        return Err(format!("Army plan: {result:?}"));
    };
    let result = country_order(
        game,
        GameCommand::SetOffensiveExecution {
            issuing_faction,
            plan_id,
            action: OffensiveExecutionAction::Execute,
        },
    )?;
    if game
        .offensive_plan(plan_id)
        .is_none_or(|p| p.execution.phase != OffensiveExecutionPhase::Active)
    {
        return Err(format!("execute Army plan: {result:?}"));
    }
    Ok(())
}
