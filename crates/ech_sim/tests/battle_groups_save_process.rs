//! Two independent readers resume actual temporary loans after the writer exits.
//! Commands exercise pure-Rust production admission, not framework or OS input.
use std::{collections::BTreeSet, fs, path::PathBuf, process::Command};

use ech_core::{MicroHexCoord, MicroHexMap, SyntheticMapConfig, generate_synthetic_map};
use ech_sim::{
    BATTLE_GROUP_SAVE_FORMAT_VERSION, BattleGroupAction, BattleGroupCommandResult, BattleGroupId,
    BattleGroupRequest, CommandResult, FactionId, FormationId, FrozenSimulation, GameCommand,
    GameState, HexDirection, RelocationCommandResult, RelocationRequest, RiverCrossings,
    SaveMetadata, SimTick, SupplyConfig, SupplySource, SupplySourceId, UnitId,
    build_provisional_scenario, decode_save, encode_save, map_fingerprint,
};

fn environment() -> (MicroHexMap, SupplyConfig) {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let config = SupplyConfig::v1(vec![
        SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(-4, 0),
            output_per_cycle: 31,
            range_cost: 30,
        },
        SupplySource {
            id: SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: MicroHexCoord::new(4, 0),
            output_per_cycle: 31,
            range_cost: 30,
        },
    ]);
    (map, config)
}

fn apply_group(state: &mut GameState, action: BattleGroupAction) -> BattleGroupId {
    let preview = state
        .preview_battle_group(&BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action,
        })
        .unwrap();
    let approved_handoffs = preview.required_handoffs.clone();
    match state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ApplyBattleGroup {
                preview: Box::new(preview),
                approved_handoffs,
            },
        )
        .unwrap()
    {
        CommandResult::BattleGroup(
            BattleGroupCommandResult::Created { group_id }
            | BattleGroupCommandResult::Updated { group_id }
            | BattleGroupCommandResult::Dissolved { group_id },
        ) => group_id,
        result => panic!("legal group command rejected: {result:?}"),
    }
}

fn roster(state: &GameState) -> Vec<UnitId> {
    state.effective_operational_manoeuvre_battalion_ids(FormationId::new(112))
}

fn total_stock(state: &GameState) -> u64 {
    state
        .units()
        .filter_map(|unit| state.unit_supply_status(unit.id()))
        .map(|status| u64::from(status.stock))
        .sum()
}

fn fixture() -> GameState {
    let (map, config) = environment();
    let mut state = build_provisional_scenario(map).unwrap();
    state.enable_supply(config).unwrap();
    let physical_before = state.units().cloned().collect::<Vec<_>>();
    let supply_before = state.supply_state().clone();
    let group = apply_group(
        &mut state,
        BattleGroupAction::Create {
            host: FormationId::new(112),
            name: "Two-parent temporary force".into(),
            loan_units: [1001, 1020].map(UnitId::new).to_vec(),
            duration_ticks: Some(16),
        },
    );
    assert_eq!(state.units().cloned().collect::<Vec<_>>(), physical_before);
    assert_eq!(state.supply_state(), &supply_before);
    assert_eq!(
        roster(&state),
        [1001, 1010, 1011, 1012, 1020].map(UnitId::new)
    );
    assert!(
        !state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(110))
            .contains(&UnitId::new(1001))
    );
    assert!(
        !state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(130))
            .contains(&UnitId::new(1020))
    );
    let relocation = state
        .preview_formation_relocation(RelocationRequest {
            issuing_faction: FactionId::SideA,
            formation: FormationId::new(112),
            hq_destination: MicroHexCoord::new(-5, 0),
            facing: HexDirection::East,
        })
        .unwrap();
    let expected: BTreeSet<_> = [1001, 1010, 1011, 1012, 1020, 1190]
        .map(UnitId::new)
        .into_iter()
        .collect();
    assert_eq!(
        relocation
            .participants
            .iter()
            .map(|member| member.unit_id)
            .collect::<BTreeSet<_>>(),
        expected
    );
    assert!(matches!(
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::RepositionFormation {
                    preview: Box::new(relocation),
                }
            )
            .unwrap(),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    assert!(state.relocation_owner(UnitId::new(1020)).is_some());
    state.advance_ticks(2);
    for unit in [1001, 1020].map(UnitId::new) {
        assert!(
            state
                .order(unit)
                .and_then(|order| order.active_route())
                .is_some_and(|route| route.progress_ticks().value() > 0),
            "host relocation must execute borrowed unit {unit}"
        );
    }
    let physical_before = state.units().cloned().collect::<Vec<_>>();
    let supply_before = state.supply_state().clone();
    apply_group(
        &mut state,
        BattleGroupAction::Update {
            group_id: group,
            name: Some("Retained loan after detach".into()),
            add_units: Vec::new(),
            remove_units: vec![UnitId::new(1001)],
        },
    );
    assert_eq!(state.units().cloned().collect::<Vec<_>>(), physical_before);
    assert_eq!(state.supply_state(), &supply_before);
    assert_eq!(roster(&state), [1010, 1011, 1012, 1020].map(UnitId::new));
    assert!(
        state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(110))
            .contains(&UnitId::new(1001))
    );
    state
}

