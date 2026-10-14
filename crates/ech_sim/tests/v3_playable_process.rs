//! Existing external assets and ordinary commands only. A writer exits before
//! two fresh readers restore and compare every authoritative continuation tick.
use std::{fs, path::PathBuf, process::Command};

use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::{
    CommandResult, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    FrontLineObjectiveMode, FrontLineObjectiveRequest, FrontLineObjectiveSpec, FrozenSimulation,
    GameCommand, GameState, HexDirection, OperationalAssignment, RelocationCommandResult,
    RelocationRequest, RelocationStatus, SaveMetadata, SimTick, UnitId, V3_PLAYABLE_PLAYER,
    V3_PLAYABLE_PLAYER_HQ_DESTINATION, V3_PLAYABLE_SCENARIO_ID, V3_PLAYABLE_TARGET,
    build_v3_playable_encounter, decode_save, encode_save, map_fingerprint, v3_playable_rules,
};
use serde_json::{Value, json};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../map-generation/output/northern-italy-v3")
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 assets; never falls back or regenerates"]
fn v3_playable_disk_exit_relaunch_same_input_continuation() {
    let directory = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/v3-playable-integration-v1/process")
            },
            |root| PathBuf::from(root).join("v3-playable-integration-v1/process"),
        )
        .join(std::process::id().to_string());
    fs::create_dir_all(&directory).unwrap();
    for case in [
        "movement",
        "combat",
        "hold",
        "capture",
        "relocation-moving",
        "relocation-held",
        "temporary-attachment",
        "terminal",
    ] {
        for (iteration, phase) in ["write", "read", "read"].into_iter().enumerate() {
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "v3_playable_process_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ECH_V3_PROCESS_PHASE", phase)
                .env("ECH_V3_PROCESS_CASE", case)
                .env("ECH_V3_PROCESS_DIRECTORY", &directory)
                .output()
                .unwrap();
            fs::write(
                directory.join(format!("{case}-{phase}-{iteration}.log")),
                &output.stdout,
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{case}/{phase}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
    println!("V3 process evidence: {}", directory.display());
}

fn fixture(case: &str, imported: &ImportedMap) -> GameState {
    let encounter = build_v3_playable_encounter(imported, v3_playable_rules()).unwrap();
    let source = encounter.player_source;
    let mut state = encounter.state;
    match case {
        "movement" => {
            assert!(matches!(
                state.apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::IssueAdvanceTo {
                        unit_id: UnitId::new(1009),
                        destination: V3_PLAYABLE_PLAYER_HQ_DESTINATION,
                        append: false
                    }
                ),
                Ok(CommandResult::DestinationIntentSet { .. })
            ));
            state.advance_ticks(3);
            assert!(
                state
                    .order(UnitId::new(1009))
                    .unwrap()
                    .active_route()
                    .is_some()
            );
        }
        "combat" => {
            for _ in 0..384 {
                state.advance_one_tick();
                if state.active_combat_at(V3_PLAYABLE_TARGET).is_some() {
                    break;
                }
            }
            assert!(state.active_combat_at(V3_PLAYABLE_TARGET).is_some());
        }
        "hold" | "capture" => {
            let capture = case == "capture";
            let preview = state
                .preview_frontline_objective(FrontLineObjectiveRequest {
                    issuing_faction: FactionId::SideA,
                    source,
                    execution_source: None,
                    objective: FrontLineObjectiveSpec {
                        target: if capture {
                            MicroHexCoord::new(2, -5)
                        } else {
                            V3_PLAYABLE_TARGET
                        },
                        mode: if capture {
                            FrontLineObjectiveMode::CaptureAndHold
                        } else {
                            FrontLineObjectiveMode::Hold
                        },
                        minimum_holders: 1,
                        secure_ticks: 12,
                    },
                    relocation_handoffs: vec![],
                    offensive_handoff: None,
                })
                .unwrap();
            let result = state
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::SetFrontLineObjective {
                        preview: Box::new(preview),
                    },
                )
                .unwrap();
            assert!(matches!(result, CommandResult::FrontLineObjective(_)));
            state.advance_ticks(3);
            assert!(state.objective_for_source(source).is_some());
        }
        "relocation-moving" | "relocation-held" => {
            let preview = state
                .preview_formation_relocation(RelocationRequest {
                    issuing_faction: FactionId::SideA,
                    formation: V3_PLAYABLE_PLAYER,
                    hq_destination: V3_PLAYABLE_PLAYER_HQ_DESTINATION,
                    facing: HexDirection::East,
                })
                .unwrap();
            let result = state
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::RepositionFormation {
                        preview: Box::new(preview),
                    },
                )
                .unwrap();
            let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
                result
            else {
                panic!("{result:?}")
            };
            state.advance_ticks(3);
            if case == "relocation-held" {
                for _ in 0..150 {
                    if state.relocation_plan(plan_id).unwrap().status == RelocationStatus::Completed
                    {
                        break;
                    }
                    state.advance_one_tick();
                }
                assert_eq!(
                    state.relocation_plan(plan_id).unwrap().status,
                    RelocationStatus::Completed
                );
            } else {
                assert_eq!(
                    state.relocation_plan(plan_id).unwrap().status,
                    RelocationStatus::Moving
                );
            }
        }
        "temporary-attachment" => {
            // Initial OOB fixture injection, explicitly not a player attachment
            // command. No positions, readiness, ownership or outcome are edited.
            let mut definition = state.oob().definition().clone();
            definition.formations.push(
                FormationRecord::new(
                    FormationId::new(300),
                    FormationKind::AdHocGroup,
                    FactionId::SideA,
                    "Temporary V3 detachment fixture",
                    None,
                    8,
                    None,
                    None,
                    true,
                )
                .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
                .with_command_host(V3_PLAYABLE_PLAYER),
            );
            definition
                .operational_assignments
                .push(OperationalAssignment {
                    assignment_id: 899,
                    assignee: FormationId::new(300),
                    operational_parent: V3_PLAYABLE_PLAYER,
                    effective_tick: SimTick::ZERO,
                    expiry_tick: Some(SimTick::new(12)),
                    sequence: 899,
                });
            definition
                .operational_assignments
                .push(OperationalAssignment {
                    assignment_id: 900,
                    assignee: FormationId::new(10001),
                    operational_parent: FormationId::new(300),
                    effective_tick: SimTick::ZERO,
                    expiry_tick: Some(SimTick::new(12)),
                    sequence: 900,
                });
            state.install_order_of_battle(definition).unwrap();
            state.advance_ticks(3);
            assert_eq!(
                state
                    .oob()
                    .effective_parent(FormationId::new(10001), state.clock().elapsed())
                    .unwrap()
                    .id(),
                FormationId::new(300)
            );
        }
        "terminal" => {
            state.advance_ticks(384);
            assert!(state.playable_encounter().unwrap().terminal());
        }
        _ => panic!("unknown V3 process case"),
    }
    state
}

