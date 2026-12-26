//! Real Italian terrain, current OOB and factory commands for each opening.
use ech_core::imported_map::ImportedMap;
use ech_sim::*;

fn snapshot(game: &GameState) -> GameState {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Production".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        player_faction: Some(FactionId::SideA),
        content_fingerprint: free_play_content_fingerprint(),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    assert_eq!(&bytes[8..12], &EQUIPMENT_SAVE_FORMAT_VERSION.to_le_bytes());
    let (m, f) = decode_save(&bytes).unwrap();
    assert_eq!(encode_save(&m, &f).unwrap(), bytes);
    let restored = f
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(restored == *game);
    restored
}

#[test]
#[ignore = "requires installed V3 terrain"]
fn equipment_openings_and_hourly_receipts() {
    use EquipmentFamily as F;
    use EquipmentReview::*;
    let data = ImportedMap::load(&std::path::PathBuf::from(
        std::env::var_os("ECH_V3_ASSET_DIR").unwrap(),
    ))
    .unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    for review in [
        Guns, Infantry, Army, Company, Opponent, Reload, Line, Factories, Switch, Steel,
    ] {
        let (mut game, focus) = review.build(data.map.clone(), rivers.clone()).unwrap();
        let a = game.unique_country_for_faction(FactionId::SideA).unwrap();
        let high = EquipmentTarget::Formation(focus);
        let set = |target, priority| GameCommand::SetEquipmentPriority {
            issuing_faction: FactionId::SideA,
            target,
            priority,
        };
        if review == Army {
            assert!(matches!(
                game.apply_country_command(a, &set(high, Some(EquipmentPriority::High))),
                Ok(CommandResult::EquipmentPriority(
                    EquipmentPriorityResult::Applied
                ))
            ));
            assert_eq!(
                game.equipment_priority(EquipmentTarget::Unit(UnitId::new(1001)))
                    .1,
                Some(high)
            );
            assert_eq!(
                game.equipment_priority(EquipmentTarget::Unit(UnitId::new(1041)))
                    .1,
                None
            );
        }
        eprintln!(
            "{review:?} start tick {} focus {focus} fronts {} review {:?}",
            game.clock().elapsed().value(),
            game.front_line_orders().count(),
            game.equipment_production(a).unwrap().review
        );
        let mut restored = snapshot(&game);
        for _ in 0..16 {
            game.advance_one_tick();
            restored.advance_one_tick();
            assert!(game == restored);
        }
        for (id, f) in [
            (1061, F::LightArtillery),
            (1001, F::InfantryEquipment),
            (1041, F::InfantryEquipment),
            (1010, F::LightAntiTank),
        ] {
            let uid = UnitId::new(id);
            eprintln!(
                "{review:?} {id} {:?} {:?}",
                game.equipment_delivery(uid),
                game.unit_equipment(uid, f)
            );
        }
        let missing = |id, f| game.unit_equipment(UnitId::new(id), f).missing();
        let active = game.equipment_production(a).unwrap();
        let stock = game.equipment_totals(a, F::InfantryEquipment);
        match review {
            Line => assert!(active.lines.is_empty()),
            Factories => assert_eq!(stock.produced, 0),
            Switch | Reload => assert!(stock.produced >= 2),
            Steel => assert_eq!(active.lines.values().next().unwrap().shortage, 2),
            Guns => {
                assert_eq!(missing(1061, F::LightArtillery), 0);
                assert_eq!(
                    game.unit_equipment(UnitId::new(1061), F::LightArtillery)
                        .damaged(),
                    1
                );
            }
            Infantry => assert_eq!(missing(1001, F::InfantryEquipment), 0),
            Army => assert_eq!(
                (
                    missing(1001, F::InfantryEquipment),
                    missing(1041, F::InfantryEquipment)
                ),
                (4, 12)
            ),
            Company => {
                assert_eq!(missing(1010, F::LightAntiTank), 0);
                assert_eq!(
                    game.unit_equipment(UnitId::new(1190), F::Communications)
                        .held,
                    16
                );
            }
            Opponent => assert!(
                active.review.is_some_and(|r| r.accepted)
                    && stock.produced > 0
                    && game.opponent().is_none()
            ),
        }
        snapshot(&game);
    }
}
