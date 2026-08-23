use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use ech_core::MicroHexCoord;

use crate::map_layout::{HEX_SIDE, MAP_RADIUS, SQRT_3, micro_hex_center_xz};

const HALF_SQRT_3: f32 = SQRT_3 * 0.5;
const INV_SQRT_3: f32 = 0.577_350_26;
pub(crate) const MAX_SYNTHETIC_TERRAIN_HEIGHT: f32 = 2.2;

pub(crate) struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::srgb(0.08, 0.11, 0.14)))
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.72, 0.78, 0.9),
                brightness: 250.0,
                ..default()
            })
            .add_systems(Startup, setup_terrain);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TerrainKind {
    Plains,
    Hills,
    Mountains,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TerrainAppearance {
    kind: TerrainKind,
    height: f32,
}

struct TerrainMaterials {
    plains: Handle<StandardMaterial>,
    hills: Handle<StandardMaterial>,
    mountains: Handle<StandardMaterial>,
}

#[derive(Clone, Debug, Component)]
pub(crate) struct TerrainTile {
    coord: MicroHexCoord,
    elevation: f32,
    base_material: Handle<StandardMaterial>,
}

impl TerrainTile {
    pub(crate) fn new(
        coord: MicroHexCoord,
        elevation: f32,
        base_material: Handle<StandardMaterial>,
    ) -> Self {
        Self {
            coord,
            elevation,
            base_material,
        }
    }

    pub(crate) const fn coord(&self) -> MicroHexCoord {
        self.coord
    }

    pub(crate) const fn elevation(&self) -> f32 {
        self.elevation
    }

    pub(crate) fn base_material(&self) -> Handle<StandardMaterial> {
        self.base_material.clone()
    }
}

impl TerrainMaterials {
    fn for_kind(&self, kind: TerrainKind) -> Handle<StandardMaterial> {
        match kind {
            TerrainKind::Plains => self.plains.clone(),
            TerrainKind::Hills => self.hills.clone(),
            TerrainKind::Mountains => self.mountains.clone(),
        }
    }
}

fn setup_terrain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let hex_mesh = meshes.add(hex_column_mesh());
    let terrain_materials = TerrainMaterials {
        plains: materials.add(StandardMaterial {
            base_color: Color::srgb(0.34, 0.48, 0.24),
            perceptual_roughness: 0.95,
            ..default()
        }),
        hills: materials.add(StandardMaterial {
            base_color: Color::srgb(0.48, 0.42, 0.2),
            perceptual_roughness: 0.92,
            ..default()
        }),
        mountains: materials.add(StandardMaterial {
            base_color: Color::srgb(0.46, 0.48, 0.5),
            perceptual_roughness: 0.88,
            ..default()
        }),
    };

    let Some(map_coords) = MicroHexCoord::new(0, 0).checked_within_radius(MAP_RADIUS) else {
        error!("synthetic map radius does not fit the micro-hex coordinate domain");
        return;
    };
    for coord in map_coords {
        let center = micro_hex_center_xz(coord);
        let appearance = terrain_appearance(coord);
        let base_material = terrain_materials.for_kind(appearance.kind);
        commands.spawn((
            Mesh3d(hex_mesh.clone()),
            MeshMaterial3d(base_material.clone()),
            Transform::from_xyz(center.x, 0.0, center.y).with_scale(Vec3::new(
                1.0,
                appearance.height,
                1.0,
            )),
            TerrainTile::new(coord, appearance.height, base_material),
        ));
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(24.0, 32.0, 28.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn terrain_appearance(coord: MicroHexCoord) -> TerrainAppearance {
    let q = i128::from(coord.q());
    let r = i128::from(coord.r());
    let signal = (q * q + 3 * r * r + 2 * q * r + 7 * q - 5 * r).rem_euclid(23);

    match signal {
        0..=12 => TerrainAppearance {
            kind: TerrainKind::Plains,
            height: 0.35,
        },
        13..=19 => TerrainAppearance {
            kind: TerrainKind::Hills,
            height: 1.15,
        },
        _ => TerrainAppearance {
            kind: TerrainKind::Mountains,
            height: MAX_SYNTHETIC_TERRAIN_HEIGHT,
        },
    }
}

fn hex_column_mesh() -> Mesh {
    const CORNERS: [[f32; 2]; 6] = [
        [HEX_SIDE, 0.0],
        [HEX_SIDE * 0.5, HALF_SQRT_3 * HEX_SIDE],
        [-HEX_SIDE * 0.5, HALF_SQRT_3 * HEX_SIDE],
        [-HEX_SIDE, 0.0],
        [-HEX_SIDE * 0.5, -HALF_SQRT_3 * HEX_SIDE],
        [HEX_SIDE * 0.5, -HALF_SQRT_3 * HEX_SIDE],
    ];

    let mut positions = Vec::with_capacity(38);
    let mut normals = Vec::with_capacity(38);
    let mut indices = Vec::with_capacity(72);

    positions.push([0.0, 1.0, 0.0]);
    normals.push([0.0, 1.0, 0.0]);
    for [x, z] in CORNERS {
        positions.push([x, 1.0, z]);
        normals.push([0.0, 1.0, 0.0]);
    }
    for side in 0_u32..6 {
        let current = 1 + side;
        let next = 1 + (side + 1) % 6;
        indices.extend_from_slice(&[0, next, current]);
    }

    positions.push([0.0, 0.0, 0.0]);
    normals.push([0.0, -1.0, 0.0]);
    for [x, z] in CORNERS {
        positions.push([x, 0.0, z]);
        normals.push([0.0, -1.0, 0.0]);
    }
    for side in 0_u32..6 {
        let current = 8 + side;
        let next = 8 + (side + 1) % 6;
        indices.extend_from_slice(&[7, current, next]);
    }

    let corner_pairs = CORNERS
        .iter()
        .zip(CORNERS.iter().cycle().skip(1))
        .take(CORNERS.len());
    let mut side_base = 14_u32;
    for (first, second) in corner_pairs {
        positions.extend_from_slice(&[
            [first[0], 0.0, first[1]],
            [second[0], 0.0, second[1]],
            [second[0], 1.0, second[1]],
            [first[0], 1.0, first[1]],
        ]);
        let normal = [
            (first[0] + second[0]) * INV_SQRT_3,
            0.0,
            (first[1] + second[1]) * INV_SQRT_3,
        ];
        normals.extend_from_slice(&[normal; 4]);
        indices.extend_from_slice(&[
            side_base,
            side_base + 2,
            side_base + 1,
            side_base,
            side_base + 3,
            side_base + 2,
        ]);
        side_base += 4;
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::{
        MAP_RADIUS, MAX_SYNTHETIC_TERRAIN_HEIGHT, SQRT_3, TerrainAppearance, TerrainKind,
        micro_hex_center_xz, terrain_appearance,
    };
    use bevy::prelude::Vec2;
    use ech_core::MicroHexCoord;

    const EPSILON: f32 = 0.000_01;

    fn assert_vec2_close(actual: Vec2, expected: Vec2) {
        assert!(
            actual.distance(expected) <= EPSILON,
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn flat_top_axial_coordinates_map_to_expected_centres() {
        assert_vec2_close(micro_hex_center_xz(MicroHexCoord::new(0, 0)), Vec2::ZERO);
        assert_vec2_close(
            micro_hex_center_xz(MicroHexCoord::new(1, 0)),
            Vec2::new(1.5, SQRT_3 * 0.5),
        );
        assert_vec2_close(
            micro_hex_center_xz(MicroHexCoord::new(0, 1)),
            Vec2::new(0.0, SQRT_3),
        );
        assert_vec2_close(
            micro_hex_center_xz(MicroHexCoord::new(-2, 3)),
            Vec2::new(-3.0, SQRT_3 * 2.0),
        );
    }

    #[test]
    fn all_adjacent_hex_centres_have_two_apothems_of_spacing() {
        let center_coord = MicroHexCoord::new(-4, 7);
        let center = micro_hex_center_xz(center_coord);

        for neighbour in center_coord
            .checked_neighbours()
            .expect("test coordinate has representable neighbours")
        {
            let spacing = center.distance(micro_hex_center_xz(neighbour));
            assert!((spacing - SQRT_3).abs() <= EPSILON);
        }
    }

    #[test]
    fn synthetic_grid_contains_expected_number_of_hexes() {
        assert_eq!(
            MicroHexCoord::new(0, 0)
                .checked_within_radius(MAP_RADIUS)
                .expect("the synthetic grid fits the coordinate domain")
                .len(),
            331
        );
    }

    #[test]
    fn terrain_elevation_is_coordinate_based_and_deterministic() {
        let plains = TerrainAppearance {
            kind: TerrainKind::Plains,
            height: 0.35,
        };
        let hills = TerrainAppearance {
            kind: TerrainKind::Hills,
            height: 1.15,
        };
        let mountains = TerrainAppearance {
            kind: TerrainKind::Mountains,
            height: MAX_SYNTHETIC_TERRAIN_HEIGHT,
        };

        assert_eq!(terrain_appearance(MicroHexCoord::new(0, 0)), plains);
        assert_eq!(terrain_appearance(MicroHexCoord::new(-1, 0)), hills);
        assert_eq!(terrain_appearance(MicroHexCoord::new(0, 1)), mountains);
        assert_eq!(terrain_appearance(MicroHexCoord::new(-8, 5)), plains);
    }
}
