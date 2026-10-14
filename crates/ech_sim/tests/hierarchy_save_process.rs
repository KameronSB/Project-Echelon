//! Actual sandbox Corps/Army transactions survive writer exit and fresh readers.
//! Reader branches restore the saved OOB and never reconstruct a scenario.
use std::{fs, path::PathBuf, process::Command};

use ech_core::{MicroHexMap, imported_map::ImportedMap, imported_rivers::ImportedRivers};
use ech_sim::{
    ArmyFormationResult, CommandResult, CorpsCreationResult, FactionId, FormationId, FormationKind,
    FrozenSimulation, GameCommand, GameState, RiverCrossingRules, RiverCrossings, SaveMetadata,
    Unit, UnitId, UnitRole, build_northern_italy_river_scenario, build_northern_italy_scenario,
    decode_save, encode_save, map_fingerprint,
};

fn environment(rivers: bool) -> (MicroHexMap, RiverCrossings) {
    let directory = if rivers {
        std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            PathBuf::from,
        )
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy")
    };
    let imported = ImportedMap::load(&directory).unwrap();
    let crossings = if rivers {
        assert_eq!(
            imported.metadata["candidate"]["scenario_version"], 3,
            "river hierarchy evidence requires actual V3, never V2 fallback"
        );
        let layer = ImportedRivers::load_candidate(&directory, &imported).unwrap();
        RiverCrossings::from_imported(&layer, &imported.map, RiverCrossingRules::v1()).unwrap()
    } else {
        RiverCrossings::default()
    };
    (imported.map, crossings)
}

fn children(state: &GameState, parent: FormationId) -> Vec<FormationId> {
    state
        .oob()
        .effective_children(parent, state.clock().elapsed())
        .into_iter()
        .map(|record| record.id())
        .collect()
}

fn check_rosters(state: &GameState, army: bool) {
    let runtime = state
        .oob()
        .formations()
        .filter(|record| record.is_runtime_created())
        .collect::<Vec<_>>();
    assert_eq!(runtime.len(), if army { 3 } else { 1 });
    let corps = runtime
        .iter()
        .find(|record| {
            record.kind() == FormationKind::ArmyCorps
                && children(state, record.id()).contains(&FormationId::new(112))
        })
        .unwrap()
        .id();
    let mut actual = children(state, corps);
    actual.sort_unstable();
    assert_eq!(actual, [112, 115, 130].map(FormationId::new));
    let mut hqs = std::collections::BTreeSet::new();
    for record in &runtime {
        let hq = record.hq_unit().unwrap();
        assert!(hqs.insert(hq), "runtime commands have unique physical HQs");
        let unit = state.unit(hq).unwrap();
        assert_eq!(unit.role(), UnitRole::Headquarters);
        assert_eq!(unit.faction(), FactionId::SideA);
        assert!(unit.is_on_map());
        assert!(state.occupants_at(unit.position()).contains(&hq));
        assert_eq!(
            state.oob().hq_formation_for_unit(hq).unwrap().id(),
            record.id()
        );
    }
    for (source, expected) in [(112, 3), (115, 4), (130, 9), (140, 9)] {
        let roster = state.effective_operational_manoeuvre_battalion_ids(FormationId::new(source));
        assert_eq!(roster.len(), expected);
        assert_eq!(
            roster
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            expected
        );
    }
    if army {
        let army = runtime
            .iter()
            .find(|record| record.kind() == FormationKind::Army)
            .unwrap()
            .id();
        let army_children = children(state, army);
        assert_eq!(army_children.len(), 2);
        assert!(army_children.contains(&corps));
        let new_corps = army_children.into_iter().find(|id| *id != corps).unwrap();
        assert_eq!(children(state, new_corps), [FormationId::new(140)]);
        let roster = state.effective_operational_manoeuvre_battalion_ids(army);
        assert_eq!(roster.len(), 25);
        assert_eq!(
            roster
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            25
        );
    }
}

fn fixture(army: bool, rivers: bool) -> GameState {
    let (map, crossings) = environment(rivers);
    let mut state = if rivers {
        build_northern_italy_river_scenario(map, crossings).unwrap()
    } else {
        build_northern_italy_scenario(map).unwrap()
    };
    let before = state.clone();
    let command = GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [112, 115, 130].map(FormationId::new).to_vec(),
    };
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = state
        .apply_faction_command(FactionId::SideA, &command)
        .unwrap()
    else {
        panic!("legal sandbox Corps required");
    };
    if army {
        assert!(matches!(
            state
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::FormArmy {
                        issuing_faction: FactionId::SideA,
                        subordinate_formations: vec![corps_id, FormationId::new(140)],
                    }
                )
                .unwrap(),
            CommandResult::ArmyFormation(ArmyFormationResult::Created { .. })
        ));
    }
    for record in before.oob().formations() {
        assert_eq!(state.oob().formation(record.id()), Some(record));
    }
    for unit in before.units() {
        assert_eq!(state.unit(unit.id()), Some(unit));
        assert_eq!(state.order(unit.id()), before.order(unit.id()));
        assert_eq!(
            state.destination_intent(unit.id()),
            before.destination_intent(unit.id())
        );
    }
    assert_eq!(
        state.units().len(),
        before.units().len() + if army { 3 } else { 1 }
    );
    check_rosters(&state, army);
    state
}

