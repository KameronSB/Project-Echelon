//! Disk/process continuation evidence: the writer exits before a fresh reader
//! process restores authoritative state without running a scenario constructor.
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

use ech_core::{
    Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
    generate_synthetic_map, imported_map::ImportedMap,
};
use ech_sim::{
    ArmyFormationResult, CommandResult, CorpsCreationResult, DefensiveEncounterCase,
    EncounterRules, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    FrontLineCommandResult, FrontLineEdge, FrontLineObjectiveMode, FrontLineObjectiveRequest,
    FrontLineObjectiveSpec, FrozenSimulation, GameCommand, GameState, HexDirection,
    MovementProfile, OffensiveExecutionAction, OffensivePlanCommandResult, OperationalAssignment,
    RelocationRequest, ReserveFormationResult, SaveMetadata, SimTick, TerritorialControl, Unit,
    UnitId, build_defensive_encounter, build_objective_encounter, build_playable_encounter,
    build_provisional_scenario, decode_save, encode_save, map_fingerprint,
};
use serde_json::{Value, json};

const CASES: &[&str] = &[
    "movement",
    "combat",
    "hold",
    "capture",
    "relocation-moving",
    "relocation-held",
    "encounter-live",
    "encounter-terminal",
    "hierarchy-expiry",
    "army-reserve",
];

fn scratch(name: &str) -> PathBuf {
    std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/save-load-v1/process"),
            |root| PathBuf::from(root).join("save-load-v1/process"),
        )
        .join(format!("{name}-{}", std::process::id()))
}

#[test]
fn disk_save_exit_new_process_load_and_continue() {
    let directory = scratch("continuation");
    run_disk_cases(CASES, &directory);
}

#[test]
#[ignore = "requires existing Northern Italy V3 assets; explicit disk/process continuation with no fallback or generation"]
fn external_v3_disk_process_frontline_continuation() {
    assert!(
        v3_directory().join("northern_italy.echmap").is_file(),
        "Northern Italy V3 package missing: {}; this test never falls back or regenerates assets",
        v3_directory().display()
    );
    run_disk_cases(
        &["v3-frontline-100", "v3-frontline-300"],
        &scratch("v3-continuation"),
    );
}

