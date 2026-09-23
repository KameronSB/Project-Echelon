use std::cmp::Ordering;

use bevy::prelude::{Vec2, Vec3};
use ech_core::{MicroHexCoord, MicroHexTile};

use crate::{
    map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz, world_xz_to_fractional_axial},
    simulation::{SimulationMapBounds, SimulationResource},
    terrain::elevation_to_world_height,
};

const CANDIDATE_PADDING: f32 = 1.0;
const MAX_CANDIDATE_AXIS_SPAN: i64 = 12;
const HEX_EDGE_EPSILON: f32 = 0.000_01;
const MIN_DOWNWARD_COMPONENT: f32 = 0.000_01;

#[derive(Clone, Copy, Debug)]
struct MapRay {
    origin: Vec3,
    direction: Vec3,
}

impl MapRay {
    fn new(origin: Vec3, direction: Vec3) -> Option<Self> {
        if !origin.is_finite() {
            return None;
        }
        let direction = direction.try_normalize()?;
        (direction.y < -MIN_DOWNWARD_COMPONENT).then_some(Self { origin, direction })
    }

    fn point_at(self, distance: f32) -> Vec3 {
        self.origin + self.direction * distance
    }
}

#[derive(Clone, Copy, Debug)]
struct CandidateBounds {
    minimum_q: i32,
    maximum_q: i32,
    minimum_r: i32,
    maximum_r: i32,
}

#[derive(Clone, Copy, Debug)]
struct TopHit {
    coordinate: MicroHexCoord,
    distance: f32,
}

/// Finds the visible raised micro-hex top below a Bevy world-space ray.
///
/// The ray is clipped to the authoritative elevation slab. Its short projected
/// segment becomes a padded axial-coordinate rectangle, clipped to map bounds
/// and capped per axis. Only present tiles in that corridor are tested. Exact
/// distance ties select the lower `(q, r)` coordinate.
pub(crate) fn pick_visible_micro_hex(
    origin: Vec3,
    direction: Vec3,
    simulation: &SimulationResource,
) -> Option<MicroHexCoord> {
    let ray = MapRay::new(origin, direction)?;
    let candidate_bounds = candidate_bounds(ray, simulation.map_bounds()?)?;
    let mut nearest: Option<TopHit> = None;

    for q in candidate_bounds.minimum_q..=candidate_bounds.maximum_q {
        for r in candidate_bounds.minimum_r..=candidate_bounds.maximum_r {
            let coordinate = MicroHexCoord::new(q, r);
            let Some(tile) = simulation.tile(coordinate) else {
                continue;
            };
            let Some(distance) = top_intersection_distance(ray, tile) else {
                continue;
            };
            let hit = TopHit {
                coordinate,
                distance,
            };

            if nearest.is_none_or(|current| hit_precedes(hit, current)) {
                nearest = Some(hit);
            }
        }
    }

    nearest.map(|hit| hit.coordinate)
}

fn candidate_bounds(ray: MapRay, map: SimulationMapBounds) -> Option<CandidateBounds> {
    let minimum_height = elevation_to_world_height(map.minimum_elevation);
    let maximum_height = elevation_to_world_height(map.maximum_elevation);
    let first_distance = (minimum_height - ray.origin.y) / ray.direction.y;
    let second_distance = (maximum_height - ray.origin.y) / ray.direction.y;
    let segment_start = first_distance.min(second_distance).max(0.0);
    let segment_end = first_distance.max(second_distance);
    if !segment_start.is_finite() || !segment_end.is_finite() || segment_end < segment_start {
        return None;
    }

    let first_point = ray.point_at(segment_start);
    let second_point = ray.point_at(segment_end);
    let first = world_xz_to_fractional_axial(Vec2::new(first_point.x, first_point.z))?;
    let second = world_xz_to_fractional_axial(Vec2::new(second_point.x, second_point.z))?;
    let minimum_q = padded_minimum(first.x, second.x).max(map.minimum_q);
    let maximum_q = padded_maximum(first.x, second.x).min(map.maximum_q);
    let minimum_r = padded_minimum(first.y, second.y).max(map.minimum_r);
    let maximum_r = padded_maximum(first.y, second.y).min(map.maximum_r);
    if minimum_q > maximum_q || minimum_r > maximum_r {
        return None;
    }

    let q_span = i64::from(maximum_q) - i64::from(minimum_q) + 1;
    let r_span = i64::from(maximum_r) - i64::from(minimum_r) + 1;
    if q_span > MAX_CANDIDATE_AXIS_SPAN || r_span > MAX_CANDIDATE_AXIS_SPAN {
        return None;
    }

    Some(CandidateBounds {
        minimum_q,
        maximum_q,
        minimum_r,
        maximum_r,
    })
}

