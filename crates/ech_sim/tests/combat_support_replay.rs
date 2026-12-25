//! Replay an active Northern Italy engagement in a clean process with no
//! inherited derived indexes. Only the restored worker polls support status.
use ech_core::imported_map::ImportedMap;
use ech_sim::*;
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

#[test]
#[ignore = "requires an Artillery V1 native reload lesson save from the previous client"]
fn previous_artillery_client_checkpoint_matches_live_fire_and_continuation() {
    let bytes = std::fs::read(env::var_os("ECH_ARTILLERY_V18_SAMPLE").unwrap()).unwrap();
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        ARTILLERY_SAVE_FORMAT_VERSION
    );
    let (metadata, saved) = decode_save(&bytes).unwrap();
    let map = template();
    let mut live =
        build_artillery_northern_italy_free_play(map.map().clone(), map.river_crossings().clone())
            .unwrap();
    live.prepare_fire_review(FireReview::Reload).unwrap();
    let mut loaded = saved
        .restore_with_supply_environment(
            map.map().clone(),
            map.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    let initial = FrozenSimulation::capture(&loaded).unwrap();
    assert_eq!(encode_save(&metadata, &initial).unwrap(), bytes);
    let gun = UnitId::new(1061);
    let before = loaded.artillery_status(gun).unwrap();
    assert!(before.combat.is_some());
    for tick in 0..=24 {
        let expected = FrozenSimulation::capture(&live)
            .unwrap()
            .canonical_digest()
            .unwrap();
        assert_eq!(
            FrozenSimulation::capture(&loaded)
                .unwrap()
                .canonical_digest()
                .unwrap(),
            expected,
            "diverged after {tick} ticks"
        );
        if tick < 24 {
            live.advance_one_tick();
            loaded.advance_one_tick();
        }
    }
    assert!(loaded.artillery_status(gun).unwrap().pulses > before.pulses);
}

fn template() -> GameState {
    let root = env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&root).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_support_northern_italy_free_play(data.map, rivers).unwrap()
}

fn save(state: &GameState) -> Vec<u8> {
    let frozen = FrozenSimulation::capture(state).unwrap();
    let metadata = SaveMetadata {
        name: "Support replay".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        COMBAT_SUPPORT_SAVE_FORMAT_VERSION
    );
    bytes
}

fn trace(mut state: GameState, inspect: bool) -> Vec<String> {
    assert!(state.combats().any(|c| c.status() == CombatStatus::Active));
    let mut trace = Vec::new();
    let specialist = UnitId::new(1081);
    let initial_duties = state.support_status(specialist).unwrap().duties;
    assert!(initial_duties > 0);
    let mut later_support = false;
    let start = state.clock().elapsed().value();
    for elapsed in 0..=48 {
        if elapsed > 0 {
            state.advance_one_tick();
        }
        assert_eq!(state.clock().elapsed().value(), start + elapsed);
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        state.validate_destination_intent_index().unwrap();
        if inspect {
            for unit in state.units() {
                let Some(definition) = unit.battalion_type().and_then(BattalionType::support)
                else {
                    continue;
                };
                let status = state.support_status(unit.id()).unwrap();
                assert!(status.operational_equipment <= definition.authorised_equipment);
                if definition.air_defence != 0 {
                    assert_eq!(status.duties, 0);
                }
            }
        }
        later_support |= state.combats().any(|c| {
            state.combat_support_report(c.id()).is_some_and(|r| {
                r.tick > start && r.attacker_specialist == Some(specialist) && r.attacker_at > 0
            })
        });
        trace.push(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    assert!(later_support, "no new supported pulse after checkpoint");
    assert!(state.support_status(specialist).unwrap().duties > initial_duties);
    trace
}

#[test]
#[ignore = "requires installed Northern Italy V3 data"]
fn support_replay_in_a_fresh_process() {
    const WORKER: &str = "ECH_SUPPORT_REPLAY_WORKER";
    let mut state = template();
    if env::var_os(WORKER).is_some() {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).unwrap();
        let (_, snapshot) = decode_save(&bytes).unwrap();
        let restored = snapshot
            .restore_with_supply_environment(
                state.map().clone(),
                state.river_crossings().clone(),
                free_play_supply_config(),
            )
            .unwrap();
        assert_eq!(bytes, save(&restored));
        println!(
            "support-trace={}",
            serde_json::to_string(&trace(restored, true)).unwrap()
        );
        return;
    }
    state.prepare_support_review(SupportReview::Reload).unwrap();
    let bytes = save(&state);
    let expected = trace(state, false);
    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "support_replay_in_a_fresh_process",
            "--ignored",
            "--nocapture",
        ])
        .env(WORKER, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8(result.stdout).unwrap();
    let encoded = output
        .lines()
        .find_map(|line| line.strip_prefix("support-trace="))
        .unwrap();
    let actual: Vec<String> = serde_json::from_str(encoded).unwrap();
    assert_eq!(actual, expected);
}