fn run_disk_cases(cases: &[&str], directory: &Path) {
    fs::create_dir_all(directory).unwrap();
    for case in cases {
        for (index, phase) in ["write", "read", "read"].into_iter().enumerate() {
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "save_load_process_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ECH_SAVE_PROCESS_PHASE", phase)
                .env("ECH_SAVE_PROCESS_CASE", case)
                .env("ECH_SAVE_PROCESS_DIR", directory)
                .output()
                .unwrap();
            fs::write(
                directory.join(format!("{case}-{phase}-{index}.stdout.log")),
                &output.stdout,
            )
            .unwrap();
            fs::write(
                directory.join(format!("{case}-{phase}-{index}.stderr.log")),
                &output.stderr,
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
}

#[test]
#[ignore = "child worker invoked by disk_save_exit_new_process_load_and_continue"]
fn save_load_process_worker() {
    let Ok(phase) = std::env::var("ECH_SAVE_PROCESS_PHASE") else {
        return;
    };
    let case = std::env::var("ECH_SAVE_PROCESS_CASE").unwrap();
    let directory = PathBuf::from(std::env::var_os("ECH_SAVE_PROCESS_DIR").unwrap());
    let save = directory.join(format!("{case}.echsave"));
    let checkpoint = directory.join(format!("{case}-checkpoint.bin"));
    let trace = directory.join(format!("{case}-trace.json"));
    if phase == "measure" {
        measure(&case, &directory);
        return;
    }
    let mut state = if phase == "write" {
        let state = fixture(&case);
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        fs::write(&checkpoint, snapshot.canonical_bytes().unwrap()).unwrap();
        let bytes = encode_save(&metadata(&case), &snapshot).unwrap();
        let mut file = File::create(&save).unwrap();
        file.write_all(&bytes).unwrap();
        file.sync_all().unwrap();
        state
    } else {
        // This branch loads only immutable map data, never a scenario/OOB/opening order.
        let bytes = fs::read(&save).unwrap();
        let (loaded_metadata, simulation) = decode_save(&bytes).unwrap();
        assert_eq!(loaded_metadata, metadata(&case));
        let state = simulation.restore(map_for(&case)).unwrap();
        assert_eq!(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            fs::read(&checkpoint).unwrap(),
            "saved boundary must be exact"
        );
        state
    };
    let result = continue_trace(&mut state, &case);
    if phase == "write" {
        fs::write(trace, serde_json::to_vec(&result).unwrap()).unwrap();
    } else {
        let expected: Value = serde_json::from_slice(&fs::read(trace).unwrap()).unwrap();
        fs::write(
            directory.join(format!("{case}-read-trace.json")),
            serde_json::to_vec(&result).unwrap(),
        )
        .unwrap();
        for (index, (actual, expected)) in result
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
            .enumerate()
        {
            for field in ["canonical", "commands", "tick", "work_comparable"] {
                assert_eq!(
                    actual[field], expected[field],
                    "continuation sample {index}, field {field}"
                );
            }
        }
    }
    println!(
        "Project Echelon {case}/{phase}: disk boundary and 140 continuation samples verified at final tick {}",
        state.clock().elapsed()
    );
}

fn metadata(case: &str) -> SaveMetadata {
    SaveMetadata {
        name: format!("process-{case}"),
        scenario: case.into(),
        map_fingerprint: map_fingerprint(&map_for(case)),
        content_fingerprint: "1".repeat(64),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    }
}

fn flat_map(radius: u32) -> MicroHexMap {
    let mut map = MicroHexMap::new();
    for coordinate in MicroHexCoord::new(0, 0)
        .checked_within_radius(radius)
        .unwrap()
    {
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    map
}

fn map_for(case: &str) -> MicroHexMap {
    match case {
        "movement" | "hierarchy-expiry" | "ordinary" => {
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap()
        }
        "combat" => flat_map(4),
        "army-reserve" => flat_map(18),
        "larger" => flat_map(30),
        "v3-frontline-100" | "v3-frontline-300" => {
            let imported = ImportedMap::load(&v3_directory()).unwrap();
            assert_eq!(imported.metadata["candidate"]["scenario_version"], 3);
            imported.map
        }
        _ => {
            ImportedMap::load(
                &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../assets/scenarios/northern_italy"),
            )
            .unwrap()
            .map
        }
    }
}

fn v3_directory() -> PathBuf {
    std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    )
}

fn fixture(case: &str) -> GameState {
    let map = map_for(case);
    match case {
        "movement" | "ordinary" => {
            let mut state = build_provisional_scenario(map).unwrap();
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1001),
                destination: MicroHexCoord::new(-6, -2),
            });
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(1001),
                destination: MicroHexCoord::new(-5, -3),
            });
            state.advance_ticks(3);
            assert!(
                state
                    .order(UnitId::new(1001))
                    .unwrap()
                    .active_route()
                    .is_some()
            );
            state
        }
        "combat" => {
            let mut state = GameState::new(map);
            for (id, faction, position) in [
                (1, FactionId::SideA, MicroHexCoord::new(0, 0)),
                (2, FactionId::SideB, MicroHexCoord::new(1, 0)),
            ] {
                state
                    .insert_unit(Unit::new(
                        UnitId::new(id),
                        faction,
                        "combat witness",
                        position,
                        MovementProfile::ProvisionalGround,
                    ))
                    .unwrap();
            }
            state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: vec![UnitId::new(1)],
                target: MicroHexCoord::new(1, 0),
            });
            state.advance_ticks(3);
            assert!(state.active_combat_at(MicroHexCoord::new(1, 0)).is_some());
            state
        }
        "hold" | "capture" => {
            let mut demo = build_objective_encounter(map).unwrap();
            let capture = case == "capture";
            let preview = demo
                .state
                .preview_frontline_objective(FrontLineObjectiveRequest {
                    issuing_faction: FactionId::SideA,
                    source: demo.player_source,
                    execution_source: None,
                    objective: FrontLineObjectiveSpec {
                        target: if capture {
                            demo.capture_target
                        } else {
                            demo.hold_target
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
            demo.state
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::SetFrontLineObjective {
                        preview: Box::new(preview),
                    },
                )
                .unwrap();
            demo.state.advance_ticks(if capture { 37 } else { 8 });
            demo.state
        }
        "relocation-moving" | "relocation-held" => {
            let mut encounter = build_playable_encounter(
                map,
                EncounterRules {
                    deadline_ticks: 800,
                    hold_ticks: 400,
                    ..EncounterRules::default()
                },
            )
            .unwrap();
            let preview = encounter
                .state
                .preview_formation_relocation(RelocationRequest {
                    issuing_faction: FactionId::SideA,
                    formation: encounter.player_formation,
                    hq_destination: MicroHexCoord::new(-8, -3),
                    facing: HexDirection::East,
                })
                .unwrap();
            encounter
                .state
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::RepositionFormation {
                        preview: Box::new(preview),
                    },
                )
                .unwrap();
            encounter
                .state
                .advance_ticks(if case == "relocation-held" { 200 } else { 13 });
            encounter.state
        }
        "encounter-live" | "encounter-terminal" => {
            let mut encounter = build_playable_encounter(map, EncounterRules::default()).unwrap();
            encounter
                .state
                .advance_ticks(if case == "encounter-live" { 39 } else { 600 });
            assert_eq!(
                encounter.state.playable_encounter().unwrap().terminal(),
                case == "encounter-terminal"
            );
            encounter.state
        }
        "hierarchy-expiry" => {
            let mut state = build_provisional_scenario(map).unwrap();
            let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = state
                .apply_command(&GameCommand::CreateCorps {
                    issuing_faction: FactionId::SideA,
                    subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
                })
            else {
                panic!("actual runtime Corps required")
            };
            let mut definition = state.oob().definition().clone();
            let record = definition
                .formations
                .iter_mut()
                .find(|r| r.id() == FormationId::new(115))
                .unwrap();
            *record = FormationRecord::new(
                record.id(),
                FormationKind::AdHocGroup,
                record.faction(),
                record.technical_label(),
                record.administrative_parent(),
                record.display_slot(),
                record.unit(),
                record.hq_unit(),
                record.is_active(),
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
            definition
                .operational_assignments
                .push(OperationalAssignment {
                    assignment_id: 500,
                    assignee: FormationId::new(115),
                    operational_parent: corps_id,
                    effective_tick: SimTick::new(0),
                    expiry_tick: Some(SimTick::new(10)),
                    sequence: 500,
                });
            state.install_order_of_battle(definition).unwrap();
            state.advance_ticks(5);
            assert_eq!(
                state
                    .oob()
                    .effective_parent(FormationId::new(115), state.clock().elapsed())
                    .unwrap()
                    .id(),
                corps_id
            );
            state
        }
        "v3-frontline-100" | "v3-frontline-300" => {
            let mut encounter =
                build_defensive_encounter(map, DefensiveEncounterCase::Reinforcement).unwrap();
            encounter
                .state
                .advance_ticks(if case == "v3-frontline-100" { 100 } else { 300 });
            assert!(encounter.state.front_line_order(encounter.source).is_some());
            encounter.state
        }
        "army-reserve" => army_reserve_fixture(map),
        "larger" => {
            let mut state = GameState::new(map);
            let coordinates = state
                .map()
                .iter()
                .take(2_048)
                .map(|tile| tile.coordinate())
                .collect::<Vec<_>>();
            for (index, coordinate) in coordinates.into_iter().enumerate() {
                state
                    .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                    .unwrap();
                state
                    .insert_unit(Unit::new(
                        UnitId::new(index as u32 + 1),
                        FactionId::SideA,
                        "large legal witness",
                        coordinate,
                        MovementProfile::ProvisionalGround,
                    ))
                    .unwrap();
            }
            let movers = state
                .units()
                .take(128)
                .map(|unit| (unit.id(), unit.position()))
                .collect::<Vec<_>>();
            for (unit_id, position) in movers {
                assert!(matches!(
                    state.apply_command(&GameCommand::ReplaceMovementPlan {
                        unit_id,
                        destination: MicroHexCoord::new(position.q() + 12, position.r()),
                    }),
                    CommandResult::MovementPlanReplaced { .. }
                ));
            }
            state.advance_ticks(3);
            state
        }
        _ => panic!("unknown fixture"),
    }
}

fn army_reserve_fixture(map: MicroHexMap) -> GameState {
    let mut state = build_provisional_scenario(map).unwrap();
    let cells = state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    for cell in cells {
        state
            .set_control(
                cell,
                TerritorialControl::Controlled(if cell.q() <= 0 {
                    FactionId::SideA
                } else {
                    FactionId::SideB
                }),
            )
            .unwrap();
    }
    let result = state.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
    });
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result else {
        panic!("{result:?}")
    };
    let reserve = FormationId::new(115);
    let owner = state
        .oob()
        .effective_parent(reserve, state.clock().elapsed())
        .unwrap()
        .id();
    let result = state.apply_command(&GameCommand::SetReserveFormation {
        issuing_faction: FactionId::SideA,
        owner,
        formation: reserve,
        designated: true,
    });
    assert!(
        matches!(
            result,
            CommandResult::ReserveFormation(ReserveFormationResult::Updated(_))
        ),
        "{result:?}"
    );
    let edges = (-3..=3)
        .flat_map(|r| {
            [
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r),
                    HexDirection::East,
                ),
            ]
        })
        .collect();
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}")
    };
    state.advance_ticks(120);
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source: order_id,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(4, r)).collect(),
    });
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        panic!("{result:?}")
    };
    let result = state.apply_command(&GameCommand::SetOffensiveExecution {
        issuing_faction: FactionId::SideA,
        plan_id,
        action: OffensiveExecutionAction::Execute,
    });
    assert!(
        matches!(
            result,
            CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(_))
        ),
        "{result:?}"
    );
    state.advance_ticks(60);
    assert!(
        state
            .offensive_plan(plan_id)
            .unwrap()
            .execution
            .participants
            .is_empty(),
        "Army intent must retain delegated Corps execution"
    );
    state
}

