//! Independent frontage orders admitted against the installed Northern Italy map.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;

fn prepared_milan() -> GameState {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ImportedMap::load(&directory).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let mut game = build_northern_italy_free_play(data.map, rivers).unwrap();
    prepare_frontage_demo(&mut game, FrontageDemo::Milan).unwrap();
    game
}

fn milan() -> GameState {
    let mut game = prepared_milan();
    game.advance_ticks(98);
    assert_eq!(game.clock().elapsed().value(), 102);
    game
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn reduction_retains_owner_across_save_and_respects_a_player_halt() {
    let mut game = milan();
    let faction = FactionId::SideA;
    let country = game.unique_country_for_faction(faction).unwrap();
    let owner = FormationId::new(140);
    let source = FrontLineOrderId::new(1);
    let topology = game.committed_frontage_topology(source).unwrap();
    let pocket = topology
        .components
        .iter()
        .find(|component| component.kind == FrontComponentKind::Closed)
        .unwrap();
    let request = FrontageMissionRequest {
        source,
        component: pocket.id,
        generation: topology.generation,
        owner,
        kind: FrontageMissionKind::Reduce,
    };
    let preview = game.preview_frontage_mission(request).unwrap();
    let scopes = game.army_delegation(source).unwrap().scopes.clone();
    let CommandResult::FrontageMission(FrontageMissionResult::Assigned(mission)) = game
        .apply_country_command(
            country,
            &GameCommand::AssignFrontageMission {
                issuing_faction: faction,
                preview: Box::new(preview.clone()),
            },
        )
        .unwrap()
    else {
        panic!("pocket assignment was rejected");
    };
    assert_eq!(game.army_delegation(source).unwrap().scopes, scopes);
    game.advance_ticks(10);
    let moving = preview
        .participants
        .iter()
        .copied()
        .find(|&id| {
            game.order(id).is_some_and(|order| {
                order.status().is_active()
                    && order.source() == (MovementPlanSource::FrontageMission { mission })
            })
        })
        .expect("the mission should stage at least one battalion");
    assert!(matches!(
        game.apply_country_command(country, &GameCommand::ClearMovementPlan { unit_id: moving }),
        Ok(CommandResult::MovementPlanCleared { .. })
    ));
    assert!(
        !game
            .frontage_mission(mission)
            .unwrap()
            .participants
            .contains(&moving)
    );
    let halted_position = game.unit(moving).unwrap().position();

    let frozen = FrozenSimulation::capture(&game).unwrap();
    let meta = SaveMetadata {
        name: "Independent reduction".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(faction),
        objective_demo: None,
    };
    let bytes = encode_save(&meta, &frozen).unwrap();
    assert_eq!(
        &bytes[8..12],
        &FRONTAGE_MISSION_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    let (_, decoded) = decode_save(&bytes).unwrap();
    let mut restored = decoded
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();

    game.advance_ticks(220);
    restored.advance_ticks(220);
    assert!(restored == game);
    assert_eq!(game.unit(moving).unwrap().position(), halted_position);
    assert_eq!(
        game.frontage_mission(mission).unwrap().status,
        FrontageMissionStatus::Completed
    );
    assert_eq!(
        game.frontage_mission(mission).unwrap().reason,
        FrontageMissionReason::PocketCleared
    );
    for q in 1..=2 {
        assert_eq!(
            game.control_at(MicroHexCoord::new(q, -3)),
            Some(TerritorialControl::Controlled(faction))
        );
    }
    assert!(game.validate_combat_indexes().is_ok());
}
