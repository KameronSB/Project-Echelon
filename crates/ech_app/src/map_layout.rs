use bevy::prelude::Vec2;
use ech_core::MicroHexCoord;
#[cfg(test)]
use ech_core::SyntheticMapConfig;

#[cfg(test)]
pub(crate) const MAP_RADIUS: u32 = SyntheticMapConfig::DEMONSTRATION_RADIUS;
pub(crate) const HEX_SIDE: f32 = 1.0;
pub(crate) const SQRT_3: f32 = 1.732_050_8;

#[cfg(test)]
const MAX_ROUNDABLE_COMPONENT: f32 = MAP_RADIUS as f32 + 1.0;

/// Converts a micro-hex coordinate to its flat-top centre on the Bevy XZ plane.
/// The second axial-plane axis points toward Bevy -Z: geographic north is +X
/// and east is +Z for the preserved imported grid. Elevation remains +Y.
pub(crate) fn micro_hex_center_xz(coord: MicroHexCoord) -> Vec2 {
    fractional_axial_to_world_xz(Vec2::new(coord.q() as f32, coord.r() as f32))
}

/// Shared conversion for cell centres and fixed sub-cell geographic anchors.
pub(crate) fn fractional_axial_to_world_xz(axial: Vec2) -> Vec2 {
    let q = axial.x;
    let r = axial.y;
    Vec2::new(1.5 * HEX_SIDE * q, -SQRT_3 * HEX_SIDE * (r + 0.5 * q))
}

/// Exact authoritative corners use the same ground-plane embedding as cells.
pub(crate) fn boundary_endpoint_xz(endpoint: ech_sim::BoundaryEndpoint) -> Vec2 {
    let q = endpoint.u() as f32 / 3.0;
    let r = endpoint.v() as f32 * 0.5 - q * 0.5;
    fractional_axial_to_world_xz(Vec2::new(q, r))
}

/// Returns the nearest generated micro hex to a position on the Bevy XZ plane.
///
/// The inverse layout and cube rounding are presentation-only. Exact rounding
/// ties use the stable correction priority cube `s`, then `r`, then `q`.
#[cfg(test)]
pub(crate) fn micro_hex_at_world_xz(world: Vec2) -> Option<MicroHexCoord> {
    let axial = world_xz_to_fractional_axial(world)?;
    let coord = round_fractional_axial(axial.x, axial.y)?;

    (MicroHexCoord::new(0, 0).distance_to(coord) <= u64::from(MAP_RADIUS)).then_some(coord)
}

/// Converts Bevy XZ world position to fractional Project Echelon axial coordinates.
pub(crate) fn world_xz_to_fractional_axial(world: Vec2) -> Option<Vec2> {
    if !world.is_finite() {
        return None;
    }

    let scaled_x = world.x / HEX_SIDE;
    let scaled_z = -world.y / HEX_SIDE;
    let q = (2.0 / 3.0) * scaled_x;
    let r = scaled_z / SQRT_3 - 0.5 * q;
    Vec2::new(q, r).is_finite().then_some(Vec2::new(q, r))
}