fn continue_trace(state: &mut GameState, case: &str) -> Value {
    state.reset_work_diagnostics();
    let mut samples = Vec::new();
    for offset in 0..140 {
        let mut commands = Vec::new();
        if matches!(offset, 5 | 11 | 17) {
            let id = if case == "combat" { 1 } else { 1001 };
            let destination = if offset == 5 {
                MicroHexCoord::new(999, 999)
            } else {
                MicroHexCoord::new(-7, -2)
            };
            let command = if offset == 17 {
                GameCommand::AppendMovementWaypoint {
                    unit_id: UnitId::new(id),
                    destination,
                }
            } else {
                GameCommand::ReplaceMovementPlan {
                    unit_id: UnitId::new(id),
                    destination,
                }
            };
            let result = state.apply_faction_command(FactionId::SideA, &command);
            commands.push(
                json!({"tick": state.clock().elapsed(), "command": command, "result": result}),
            );
        }
        if offset == 29 && matches!(case, "movement" | "hierarchy-expiry") {
            let command = GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![FormationId::new(130), FormationId::new(140)],
            };
            let result = state.apply_faction_command(FactionId::SideA, &command);
            assert!(matches!(
                result,
                Ok(CommandResult::CorpsCreation(
                    CorpsCreationResult::Created { .. }
                ))
            ));
            commands.push(
                json!({"tick": state.clock().elapsed(), "command": command, "result": result}),
            );
        }
        state.advance_one_tick();
        if case == "hierarchy-expiry" && offset == 10 {
            assert!(
                state
                    .oob()
                    .effective_parent(FormationId::new(115), state.clock().elapsed())
                    .is_none(),
                "temporary ad hoc attachment must expire without administrative reparenting"
            );
        }
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        state.validate_destination_intent_index().unwrap();
        let frozen = FrozenSimulation::capture(state).unwrap();
        let work = state.work_diagnostics();
        let mut comparable_work = work;
        // The sector partition cache is purely derived and rebuilt on demand after
        // restore. Keep its cold-cache cost in raw evidence, but compare every other
        // work counter plus exact canonical authority and same-tick commands.
        comparable_work.front_line_partitions = 0;
        samples.push(json!({"tick":state.clock().elapsed(), "commands": commands,
            "canonical":frozen.canonical_digest().unwrap(), "work":format!("{work:?}"),
            "work_comparable":format!("{comparable_work:?}")}));
    }
    json!(samples)
}