fn trace(state: &mut GameState, army: bool) -> Vec<String> {
    let mut result = Vec::new();
    for _ in 0..24 {
        state.advance_one_tick();
        check_rosters(state, army);
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        result.push(
            FrozenSimulation::capture(state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    let before = FrozenSimulation::capture(state)
        .unwrap()
        .canonical_bytes()
        .unwrap();
    let repeated = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: [112, 115, 130].map(FormationId::new).to_vec(),
            },
        )
        .unwrap();
    assert!(matches!(
        repeated,
        CommandResult::CorpsCreation(CorpsCreationResult::Rejected(_))
    ));
    assert_eq!(
        FrozenSimulation::capture(state)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        before
    );
    assert!(
        state
            .apply_faction_command(
                FactionId::SideB,
                &GameCommand::FormArmy {
                    issuing_faction: FactionId::SideA,
                    subordinate_formations: vec![FormationId::new(140)],
                }
            )
            .is_err()
    );
    // Unique stable IDs cover every physical Battalion, even under the new Army.
    let ids = state
        .units()
        .map(Unit::id)
        .collect::<std::collections::BTreeSet<UnitId>>();
    assert_eq!(ids.len(), state.units().len());
    result
}

#[test]
fn hierarchy_sandbox_corps_and_army_exit_load_in_fresh_processes() {
    run_cases(&["corps", "army"]);
}

#[test]
#[ignore = "requires existing validated Northern Italy V3 river assets; no fallback or regeneration"]
fn hierarchy_v3_rivers_corps_and_army_exit_load_in_fresh_processes() {
    run_cases(&["corps-rivers", "army-rivers"]);
}

fn run_cases(cases: &[&str]) {
    let directory = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/river-crossing-v1/hierarchy-process")
            },
            |root| PathBuf::from(root).join("river-crossing-v1/hierarchy-process"),
        )
        .join(std::process::id().to_string());
    fs::create_dir_all(&directory).unwrap();
    for case in cases {
        for phase in ["write", "read", "read"] {
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "hierarchy_process_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ECH_HIERARCHY_PROCESS_DIR", &directory)
                .env("ECH_HIERARCHY_PROCESS_CASE", case)
                .env("ECH_HIERARCHY_PROCESS_PHASE", phase)
                .output()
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
#[ignore = "subprocess worker invoked by the hierarchy continuation test"]
fn hierarchy_process_worker() {
    let Ok(phase) = std::env::var("ECH_HIERARCHY_PROCESS_PHASE") else {
        return;
    };
    let case = std::env::var("ECH_HIERARCHY_PROCESS_CASE").unwrap();
    let army = case.starts_with("army");
    let rivers = case.ends_with("rivers");
    let scenario = if rivers { "italy-v3-rivers" } else { "italy" };
    let directory = PathBuf::from(std::env::var_os("ECH_HIERARCHY_PROCESS_DIR").unwrap());
    let checkpoint = directory.join(format!("{case}.checkpoint"));
    let save = directory.join(format!("{case}.echsave"));
    let trace_file = directory.join(format!("{case}.trace.json"));
    let mut state = if phase == "write" {
        let state = fixture(army, rivers);
        let frozen = FrozenSimulation::capture(&state).unwrap();
        let metadata = SaveMetadata {
            name: format!("Hierarchy sandbox {case}"),
            scenario: scenario.into(),
            map_fingerprint: map_fingerprint(state.map()),
            content_fingerprint: "1".repeat(64),
            player_faction: Some(FactionId::SideA),
            objective_demo: None,
        };
        fs::write(&checkpoint, frozen.canonical_bytes().unwrap()).unwrap();
        fs::write(save, encode_save(&metadata, &frozen).unwrap()).unwrap();
        state
    } else {
        // Load only immutable map content; runtime command parentage, IDs,
        // physical HQs and authority all come from the saved snapshot.
        let (metadata, frozen) = decode_save(&fs::read(save).unwrap()).unwrap();
        assert_eq!(metadata.scenario, scenario);
        assert_eq!(metadata.player_faction, Some(FactionId::SideA));
        let (map, crossings) = environment(rivers);
        if rivers {
            frozen.restore_with_rivers(map, crossings).unwrap()
        } else {
            frozen.restore(map).unwrap()
        }
    };
    assert_eq!(
        FrozenSimulation::capture(&state)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        fs::read(checkpoint).unwrap()
    );
    check_rosters(&state, army);
    assert_eq!(state.river_crossings().enabled(), rivers);
    if rivers {
        assert!(state.river_crossings().indexed_sides() > 0);
        assert_eq!(
            state.river_crossings().rules(),
            Some(RiverCrossingRules::v1())
        );
    }
    let actual = trace(&mut state, army);
    if phase == "write" {
        fs::write(trace_file, serde_json::to_vec(&actual).unwrap()).unwrap();
    } else {
        let expected: Vec<String> = serde_json::from_slice(&fs::read(trace_file).unwrap()).unwrap();
        assert_eq!(actual, expected);
    }
    println!(
        "Project Echelon {case}/{phase}: exact hierarchy boundary and 24 deterministic ticks verified"
    );
}
