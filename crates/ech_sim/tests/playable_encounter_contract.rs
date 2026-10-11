//! The recurring opponent must coexist with the accepted player order contract.
use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    CommandResult, EncounterRules, FactionId, GameCommand, HexDirection, RelocationCommandResult,
    RelocationParticipantStatus, RelocationRequest, RelocationStatus, build_playable_encounter,
};

fn map() -> MicroHexMap {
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
    map
}

#[test]
fn playable_opponent_preserves_completed_player_relocation_and_explicit_handoff() {
    // The longer ordinary deadline leaves time to inspect a completed relocation
    // while the opposing commander keeps running, without forcing a result.
    let encounter = build_playable_encounter(
        map(),
        EncounterRules {
            deadline_ticks: 800,
            hold_ticks: 400,
            ..EncounterRules::default()
        },
    )
    .unwrap();
    let owner = encounter.player_formation;
    let mut state = encounter.state;
    let preview = state
        .preview_formation_relocation(RelocationRequest {
            issuing_faction: FactionId::SideA,
            formation: owner,
            hq_destination: MicroHexCoord::new(-8, -3),
            facing: HexDirection::East,
        })
        .unwrap();
    let command = GameCommand::RepositionFormation {
        preview: Box::new(preview.clone()),
    };
    let before = state.clone();
    assert!(
        state
            .apply_faction_command(FactionId::SideB, &command)
            .is_err()
    );
    assert_eq!(state, before, "the opponent cannot acquire a player lease");
    let Ok(CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id })) =
        state.apply_faction_command(FactionId::SideA, &command)
    else {
        panic!("valid player relocation must be admitted");
    };
    for _ in 0..200 {
        state.advance_one_tick();
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
    }
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .decisions
            .len()
            > 2
    );
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .decisions
            .iter()
            .any(|decision| !decision.commands.is_empty())
    );
    assert_eq!(
        state.relocation_plan(plan_id).unwrap().status,
        RelocationStatus::Completed
    );
    for participant in &preview.participants {
        assert_eq!(
            state.unit(participant.unit_id).unwrap().position(),
            participant.destination
        );
    }
    let completed = state.relocation_plan(plan_id).unwrap().clone();
    state.advance_ticks(32);
    assert_eq!(state.relocation_plan(plan_id), Some(&completed));

    let participant = &preview.participants[0];
    let invalid = GameCommand::ReplaceMovementPlan {
        unit_id: participant.unit_id,
        destination: MicroHexCoord::new(999, 999),
    };
    let before = state.clone();
    assert!(matches!(
        state.apply_faction_command(FactionId::SideA, &invalid),
        Ok(CommandResult::InvalidDestination { .. })
    ));
    assert_eq!(state, before, "rejection must preserve completed ownership");

    let destination = participant.destination.checked_neighbours().unwrap()[3];
    let result = state.apply_faction_command(
        FactionId::SideA,
        &GameCommand::ReplaceMovementPlan {
            unit_id: participant.unit_id,
            destination,
        },
    );
    assert!(
        matches!(result, Ok(CommandResult::MovementPlanReplaced { .. })),
        "{result:?}"
    );
    let plan = state.relocation_plan(plan_id).unwrap();
    assert_eq!(
        plan.participants
            .iter()
            .filter(|p| matches!(p.status, RelocationParticipantStatus::Released(_)))
            .count(),
        1
    );
    assert_eq!(
        state.order(participant.unit_id).unwrap().destination(),
        Some(destination)
    );
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::CancelFormationRelocation {
                issuing_faction: FactionId::SideA,
                plan_id,
            },
        )
        .unwrap();
    assert_eq!(
        state.order(participant.unit_id).unwrap().destination(),
        Some(destination)
    );
}
