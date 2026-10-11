//! Player point intent never edits the independent scenario victory contract.
use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    CommandResult, EncounterRules, FactionId, FrontLineCommandResult, FrontLineEdge,
    FrontLineObjectiveCommandResult, FrontLineObjectiveRequest, FrontLineObjectiveSpec,
    GameCommand, HexDirection, build_playable_encounter,
};

#[test]
fn objective_edits_and_cancellation_preserve_encounter_victory_and_commander_state() {
    let mut map = MicroHexMap::new();
    for coordinate in MicroHexCoord::new(0, 0).checked_within_radius(18).unwrap() {
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let encounter = build_playable_encounter(map, EncounterRules::default()).unwrap();
    let owner = encounter.player_formation;
    let mut state = encounter.state;
    let scenario = state.playable_encounter().unwrap().clone();
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: owner,
                edges: vec![FrontLineEdge::new(
                    MicroHexCoord::new(0, -3),
                    MicroHexCoord::new(1, -3),
                    HexDirection::East,
                )],
            },
        )
        .unwrap();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    for target in [MicroHexCoord::new(-1, -3), MicroHexCoord::new(-2, -3)] {
        let preview = state
            .preview_frontline_objective(FrontLineObjectiveRequest {
                issuing_faction: FactionId::SideA,
                source: order_id,
                execution_source: None,
                objective: FrontLineObjectiveSpec {
                    target,
                    secure_ticks: 7,
                    ..Default::default()
                },
                relocation_handoffs: vec![],
                offensive_handoff: None,
            })
            .unwrap();
        assert!(matches!(
            state.apply_faction_command(
                FactionId::SideA,
                &GameCommand::SetFrontLineObjective {
                    preview: Box::new(preview)
                }
            ),
            Ok(CommandResult::FrontLineObjective(
                FrontLineObjectiveCommandResult::Updated { .. }
            ))
        ));
        assert_eq!(state.playable_encounter(), Some(&scenario));
        assert_eq!(
            state
                .objective_for_source(order_id)
                .unwrap()
                .objective
                .target,
            target
        );
    }
    let revision = state.objective_for_source(order_id).unwrap().revision;
    assert!(matches!(
        state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::ClearFrontLineObjective {
                issuing_faction: FactionId::SideA,
                source: order_id,
                expected_revision: revision
            }
        ),
        Ok(CommandResult::FrontLineObjective(
            FrontLineObjectiveCommandResult::Cleared { .. }
        ))
    ));
    assert_eq!(state.playable_encounter(), Some(&scenario));
    assert!(!state.playable_encounter().unwrap().terminal());
}
