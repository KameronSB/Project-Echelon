//! Country-command regression using the same two routes and checks as the renderer.
use super::case::*;
use ech_sim::{
    ArmyFormationResult, CommandResult, CorpsCreationResult, FactionId, FrontLineCommandResult,
    FrozenSimulation, GameCommand, GameState, OffensiveExecutionAction, OffensivePlanCommandResult,
    OffensivePosture, OffensiveReservePolicy, RiverCrossingRules, RiverCrossings, SaveMetadata,
};

#[test]
#[ignore = "requires the canonical Northern Italy V3 package"]
fn reinforcement_free_play_army_and_corps_first_both_countries() {
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let initial =
        ech_sim::build_northern_italy_free_play(data.map.clone(), rivers.clone()).unwrap();
    for side in [FactionId::SideA, FactionId::SideB] {
        for corps_first in [false, true] {
            let mut game = initial.clone();
            let corps = execute_and_attach(&mut game, side, corps_first);
            let metadata = SaveMetadata {
                name: "Reinforcement".into(),
                scenario: ech_sim::FREE_PLAY_SCENARIO_ID.into(),
                map_fingerprint: ech_sim::map_fingerprint(&data.map),
                content_fingerprint: ech_sim::free_play_content_fingerprint(),
                player_faction: Some(side),
                objective_demo: None,
            };
            let bytes = ech_sim::encode_save(&metadata, &FrozenSimulation::capture(&game).unwrap())
                .unwrap();
            let (loaded, frozen) = ech_sim::decode_save(&bytes).unwrap();
            assert_eq!(metadata, loaded);
            let mut restored = frozen
                .restore_with_supply_environment(
                    data.map.clone(),
                    rivers.clone(),
                    ech_sim::free_play_supply_config(),
                )
                .unwrap();
            assert!(restored == game);
            assert_held_out(&restored, side, corps);
            for _ in 0..8 {
                assert_eq!(
                    restored.advance_one_tick_detailed(),
                    game.advance_one_tick_detailed()
                );
                assert!(restored == game);
                assert_held_out(&restored, side, corps);
            }
        }
    }
}

fn execute_and_attach(
    game: &mut GameState,
    issuing_faction: FactionId,
    corps_first: bool,
) -> ech_sim::FormationId {
    let owner = game.unique_country_for_faction(issuing_faction).unwrap();
    let apply =
        |state: &mut GameState, command| state.apply_country_command(owner, &command).unwrap();
    let [first, second, third, fourth, division] = roots(issuing_faction);
    let retained = corps_first.then(|| {
        let result = apply(
            game,
            GameCommand::CreateCorps {
                issuing_faction,
                subordinate_formations: vec![first, second],
            },
        );
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("Corps creation: {result:?}");
        };
        corps_id
    });
    let subordinate_formations = retained.map_or_else(
        || vec![first, second, third, fourth],
        |id| vec![id, third, fourth],
    );
    let creation = apply(
        game,
        GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations,
        },
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = creation else {
        panic!("Army creation: {creation:?}");
    };
    assert_eq!(army, army_with_two_corps(game, issuing_faction, retained));
    let line = apply(
        game,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction,
            commanding_formation: army,
            edges: front(issuing_faction),
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = line
    else {
        panic!("delegated front: {line:?}");
    };
    let objective = apply(
        game,
        GameCommand::CreateOffensivePlan {
            issuing_faction,
            source,
            objective_cells: objective(issuing_faction),
        },
    );
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = objective
    else {
        panic!("Army objective: {objective:?}");
    };
    for command in [
        GameCommand::SetOffensivePosture {
            issuing_faction,
            plan_id,
            posture: OffensivePosture::Aggressive,
        },
        GameCommand::SetOffensiveReservePolicy {
            issuing_faction,
            plan_id,
            policy: OffensiveReservePolicy::Percent10,
        },
        GameCommand::SetOffensiveExecution {
            issuing_faction,
            plan_id,
            action: OffensiveExecutionAction::Execute,
        },
    ] {
        let result = apply(game, command);
        assert!(
            matches!(result, CommandResult::OffensivePlan(_)),
            "{result:?}"
        );
    }
    game.advance_ticks(2);
    let before = game.clone();
    let corps = target(game, issuing_faction);
    let command = game
        .preview_command_transfer(owner, &[division], Some(corps))
        .unwrap();
    assert!(&before == game);
    apply(game, command);
    verify(&before, game, issuing_faction, corps);
    corps
}
