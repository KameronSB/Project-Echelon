//! Independent acceptance through the same public country boundary as Free Play.
use FactionId::SideA;
use ech_core::{MicroHexCoord as Hex, SyntheticMapConfig, generate_synthetic_map};
use ech_sim::*;

fn issue(state: &mut GameState, side: FactionId, command: GameCommand) -> CommandResult {
    let actor = state.unique_country_for_faction(side).unwrap();
    let wire = bincode::serialize(&command).unwrap();
    let decoded: GameCommand = bincode::deserialize(&wire).unwrap();
    assert_eq!(command, decoded);
    state.apply_country_command(actor, &decoded).unwrap()
}

fn check_indexes(state: &GameState) {
    state.validate_movement_order_index().unwrap();
    state.validate_destination_intent_index().unwrap();
    state.validate_combat_indexes().unwrap();
}

#[test]
fn countdown_publishes_progress_without_recomputing_unchanged_strength() {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let mut state = build_provisional_scenario(map).unwrap();
    let id = UnitId::new(1002);
    let leaf = FormationId::new(10002);
    let target = Hex::new(-4, 1);
    let receipt = issue(
        &mut state,
        SideA,
        GameCommand::PlayerOrder {
            unit_ids: vec![id],
            target,
            append: false,
        },
    );
    assert!(
        matches!(receipt, CommandResult::GroupAreaMove(ref group) if group.assigned.len()==1),
        "{receipt:?}"
    );
    state.advance_one_tick();
    let initial = state.operational_summary(leaf).unwrap().clone();
    let work = state.work_diagnostics();
    let outcome = state.advance_one_tick_detailed();
    assert!(outcome.changed_units().contains(&id));
    assert_eq!(
        state.work_diagnostics().since(work).command_summary_units,
        0
    );
    assert_eq!(state.operational_summary(leaf), Some(&initial));
    let mut twin = FrozenSimulation::capture(&state)
        .unwrap()
        .restore(state.map().clone())
        .unwrap();
    for _ in 0..24 {
        assert_eq!(
            state.advance_one_tick_detailed(),
            twin.advance_one_tick_detailed()
        );
        assert!(state == twin);
        check_indexes(&state);
        let at = state.unit(id).unwrap().position();
        assert_eq!(state.operational_summary(leaf).unwrap().anchor, Some(at));
    }
    assert_eq!(state.unit(id).unwrap().position(), target);
    assert!(state.has_player_order(id));
}
