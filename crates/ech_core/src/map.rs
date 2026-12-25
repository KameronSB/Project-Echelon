use std::{collections::BTreeMap, error::Error, fmt, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::{MicroHexCoord, geography::Geography};

/// Minimal authoritative terrain categories for the synthetic demonstration.
///
/// More detailed terrain modelling belongs in a later milestone.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum TerrainClass {
    Plains,
    Hills,
    Mountains,
}

/// Deterministic fixed-point elevation measured in hundredths of an elevation unit.
///
/// The stored integer is authoritative. Presentation code decides how one elevation
/// unit maps to Bevy world space and may convert it to floating point only there.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Elevation(i32);

impl Elevation {
    /// Number of fixed-point units in one whole elevation unit.
    pub const UNITS_PER_ELEVATION: i32 = 100;

    /// Creates an elevation from its authoritative fixed-point units.
    #[must_use]
    pub const fn new(units: i32) -> Self {
        Self(units)
    }

    /// Returns the authoritative fixed-point units.
    #[must_use]
    pub const fn units(self) -> i32 {
        self.0
    }
}

/// Authoritative state for one micro hex.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MicroHexTile {
    coordinate: MicroHexCoord,
    terrain: TerrainClass,
    elevation: Elevation,
    traversable: bool,
}

impl MicroHexTile {
    /// Creates an authoritative tile at `coordinate`.
    #[must_use]
    pub const fn new(
        coordinate: MicroHexCoord,
        terrain: TerrainClass,
        elevation: Elevation,
        traversable: bool,
    ) -> Self {
        Self {
            coordinate,
            terrain,
            elevation,
            traversable,
        }
    }

    /// Returns this tile's micro-hex coordinate.
    #[must_use]
    pub const fn coordinate(self) -> MicroHexCoord {
        self.coordinate
    }

    /// Returns this tile's terrain classification.
    #[must_use]
    pub const fn terrain(self) -> TerrainClass {
        self.terrain
    }

    /// Returns this tile's authoritative fixed-point elevation.
    #[must_use]
    pub const fn elevation(self) -> Elevation {
        self.elevation
    }

    /// Reports whether the tile is traversable according to authoritative map data.
    #[must_use]
    pub const fn is_traversable(self) -> bool {
        self.traversable
    }
}

/// Error returned when insertion would create a second tile at one coordinate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DuplicateMicroHexTile {
    coordinate: MicroHexCoord,
}

impl DuplicateMicroHexTile {
    /// Returns the coordinate that already has a tile.
    #[must_use]
    pub const fn coordinate(self) -> MicroHexCoord {
        self.coordinate
    }
}

impl fmt::Display for DuplicateMicroHexTile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "a micro-hex tile already exists at q={}, r={}",
            self.coordinate.q(),
            self.coordinate.r()
        )
    }
}

impl Error for DuplicateMicroHexTile {}

/// Ordered authoritative micro-hex map state.
///
/// Tiles are keyed by their project-owned coordinate in a `BTreeMap`, so each
/// coordinate has at most one tile and iteration is always ascending `(q, r)`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MicroHexMap {
    tiles: BTreeMap<MicroHexCoord, MicroHexTile>,
    pub(crate) geography: Arc<Geography>,
}

impl MicroHexMap {
    /// Creates an empty authoritative map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of present tiles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    /// Returns whether no tiles are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Inserts a tile, rejecting duplicate coordinates without replacing data.
    pub fn insert(&mut self, tile: MicroHexTile) -> Result<(), DuplicateMicroHexTile> {
        self.insert_tile(tile)?;
        Arc::make_mut(&mut self.geography).insert_synthetic(tile.coordinate());
        Ok(())
    }

    pub(crate) fn insert_tile(&mut self, tile: MicroHexTile) -> Result<(), DuplicateMicroHexTile> {
        let coordinate = tile.coordinate();
        if self.tiles.contains_key(&coordinate) {
            return Err(DuplicateMicroHexTile { coordinate });
        }
        self.tiles.insert(coordinate, tile);
        Ok(())
    }

    /// Returns the tile at `coordinate`, or `None` when that coordinate is absent.
    #[must_use]
    pub fn get(&self, coordinate: MicroHexCoord) -> Option<&MicroHexTile> {
        self.tiles.get(&coordinate)
    }

    /// Iterates present tiles in stable ascending `(q, r)` coordinate order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &MicroHexTile> + DoubleEndedIterator {
        self.tiles.values()
    }
}

/// Configuration for the deterministic synthetic demonstration map.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntheticMapConfig {
    radius: u32,
}

impl SyntheticMapConfig {
    /// Radius used by the current 331-tile demonstration map.
    pub const DEMONSTRATION_RADIUS: u32 = 10;

    /// Creates a synthetic-map configuration with the given micro-hex radius.
    #[must_use]
    pub const fn new(radius: u32) -> Self {
        Self { radius }
    }

    /// Creates the fixed radius-10 configuration used by the application.
    #[must_use]
    pub const fn demonstration() -> Self {
        Self::new(Self::DEMONSTRATION_RADIUS)
    }

    /// Returns the configured map radius.
    #[must_use]
    pub const fn radius(self) -> u32 {
        self.radius
    }
}

/// Error returned when a complete synthetic map cannot fit the coordinate domain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntheticMapGenerationError {
    radius: u32,
}

