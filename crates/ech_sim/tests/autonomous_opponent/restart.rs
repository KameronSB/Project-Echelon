//! A fresh OS process must resolve scheduled country work from disk alone.
use super::*;

fn restore(data: &[u8]) -> GameState {
    let (header, snapshot) = decode_save(data).unwrap();
    assert_eq!(header.scenario, FREE_PLAY_SCENARIO_ID);
    assert_eq!(header.player_faction, Some(FactionId::SideA));
    let template = free_play();
    let game = snapshot
        .restore_with_supply_environment(
            template.map().clone(),
            template.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    let frozen = FrozenSimulation::capture(&game).unwrap();
    assert!(encode_save(&header, &frozen).unwrap() == data);
    println!(
        "reloaded t{} policy {} digest {}",
        game.clock().elapsed().value(),
        game.opponent().unwrap().version,
        frozen.canonical_digest().unwrap()
    );
    game
}

fn finish(mut state: GameState) -> String {
    let start = state.clock().elapsed().value();
    assert!(start < DAY * 4);
    state.advance_ticks(DAY * 4 - start);
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
    FrozenSimulation::capture(&state)
        .unwrap()
        .canonical_digest()
        .unwrap()
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn pending_country_work() {
    if let Some(path) = std::env::var_os("ECH_OPPONENT_RESTART_INPUT") {
        let state = restore(&std::fs::read(path).unwrap());
        let digest = finish(state);
        println!("independent AI replay t384 {digest}");
        assert_eq!(
            digest,
            std::env::var("ECH_OPPONENT_RESTART_RESULT").unwrap()
        );
        return;
    }
    let mut state = versus_ai(FactionId::SideA);
    for _ in 0..4 * DAY {
        state.advance_one_tick();
        let ai = state.opponent().unwrap();
        if ai.phase == OpponentPhase::Allocate && state.opponent_lead_corps().is_some() {
            break;
        }
    }
    assert_eq!(state.opponent().unwrap().phase, OpponentPhase::Allocate);
    assert!(state.opponent_lead_corps().is_some());
    let frozen = FrozenSimulation::capture(&state).unwrap();
    let metadata = SaveMetadata {
        name: "Pending lead Corps".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let dir = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("pending-ai-{}.ech", std::process::id()));
    std::fs::write(&path, encode_save(&metadata, &frozen).unwrap()).unwrap();
    assert!(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "restart::pending_country_work",
                "--nocapture"
            ])
            .env("ECH_OPPONENT_RESTART_INPUT", &path)
            .env("ECH_OPPONENT_RESTART_RESULT", finish(state))
            .status()
            .unwrap()
            .success()
    );

    // Optional genuine native V1 battle save from the pre-change executable.
    if let Some(path) = std::env::var_os("ECH_V1_OPPONENT_SAMPLE") {
        let old = restore(&std::fs::read(path).unwrap());
        assert_eq!(old.opponent().unwrap().version, 1);
        assert!(old.combats().any(|c| c.status() == CombatStatus::Active));
        let twin = continuation::checkpoint(&old, FactionId::SideA);
        assert_eq!(finish(old), finish(twin));
    }
}
