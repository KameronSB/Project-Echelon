//! Installed map verification for national policy and historical envelopes.
use ech_core::imported_map::ImportedMap;
use ech_sim::*;
use std::path::{Path, PathBuf};
use std::{env, fs, process::Command};

const ASSETS: &str = "ECH_V3_ASSET_DIR";
const LEGACY: &str = "ECH_V31_LEGACY_CHECKPOINTS";
const CHECKPOINT: &str = "ECH_V31_REPLAY_CHECKPOINT";
const TRACE: &str = "ECH_V31_REPLAY_TRACE";
const POLL: &str = "ECH_V31_REPLAY_POLL_STRENGTH";
const CONTINUATION_TICKS: u64 = 96;
const SIDES: [FactionId; 2] = [FactionId::SideA, FactionId::SideB];

fn free_play() -> GameState {
    let path = env::var_os(ASSETS).map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let imported = ImportedMap::load(&path).unwrap();
    assert_eq!(imported.metadata["candidate"]["scenario_version"], 3);
    let rivers =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    build_northern_italy_free_play(imported.map, rivers).unwrap()
}

fn save(game: &GameState, human: FactionId, name: &str) -> Vec<u8> {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: name.into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(human),
        objective_demo: None,
    };
    encode_save(&metadata, &frozen).unwrap()
}

fn restore(bytes: &[u8]) -> GameState {
    let (metadata, snapshot) = decode_save(bytes).unwrap();
    assert_eq!(metadata.scenario, FREE_PLAY_SCENARIO_ID);
    assert_eq!(
        metadata.content_fingerprint,
        free_play_content_fingerprint()
    );
    let template = free_play();
    let state = snapshot
        .restore_with_supply_environment(
            template.map().clone(),
            template.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert_eq!(
        bytes,
        encode_save(&metadata, &FrozenSimulation::capture(&state).unwrap()).unwrap()
    );
    state
}

fn replay(mut game: GameState) -> String {
    let mut trace = Vec::new();
    for elapsed in 0..=CONTINUATION_TICKS {
        game.validate_combat_indexes().unwrap();
        game.validate_movement_order_index().unwrap();
        game.validate_destination_intent_index().unwrap();
        let tick = game.clock().elapsed().value();
        if env::var_os(POLL).is_some()
            && let Some(policy) = game.opponent()
        {
            let work = game.strength_work();
            for formation in policy.army.into_iter().chain(policy.corps.iter().copied()) {
                std::hint::black_box(game.strength_report(formation));
            }
            assert_eq!(game.strength_work(), work);
        }
        let digest = FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_digest()
            .unwrap();
        trace.push(format!("{tick} {digest}"));
        if elapsed != CONTINUATION_TICKS {
            let previous = game
                .opponent()
                .map(|policy| (policy.reviews, policy.submissions));
            game.advance_one_tick_detailed();
            if let Some((reviews, submissions)) = previous {
                let policy = game.opponent().unwrap();
                assert!(policy.reviews - reviews <= 1);
                assert!(policy.submissions - submissions <= 1);
                assert!(policy.history.len() <= 24);
                assert!(policy.next_review > tick + 1);
            }
        }
    }
    trace.join("\n")
}

fn advance_until(game: &mut GameState, condition: impl Fn(&GameState) -> bool) {
    assert!((0..=384).any(|_| {
        if condition(game) {
            true
        } else {
            game.advance_one_tick();
            false
        }
    }));
}

fn has_battle(game: &GameState) -> bool {
    game.combats()
        .any(|battle| battle.status() == CombatStatus::Active)
}

fn has_mission_route(game: &GameState) -> bool {
    game.frontage_missions().any(|mission| {
        mission.status == FrontageMissionStatus::Active
            && mission.participants.iter().any(|&unit| {
                game.order(unit).is_some_and(|order| {
                    order.source()
                        == (MovementPlanSource::FrontageMission {
                            mission: mission.id,
                        })
                        && order.status().is_active()
                })
            })
    })
}

fn side_name(side: FactionId) -> &'static str {
    match side {
        FactionId::SideA => "A",
        FactionId::SideB => "B",
    }
}

fn write_legacy(directory: &Path, game: GameState, human: FactionId, name: &str, envelope: u32) {
    let bytes = save(&game, human, name);
    assert_eq!(&bytes[8..12], &envelope.to_le_bytes());
    fs::write(directory.join(format!("{name}.echsave")), &bytes).unwrap();
    fs::write(directory.join(format!("{name}.baseline")), replay(game)).unwrap();
}

#[test]
#[ignore = "writes real historical checkpoints from the baseline executable"]
fn capture_historical_free_play_checkpoints() {
    let directory = PathBuf::from(env::var_os(LEGACY).unwrap());
    fs::create_dir_all(&directory).unwrap();
    let fresh = free_play();
    let mut manual = fresh.clone();
    prepare_frontage_demo(&mut manual, FrontageDemo::Milan).unwrap();
    advance_until(&mut manual, has_battle);
    assert!(manual.opponent().is_none());
    write_legacy(&directory, manual, FactionId::SideA, "manual-milan", 10);
    for human in SIDES {
        let computer = side_name(human.opposite());
        let mut legacy = fresh.clone();
        legacy.enable_free_play_opponent(human).unwrap();
        advance_until(&mut legacy, has_battle);
        assert_eq!(legacy.opponent().unwrap().version, 2);
        write_legacy(
            &directory,
            legacy,
            human,
            &format!("policy2-{computer}"),
            11,
        );
        let mut adaptive = fresh.clone();
        adaptive.enable_free_play_opponent_v3(human).unwrap();
        advance_until(&mut adaptive, has_mission_route);
        assert_eq!(adaptive.opponent().unwrap().version, 3);
        write_legacy(
            &directory,
            adaptive,
            human,
            &format!("policy3-{computer}"),
            12,
        );
    }
}