impl SyntheticMapGenerationError {
    /// Returns the radius that could not be generated completely.
    #[must_use]
    pub const fn radius(self) -> u32 {
        self.radius
    }
}

impl fmt::Display for SyntheticMapGenerationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "a complete synthetic map of radius {} is not representable",
            self.radius
        )
    }
}

impl Error for SyntheticMapGenerationError {}

/// Generates deterministic authoritative map data for the synthetic demonstration.
///
/// Equal configurations always produce equal maps. The generator intentionally has
/// no random input or presentation dependency.
pub fn generate_synthetic_map(
    config: SyntheticMapConfig,
) -> Result<MicroHexMap, SyntheticMapGenerationError> {
    let coordinates = MicroHexCoord::new(0, 0)
        .checked_within_radius(config.radius())
        .ok_or(SyntheticMapGenerationError {
            radius: config.radius(),
        })?;
    let mut map = MicroHexMap::new();

    for coordinate in coordinates {
        // The source iterator contains unique coordinates, and each coordinate is
        // inserted once, so this cannot fail.
        map.insert(synthetic_tile(coordinate))
            .expect("synthetic coordinate iterator is unique");
    }

    Ok(map)
}

fn synthetic_tile(coordinate: MicroHexCoord) -> MicroHexTile {
    let q = i128::from(coordinate.q());
    let r = i128::from(coordinate.r());
    let signal = (q * q + 3 * r * r + 2 * q * r + 7 * q - 5 * r).rem_euclid(23);
    let (terrain, elevation) = match signal {
        0..=12 => (TerrainClass::Plains, Elevation::new(35)),
        13..=19 => (TerrainClass::Hills, Elevation::new(115)),
        _ => (TerrainClass::Mountains, Elevation::new(220)),
    };

    MicroHexTile::new(coordinate, terrain, elevation, true)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        Elevation, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
        generate_synthetic_map,
    };
    use crate::MicroHexCoord;

    fn tile(coord: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coord, TerrainClass::Plains, Elevation::new(35), true)
    }

    #[test]
    fn duplicate_coordinates_are_rejected_without_replacing_the_original_tile() {
        let coordinate = MicroHexCoord::new(-2, 7);
        let original = tile(coordinate);
        let replacement = MicroHexTile::new(
            coordinate,
            TerrainClass::Mountains,
            Elevation::new(220),
            false,
        );
        let mut map = MicroHexMap::new();

        assert_eq!(map.insert(original), Ok(()));
        assert_eq!(
            map.insert(replacement).unwrap_err().coordinate(),
            coordinate
        );
        assert_eq!(map.len(), 1);
        assert_eq!(map.get(coordinate), Some(&original));
    }

    #[test]
    fn lookup_supports_negative_coordinates_and_distinguishes_absence() {
        let present = MicroHexCoord::new(-8, -3);
        let absent = MicroHexCoord::new(-8, -2);
        let mut map = MicroHexMap::new();
        let present_tile = tile(present);

        map.insert(present_tile).unwrap();

        assert_eq!(map.get(present), Some(&present_tile));
        assert_eq!(map.get(absent), None);
    }

    #[test]
    fn iteration_order_is_stable_and_ascending_by_coordinate() {
        let mut map = MicroHexMap::new();
        for coordinate in [
            MicroHexCoord::new(2, -1),
            MicroHexCoord::new(-1, 9),
            MicroHexCoord::new(2, -3),
            MicroHexCoord::new(-1, 4),
        ] {
            map.insert(tile(coordinate)).unwrap();
        }

        let coordinates = map
            .iter()
            .map(|tile| (tile.coordinate().q(), tile.coordinate().r()))
            .collect::<Vec<_>>();
        assert_eq!(coordinates, vec![(-1, 4), (-1, 9), (2, -3), (2, -1)]);
    }

    #[test]
    fn identical_generation_inputs_produce_identical_maps() {
        let config = SyntheticMapConfig::new(7);
        assert_eq!(
            generate_synthetic_map(config).unwrap(),
            generate_synthetic_map(config).unwrap()
        );
    }

    #[test]
    fn radius_ten_map_has_the_expected_coordinate_set_and_tile_count() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let expected = MicroHexCoord::new(0, 0)
            .checked_within_radius(SyntheticMapConfig::DEMONSTRATION_RADIUS)
            .unwrap()
            .collect::<BTreeSet<_>>();
        let actual = map
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<BTreeSet<_>>();

        assert_eq!(map.len(), 331);
        assert_eq!(actual, expected);
    }

    #[test]
    fn terrain_elevation_and_traversability_are_deterministic() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();

        assert_eq!(
            map.get(MicroHexCoord::new(0, 0)),
            Some(&MicroHexTile::new(
                MicroHexCoord::new(0, 0),
                TerrainClass::Plains,
                Elevation::new(35),
                true,
            ))
        );
        assert_eq!(
            map.get(MicroHexCoord::new(-1, 0)),
            Some(&MicroHexTile::new(
                MicroHexCoord::new(-1, 0),
                TerrainClass::Hills,
                Elevation::new(115),
                true,
            ))
        );
        assert_eq!(
            map.get(MicroHexCoord::new(0, 1)),
            Some(&MicroHexTile::new(
                MicroHexCoord::new(0, 1),
                TerrainClass::Mountains,
                Elevation::new(220),
                true,
            ))
        );
    }
}
