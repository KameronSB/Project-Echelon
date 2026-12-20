//! Compile this unchanged fixture on the reference revision to write the two
//! checkpoints. With no capture flag the candidate can only read them.
use ech_core::imported_map::ImportedMap;
use ech_sim::*;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "requires the V3 package and optional pre-tactical checkpoint directory"]
fn tactical_legacy_active_capture_continuation() {
    let Some(root) = std::env::var_os("ECH_TACTICAL_LEGACY") else {
        return;
    };
    let root = PathBuf::from(root);
    let capture = std::env::var("ECH_TACTICAL_WRITE_LEGACY").as_deref() == Ok("1");
    if capture {
        fs::create_dir(&root).unwrap();
    }
    let assets = PathBuf::from(std::env::var_os("ECH_V3_ASSET_DIR").unwrap());
    let data = ImportedMap::load(&assets).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let initial = build_northern_italy_free_play(data.map, rivers).unwrap();
    for (side, division, defender) in [(FactionId::SideA, 110, 2004), (FactionId::SideB, 210, 1004)]
    {
        let path = root.join(format!("{side:?}.echsave"));
        let trace = path.with_extension("digests");
        let owner = FormationId::new(division);
        let mut game = initial.clone();
        if capture {
            let actor = game.unique_country_for_faction(side).unwrap();
            let target = game.unit(UnitId::new(defender)).unwrap().position();
            let order = game
                .preview_formation_advance(owner, side, target, false)
                .unwrap();
            let result = game.apply_country_command(actor, &order.command()).unwrap();
            assert!(matches!(
                result,
                CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated { .. })
            ));
            game.advance_ticks(24);
            let frozen = FrozenSimulation::capture(&game).unwrap();
            let meta = SaveMetadata {
                name: "Active point order".into(),
                scenario: FREE_PLAY_SCENARIO_ID.into(),
                map_fingerprint: frozen.map_fingerprint().into(),
                content_fingerprint: free_play_content_fingerprint(),
                player_faction: Some(side),
                objective_demo: None,
            };
            fs::write(&path, encode_save(&meta, &frozen).unwrap()).unwrap();
        } else {
            let (meta, frozen) = decode_save(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(meta.player_faction, Some(side));
            game = frozen
                .restore_with_supply_environment(
                    initial.map().clone(),
                    initial.river_crossings().clone(),
                    free_play_supply_config(),
                )
                .unwrap();
        }
        let line = game.front_line_order_for_formation(owner).unwrap().id();
        let point = game.objective_for_source(line).unwrap();
        assert!(point.offensive_plan.is_some());
        assert_eq!(point.policy_version, 1);
        let mut actual = String::new();
        let mut contact = false;
        for offset in 0..=160 {
            if offset > 0 {
                game.advance_one_tick();
            }
            contact |= game.combats().next().is_some();
            if offset % 8 == 0 {
                let digest = FrozenSimulation::capture(&game)
                    .unwrap()
                    .canonical_digest()
                    .unwrap();
                actual.push_str(&format!("{} {digest}\n", game.clock().elapsed().value()));
            }
        }
        assert!(contact);
        assert_eq!(
            game.objective_for_source(line).unwrap().status,
            FrontLineObjectiveStatus::Secured
        );
        if capture {
            fs::write(trace, &actual).unwrap();
        } else {
            assert_eq!(actual, fs::read_to_string(trace).unwrap());
        }
        println!(
            "{side:?} active policy 1 through physical combat and capture, {} authority samples",
            actual.lines().count()
        );
    }
}
