//! Exact endpoint termination on the finite authoritative playable map.
use super::{BoundaryEndpoint, HexDirection, PhysicalBoundaryEdge, physical_edge_for};
use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};

/// A legitimate non-contact boundary. Other boundary types require domain data.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum FrontSealingBoundary {
    PlayableMap,
}

/// Deterministic evidence that an open contact endpoint meets a map boundary.
/// The witness edge is not an enemy-contact edge and must never extend a rail.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct FrontBoundaryAnchor {
    pub boundary: FrontSealingBoundary,
    pub endpoint: BoundaryEndpoint,
    pub boundary_edge: PhysicalBoundaryEdge,
    /// Present tile on the inside of the sealing edge.
    pub inside: MicroHexCoord,
    /// Points to an absent tile, including beyond the coordinate type's limits.
    pub outside_direction: HexDirection,
}

impl FrontBoundaryAnchor {
    /// Finds the canonical boundary witness using only the three incident cells.
    /// Tile absence seals the playable map; present untraversable tiles do not.
    #[must_use]
    pub fn at(map: &MicroHexMap, endpoint: BoundaryEndpoint) -> Option<Self> {
        let mut witness = None;
        for (du, dv) in [(2, 0), (1, 1), (-1, 1), (-2, 0), (-1, -1), (1, -1)] {
            // Invert the exact corner lattice in wide integers. This also makes
            // arbitrary deserialized endpoints safe at both integer limits.
            let centre_u = i128::from(endpoint.u()) - du;
            if centre_u % 3 != 0 {
                continue;
            }
            let q = centre_u / 3;
            let twice_r = i128::from(endpoint.v()) - dv - q;
            if twice_r % 2 != 0 {
                continue;
            }
            let (Ok(q), Ok(r)) = (i32::try_from(q), i32::try_from(twice_r / 2)) else {
                continue;
            };
            let inside = MicroHexCoord::new(q, r);
            if map.get(inside).is_none() {
                continue;
            }
            for outside_direction in HexDirection::ALL {
                let boundary_edge = physical_edge_for(inside, outside_direction);
                if !boundary_edge.endpoints().contains(&endpoint)
                    || super::offset_coordinate(inside, outside_direction)
                        .is_some_and(|outside| map.get(outside).is_some())
                {
                    continue;
                }
                let candidate = Self {
                    boundary: FrontSealingBoundary::PlayableMap,
                    endpoint,
                    boundary_edge,
                    inside,
                    outside_direction,
                };
                if witness.is_none_or(|current| candidate < current) {
                    witness = Some(candidate);
                }
            }
        }
        witness
    }

    /// Checks the authoritative absence proof and canonical identity locally.
    #[must_use]
    pub fn is_valid(self, map: &MicroHexMap) -> bool {
        Self::at(map, self.endpoint) == Some(self)
    }

    /// The absent adjacent coordinate, or `None` beyond the coordinate limits.
    #[must_use]
    pub fn outside(self) -> Option<MicroHexCoord> {
        super::offset_coordinate(self.inside, self.outside_direction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{Elevation, MicroHexTile, TerrainClass};

    fn add_tile(map: &mut MicroHexMap, coordinate: MicroHexCoord, traversable: bool) {
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(0),
            traversable,
        ))
        .unwrap();
    }

    #[test]
    fn boundary_anchor_is_exact_stable_and_serializable_at_negative_coordinates() {
        let mut map = MicroHexMap::new();
        let friendly = MicroHexCoord::new(-5, -4);
        let opposing = MicroHexCoord::new(-4, -4);
        add_tile(&mut map, friendly, true);
        add_tile(&mut map, opposing, true);
        let contact = physical_edge_for(friendly, HexDirection::East);
        for endpoint in contact.endpoints() {
            let anchor = FrontBoundaryAnchor::at(&map, endpoint).unwrap();
            assert_eq!(anchor.boundary, FrontSealingBoundary::PlayableMap);
            assert!(anchor.boundary_edge.endpoints().contains(&endpoint));
            assert_ne!(anchor.boundary_edge, contact, "no fake contact closure");
            assert!(anchor.is_valid(&map));
            assert!(map.get(anchor.inside).is_some());
            assert!(map.get(anchor.outside().unwrap()).is_none());
            assert_eq!(
                FrontBoundaryAnchor::at(&map.clone(), endpoint),
                Some(anchor)
            );
            let encoded = serde_json::to_string(&anchor).unwrap();
            assert_eq!(
                serde_json::from_str::<FrontBoundaryAnchor>(&encoded).unwrap(),
                anchor
            );
        }
    }

    #[test]
    fn boundary_anchor_requires_absence_not_untraversable_or_control() {
        let mut map = MicroHexMap::new();
        let centre = MicroHexCoord::new(0, 0);
        // All three cells incident to this endpoint are present. The third is
        // untraversable, which is not a supported sealing-boundary category.
        let endpoint = BoundaryEndpoint::new(1, 1);
        add_tile(&mut map, centre, true);
        add_tile(&mut map, MicroHexCoord::new(1, 0), true);
        assert!(FrontBoundaryAnchor::at(&map, endpoint).is_some());
        let old = FrontBoundaryAnchor::at(&map, endpoint).unwrap();
        add_tile(&mut map, MicroHexCoord::new(0, 1), false);
        assert_eq!(FrontBoundaryAnchor::at(&map, endpoint), None);
        assert!(!old.is_valid(&map));
    }

    #[test]
    fn boundary_anchor_checked_domain_limits_and_invalid_endpoints() {
        for coordinate in [
            MicroHexCoord::new(i32::MIN, 0),
            MicroHexCoord::new(i32::MAX, 0),
            MicroHexCoord::new(0, i32::MIN),
            MicroHexCoord::new(0, i32::MAX),
        ] {
            let mut map = MicroHexMap::new();
            add_tile(&mut map, coordinate, true);
            for direction in HexDirection::ALL {
                for endpoint in physical_edge_for(coordinate, direction).endpoints() {
                    let anchor = FrontBoundaryAnchor::at(&map, endpoint).unwrap();
                    assert!(anchor.is_valid(&map));
                    assert_eq!(anchor.inside, coordinate);
                    assert!(
                        anchor
                            .outside()
                            .is_none_or(|outside| map.get(outside).is_none())
                    );
                }
            }
        }
        let empty = MicroHexMap::new();
        for endpoint in [
            BoundaryEndpoint::new(i64::MIN, i64::MAX),
            BoundaryEndpoint::new(i64::MAX, i64::MIN),
            BoundaryEndpoint::new(0, 0),
        ] {
            assert_eq!(FrontBoundaryAnchor::at(&empty, endpoint), None);
        }
    }
}
