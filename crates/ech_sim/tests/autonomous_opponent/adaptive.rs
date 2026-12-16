//! National V3 reviews must survive disk restart and end with the host grant.
use super::*;

fn reload(game: &GameState, human: FactionId) -> GameState {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Adaptive opponent".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(human),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    let (header, saved) = decode_save(&bytes).unwrap();
    let restored = saved
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(
        game == &restored,
        "restart diverged at {}",
        game.clock().elapsed().value()
    );
    assert!(encode_save(&header, &FrozenSimulation::capture(&restored).unwrap()).unwrap() == bytes);
    restored
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn adaptive_both_countries_restore_due_reviews_and_takeover() {
    for human in SIDES {
        let mut game = free_play();
        game.enable_free_play_opponent_v3(human).unwrap();
        let country = game.unique_country_for_faction(human).unwrap();
        let computer = human.opposite();
        let mut resumed = reload(&game, human);
        let mut contacts = 0;
        let mut accepted = Vec::new();
        let mut submissions = 0;
        for tick in 1..=DAY * 6 {
            let outcome = game.advance_one_tick_detailed();
            assert_eq!(outcome, resumed.advance_one_tick_detailed());
            assert!(game == resumed, "{computer:?} diverged at tick {tick}");
            let ai = game.opponent().unwrap();
            assert_eq!((ai.version, ai.faction), (3, computer));
            assert!(ai.next_review > tick && ai.history.len() <= 24);
            assert!(ai.submissions - submissions <= 1);
            if ai.submissions > submissions {
                let event = ai.last_command.as_ref().unwrap();
                assert_eq!(event.tick, tick);
                println!(
                    "{computer:?} t{tick} {:?} {:?}",
                    event.action, event.admission
                );
                if event.admission == OpponentAdmission::Accepted {
                    accepted.push(event.action);
                    if event.action == OpponentAction::AssignContainment {
                        let mission = game.frontage_missions().next().unwrap();
                        assert_eq!(mission.status, FrontageMissionStatus::Active);
                        assert_eq!(mission.request.kind, FrontageMissionKind::Contain);
                        assert_eq!(Some(mission.request.source), ai.source);
                        assert_eq!(
                            game.command_formation_country(mission.request.owner),
                            Some(ai.country)
                        );
                        assert_ne!(Some(mission.request.owner), ai.reserve);
                        assert!(!ai.corps.contains(&mission.request.owner));
                        resumed = reload(&game, human);
                    }
                }
            }
            submissions = ai.submissions;
            game.validate_combat_indexes().unwrap();
            game.validate_movement_order_index().unwrap();
            game.validate_destination_intent_index().unwrap();
            if game.combats().any(|c| c.status() == CombatStatus::Active) {
                contacts += 1;
            }
            if tick == 1 || tick % DAY == 0 || contacts == 1 {
                resumed = reload(&game, human);
            }
        }
        assert!(contacts > 0 && accepted.contains(&OpponentAction::Launch));
        assert!(accepted.contains(&OpponentAction::AssignContainment));
        let ai = game.opponent().unwrap();
        println!(
            "{computer:?} reviews={} submissions={} combat_ticks={contacts} missions={}",
            ai.reviews,
            ai.submissions,
            game.frontage_missions().count()
        );
        let owner = ai.country;
        let command = GameCommand::ClearMovementPlan {
            unit_id: game.units().find(|u| u.faction() == computer).unwrap().id(),
        };
        assert!(game.apply_country_command(owner, &command).is_err());
        let plans = game.offensive_plans().cloned().collect::<Vec<_>>();
        let missions = game.frontage_missions().cloned().collect::<Vec<_>>();
        game.take_over_opponent(country, computer).unwrap();
        assert!(game.offensive_plans().eq(&plans));
        assert!(game.frontage_missions().eq(&missions));
        assert!(game.command_belongs_to_country(owner, &command));
        let mut after = reload(&game, computer);
        after.advance_ticks(48);
        assert!(after.opponent().is_none());
    }
}
