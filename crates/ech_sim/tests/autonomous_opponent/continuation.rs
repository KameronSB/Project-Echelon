//! Repeated disk-format checkpoints in one branch of the same command stream.
use super::*;

pub(super) fn checkpoint(game: &GameState, player: FactionId) -> GameState {
    let tick = game.clock().elapsed().value();
    let snapshot = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Free Play continuation".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: snapshot.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(player),
        objective_demo: None,
    };
    let version = if let Some(ai) = game.opponent() {
        assert_eq!(ai.faction, player.opposite());
        assert_eq!(OPPONENT_SAVE_FORMAT_VERSION, 11);
        if tick == 0 {
            for player_faction in [None, Some(ai.faction)] {
                let invalid = SaveMetadata {
                    player_faction,
                    ..metadata.clone()
                };
                assert!(
                    encode_save(&invalid, &snapshot).is_err(),
                    "ambiguous human authority"
                );
            }
        }
        OPPONENT_SAVE_FORMAT_VERSION
    } else {
        assert_eq!(PRODUCTION_SAVE_FORMAT_VERSION, 10);
        PRODUCTION_SAVE_FORMAT_VERSION
    };
    let digest = snapshot.canonical_digest().unwrap();
    let bytes = encode_save(&metadata, &snapshot).unwrap();
    assert_eq!(&bytes[8..12], &version.to_le_bytes());
    let (header, decoded) = decode_save(&bytes).unwrap();
    assert_eq!(metadata, header);
    let restored = decoded
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(
        game == &restored,
        "restoration changed authority at tick {tick}"
    );
    assert!(
        game.opponent() == restored.opponent(),
        "controller mismatch at {tick}"
    );
    let fresh = FrozenSimulation::capture(&restored).unwrap();
    assert_eq!(digest, fresh.canonical_digest().unwrap());
    assert!(
        bytes == encode_save(&header, &fresh).unwrap(),
        "save bytes changed at {tick}"
    );
    println!(
        "save v{version} tick={tick} player={player} AI={:?} bytes={} digest={digest}",
        restored
            .opponent()
            .map(|p| (p.faction, p.phase, p.next_review)),
        bytes.len()
    );
    restored
}

/// Pin observations on both sides of controller decisions and during a live
/// battle. The divergent paths here are the outcomes of the unopposed openings.
pub(super) fn opening_checkpoint(game: &GameState, player: FactionId, tick: u64) -> bool {
    let ai = game.opponent().unwrap();
    match (player, tick) {
        (_, 1 | 3 | 18 | 23 | 384) => {}
        (FactionId::SideA, 96) | (FactionId::SideB, 105) => {
            assert!(game.combats().any(|c| c.status() == CombatStatus::Active));
        }
        (FactionId::SideA, 167) => assert_eq!(ai.phase, OpponentPhase::Recover),
        (FactionId::SideA, 199) | (FactionId::SideB, 295) => {
            let action = ai.last_command.as_ref().unwrap();
            assert_eq!(action.tick, tick);
            assert_eq!(action.action, OpponentAction::Reinforce);
            assert_eq!(action.admission, OpponentAdmission::Accepted);
        }
        (FactionId::SideB, 303) => assert_eq!(ai.assessment, Some(ProgressReason::FailedContacts)),
        _ => return false,
    }
    true
}

pub(super) fn takeover(mut game: GameState, player: FactionId) {
    let target = player.opposite();
    let actor = game.unique_country_for_faction(player).unwrap();
    game.take_over_opponent(actor, target).unwrap();
    assert!(game.opponent().is_none());
    let mut restored = checkpoint(&game, target);
    game.advance_ticks(DAY);
    restored.advance_ticks(DAY);
    assert!(game == restored && restored.opponent().is_none());
}