fn compare_trace(expected: &str, actual: &str, name: &str) {
    assert_eq!(expected.lines().count(), CONTINUATION_TICKS as usize + 1);
    assert_eq!(expected.lines().count(), actual.lines().count(), "{name}");
    for (expected, actual) in expected.lines().zip(actual.lines()) {
        assert_eq!(expected, actual, "{name}");
    }
}

fn replay_in_new_process(checkpoint: &Path, trace: &Path, poll: bool) -> String {
    let mut worker = Command::new(env::current_exe().unwrap());
    worker
        .args([
            "--ignored",
            "--exact",
            "free_play_replay_worker",
            "--nocapture",
        ])
        .env(CHECKPOINT, checkpoint)
        .env(TRACE, trace)
        .env_remove(POLL);
    if poll {
        worker.env(POLL, "1");
    }
    assert!(worker.status().unwrap().success());
    fs::read_to_string(trace).unwrap()
}

#[test]
#[ignore = "needs the installed V3 package and baseline-generated checkpoints"]
fn historical_free_play_checkpoints_replay_in_new_processes() {
    let directory = PathBuf::from(env::var_os(LEGACY).unwrap());
    for name in [
        "manual-milan",
        "policy2-A",
        "policy2-B",
        "policy3-A",
        "policy3-B",
    ] {
        let expected = fs::read_to_string(directory.join(format!("{name}.baseline"))).unwrap();
        let actual = replay_in_new_process(
            &directory.join(format!("{name}.echsave")),
            &directory.join(format!("{name}.candidate")),
            false,
        );
        compare_trace(&expected, &actual, name);
    }
}

fn check_current_restart(directory: &Path, game: &GameState, human: FactionId, name: &str) {
    let checkpoint = directory.join(format!("{name}.echsave"));
    let expected = replay(game.clone());
    fs::write(&checkpoint, save(game, human, name)).unwrap();
    fs::write(directory.join(format!("{name}.uninterrupted")), &expected).unwrap();
    for (worker, poll) in [(1, false), (2, true)] {
        let trace = directory.join(format!("{name}.worker{worker}"));
        let observed = replay_in_new_process(&checkpoint, &trace, poll);
        compare_trace(&expected, &observed, name);
    }
}

#[test]
#[ignore = "requires the installed V3 package and fresh workers for both countries"]
fn v31_both_countries_replay_pending_reviews_and_active_orders() {
    let directory = env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(env::temp_dir, PathBuf::from)
        .join(format!("ech-v31-opponent-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let fresh = free_play();
    for human in SIDES {
        let computer = human.opposite();
        let country = side_name(computer);
        let mut game = fresh.clone();
        game.enable_free_play_opponent_v31(human, ForcePosture::Balanced)
            .unwrap();
        advance_until(&mut game, |game| {
            let ai = game.opponent().unwrap();
            ai.army.is_some() && ai.next_review == game.clock().elapsed().value() + 1
        });
        let policy = game.opponent().unwrap();
        assert_eq!((policy.version, policy.faction), (4, computer));
        assert_eq!(game.opponent_force_posture(), Some(ForcePosture::Balanced));
        check_current_restart(&directory, &game, human, &format!("pending-{country}"));
        advance_until(&mut game, |game| {
            has_battle(game) || has_mission_route(game)
        });
        check_current_restart(&directory, &game, human, &format!("active-{country}"));

        let player = game.unique_country_for_faction(human).unwrap();
        let target = game.opponent().unwrap().country;
        let owned_unit = game.units().find(|u| u.faction() == computer).unwrap().id();
        let command = GameCommand::ClearMovementPlan {
            unit_id: owned_unit,
        };
        assert!(game.apply_country_command(player, &command).is_err());
        assert!(game.apply_country_command(target, &command).is_err());
        let orders = game.orders().cloned().collect::<Vec<_>>();
        let missions = game.frontage_missions().cloned().collect::<Vec<_>>();
        let plans = game.offensive_plans().cloned().collect::<Vec<_>>();
        game.take_over_opponent(player, computer).unwrap();
        assert!(game.opponent().is_none());
        assert!(game.orders().eq(&orders));
        assert!(game.frontage_missions().eq(&missions));
        assert!(game.offensive_plans().eq(&plans));
        assert!(game.command_belongs_to_country(target, &command));
        check_current_restart(&directory, &game, computer, &format!("takeover-{country}"));
        assert!(game.apply_country_command(target, &command).is_ok());
    }
}

#[test]
#[ignore = "subprocess worker for disk replay"]
fn free_play_replay_worker() {
    let bytes = fs::read(PathBuf::from(env::var_os(CHECKPOINT).unwrap())).unwrap();
    let game = restore(&bytes);
    println!(
        "reloaded t{} policy {:?}",
        game.clock().elapsed().value(),
        game.opponent().map(|opponent| opponent.version)
    );
    fs::write(PathBuf::from(env::var_os(TRACE).unwrap()), replay(game)).unwrap();
}
