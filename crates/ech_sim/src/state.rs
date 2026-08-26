use std::{collections::BTreeMap, error::Error, fmt};

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{Unit, UnitId};

/// Authoritative unit-placement failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitPlacementError {
    DuplicateUnitId(UnitId),
    AbsentCoordinate(MicroHexCoord),
    UntraversableCoordinate(MicroHexCoord),
    OccupiedCoordinate {
        coordinate: MicroHexCoord,
        occupant: UnitId,
    },
}

impl fmt::Display for UnitPlacementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateUnitId(id) => write!(formatter, "unit ID {id} already exists"),
            Self::AbsentCoordinate(coordinate) => write!(
                formatter,
                "unit coordinate q={}, r={} is absent from the map",
                coordinate.q(),
                coordinate.r()
            ),
            Self::UntraversableCoordinate(coordinate) => write!(
                formatter,
                "unit coordinate q={}, r={} is not traversable",
                coordinate.q(),
                coordinate.r()
            ),
            Self::OccupiedCoordinate {
                coordinate,
                occupant,
            } => write!(
                formatter,
                "unit coordinate q={}, r={} is occupied by unit {occupant}",
                coordinate.q(),
                coordinate.r()
            ),
        }
    }
}

impl Error for UnitPlacementError {}

/// Authoritative runtime game state.
///
/// Units are ordered by stable [`UnitId`]. A second ordered index maps occupied
/// micro hexes to unit IDs and enforces the temporary one-unit-per-hex rule.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    map: MicroHexMap,
    units: BTreeMap<UnitId, Unit>,
    occupancy: BTreeMap<MicroHexCoord, UnitId>,
}

impl GameState {
    /// Creates an empty simulation over the supplied authoritative map.
    #[must_use]
    pub fn new(map: MicroHexMap) -> Self {
        Self {
            map,
            units: BTreeMap::new(),
            occupancy: BTreeMap::new(),
        }
    }

    /// Returns the authoritative map used to validate simulation state.
    #[must_use]
    pub const fn map(&self) -> &MicroHexMap {
        &self.map
    }

    /// Inserts a unit after validating ID and coordinate uniqueness and terrain.
    pub fn insert_unit(&mut self, unit: Unit) -> Result<(), UnitPlacementError> {
        let id = unit.id();
        let coordinate = unit.position();
        if self.units.contains_key(&id) {
            return Err(UnitPlacementError::DuplicateUnitId(id));
        }
        let Some(tile) = self.map.get(coordinate) else {
            return Err(UnitPlacementError::AbsentCoordinate(coordinate));
        };
        if !tile.is_traversable() {
            return Err(UnitPlacementError::UntraversableCoordinate(coordinate));
        }
        if let Some(occupant) = self.occupancy.get(&coordinate).copied() {
            return Err(UnitPlacementError::OccupiedCoordinate {
                coordinate,
                occupant,
            });
        }

        self.occupancy.insert(coordinate, id);
        self.units.insert(id, unit);
        Ok(())
    }

    /// Looks up one unit by its stable authoritative ID.
    #[must_use]
    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.get(&id)
    }

    /// Iterates units in stable ascending [`UnitId`] order.
    pub fn units(&self) -> impl ExactSizeIterator<Item = &Unit> + DoubleEndedIterator {
        self.units.values()
    }

    /// Returns the unit ID occupying a coordinate, or `None` when unoccupied.
    #[must_use]
    pub fn occupant_at(&self, coordinate: MicroHexCoord) -> Option<UnitId> {
        self.occupancy.get(&coordinate).copied()
    }
}

#[cfg(test)]
mod tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::{GameState, UnitPlacementError};
    use crate::{FactionId, MovementProfile, Unit, UnitId};

    fn tile(coordinate: MicroHexCoord, traversable: bool) -> MicroHexTile {
        MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(35),
            traversable,
        )
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideA,
            format!("T-{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    #[test]
    fn duplicate_unit_id_is_rejected_and_lookup_is_unambiguous() {
        let first_coordinate = MicroHexCoord::new(0, 0);
        let second_coordinate = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(map([
            tile(first_coordinate, true),
            tile(second_coordinate, true),
        ]));
        let first = unit(10, first_coordinate);
        let duplicate = unit(10, second_coordinate);

        state.insert_unit(first.clone()).unwrap();
        assert_eq!(
            state.insert_unit(duplicate),
            Err(UnitPlacementError::DuplicateUnitId(UnitId::new(10)))
        );
        assert_eq!(state.unit(UnitId::new(10)), Some(&first));
        assert_eq!(state.unit(UnitId::new(11)), None);
    }

    #[test]
    fn unit_iteration_order_is_deterministic() {
        let coordinates = [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
        ];
        let mut state = GameState::new(map(coordinates.map(|coord| tile(coord, true))));
        for (id, coordinate) in [
            (30, coordinates[0]),
            (10, coordinates[1]),
            (20, coordinates[2]),
        ] {
            state.insert_unit(unit(id, coordinate)).unwrap();
        }

        assert_eq!(
            state.units().map(Unit::id).collect::<Vec<_>>(),
            [10, 20, 30].map(UnitId::new)
        );
    }

    #[test]
    fn negative_coordinate_placement_and_occupancy_lookup_work() {
        let coordinate = MicroHexCoord::new(-7, -2);
        let mut state = GameState::new(map([tile(coordinate, true)]));

        state.insert_unit(unit(4, coordinate)).unwrap();

        assert_eq!(state.occupant_at(coordinate), Some(UnitId::new(4)));
        assert_eq!(state.unit(UnitId::new(4)).unwrap().position(), coordinate);
    }

    #[test]
    fn absent_coordinate_is_rejected() {
        let absent = MicroHexCoord::new(4, -3);
        let mut state = GameState::new(MicroHexMap::new());

        assert_eq!(
            state.insert_unit(unit(1, absent)),
            Err(UnitPlacementError::AbsentCoordinate(absent))
        );
    }

    #[test]
    fn untraversable_coordinate_is_rejected() {
        let coordinate = MicroHexCoord::new(-1, 3);
        let mut state = GameState::new(map([tile(coordinate, false)]));

        assert_eq!(
            state.insert_unit(unit(1, coordinate)),
            Err(UnitPlacementError::UntraversableCoordinate(coordinate))
        );
    }

    #[test]
    fn duplicate_occupation_is_rejected_and_original_occupant_remains() {
        let coordinate = MicroHexCoord::new(2, -4);
        let mut state = GameState::new(map([tile(coordinate, true)]));

        state.insert_unit(unit(1, coordinate)).unwrap();
        assert_eq!(
            state.insert_unit(unit(2, coordinate)),
            Err(UnitPlacementError::OccupiedCoordinate {
                coordinate,
                occupant: UnitId::new(1),
            })
        );
        assert_eq!(state.occupant_at(coordinate), Some(UnitId::new(1)));
    }
}
