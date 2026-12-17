//! Real command openings on the installed Northern Italy V3 package.
use ech_core::imported_map::ImportedMap;
use ech_sim::*;
use std::path::PathBuf;

fn fresh() -> GameState {
    let root = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&root).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

#[test]
#[ignore = "eight national policy trials on installed Northern Italy V3 terrain"]
fn posture_trials_compare_both_countries_on_the_same_opening() {
    use ForcePosture::*;
    let start = fresh();
    for computer in [FactionId::SideA, FactionId::SideB] {
        let mut preservation = None;
        for posture in [Preservation, Defensive, Balanced, Offensive] {
            let mut game = start.clone();
            game.enable_free_play_opponent_v31(computer.opposite(), posture)
                .unwrap();
            let mut launch = None;
            let mut contact = None;
            let mut containment = None;
            let mut submissions = 0;
            let control = game.control_revision();
            for tick in 1..=576 {
                game.advance_one_tick();
                let ai = game.opponent().unwrap();
                assert_eq!(ai.faction, computer);
                assert!(ai.submissions <= submissions + 1 && ai.submissions <= ai.reviews);
                submissions = ai.submissions;
                if let Some(order) = ai.last_command.as_ref().filter(|d| d.tick == tick) {
                    assert_eq!(order.admission, OpponentAdmission::Accepted);
                    match order.action {
                        OpponentAction::Launch => {
                            assert!(!order.objective.is_empty());
                            launch.get_or_insert(tick);
                        }
                        OpponentAction::AssignContainment => {
                            containment.get_or_insert(tick);
                        }
                        _ => {}
                    }
                }
                if contact.is_none() && game.combats().any(|c| c.status() == CombatStatus::Active) {
                    contact = Some(tick);
                }
            }
            let ai = game.opponent().unwrap();
            assert_eq!(ai.rejections, 0);
            assert_eq!(game.opponent_force_posture(), Some(posture));
            assert_eq!(game.force_posture(ai.army.unwrap()), posture);
            assert!(ai.corps.iter().all(|&c| game.force_posture(c) == posture));
            game.validate_movement_order_index().unwrap();
            game.validate_combat_indexes().unwrap();
            let delta = game.control_revision() - control;
            println!(
                "AI {computer} {posture}: launch {launch:?} battle {contact:?} containment {containment:?} control revisions {delta} submissions {submissions}"
            );
            if posture == Preservation {
                preservation = launch;
            } else if posture == Balanced {
                let first = launch.expect("Balanced can attack the passive opening");
                assert!(preservation.is_none_or(|later| later >= first));
                assert!(contact.is_some_and(|t| t >= first));
                assert!(delta > 0);
            }
        }
    }
}

#[test]
#[ignore = "requires the installed Northern Italy V3 terrain"]
fn six_strength_reviews_use_live_orders_and_passive_reports() {
    use StrengthReview::*;
    let start = fresh();
    let mut initial = None;
    for review in [Defence, Local, Recovery, Advantage, Contact, Reserve] {
        let mut game = start.clone();
        let id = game.prepare_strength_review(review).unwrap();
        assert_eq!(game.clock().elapsed().value(), review.tick());
        assert_eq!(game.commander_policy(id).mode, CommanderMode::Manual);
        assert!(game.opponent().is_none());
        let before = FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_bytes()
            .unwrap();
        let work = game.strength_work();
        let report = game.strength_report(id).unwrap();
        let policy = assess_doctrine(report, game.force_posture(id));
        let local = report.opportunities.iter().filter_map(|o| o.ratio_bp).max();
        let own = &report.friendly;
        println!(
            "{review:?} t{} available {} effective {} reserve {} enemy {:?} ratio {:?} best {:?} {}",
            report.observed_at,
            own.local_available.attack,
            own.effective.attack,
            own.reserve.attack,
            report
                .enemy
                .deployed
                .and_then(|r| r.maximum)
                .map(|p| p.defence),
            report.attack_ratio_bp(),
            local,
            policy.reason
        );
        assert!(own.complete && !report.is_stale_at(review.tick()));
        assert!(report.enemy.reserve.is_none());
        assert_eq!(work, game.strength_work());
        assert_eq!(
            before,
            FrozenSimulation::capture(&game)
                .unwrap()
                .canonical_bytes()
                .unwrap()
        );
        match review {
            Defence | Local => {
                assert!(report.attack_ratio_bp().is_some_and(|bp| bp < 10_000));
                assert!(!policy.admit);
                if review == Defence {
                    initial = Some((own.effective.attack, own.local_available.attack));
                } else {
                    assert!(local.is_some_and(|bp| bp > 10_000));
                }
            }
            Recovery => {
                let (effective, available) = initial.unwrap();
                assert!(own.effective.attack > effective && own.local_available.attack > available);
                let corps = game
                    .oob()
                    .effective_parent(FormationId::new(110), game.clock().elapsed())
                    .unwrap();
                assert!(report.sectors.iter().any(|s| s.formation == corps.id()));
                // An administrative move alone cannot place a whole Division at contact.
                assert!(own.local_available.attack < own.effective.attack);
            }
            Advantage => {
                assert!(policy.admit);
                let plan_id = game.offensive_plans().find(|p| p.owner == id).unwrap().id;
                let issuing_faction = FactionId::SideA;
                let actor = game.unique_country_for_faction(issuing_faction).unwrap();
                assert_eq!(
                    game.apply_country_command(
                        actor,
                        &GameCommand::SetOffensiveExecution {
                            issuing_faction,
                            plan_id,
                            action: OffensiveExecutionAction::Execute,
                        }
                    ),
                    Ok(CommandResult::OffensivePlan(
                        OffensivePlanCommandResult::ExecutionChanged(plan_id)
                    ))
                );
            }
            Contact => {
                let old = report.enemy.deployed;
                game.advance_ticks(88);
                let new = game.strength_report(id).unwrap();
                assert_ne!(old, new.enemy.deployed);
                assert!(new.observed_at > review.tick());
            }
            Reserve => {
                let held = *report.reserve_commands.first().unwrap();
                let reserve = game.reserve_formation(held).unwrap();
                assert_eq!(reserve.owner, id);
                assert!(reserve.committed.is_empty());
                let corps = game.strength_report(held).unwrap();
                assert!(corps.friendly.reserve.attack > 0);
                assert_eq!(corps.friendly.local_available.attack, 0);
                assert_eq!(corps.friendly.deployed_ready.attack, 0);
                assert_eq!(report.sectors.len(), 2);
                assert!(
                    own.local_available.attack + corps.friendly.reserve.attack
                        <= own.effective.attack
                );
            }
        }
    }
}