#[test]
#[ignore = "child worker for v3_playable_disk_exit_relaunch_same_input_continuation"]
fn v3_playable_process_worker() {
    let Ok(phase) = std::env::var("ECH_V3_PROCESS_PHASE") else {
        return;
    };
    let case = std::env::var("ECH_V3_PROCESS_CASE").unwrap();
    let directory = PathBuf::from(std::env::var_os("ECH_V3_PROCESS_DIRECTORY").unwrap());
    let imported = ImportedMap::load(&assets()).unwrap();
    let file = directory.join(format!("{case}.echsave"));
    let trace = directory.join(format!("{case}-trace.json"));
    let boundary = directory.join(format!("{case}-boundary.bin"));
    let metadata = SaveMetadata {
        name: format!("V3 {case}"),
        scenario: V3_PLAYABLE_SCENARIO_ID.into(),
        map_fingerprint: map_fingerprint(&imported.map),
        // This process test uses only the pure-Rust codec. The app's separate
        // restore tests verify its full immutable asset/scenario fingerprint.
        content_fingerprint: blake3::hash(
            &fs::read(assets().join("northern_italy.echmap")).unwrap(),
        )
        .to_hex()
        .to_string(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let mut state = if phase == "write" {
        let state = fixture(&case, &imported);
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        fs::write(&boundary, snapshot.canonical_bytes().unwrap()).unwrap();
        fs::write(&file, encode_save(&metadata, &snapshot).unwrap()).unwrap();
        state
    } else {
        // No encounter constructor/opening orders, planner, projection or ticks.
        let (loaded, snapshot) = decode_save(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(loaded, metadata);
        let state = snapshot.restore(imported.map).unwrap();
        assert_eq!(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            fs::read(&boundary).unwrap()
        );
        state
    };
    let mut samples = Vec::new();
    state.reset_work_diagnostics();
    for offset in 0..140 {
        let mut commands = Vec::new();
        if offset == 3 && case != "terminal" {
            let command = GameCommand::IssueGroupAreaAdvance {
                unit_ids: (1002..=1009).map(UnitId::new).collect(),
                target: V3_PLAYABLE_TARGET,
                append: false,
            };
            let result = state.apply_faction_command(FactionId::SideA, &command);
            assert!(
                matches!(&result, Ok(CommandResult::GroupAreaAdvance(r)) if !r.assigned.is_empty())
            );
            commands.push(json!({"command":command,"result":result}));
        }
        state.advance_one_tick();
        // Existing attachment intervals include their expiry tick.
        if case == "temporary-attachment" && state.clock().elapsed().value() > 12 {
            assert_eq!(
                state
                    .oob()
                    .effective_parent(FormationId::new(10001), state.clock().elapsed())
                    .unwrap()
                    .id(),
                FormationId::new(111)
            );
            let roster = state.effective_operational_manoeuvre_battalion_ids(V3_PLAYABLE_PLAYER);
            assert_eq!(roster.len(), 9);
            assert_eq!(
                roster
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                9
            );
        }
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        state.validate_destination_intent_index().unwrap();
        let mut work = state.work_diagnostics();
        work.front_line_partitions = 0; // disposable cold restore cache only
        samples.push(json!({"tick":state.clock().elapsed(),"commands":commands,
            "canonical":FrozenSimulation::capture(&state).unwrap().canonical_digest().unwrap(),
            "work":format!("{work:?}")}));
    }
    let samples = json!(samples);
    if phase == "write" {
        fs::write(&trace, serde_json::to_vec(&samples).unwrap()).unwrap();
    } else {
        let expected: Value = serde_json::from_slice(&fs::read(&trace).unwrap()).unwrap();
        assert_eq!(samples, expected, "V3 {case} exact same-input continuation");
    }
    println!(
        "Project Echelon V3 {case}/{phase} PASS: exact disk boundary + 140 same-input continuation ticks"
    );
}
