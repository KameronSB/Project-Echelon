use super::*;
use crate::{
    ArtilleryPhase, FormationId, FrozenSimulation, RiverCrossingRules, RiverCrossings,
    build_support_northern_italy_free_play,
};

#[test]
#[ignore = "requires installed Northern Italy V3 terrain"]
fn support_review_rejects_impossible_losses_effects_and_early_recovery() {
    let mut game = fresh();
    game.prepare_support_review(SupportReview::Reload).unwrap();
    let battle = game.active_combat_at(TARGET).unwrap();
    let mut forged = game.clone();
    forged
        .artillery
        .records
        .get_mut(&AT)
        .unwrap()
        .gun_loss_remainder = 1;
    assert!(forged.validate_artillery_records().is_err());
    for (source, power) in [(Some(AT), 8), (None, 3), (Some(TEAM), 1)] {
        let mut forged = game.clone();
        let report = forged.artillery.local.get_mut(&battle).unwrap();
        report.attacker_specialist = source;
        report.attacker_at = power;
        assert!(forged.validate_artillery_records().is_err());
    }
    for kind in BattalionType::ALL {
        if let Some(spec) = kind.support() {
            assert!(spec.deployment_ticks >= spec.recovery_ticks);
        }
    }
    let actor = game.unit_country(AT).unwrap();
    let before = game.support_status(AT).unwrap();
    assert_eq!(before.phase, ArtilleryPhase::Recovering);
    issue(
        &mut game,
        actor,
        GameCommand::PlayerOrder {
            unit_ids: vec![AT],
            target: Cell::new(-1, 4),
            append: false,
        },
    )
    .unwrap();
    assert_eq!(
        game.support_status(AT).unwrap().phase,
        ArtilleryPhase::Moving
    );
    release(&mut game, AT).unwrap();
    let after = game.support_status(AT).unwrap();
    assert_eq!(after.phase, ArtilleryPhase::Deploying);
    assert!(after.until >= before.until);
    game.validate_artillery_records().unwrap();
}

fn fresh() -> GameState {
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        Into::into,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_support_northern_italy_free_play(data.map, rivers).unwrap()
}

#[test]
#[ignore = "requires installed Northern Italy V3 terrain"]
fn support_review_all_nine_must_reach_real_observations() {
    use SupportReview::*;
    let original = fresh();
    for id in [
        1001, 1007, 1080, 1081, 1082, 1083, 1084, 1085, 1086, 2004, 2085,
    ] {
        eprintln!(
            "U{id} at {:?}",
            original.unit(UnitId::new(id)).unwrap().position()
        );
    }
    for exercise in [
        Division, AntiAir, Attachment, Transport, Armour, AntiTank, Reload, Defence, Crossing,
    ] {
        let mut game = original.clone();
        game.prepare_support_review(exercise)
            .unwrap_or_else(|reason| panic!("{exercise:?} {reason}"));
        assert_eq!(game.clock().elapsed().value(), exercise.tick());
        FrozenSimulation::capture(&game).unwrap();
        let actor = game.unit_country(INFANTRY).unwrap();
        match exercise {
            Armour | AntiTank | Reload => {
                if exercise == Armour {
                    issue(
                        &mut game,
                        actor,
                        GameCommand::PlayerOrder {
                            unit_ids: vec![INFANTRY],
                            target: TARGET,
                            append: false,
                        },
                    )
                    .unwrap();
                }
                let battle = game.active_combat_at(TARGET).unwrap();
                if exercise == AntiTank {
                    let report = game.combat_support_report(battle).unwrap();
                    assert!(report.attacker_at > 0 && report.attacker_specialist.is_none());
                    eprintln!("before {report:?}");
                    release(&mut game, AT).unwrap();
                }
                game.advance_ticks(4);
                let report = game.combat_support_report(battle).unwrap();
                eprintln!("{exercise:?} {report:?}");
                assert_eq!(report.tick, exercise.tick() + 4);
                assert_eq!(
                    report.attacker_specialist,
                    (exercise != Armour).then_some(AT)
                );
                assert!(if exercise == Armour {
                    report.attacker_at <= 2 && report.attacker_at > 0
                } else {
                    report.attacker_at > 2
                });
            }
            Defence => {
                let battle = game.active_combat_at(ORIGIN).unwrap();
                game.advance_ticks(4);
                let report = game.combat_support_report(battle).unwrap();
                eprintln!("{exercise:?} {report:?}");
                assert_eq!(report.engineer, Some(TEAM));
                assert!(report.prepared_defence > 0);
            }
            Crossing => {
                let mut arrivals = [None; 2];
                for tick in 1..=32 {
                    let outcome = game.advance_one_tick_detailed();
                    if tick == 1 {
                        assert!(outcome.changed_units().contains(&TEAM));
                    }
                    for (index, id) in [INFANTRY, UnitId::new(1007)].into_iter().enumerate() {
                        if game.unit(id).unwrap().position() == EXIT && arrivals[index].is_none() {
                            arrivals[index] = Some(tick);
                        }
                    }
                    if tick == 1 {
                        FrozenSimulation::capture(&game).unwrap();
                    }
                }
                eprintln!("crossing {arrivals:?}");
                assert_eq!(arrivals, [Some(12), Some(18)]);
                assert_eq!(game.support_status(TEAM).unwrap().duties, 1);
            }
            Division => {
                assert_eq!(game.support_command(AT), Some(FormationId::new(110)));
                assert_eq!(game.support_command(TEAM), game.support_command(AT));
                assert_eq!(
                    game.support_command(UnitId::new(1061)),
                    game.support_command(AT)
                );
            }
            AntiAir => {
                for id in [1082, 1086] {
                    let s = game.air_defence_status(UnitId::new(id)).unwrap();
                    assert_eq!(s.available, s.rated);
                    assert_eq!(s.support.duties, 0);
                }
            }
            Attachment => assert!(game.support_command(UnitId::new(1085)).is_none()),
            Transport => {
                let id = UnitId::new(1085);
                let target = Cell::new(-7, 6);
                let before = game.support_status(id).unwrap();
                issue(
                    &mut game,
                    actor,
                    GameCommand::Redeploy {
                        unit_ids: vec![id],
                        target,
                        append: false,
                    },
                )
                .unwrap();
                assert!(game.redeployment(id).is_some());
                let mut deploying = false;
                for _ in 0..180 {
                    game.advance_one_tick();
                    deploying |=
                        game.support_status(id).unwrap().phase == ArtilleryPhase::Deploying;
                }
                assert!(deploying);
                assert_eq!(game.unit(id).unwrap().position(), target);
                let after = game.support_status(id).unwrap();
                assert_eq!(before.operational_equipment, after.operational_equipment);
                assert_eq!(after.phase, ArtilleryPhase::Ready);
                assert!(game.has_player_order(id));
            }
        }
        FrozenSimulation::capture(&game).unwrap();
        game.validate_combat_indexes().unwrap();
        game.validate_movement_order_index().unwrap();
    }
}
