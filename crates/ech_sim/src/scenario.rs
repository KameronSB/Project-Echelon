use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{FactionId, GameState, MovementProfile, Unit, UnitId, UnitPlacementError};

struct ProvisionalUnit {
    id: u32,
    faction: FactionId,
    label: &'static str,
    q: i32,
    r: i32,
}

const PROVISIONAL_UNITS: [ProvisionalUnit; 6] = [
    ProvisionalUnit {
        id: 1001,
        faction: FactionId::SideA,
        label: "A-01",
        q: -4,
        r: -2,
    },
    ProvisionalUnit {
        id: 1002,
        faction: FactionId::SideA,
        label: "A-02",
        q: -3,
        r: -1,
    },
    ProvisionalUnit {
        id: 1003,
        faction: FactionId::SideA,
        label: "A-03",
        q: -2,
        r: -3,
    },
    ProvisionalUnit {
        id: 2001,
        faction: FactionId::SideB,
        label: "B-01",
        q: 4,
        r: 2,
    },
    ProvisionalUnit {
        id: 2002,
        faction: FactionId::SideB,
        label: "B-02",
        q: 3,
        r: 1,
    },
    ProvisionalUnit {
        id: 2003,
        faction: FactionId::SideB,
        label: "B-03",
        q: 2,
        r: 3,
    },
];

/// Builds the deterministic six-unit provisional scenario over `map`.
///
/// Scenario construction is separate from [`GameState`] so a later loader can
/// replace this function without changing simulation storage or validation.
pub fn build_provisional_scenario(map: MicroHexMap) -> Result<GameState, UnitPlacementError> {
    let mut state = GameState::new(map);
    for provisional in PROVISIONAL_UNITS {
        state.insert_unit(Unit::new(
            UnitId::new(provisional.id),
            provisional.faction,
            provisional.label,
            MicroHexCoord::new(provisional.q, provisional.r),
            MovementProfile::ProvisionalGround,
        ))?;
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ech_core::{SyntheticMapConfig, generate_synthetic_map};

    use super::build_provisional_scenario;
    use crate::{DEFAULT_PLANNING_HORIZON, FactionId, TravelTicks, reachable_area};

    fn scenario() -> crate::GameState {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        build_provisional_scenario(map).unwrap()
    }

    #[test]
    fn all_provisional_units_occupy_existing_traversable_tiles() {
        let state = scenario();

        assert_eq!(state.units().len(), 6);
        for unit in state.units() {
            let tile = state.map().get(unit.position()).unwrap();
            assert!(tile.is_traversable());
            assert_eq!(state.occupant_at(unit.position()), Some(unit.id()));
        }
    }

    #[test]
    fn provisional_scenario_construction_is_deterministic() {
        assert_eq!(scenario(), scenario());
    }

    #[test]
    fn provisional_ids_and_coordinates_are_unique_and_both_factions_exist() {
        let state = scenario();
        let ids = state.units().map(|unit| unit.id()).collect::<BTreeSet<_>>();
        let coordinates = state
            .units()
            .map(|unit| unit.position())
            .collect::<BTreeSet<_>>();
        let factions = state
            .units()
            .map(|unit| unit.faction())
            .collect::<BTreeSet<_>>();

        assert_eq!(ids.len(), 6);
        assert_eq!(coordinates.len(), 6);
        assert_eq!(
            factions,
            BTreeSet::from([FactionId::SideA, FactionId::SideB])
        );
    }

    #[test]
    fn default_horizon_is_a_real_boundary_on_the_demonstration_map() {
        let state = scenario();

        assert!(state.units().all(|unit| {
            let default_count = reachable_area(&state, unit.id(), DEFAULT_PLANNING_HORIZON)
                .unwrap()
                .iter()
                .count();
            let unbounded_count = reachable_area(&state, unit.id(), TravelTicks::new(u64::MAX))
                .unwrap()
                .iter()
                .count();
            default_count > 1 && default_count < unbounded_count
        }));
    }
}
