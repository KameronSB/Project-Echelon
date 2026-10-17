//! Repeated release measurements; timings are observations, never rule inputs.
#[path = "support/personnel_fixture.rs"]
mod personnel_fixture;

use ech_sim::{
    FactionId, FormationId, FormationKind, FormationRecord, FrozenSimulation, GameCommand,
    PersonnelConfig, PersonnelCounts, PersonnelPools, SupplyOffReplacementPolicy,
};
use serde_json::{Value, json};
use std::{fs, process::ExitCode, time::Instant};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon personnel measurement: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut results = Vec::new();
    for count in [1_000, 10_000, 20_000] {
        for case in [
            "idle",
            "normal",
            "all-deficit-scarcity",
            "all-deficit-ample",
        ] {
            let mut initial = personnel_fixture::fixture(count)?;
            let mut definition = initial.oob().definition().clone();
            let hq = ech_sim::UnitId::new(count as u32 + 1);
            initial
                .insert_unit(ech_sim::Unit::new_with_role(
                    hq,
                    FactionId::SideA,
                    "Scale parent HQ",
                    ech_core::MicroHexCoord::new(0, 0),
                    ech_sim::MovementProfile::ProvisionalGround,
                    ech_sim::UnitRole::Headquarters,
                ))
                .map_err(|e| e.to_string())?;
            definition.formations.push(
                FormationRecord::new(
                    FormationId::new(1_000_000),
                    FormationKind::ArmyCorps,
                    FactionId::SideA,
                    "Scale parent Corps",
                    None,
                    u16::MAX,
                    None,
                    Some(hq),
                    true,
                )
                .with_capabilities(ech_sim::FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
            );
            initial
                .install_order_of_battle(definition)
                .map_err(|e| e.to_string())?;
            let pools = if case == "all-deficit-scarcity" {
                PersonnelPools::new(count as u64 / 2, 0, 0, 0)
            } else if case == "all-deficit-ample" {
                PersonnelPools::new(
                    count as u64 * 100,
                    count as u64 * 500,
                    count as u64 * 50,
                    count as u64 * 20,
                )
            } else {
                PersonnelPools::new(
                    count as u64 * 10,
                    count as u64 * 20,
                    count as u64 * 2,
                    count as u64,
                )
            };
            initial.enable_personnel(PersonnelConfig::v1(
                [pools; 2],
                SupplyOffReplacementPolicy::FriendlyTerritory,
            ))?;
            if case != "idle" {
                let targets: Vec<_> = initial
                    .units()
                    .filter(|u| case.starts_with("all-deficit") || u.id().value() % 20 == 1)
                    .map(|u| (u.id(), u.role()))
                    .collect();
                for (id, role) in targets {
                    initial.set_initial_unit_personnel(
                        id,
                        if role == ech_sim::UnitRole::Headquarters {
                            PersonnelCounts::new(20, 4, 1)
                        } else {
                            PersonnelCounts::new(400, 40, 10)
                        },
                    )?;
                }
            }
            initial.enable_named_commanders(0x0045_4348)?;
            results.push(measure(count, case, initial)?);
        }
    }
    let output = std::env::args().nth(1).ok_or("provide output JSON path")?;
    fs::write(output,serde_json::to_vec_pretty(&json!({
        "profile":if cfg!(debug_assertions){"debug"}else{"release"},
        "conditions":"Windows x64 / Rust 1.98.0 / MSVC / one headless worker; ordinary scheduler; user's original game remains running; no render timings inferred",
        "scope":"3 repeats x120 fixed ticks, one explicit hierarchy attachment, 100 cached inspector/alert query batches; setup, cloning, validation and digest excluded from timed ticks",
        "memory":"authority_serialized_bytes is exact canonical snapshot size, not resident memory; use external process working-set sampler for resident observations",
        "samples":results
    })).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    Ok(())
}

fn measure(count: usize, case: &str, initial: ech_sim::GameState) -> Result<Value, String> {
    let mut samples = Vec::new();
    let mut previous = None;
    for repeat in 0..3 {
        let mut state = initial.clone();
        state.reset_personnel_work_diagnostics();
        state.reset_work_diagnostics();
        let mut ns = Vec::new();
        for _ in 0..120 {
            let start = Instant::now();
            state.advance_one_tick();
            ns.push(start.elapsed().as_nanos());
        }
        let personnel_work = state.personnel_work_diagnostics();
        let simulation_work = state.work_diagnostics();
        let start = Instant::now();
        let assignment = state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::AssignFormation {
                    issuing_faction: FactionId::SideA,
                    formation: FormationId::new(41),
                    parent: FormationId::new(1_000_000),
                    expected_membership_revision: state.operational_membership_revision(),
                },
            )
            .map_err(|e| format!("benchmark actor: {e:?}"))?;
        let mutation_ns = start.elapsed().as_nanos();
        if !matches!(
            assignment,
            ech_sim::CommandResult::CommandAssignment(
                ech_sim::CommandAssignmentResult::Assigned { .. }
            )
        ) {
            return Err(format!("benchmark assignment: {assignment:?}"));
        }
        let start = Instant::now();
        for _ in 0..100 {
            std::hint::black_box(state.faction_personnel_summary(FactionId::SideA));
            std::hint::black_box(state.formation_personnel_summary(FormationId::new(1_000_000)));
            std::hint::black_box(state.unit_personnel_status(ech_sim::UnitId::new(1)));
            std::hint::black_box(state.commanders_for_formation(FormationId::new(1_000_000)));
            std::hint::black_box(state.independent_hq_alert(FactionId::SideA));
            std::hint::black_box(
                state.eligible_command_parents(FactionId::SideA, FormationId::new(81)),
            );
        }
        let query_ns = start.elapsed().as_nanos();
        let frozen = FrozenSimulation::capture(&state).map_err(|e| e.to_string())?;
        let digest = frozen.canonical_digest().map_err(|e| e.to_string())?;
        if previous.as_ref().is_some_and(|old| old != &digest) {
            return Err("repeated benchmark authority differs".into());
        }
        previous = Some(digest.clone());
        ns.sort_unstable();
        samples.push(json!({"repeat":repeat,"median_tick_ns":ns[60],"p95_tick_ns":ns[114],"max_tick_ns":ns[119],
            "total_tick_ns":ns.iter().sum::<u128>(),"hierarchy_mutation_ns":mutation_ns,"hundred_panel_query_batches_ns":query_ns,
            "authority_serialized_bytes":frozen.canonical_bytes().map_err(|e|e.to_string())?.len(),"authority_digest":digest,
            "named_officers":state.command_personnel_state().officers().count(),"remaining_deficits":state.personnel_state().deficit_count(),"personnel_work":personnel_work,
            "command_summary_units":simulation_work.command_summary_units,"command_summary_children":simulation_work.command_summary_children}));
    }
    Ok(json!({"physical_units":count+1,"base_physical_units":count,"case":case,"samples":samples}))
}