#[cfg(test)]
fn round_fractional_axial(q: f32, r: f32) -> Option<MicroHexCoord> {
    let s = -q - r;
    if !q.is_finite()
        || !r.is_finite()
        || !s.is_finite()
        || q.abs() > MAX_ROUNDABLE_COMPONENT
        || r.abs() > MAX_ROUNDABLE_COMPONENT
        || s.abs() > MAX_ROUNDABLE_COMPONENT
    {
        return None;
    }

    let mut rounded_q = q.round();
    let mut rounded_r = r.round();
    let rounded_s = s.round();
    let q_error = (rounded_q - q).abs();
    let r_error = (rounded_r - r).abs();
    let s_error = (rounded_s - s).abs();

    if q_error > r_error && q_error > s_error {
        rounded_q = -rounded_r - rounded_s;
    } else if r_error > s_error {
        rounded_r = -rounded_q - rounded_s;
    }

    Some(MicroHexCoord::new(rounded_q as i32, rounded_r as i32))
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Vec2;
    use ech_core::MicroHexCoord;

    use super::{
        MAP_RADIUS, SQRT_3, micro_hex_at_world_xz, micro_hex_center_xz, round_fractional_axial,
        world_xz_to_fractional_axial,
    };

    #[test]
    fn imported_geographic_registration_preserves_north_and_east_independently() {
        // Source projected metres are independent evidence, not an inverse of
        // the presentation conversion under test. The preserved odd-r import
        // gives north +X; a camera above the ground requires east +Z.
        let map = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .expect("checked-in map loads");
        let (&reference_coord, reference_cell) = map.cells.first_key_value().unwrap();
        let reference = reference_cell.hybrid.as_ref().unwrap();
        let reference_world = micro_hex_center_xz(reference_coord);
        let side = map.metadata["grid"]["projected_micro_side_m"]
            .as_f64()
            .unwrap();
        for (&coord, cell) in &map.cells {
            let geometry = cell.hybrid.as_ref().unwrap();
            let expected = Vec2::new(
                ((geometry.center_y_m - reference.center_y_m) / side) as f32,
                ((geometry.center_x_m - reference.center_x_m) / side) as f32,
            );
            let actual = micro_hex_center_xz(coord) - reference_world;
            assert!(
                actual.distance(expected) < 0.0001,
                "global_id={} coord={coord:?}: projected north/east={expected:?}, world X/Z={actual:?}",
                cell.global_id,
            );
        }
    }

    #[test]
    fn frozen_settlement_controls_keep_geographic_west_to_east_order() {
        // These are populated-place GeoNames records in the frozen source,
        // not administrative names: Turin, Milan, Bergamo, Brescia.
        let controls = [
            (3_165_524, 9_614_413, 1941, 2581),
            (3_173_435, 9_654_050, 1949, 2602),
            (3_182_164, 9_678_817, 1954, 2609),
            (3_181_554, 9_663_968, 1951, 2616),
        ];
        let worlds = controls.map(|(_, id, row, col)| {
            assert_eq!(row * 4952 + col, id);
            micro_hex_center_xz(ech_core::imported_map::local_coordinate(
                row, col, 1939, 2604,
            ))
        });
        for adjacent in worlds.windows(2) {
            assert!(
                adjacent[0].y < adjacent[1].y,
                "east must increase world Z: {adjacent:?}"
            );
        }
    }

    #[test]
    fn exact_boundary_corners_align_with_both_displayed_cells_in_all_directions() {
        for first in [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(-19, -9),
            MicroHexCoord::new(15, -13),
        ] {
            for second in first.checked_neighbours().unwrap() {
                let direction = ech_sim::HexDirection::from_origin(first, second).unwrap();
                let edge = ech_sim::FrontLineEdge::new(first, second, direction)
                    .physical_edge()
                    .unwrap();
                let corners = edge.endpoints().map(super::boundary_endpoint_xz);
                let centers = [first, second].map(micro_hex_center_xz);
                assert!((corners[0].distance(corners[1]) - super::HEX_SIDE).abs() < 0.00001);
                assert!(
                    corners[0]
                        .midpoint(corners[1])
                        .distance(centers[0].midpoint(centers[1]))
                        < 0.00001
                );
                for corner in corners {
                    for center in centers {
                        assert!((corner.distance(center) - super::HEX_SIDE).abs() < 0.00001);
                    }
                }
            }
        }
    }

    #[test]
    fn known_positive_and_negative_centres_round_trip() {
        let cases = [
            (Vec2::ZERO, MicroHexCoord::new(0, 0)),
            (Vec2::new(1.5, -SQRT_3 * 0.5), MicroHexCoord::new(1, 0)),
            (Vec2::new(0.0, -SQRT_3), MicroHexCoord::new(0, 1)),
            (Vec2::new(-3.0, -SQRT_3 * 2.0), MicroHexCoord::new(-2, 3)),
            (Vec2::new(-6.0, SQRT_3 * 5.0), MicroHexCoord::new(-4, -3)),
        ];

        for (world, coord) in cases {
            assert_eq!(micro_hex_at_world_xz(world), Some(coord));
            assert_eq!(
                world_xz_to_fractional_axial(world),
                Some(Vec2::new(coord.q() as f32, coord.r() as f32))
            );
        }
    }

    #[test]
    fn every_generated_centre_round_trips() {
        let origin = MicroHexCoord::new(0, 0);

        for coord in origin
            .checked_within_radius(MAP_RADIUS)
            .expect("the generated map fits the coordinate domain")
        {
            assert_eq!(
                micro_hex_at_world_xz(micro_hex_center_xz(coord)),
                Some(coord)
            );
        }
    }

    #[test]
    fn both_sides_of_all_six_edges_choose_the_nearest_hex() {
        let base = MicroHexCoord::new(-4, 7);
        let base_world = micro_hex_center_xz(base);

        for neighbour in base
            .checked_neighbours()
            .expect("test coordinate has representable neighbours")
        {
            let neighbour_world = micro_hex_center_xz(neighbour);
            assert_eq!(
                micro_hex_at_world_xz(base_world.lerp(neighbour_world, 0.499)),
                Some(base)
            );
            assert_eq!(
                micro_hex_at_world_xz(base_world.lerp(neighbour_world, 0.501)),
                Some(neighbour)
            );
        }
    }

    #[test]
    fn map_boundary_accepts_radius_ten_and_rejects_radius_eleven() {
        let radius_ten = [
            MicroHexCoord::new(10, 0),
            MicroHexCoord::new(0, 10),
            MicroHexCoord::new(-10, 10),
            MicroHexCoord::new(-10, 0),
            MicroHexCoord::new(0, -10),
            MicroHexCoord::new(10, -10),
        ];
        let radius_eleven = [
            MicroHexCoord::new(11, 0),
            MicroHexCoord::new(0, 11),
            MicroHexCoord::new(-11, 11),
            MicroHexCoord::new(-11, 0),
            MicroHexCoord::new(0, -11),
            MicroHexCoord::new(11, -11),
        ];

        for coord in radius_ten {
            assert_eq!(
                micro_hex_at_world_xz(micro_hex_center_xz(coord)),
                Some(coord)
            );
        }
        for coord in radius_eleven {
            assert_eq!(micro_hex_at_world_xz(micro_hex_center_xz(coord)), None);
        }
        assert_eq!(
            micro_hex_at_world_xz(micro_hex_center_xz(MicroHexCoord::new(10, 1))),
            None
        );
    }

    #[test]
    fn outer_edge_rejects_the_outside_half_on_both_sides() {
        for (inside, outside) in [
            (MicroHexCoord::new(10, 0), MicroHexCoord::new(11, 0)),
            (MicroHexCoord::new(-10, 0), MicroHexCoord::new(-11, 0)),
        ] {
            let inside_world = micro_hex_center_xz(inside);
            let outside_world = micro_hex_center_xz(outside);
            assert_eq!(
                micro_hex_at_world_xz(inside_world.lerp(outside_world, 0.499)),
                Some(inside)
            );
            assert_eq!(
                micro_hex_at_world_xz(inside_world.lerp(outside_world, 0.501)),
                None
            );
        }
    }

    #[test]
    fn cube_rounding_ties_are_stable_for_positive_and_negative_values() {
        assert_eq!(
            round_fractional_axial(0.5, 0.0),
            Some(MicroHexCoord::new(1, 0))
        );
        assert_eq!(
            round_fractional_axial(-0.5, 0.0),
            Some(MicroHexCoord::new(-1, 0))
        );
        assert_eq!(
            round_fractional_axial(0.5, 0.5),
            Some(MicroHexCoord::new(1, 0))
        );
        assert_eq!(
            round_fractional_axial(-0.5, -0.5),
            Some(MicroHexCoord::new(-1, 0))
        );
    }

    #[test]
    fn non_finite_world_positions_are_rejected() {
        assert_eq!(micro_hex_at_world_xz(Vec2::new(f32::NAN, 0.0)), None);
        assert_eq!(micro_hex_at_world_xz(Vec2::new(f32::INFINITY, 0.0)), None);
        assert_eq!(
            micro_hex_at_world_xz(Vec2::new(0.0, f32::NEG_INFINITY)),
            None
        );
    }
}