fn padded_minimum(first: f32, second: f32) -> i32 {
    (first.min(second) - CANDIDATE_PADDING).floor() as i32
}

fn padded_maximum(first: f32, second: f32) -> i32 {
    (first.max(second) + CANDIDATE_PADDING).ceil() as i32
}

fn top_intersection_distance(ray: MapRay, tile: &MicroHexTile) -> Option<f32> {
    let height = elevation_to_world_height(tile.elevation());
    let distance = (height - ray.origin.y) / ray.direction.y;
    if !distance.is_finite() || distance <= 0.0 {
        return None;
    }

    let point = ray.point_at(distance);
    let local = Vec2::new(point.x, point.z) - micro_hex_center_xz(tile.coordinate());
    point_is_inside_flat_top_hex(local).then_some(distance)
}

fn point_is_inside_flat_top_hex(local: Vec2) -> bool {
    let absolute = local.abs();
    let half_height = SQRT_3 * HEX_SIDE * 0.5;
    absolute.y <= half_height + HEX_EDGE_EPSILON
        && SQRT_3 * absolute.x + absolute.y <= SQRT_3 * HEX_SIDE + HEX_EDGE_EPSILON
}

fn hit_precedes(candidate: TopHit, current: TopHit) -> bool {
    match candidate.distance.total_cmp(&current.distance) {
        Ordering::Less => true,
        Ordering::Equal => candidate.coordinate < current.coordinate,
        Ordering::Greater => false,
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{Vec2, Vec3};
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::GameState;

    use super::pick_visible_micro_hex;
    use crate::{
        map_layout::{micro_hex_center_xz, world_xz_to_fractional_axial},
        simulation::SimulationResource,
        terrain::elevation_to_world_height,
    };

    fn authoritative_map(tiles: impl IntoIterator<Item = MicroHexTile>) -> SimulationResource {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        SimulationResource::new(GameState::new(map))
    }

    fn tile(coordinate: MicroHexCoord, elevation_units: i32) -> MicroHexTile {
        MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(elevation_units),
            true,
        )
    }

    fn top_point(coordinate: MicroHexCoord, elevation_units: i32) -> Vec3 {
        let center = micro_hex_center_xz(coordinate);
        Vec3::new(
            center.x,
            elevation_to_world_height(Elevation::new(elevation_units)),
            center.y,
        )
    }

    #[test]
    fn flat_tile_is_selected_correctly() {
        let coordinate = MicroHexCoord::new(0, 0);
        let map = authoritative_map([tile(coordinate, 35)]);

        assert_eq!(
            pick_visible_micro_hex(Vec3::new(0.0, 10.0, 0.0), Vec3::NEG_Y, &map),
            Some(coordinate)
        );
    }

    #[test]
    fn elevated_tile_occludes_a_lower_tile_behind_it() {
        let elevated = MicroHexCoord::new(0, 0);
        let lower = MicroHexCoord::new(1, 0);
        let elevated_top = top_point(elevated, 220);
        let lower_top = top_point(lower, 35);
        let path = lower_top - elevated_top;
        let map = authoritative_map([tile(lower, 35), tile(elevated, 220)]);

        assert_eq!(
            pick_visible_micro_hex(elevated_top - path * 4.0, path, &map),
            Some(elevated)
        );
    }

    #[test]
    fn nearest_valid_intersection_wins_regardless_of_iteration_order() {
        let nearer = MicroHexCoord::new(1, 0);
        let farther = MicroHexCoord::new(2, 0);
        let nearer_top = top_point(nearer, 115);
        let farther_top = top_point(farther, 35);
        let path = farther_top - nearer_top;
        let map = authoritative_map([tile(farther, 35), tile(nearer, 115)]);

        assert_eq!(
            pick_visible_micro_hex(nearer_top - path * 6.0, path, &map),
            Some(nearer)
        );
    }

    #[test]
    fn negative_coordinate_tiles_work_at_camera_pitch_and_yaw_extremes() {
        let coordinate = MicroHexCoord::new(-4, -3);
        let target = top_point(coordinate, 115);
        let map = authoritative_map([tile(coordinate, 115)]);

        for pitch in [25.0_f32.to_radians(), 75.0_f32.to_radians()] {
            for yaw in [0.0_f32, 1.7, 3.9, 6.1] {
                let distance = 20.0;
                let horizontal = distance * pitch.cos();
                let origin = target
                    + Vec3::new(
                        yaw.sin() * horizontal,
                        pitch.sin() * distance,
                        yaw.cos() * horizontal,
                    );
                assert_eq!(
                    pick_visible_micro_hex(origin, target - origin, &map),
                    Some(coordinate)
                );
            }
        }
    }

    #[test]
    fn absent_coordinates_are_ignored_and_no_hit_is_unambiguous() {
        let present = MicroHexCoord::new(4, 2);
        let map = authoritative_map([tile(present, 35)]);

        assert_eq!(
            pick_visible_micro_hex(Vec3::new(0.0, 10.0, 0.0), Vec3::NEG_Y, &map),
            None
        );
        assert_eq!(
            pick_visible_micro_hex(Vec3::new(0.0, 10.0, 0.0), Vec3::Y, &map),
            None
        );
    }

    #[test]
    fn exact_shared_edge_tie_uses_ascending_coordinate_order() {
        let first = MicroHexCoord::new(0, 0);
        let second = MicroHexCoord::new(1, 0);
        let shared_edge = micro_hex_center_xz(first).lerp(micro_hex_center_xz(second), 0.5);
        let map = authoritative_map([tile(second, 35), tile(first, 35)]);

        assert_eq!(
            pick_visible_micro_hex(
                Vec3::new(shared_edge.x, 10.0, shared_edge.y),
                Vec3::NEG_Y,
                &map,
            ),
            Some(first)
        );
    }

    #[test]
    fn world_ray_and_fractional_map_conversion_agree() {
        let coordinate = MicroHexCoord::new(-3, 5);
        let target = top_point(coordinate, 35);
        let origin = target + Vec3::new(7.0, 15.0, -4.0);
        let map = authoritative_map([tile(coordinate, 35)]);

        assert_eq!(
            world_xz_to_fractional_axial(Vec2::new(target.x, target.z)),
            Some(Vec2::new(coordinate.q() as f32, coordinate.r() as f32))
        );
        assert_eq!(
            pick_visible_micro_hex(origin, target - origin, &map),
            Some(coordinate)
        );
    }
}

#[cfg(test)]
mod imported_tests {
    use super::*;
    #[test]
    fn imported_centres_and_crop_absence_pick_exactly() {
        let data = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let simulation = SimulationResource::new(ech_sim::GameState::new(data.map.clone()));
        for tile in data.map.iter() {
            let c = crate::map_layout::micro_hex_center_xz(tile.coordinate());
            assert_eq!(
                pick_visible_micro_hex(Vec3::new(c.x, 20.0, c.y), Vec3::NEG_Y, &simulation),
                Some(tile.coordinate())
            );
            for neighbour in tile.coordinate().checked_neighbours().unwrap() {
                if data.map.get(neighbour).is_none() {
                    let c = crate::map_layout::micro_hex_center_xz(neighbour);
                    assert_eq!(
                        pick_visible_micro_hex(Vec3::new(c.x, 20.0, c.y), Vec3::NEG_Y, &simulation),
                        None
                    );
                }
            }
        }
    }
}