fn measure(case: &str, directory: &Path) {
    let mut state = fixture(case);
    let identity = metadata(case);
    let mut samples = Vec::new();
    for iteration in 0..12 {
        let started = Instant::now();
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let snapshot_ns = started.elapsed().as_nanos();
        let started = Instant::now();
        let bytes = encode_save(&identity, &snapshot).unwrap();
        let encode_ns = started.elapsed().as_nanos();
        let path = directory.join(format!("measure-{case}.echsave"));
        let started = Instant::now();
        let mut file = File::create(&path).unwrap();
        file.write_all(&bytes).unwrap();
        file.sync_all().unwrap();
        let write_flush_ns = started.elapsed().as_nanos();
        let started = Instant::now();
        let mut loaded = Vec::new();
        File::open(&path).unwrap().read_to_end(&mut loaded).unwrap();
        let read_ns = started.elapsed().as_nanos();
        let started = Instant::now();
        let (_, decoded) = decode_save(&loaded).unwrap();
        let decode_ns = started.elapsed().as_nanos();
        let started = Instant::now();
        let mut restored = decoded.restore(state.map().clone()).unwrap();
        let restore_ns = started.elapsed().as_nanos();
        assert_eq!(
            FrozenSimulation::capture(&restored)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            snapshot.canonical_bytes().unwrap()
        );
        let started = Instant::now();
        for _ in 0..100 {
            std::hint::black_box(state.clock().elapsed());
        }
        let idle_read_100_ns = started.elapsed().as_nanos();
        state.reset_work_diagnostics();
        restored.reset_work_diagnostics();
        let started = Instant::now();
        state.advance_one_tick();
        let tick_ns = started.elapsed().as_nanos();
        let started = Instant::now();
        restored.advance_one_tick();
        let restored_tick_ns = started.elapsed().as_nanos();
        assert_eq!(state.work_diagnostics(), restored.work_diagnostics());
        assert_eq!(
            FrozenSimulation::capture(&restored)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap()
        );
        samples.push(json!({"iteration": iteration, "snapshot_ns":snapshot_ns, "encode_ns":encode_ns,
            "write_flush_ns":write_flush_ns, "read_ns":read_ns, "decode_ns":decode_ns, "restore_ns":restore_ns,
            "idle_read_100_ns":idle_read_100_ns, "baseline_tick_ns":tick_ns,
            "restored_tick_ns":restored_tick_ns, "file_bytes":bytes.len()}));
    }
    fs::write(
        directory.join(format!("measure-{case}.json")),
        serde_json::to_vec_pretty(&json!({
            "fixture":case,"units":state.units().len(),"map_cells":state.map().len(),
            "movement_histories":state.orders().len(), "profile":"debug", "samples":samples
        }))
        .unwrap(),
    )
    .unwrap();
}
