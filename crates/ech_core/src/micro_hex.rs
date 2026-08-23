use hexx::Hex;
use serde::{Deserialize, Serialize};

/// Axial coordinates for a Project Echelon micro hex.
///
/// Micro hexes have a real-world side length of 3 km. This type represents only
/// their discrete grid position; world-space conversion belongs to presentation
/// code.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct MicroHexCoord {
    q: i32,
    r: i32,
}

impl MicroHexCoord {
    /// Creates an axial coordinate from its `q` and `r` components.
    #[must_use]
    pub const fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    /// Returns the axial `q` component.
    #[must_use]
    pub const fn q(self) -> i32 {
        self.q
    }

    /// Returns the axial `r` component.
    #[must_use]
    pub const fn r(self) -> i32 {
        self.r
    }

    /// Returns the six adjacent coordinates in stable cyclic order.
    ///
    /// The order is defined by axial `(q, r)` deltas:
    /// `(1, 0)`, `(0, 1)`, `(-1, 1)`, `(-1, 0)`, `(0, -1)`,
    /// `(1, -1)`.
    #[must_use]
    pub fn neighbours(self) -> [Self; 6] {
        self.to_hexx().all_neighbors().map(Self::from_hexx)         
    }

    /// Returns the hex-grid distance to `other` in number of cell steps.
    #[must_use]
    pub const fn distance_to(self, other: Self) -> u32 {
        self.to_hexx().unsigned_distance_to(other.to_hexx())
    }

    /// Iterates over the ring exactly `radius` cells from this coordinate.
    ///
    /// Radius zero yields this coordinate once. Positive-radius rings contain
    /// `6 * radius` coordinates in deterministic order.
    pub fn ring(self, radius: u32) -> impl ExactSizeIterator<Item = Self> {
        self.to_hexx().ring(radius).map(Self::from_hexx)
    }

    /// Iterates over this coordinate and every cell within `radius` steps.
    pub fn within_radius(self, radius: u32) -> impl ExactSizeIterator<Item = Self> {
        self.to_hexx().range(radius).map(Self::from_hexx)
    }

    /// Iterates over a straight hex-grid line from this coordinate to `other`.
    ///
    /// Both endpoints are included.
    pub fn line_to(self, other: Self) -> impl ExactSizeIterator<Item = Self> {
        self.to_hexx().line_to(other.to_hexx()).map(Self::from_hexx)
    }

    /// Converts this project-owned coordinate to the underlying `hexx` type.
    #[must_use]
    pub const fn to_hexx(self) -> Hex {
        Hex::new(self.q, self.r)
    }

    /// Converts an underlying `hexx` coordinate into the project-owned type.
    #[must_use]
    pub const fn from_hexx(coord: Hex) -> Self {
        Self::new(coord.x, coord.y)
    }
}

impl From<Hex> for MicroHexCoord {
    fn from(value: Hex) -> Self {
        Self::from_hexx(value)
    }
}

impl From<MicroHexCoord> for Hex {
    fn from(value: MicroHexCoord) -> Self {
        value.to_hexx()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use hexx::Hex;

    use super::MicroHexCoord;

    #[test]
    fn has_six_unique_neighbours_in_stable_order() {
        let center = MicroHexCoord::new(-3, 5);
        let neighbours = center.neighbours();

        assert_eq!(
            neighbours,
            [
                MicroHexCoord::new(-2, 5),
                MicroHexCoord::new(-3, 6),
                MicroHexCoord::new(-4, 6),
                MicroHexCoord::new(-4, 5),
                MicroHexCoord::new(-3, 4),
                MicroHexCoord::new(-2, 4),
            ]
        );
        assert_eq!(neighbours.into_iter().collect::<HashSet<_>>().len(), 6);
    }

    #[test]
    fn distance_is_symmetric() {
        let first = MicroHexCoord::new(-7, 3);
        let second = MicroHexCoord::new(4, -9);

        assert_eq!(first.distance_to(second), second.distance_to(first));
    }

    #[test]
    fn distance_to_self_is_zero() {
        let coord = MicroHexCoord::new(-12, -8);

        assert_eq!(coord.distance_to(coord), 0);
    }

    #[test]
    fn rings_have_expected_sizes() {
        let center = MicroHexCoord::new(0, 0);

        assert_eq!(center.ring(1).len(), 6);
        assert_eq!(center.ring(2).len(), 12);
        assert_eq!(center.ring(4).len(), 24);
    }

    #[test]
    fn radius_four_contains_sixty_one_cells() {
        assert_eq!(MicroHexCoord::new(0, 0).within_radius(4).len(), 61);
    }

    #[test]
    fn zero_radius_contains_only_the_center() {
        let center = MicroHexCoord::new(-4, 7);

        assert_eq!(center.ring(0).collect::<Vec<_>>(), vec![center]);
        assert_eq!(center.within_radius(0).collect::<Vec<_>>(), vec![center]);
    }

    #[test]
    fn supports_negative_axial_coordinates() {
        let center = MicroHexCoord::new(-8, -5);
        let other = MicroHexCoord::new(-3, -9);

        assert_eq!(center.q(), -8);
        assert_eq!(center.r(), -5);
        assert_eq!(center.distance_to(other), 5);
        assert!(center.ring(2).all(|coord| center.distance_to(coord) == 2));
    }

    #[test]
    fn line_includes_both_endpoints() {
        let start = MicroHexCoord::new(-5, 2);
        let end = MicroHexCoord::new(4, -7);
        let line = start.line_to(end).collect::<Vec<_>>();

        assert_eq!(line.first(), Some(&start));
        assert_eq!(line.last(), Some(&end));
    }

    #[test]
    fn converts_to_and_from_hexx() {
        let coord = MicroHexCoord::new(-11, 6);
        let hexx_coord = coord.to_hexx();

        assert_eq!((hexx_coord.x, hexx_coord.y), (-11, 6));
        assert_eq!(MicroHexCoord::from_hexx(hexx_coord), coord);
        assert_eq!(MicroHexCoord::from(Hex::from(coord)), coord);
    }

    #[test]
    fn serialisation_round_trip() {
        let coord = MicroHexCoord::new(-14, 9);
        let encoded = serde_json::to_string(&coord).expect("coordinate should serialise as JSON");
        let decoded: MicroHexCoord =
            serde_json::from_str(&encoded).expect("coordinate JSON should deserialise");

        assert_eq!(decoded, coord);
    }
}
