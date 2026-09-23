use crate::*;
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
fn italy() -> GameState {
    let data = ImportedMap::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy"),
    )
    .unwrap();
    build_northern_italy_scenario(data.map).unwrap()
}
#[test]
fn imported_scenario_deploys_locally_with_reserves_and_fresh_clock() {
    let mut state = italy();
    assert_eq!(state.clock().elapsed(), SimTick::ZERO);
    assert_eq!(state.front_line_orders().count(), 2);
    assert!(
        state
            .front_line_orders()
            .all(|line| line.edges().len() == 7)
    );
    for u in state.units() {
        assert!(state.map().get(u.position()).unwrap().is_traversable());
        assert_eq!(
            state.control_at(u.position()),
            Some(TerritorialControl::Controlled(u.faction()))
        );
    }
    let before = state
        .units()
        .map(|u| (u.id(), u.position()))
        .collect::<Vec<_>>();
    state.advance_ticks(400);
    assert!(
        before
            .iter()
            .any(|(id, p)| state.unit(*id).unwrap().position() != *p)
    );
    state.validate_movement_order_index().unwrap();
    state.validate_combat_indexes().unwrap();
    for line in state.front_line_orders() {
        let operation = state.defensive_operation(line.id()).unwrap();
        assert!(
            !operation.reserves.is_empty(),
            "expected standard defensive reserves: {operation:?}"
        );
        for reserve in operation.reserves.values() {
            let unit = state.unit(reserve.unit).unwrap();
            assert_eq!(
                reserve.destination,
                Some(unit.position()),
                "reserve should reach its existing staging order"
            );
            assert_eq!(
                state.unit_duty(reserve.unit).unwrap().role,
                UnitDutyRole::Reserve
            );
            assert_eq!(
                state.control_at(unit.position()),
                Some(TerritorialControl::Controlled(unit.faction()))
            );
            assert!(state.map().get(unit.position()).unwrap().is_traversable());
        }
    }
    assert_eq!(italy().clock().elapsed(), SimTick::ZERO);
}
#[test]
fn imported_local_attack_uses_real_combat_and_capture() {
    let mut state = italy();
    // Release deployment automation with ordinary commands before deliberate local staging.
    let sources = state
        .front_line_orders()
        .map(|o| (o.owning_faction(), o.id()))
        .collect::<Vec<_>>();
    for (faction, source) in sources {
        state.apply_command(&GameCommand::DeleteFrontLineOrder {
            issuing_faction: faction,
            order_id: source,
        });
    }
    let staging = [
        (1001, MicroHexCoord::new(0, 0)),
        (1002, MicroHexCoord::new(0, 0)),
        (1003, MicroHexCoord::new(0, 0)),
        (1004, MicroHexCoord::new(0, 0)),
        (2001, MicroHexCoord::new(1, 0)),
    ];
    for (id, destination) in staging {
        let result = state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: UnitId::new(id),
            destination,
            append: false,
        });
        assert!(
            matches!(result, CommandResult::DestinationIntentSet { .. }),
            "{result:?}"
        );
    }
    state.advance_ticks(500);
    for (id, pos) in staging {
        assert_eq!(state.unit(UnitId::new(id)).unwrap().position(), pos);
    }
    let target = MicroHexCoord::new(1, 0);
    let result = state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: [1001, 1002, 1003, 1004].map(UnitId::new).to_vec(),
        target,
    });
    assert!(state.active_combat_at(target).is_some(), "{result:?}");
    state.advance_ticks(500);
    assert!(state.active_combat_at(target).is_none());
    assert_eq!(
        state.control_at(target),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    assert_ne!(state.unit(UnitId::new(2001)).unwrap().position(), target);
    state.validate_combat_indexes().unwrap();
}
