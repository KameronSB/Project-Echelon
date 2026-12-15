use super::*;
use crate::{
    CommandResult, FormationId, FrontLineCommandResult, GameCommand, RiverCrossings,
    UnitEntryCause, UnitId, build_northern_italy_free_play,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

#[test]
fn opponent_observation_reacts_to_local_concentration_and_lost_ground_on_both_sides() {
    for (side, owner, reinforcing, stack, shallower) in [
        (FactionId::SideA, 110, 2002, MicroHexCoord::new(3, 0), 2),
        (FactionId::SideB, 210, 1002, MicroHexCoord::new(-2, -1), -1),
    ] {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = RiverCrossings::test_environment(&map, &[]);
        let mut game = build_northern_italy_free_play(map, rivers).unwrap();
        let country = game.unique_country_for_faction(side).unwrap();
        let edges = front(&game, side, None);
        let opening = edges.first().unwrap().friendly();
        let command = GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: side,
            commanding_formation: FormationId::new(owner),
            edges,
        };
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
            order_id: source, ..
        }) = game.apply_country_command(country, &command).unwrap()
        else {
            panic!("opening sector rejected");
        };
        game.advance_one_tick();
        let before = game.clone();
        assert!(!threatened(&game, side, source));
        assert!(objective(&game, side.opposite(), source, 0).is_none());
        let choices = (0..3)
            .map(|n| objective(&game, side, source, n).unwrap())
            .collect::<BTreeSet<_>>();
        assert_eq!(choices.len(), 3);
        assert!(objective(&game, side, source, 3).is_none());
        assert!(objective(&game, side, source, 0).unwrap().contains(&stack));
        assert_eq!(game, before);
        // Move one nearby defender onto an occupied cell in the middle
        // option. The shallower objective now avoids that concentration.
        let unit = UnitId::new(reinforcing);
        game.enter_unit_coordinate(
            unit,
            game.unit(unit).unwrap().position(),
            stack,
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
        assert!(
            objective(&game, side, source, 0)
                .unwrap()
                .iter()
                .all(|cell| cell.q() == shallower)
        );
        game.set_control(opening, TerritorialControl::Controlled(side.opposite()))
            .unwrap();
        assert!(threatened(&game, side, source));
        assert!(!threatened(&game, side.opposite(), source));
    }
}
