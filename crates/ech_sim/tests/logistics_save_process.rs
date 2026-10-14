//! A writer exits during real limited replenishment, followed by two independent
//! fresh-process loads. Inputs are ordinary faction-authorised commands only.
use std::{fs, path::PathBuf, process::Command};

use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::{
    CommandResult, FactionId, FrozenSimulation, GameCommand, GameState, RiverCrossingRules,
    RiverCrossings, SaveMetadata, SupplyAccessReason, UnitId, V3_LOGISTICS_PLAYER_SOURCE,
    V3_LOGISTICS_SCENARIO_ID, V3_PLAYABLE_TARGET, build_v3_logistics_encounter, decode_save,
    encode_save, map_fingerprint, v3_logistics_supply_config,
};

fn imported() -> ImportedMap {
    ImportedMap::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../map-generation/output/northern-italy-v3"),
    )
    .unwrap()
}

fn movement(state: &mut GameState, destination: MicroHexCoord) {
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1004),
                destination,
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
}

fn fixture(imported: &ImportedMap) -> GameState {
    let mut state = build_v3_logistics_encounter(imported).unwrap().state;
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueGroupAreaAdvance {
                unit_ids: (1002..=1009)
                    .filter(|id| *id != 1004)
                    .map(UnitId::new)
                    .collect(),
                target: V3_PLAYABLE_TARGET,
                append: false,
            },
        )
        .unwrap();
    assert!(matches!(result, CommandResult::GroupAreaAdvance(_)));
    movement(&mut state, MicroHexCoord::new(0, 20));
    let id = UnitId::new(1004);
    for _ in 0..380 {
        state.advance_one_tick();
        let supply = state.unit_supply_status(id).unwrap();
        if supply.stock <= 24 && supply.reason == SupplyAccessReason::NoConnection {
            break;
        }
    }
    let supply = state.unit_supply_status(id).unwrap();
    assert!(supply.stock <= 24 && supply.reason == SupplyAccessReason::NoConnection);
    movement(&mut state, V3_LOGISTICS_PLAYER_SOURCE);
    for _ in 0..380 {
        state.advance_one_tick();
        let supply = state.unit_supply_status(id).unwrap();
        if supply.reason == SupplyAccessReason::Connected
            && supply.last_refill > 0
            && supply.stock < 60
        {
            return state;
        }
    }
    panic!("the process fixture must reach real mid-recovery before saving");
}

fn trace(state: &mut GameState) -> Vec<String> {
    let mut trace = Vec::new();
    for _ in 0..140 {
        state.advance_one_tick();
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        state.validate_destination_intent_index().unwrap();
        trace.push(
            FrozenSimulation::capture(state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    trace
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package; spawns fresh worker processes"]
fn logistics_mid_recovery_exit_two_fresh_process_loads_continue_exactly() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/logistics-encounter-v1/process")
        .join(format!("mid-recovery-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    for (index, phase) in ["write", "read", "read"].into_iter().enumerate() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "logistics_process_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("ECH_LOGISTICS_PROCESS_PHASE", phase)
            .env("ECH_LOGISTICS_PROCESS_DIRECTORY", &directory)
            .output()
            .unwrap();
        fs::write(
            directory.join(format!("{phase}-{index}.stdout.log")),
            &output.stdout,
        )
        .unwrap();
        fs::write(
            directory.join(format!("{phase}-{index}.stderr.log")),
            &output.stderr,
        )
        .unwrap();
        assert!(
            output.status.success(),
            "{phase}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
#[ignore = "child worker for logistics_mid_recovery_exit_two_fresh_process_loads_continue_exactly"]
fn logistics_process_worker() {
    let Ok(phase) = std::env::var("ECH_LOGISTICS_PROCESS_PHASE") else {
        return;
    };
    let directory = PathBuf::from(std::env::var_os("ECH_LOGISTICS_PROCESS_DIRECTORY").unwrap());
    let map = imported();
    let metadata = SaveMetadata {
        name: "Logistics mid-recovery".into(),
        scenario: V3_LOGISTICS_SCENARIO_ID.into(),
        map_fingerprint: map_fingerprint(&map.map),
        content_fingerprint: v3_logistics_supply_config().fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let save = directory.join("recovery.echsave");
    let boundary = directory.join("boundary.bin");
    let trace_file = directory.join("trace.json");
    let mut state = if phase == "write" {
        let state = fixture(&map);
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        fs::write(&boundary, snapshot.canonical_bytes().unwrap()).unwrap();
        fs::write(&save, encode_save(&metadata, &snapshot).unwrap()).unwrap();
        state
    } else {
        let (loaded, snapshot) = decode_save(&fs::read(&save).unwrap()).unwrap();
        assert_eq!(loaded, metadata);
        let crossings =
            RiverCrossings::from_imported(&map.rivers, &map.map, RiverCrossingRules::v1()).unwrap();
        let state = snapshot
            .restore_with_logistics_environment(map.map, crossings, v3_logistics_supply_config())
            .unwrap();
        assert_eq!(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            fs::read(&boundary).unwrap()
        );
        state
    };
    eprintln!(
        "{phase}: recovery tick{} stock{:?}",
        state.clock().elapsed().value(),
        state.unit_supply_status(UnitId::new(1004))
    );
    let samples = trace(&mut state);
    if phase == "write" {
        fs::write(&trace_file, serde_json::to_vec(&samples).unwrap()).unwrap();
    } else {
        assert_eq!(
            samples,
            serde_json::from_slice::<Vec<String>>(&fs::read(&trace_file).unwrap()).unwrap()
        );
    }
}
