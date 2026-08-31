use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};

use crate::FactionId;

/// Authoritative territorial control for one present map coordinate.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TerritorialControl {
    Neutral,
    Controlled(FactionId),
}

/// Rejection returned when control is assigned outside the loaded map.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AbsentControlCoordinate(pub MicroHexCoord);

pub(crate) fn neutral_control(
    map: &MicroHexMap,
) -> std::collections::BTreeMap<MicroHexCoord, TerritorialControl> {
    map.iter()
        .map(|tile| (tile.coordinate(), TerritorialControl::Neutral))
        .collect()
}

/// Deterministic provisional split for the synthetic map.
///
/// Side A controls negative `q` and the `q == 0, r <= 0` half-axis; Side B
/// controls the remainder. Every present tile is assigned exactly once.
pub(crate) fn provisional_control(
    map: &MicroHexMap,
) -> std::collections::BTreeMap<MicroHexCoord, TerritorialControl> {
    map.iter()
        .map(|tile| {
            let coordinate = tile.coordinate();
            let faction = if coordinate.q() < 0 || (coordinate.q() == 0 && coordinate.r() <= 0) {
                FactionId::SideA
            } else {
                FactionId::SideB
            };
            (coordinate, TerritorialControl::Controlled(faction))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use ech_core::{
        Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
        generate_synthetic_map,
    };

    use super::*;
    use crate::GameState;

    fn tile(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(0), true)
    }

    #[test]
    fn absent_neutral_and_controlled_coordinates_are_distinct() {
        let present = MicroHexCoord::new(-2, 3);
        let absent = MicroHexCoord::new(-2, 4);
        let mut map = MicroHexMap::new();
        map.insert(tile(present)).unwrap();
        let mut state = GameState::new(map);
        assert_eq!(state.control_at(present), Some(TerritorialControl::Neutral));
        assert_eq!(state.control_at(absent), None);
        assert!(
            state
                .set_control(absent, TerritorialControl::Controlled(FactionId::SideA))
                .is_err()
        );
        assert_eq!(
            state.set_control(present, TerritorialControl::Controlled(FactionId::SideA)),
            Ok(true)
        );
    }

    #[test]
    fn control_iteration_and_provisional_split_are_deterministic() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let first = provisional_control(&map);
        let second = provisional_control(&map);
        assert_eq!(first, second);
        let coordinates = first.keys().copied().collect::<Vec<_>>();
        assert!(coordinates.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            first
                .values()
                .all(|control| *control != TerritorialControl::Neutral)
        );
        assert_eq!(
            first.get(&MicroHexCoord::new(-1, 0)),
            Some(&TerritorialControl::Controlled(FactionId::SideA))
        );
        assert_eq!(
            first.get(&MicroHexCoord::new(1, 0)),
            Some(&TerritorialControl::Controlled(FactionId::SideB))
        );
    }

    #[test]
    fn focused_control_change_leaves_occupancy_and_other_control_untouched() {
        let first = MicroHexCoord::new(-1, 0);
        let second = MicroHexCoord::new(0, 0);
        let mut map = MicroHexMap::new();
        map.insert(tile(first)).unwrap();
        map.insert(tile(second)).unwrap();
        let mut state = GameState::new(map);
        let occupancy_revision = state.occupancy_revision();
        let before_control_revision = state.control_revision();
        let before_front_line_revision = state.front_line_revision();
        assert_eq!(
            state.set_control(first, TerritorialControl::Controlled(FactionId::SideA)),
            Ok(true)
        );
        assert_eq!(state.occupancy_revision(), occupancy_revision);
        assert_eq!(state.control_at(second), Some(TerritorialControl::Neutral));
        assert_eq!(state.control_revision(), before_control_revision + 1);
        assert_eq!(state.front_line_revision(), before_front_line_revision);
        let changed_control_revision = state.control_revision();
        assert_eq!(
            state.set_control(first, TerritorialControl::Controlled(FactionId::SideA)),
            Ok(false)
        );
        assert_eq!(state.control_revision(), changed_control_revision);
        assert_eq!(state.front_line_revision(), before_front_line_revision);
    }

    #[test]
    fn provisional_faction_areas_are_connected_without_neutral_gaps() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let control = provisional_control(&map);
        for faction in [FactionId::SideA, FactionId::SideB] {
            let expected = control
                .iter()
                .filter_map(|(coordinate, value)| {
                    (*value == TerritorialControl::Controlled(faction)).then_some(*coordinate)
                })
                .collect::<std::collections::BTreeSet<_>>();
            let mut visited = std::collections::BTreeSet::new();
            let mut pending = vec![*expected.first().unwrap()];
            while let Some(coordinate) = pending.pop() {
                if !visited.insert(coordinate) {
                    continue;
                }
                if let Some(neighbours) = coordinate.checked_neighbours() {
                    pending.extend(
                        neighbours
                            .into_iter()
                            .filter(|neighbour| expected.contains(neighbour)),
                    );
                }
            }
            assert_eq!(visited, expected);
        }
        assert!(
            control
                .values()
                .all(|value| *value != TerritorialControl::Neutral)
        );
    }
}