fn metadata(map: &MicroHexMap, config: &SupplyConfig) -> SaveMetadata {
    SaveMetadata {
        name: "Battle group boundary".into(),
        scenario: "battle-group-process-test-v1".into(),
        map_fingerprint: map_fingerprint(map),
        content_fingerprint: config.fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    }
}

fn trace(state: &mut GameState, dissolve: bool) -> Vec<String> {
    let initial_stock = total_stock(state);
    state.reset_supply_work_diagnostics();
    let mut trace = Vec::new();
    let mut manual_issued_at = None;
    for offset in 0..28 {
        if offset == 2 {
            let result = state
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::ReplaceMovementPlan {
                        unit_id: UnitId::new(1020),
                        destination: MicroHexCoord::new(-6, 1),
                    },
                )
                .unwrap();
            assert!(
                matches!(result, CommandResult::MovementPlanReplaced { .. }),
                "{result:?}"
            );
            manual_issued_at = state
                .order(UnitId::new(1020))
                .map(|order| order.issued_at());
        }
        if dissolve && offset == 8 {
            apply_group(
                state,
                BattleGroupAction::Dissolve {
                    group_id: BattleGroupId::new(1),
                },
            );
        }
        state.advance_one_tick();
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        state.validate_destination_intent_index().unwrap();
        let work = state.supply_work_diagnostics();
        assert_eq!(
            initial_stock + work.delivered,
            total_stock(state) + work.consumed
        );
        if state.clock().elapsed() >= SimTick::new(16) {
            assert_eq!(roster(state), [1010, 1011, 1012].map(UnitId::new));
            assert!(
                state
                    .effective_operational_manoeuvre_battalion_ids(FormationId::new(130))
                    .contains(&UnitId::new(1020))
            );
            assert_eq!(
                state
                    .order(UnitId::new(1020))
                    .map(|order| order.issued_at()),
                manual_issued_at
            );
            assert_eq!(
                state.order(UnitId::new(1020)).unwrap().source(),
                ech_sim::MovementPlanSource::Direct
            );
            assert_ne!(
                state.order(UnitId::new(1020)).unwrap().status(),
                ech_sim::OrderStatus::Cancelled
            );
        }
        trace.push(
            FrozenSimulation::capture(state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    assert!(
        state.unit(UnitId::new(1190)).is_some(),
        "dissolve must retain the physical host HQ"
    );
    assert_eq!(
        state
            .oob()
            .administrative_parent(FormationId::new(10020))
            .unwrap()
            .id(),
        FormationId::new(131)
    );
    trace
}

#[test]
fn battle_groups_exit_two_fresh_process_loads_continue_through_return_exactly() {
    let directory = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/temporary-battle-groups-v1/process")
            },
            |root| PathBuf::from(root).join("temporary-battle-groups-v1/process"),
        )
        .join(format!("loans-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    for case in ["expiry", "dissolve"] {
        for (index, phase) in ["write", "read", "read"].into_iter().enumerate() {
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "battle_groups_process_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ECH_BATTLE_GROUP_PROCESS_PHASE", phase)
                .env("ECH_BATTLE_GROUP_PROCESS_CASE", case)
                .env("ECH_BATTLE_GROUP_PROCESS_DIR", &directory)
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
fn battle_groups_paused_reads_never_expire_or_reset_stock_and_batching_is_exact() {
    let state = fixture();
    let before = FrozenSimulation::capture(&state)
        .unwrap()
        .canonical_bytes()
        .unwrap();
    for _ in 0..256 {
        std::hint::black_box(state.battle_group(BattleGroupId::new(1)));
        std::hint::black_box(state.unit_supply_status(UnitId::new(1020)));
    }
    assert_eq!(
        FrozenSimulation::capture(&state)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        before
    );
    assert_eq!(state.clock().elapsed(), SimTick::new(2));
    let mut single = state.clone();
    let mut batched = state;
    for _ in 0..28 {
        single.advance_one_tick();
    }
    for _ in 0..7 {
        batched.advance_ticks(4);
    }
    assert_eq!(
        FrozenSimulation::capture(&single)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        FrozenSimulation::capture(&batched)
            .unwrap()
            .canonical_bytes()
            .unwrap()
    );
}

#[test]
#[ignore = "child worker for battle_groups_exit_two_fresh_process_loads_continue_through_return_exactly"]
fn battle_groups_process_worker() {
    let Ok(phase) = std::env::var("ECH_BATTLE_GROUP_PROCESS_PHASE") else {
        return;
    };
    let case = std::env::var("ECH_BATTLE_GROUP_PROCESS_CASE").unwrap();
    let directory = PathBuf::from(std::env::var_os("ECH_BATTLE_GROUP_PROCESS_DIR").unwrap());
    let (map, config) = environment();
    let metadata = metadata(&map, &config);
    let save = directory.join(format!("{case}.echsave"));
    let boundary = directory.join(format!("{case}-boundary.bin"));
    let trace_file = directory.join(format!("{case}-trace.json"));
    let mut state = if phase == "write" {
        let state = fixture();
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let bytes = encode_save(&metadata, &snapshot).unwrap();
        assert_eq!(
            &bytes[8..12],
            &BATTLE_GROUP_SAVE_FORMAT_VERSION.to_le_bytes()
        );
        fs::write(&boundary, snapshot.canonical_bytes().unwrap()).unwrap();
        fs::write(&save, bytes).unwrap();
        state
    } else {
        let (loaded, snapshot) = decode_save(&fs::read(&save).unwrap()).unwrap();
        assert_eq!(loaded, metadata);
        let state = snapshot
            .restore_with_supply_environment(map, RiverCrossings::default(), config)
            .unwrap();
        assert_eq!(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            fs::read(&boundary).unwrap()
        );
        assert_eq!(state.clock().elapsed(), SimTick::new(2));
        let group = state.battle_group(BattleGroupId::new(1)).unwrap();
        assert_eq!(group.expires_at, Some(SimTick::new(16)));
        assert_eq!(group.name, "Retained loan after detach");
        assert_eq!(group.loans.len(), 1);
        assert_eq!(roster(&state), [1010, 1011, 1012, 1020].map(UnitId::new));
        state
    };
    let actual = trace(&mut state, case == "dissolve");
    if phase == "write" {
        fs::write(&trace_file, serde_json::to_vec(&actual).unwrap()).unwrap();
    } else {
        assert_eq!(
            actual,
            serde_json::from_slice::<Vec<String>>(&fs::read(&trace_file).unwrap()).unwrap()
        );
    }
    println!(
        "Project Echelon {case}/{phase}: exact saved loans, physical supply conservation, manual supersession and 28 continuation ticks"
    );
}
