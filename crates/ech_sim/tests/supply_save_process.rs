//! A writer exits in legal isolation; two fresh readers continue the same
//! command schedule. This is pure-Rust authority evidence, not OS input evidence.
use std::{fs, path::PathBuf, process::Command};

use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    FactionId, FrozenSimulation, GameCommand, GameState, MovementProfile, RiverCrossings,
    SaveMetadata, SupplyConfig, SupplySource, SupplySourceId, TerritorialControl, Unit, UnitId,
    decode_save, encode_save, map_fingerprint,
};

fn environment() -> (MicroHexMap, SupplyConfig) {
    let mut map = MicroHexMap::new();
    for coordinate in (-2..=2)
        .map(|q| MicroHexCoord::new(q, 0))
        .chain([MicroHexCoord::new(0, 1)])
    {
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let config = SupplyConfig::v1(vec![
        SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(-2, 0),
            output_per_cycle: 3,
            range_cost: 8,
        },
        SupplySource {
            id: SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: MicroHexCoord::new(0, 1),
            output_per_cycle: 3,
            range_cost: 8,
        },
    ]);
    (map, config)
}

fn metadata(map: &MicroHexMap, config: &SupplyConfig) -> SaveMetadata {
    SaveMetadata {
        name: "Supply isolation continuation".into(),
        scenario: "supply-isolation-test-v1".into(),
        map_fingerprint: map_fingerprint(map),
        content_fingerprint: config.fingerprint(),
        player_faction: None,
        objective_demo: None,
    }
}

fn movement(state: &mut GameState, faction: FactionId, id: u32, destination: MicroHexCoord) {
    state
        .apply_faction_command(
            faction,
            &GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(id),
                destination,
                append: false,
            },
        )
        .unwrap();
}

fn fixture() -> GameState {
    let (map, config) = environment();
    let mut state = GameState::new(map);
    let cells = state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    for cell in cells {
        state
            .set_control(
                cell,
                TerritorialControl::Controlled(if cell.r() == 1 {
                    FactionId::SideB
                } else {
                    FactionId::SideA
                }),
            )
            .unwrap();
    }
    for (id, faction, coordinate) in [
        (1, FactionId::SideA, MicroHexCoord::new(2, 0)),
        (2, FactionId::SideA, MicroHexCoord::new(-2, 0)),
        (3, FactionId::SideB, MicroHexCoord::new(0, 1)),
    ] {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                faction,
                "Supply continuation witness",
                coordinate,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state.enable_supply(config).unwrap();
    // Capture an unoccupied gate through normal movement, with no state injection.
    movement(&mut state, FactionId::SideB, 3, MicroHexCoord::new(0, 0));
    state.advance_ticks(160);
    assert_eq!(
        state.control_at(MicroHexCoord::new(0, 0)),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    let isolated = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert!(isolated.stock > 0 && isolated.stock < isolated.capacity);
    assert_eq!(isolated.last_refill, 0);
    state
}

fn trace(state: &mut GameState) -> Vec<String> {
    let mut trace = Vec::new();
    for offset in 0..360 {
        if offset == 120 {
            assert_eq!(state.unit_supply_status(UnitId::new(1)).unwrap().stock, 0);
            movement(state, FactionId::SideB, 3, MicroHexCoord::new(0, 1));
        }
        if offset == 150 {
            movement(state, FactionId::SideA, 1, MicroHexCoord::new(-2, 0));
        }
        state.advance_one_tick();
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        for unit in state.units() {
            let status = state.unit_supply_status(unit.id()).unwrap();
            assert!(status.stock <= status.capacity);
        }
        trace.push(
            FrozenSimulation::capture(state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    assert_eq!(
        state.unit(UnitId::new(1)).unwrap().position(),
        MicroHexCoord::new(-2, 0)
    );
    assert!(
        state
            .unit_supply_status(UnitId::new(1))
            .unwrap()
            .last_refill
            > 0
    );
    trace
}

#[test]
fn supply_mid_isolation_exit_two_fresh_process_loads_continue_exactly() {
    let directory = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/basic-supply-v1/process")
            },
            |root| PathBuf::from(root).join("basic-supply-v1/process"),
        )
        .join(format!("isolation-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    for (index, phase) in ["write", "read", "read"].into_iter().enumerate() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "supply_process_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("ECH_SUPPLY_PROCESS_PHASE", phase)
            .env("ECH_SUPPLY_PROCESS_DIR", &directory)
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
            "{phase}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn supply_paused_reads_and_fixed_tick_batch_sizes_preserve_authority() {
    let state = fixture();
    let before = FrozenSimulation::capture(&state)
        .unwrap()
        .canonical_bytes()
        .unwrap();
    let work = state.supply_work_diagnostics();
    for _ in 0..1_000 {
        std::hint::black_box(state.unit_supply_status(UnitId::new(1)));
        std::hint::black_box(state.supply_work_diagnostics());
        std::hint::black_box(state.supply_config());
    }
    assert_eq!(state.supply_work_diagnostics(), work);
    assert_eq!(
        FrozenSimulation::capture(&state)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        before
    );
    let mut one_tick = state.clone();
    let mut batched = state;
    for _ in 0..240 {
        one_tick.advance_one_tick();
    }
    for _ in 0..15 {
        batched.advance_ticks(16);
    }
    assert_eq!(
        FrozenSimulation::capture(&one_tick)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        FrozenSimulation::capture(&batched)
            .unwrap()
            .canonical_bytes()
            .unwrap()
    );
    assert_eq!(
        one_tick.unit_supply_status(UnitId::new(1)).unwrap().stock,
        0
    );
}

#[test]
#[ignore = "fresh-process worker invoked by supply_mid_isolation_exit_two_fresh_process_loads_continue_exactly"]
fn supply_process_worker() {
    let Ok(phase) = std::env::var("ECH_SUPPLY_PROCESS_PHASE") else {
        return;
    };
    let directory = PathBuf::from(std::env::var_os("ECH_SUPPLY_PROCESS_DIR").unwrap());
    let (map, config) = environment();
    let identity = metadata(&map, &config);
    let mut state = if phase == "write" {
        let state = fixture();
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        fs::write(
            directory.join("checkpoint.bin"),
            snapshot.canonical_bytes().unwrap(),
        )
        .unwrap();
        fs::write(
            directory.join("isolation.echsave"),
            encode_save(&identity, &snapshot).unwrap(),
        )
        .unwrap();
        state
    } else {
        // Read only immutable environment; never reconstruct units, OOB or orders.
        let bytes = fs::read(directory.join("isolation.echsave")).unwrap();
        let (loaded_identity, snapshot) = decode_save(&bytes).unwrap();
        assert_eq!(loaded_identity, identity);
        let state = snapshot
            .restore_with_supply_environment(map, RiverCrossings::default(), config)
            .unwrap();
        assert_eq!(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            fs::read(directory.join("checkpoint.bin")).unwrap()
        );
        state
    };
    let actual = trace(&mut state);
    let path = directory.join("trace.json");
    if phase == "write" {
        fs::write(path, serde_json::to_vec(&actual).unwrap()).unwrap();
    } else {
        let expected: Vec<String> = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(actual, expected);
    }
    eprintln!(
        "Project Echelon supply {phase}: saved mid-isolation at tick 160; 360 exact authority samples through depletion, normal movement/control restoration and limited refill"
    );
}
