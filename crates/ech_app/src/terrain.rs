use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use ech_core::{
    Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
    generate_synthetic_map,
};

use crate::map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz};

const HALF_SQRT_3: f32 = SQRT_3 * 0.5;
const INV_SQRT_3: f32 = 0.577_350_26;
pub(crate) const MAX_SYNTHETIC_TERRAIN_HEIGHT: f32 = 2.2;

/// Bevy-owned access to the authoritative map used by this presentation scene.
#[derive(Resource)]
pub(crate) struct AuthoritativeMapResource {
    map: MicroHexMap,
    bounds: Option<AuthoritativeMapBounds>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AuthoritativeMapBounds {
    pub(crate) minimum_q: i32,
    pub(crate) maximum_q: i32,
    pub(crate) minimum_r: i32,
    pub(crate) maximum_r: i32,
    pub(crate) minimum_elevation: Elevation,
    pub(crate) maximum_elevation: Elevation,
}

impl AuthoritativeMapResource {
    fn demonstration() -> Self {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration())
            .expect("the fixed radius-10 synthetic map is representable");
        Self::new(map)
    }

    pub(crate) fn new(map: MicroHexMap) -> Self {
        let bounds = authoritative_map_bounds(&map);
        Self { map, bounds }
    }

    pub(crate) fn get(&self, coordinate: MicroHexCoord) -> Option<&MicroHexTile> {
        self.map.get(coordinate)
    }

    pub(crate) const fn bounds(&self) -> Option<AuthoritativeMapBounds> {
        self.bounds
    }

    fn iter(&self) -> impl ExactSizeIterator<Item = &MicroHexTile> + DoubleEndedIterator {
        self.map.iter()
    }
}

fn authoritative_map_bounds(map: &MicroHexMap) -> Option<AuthoritativeMapBounds> {
    let mut tiles = map.iter();
    let first = *tiles.next()?;
    let first_coordinate = first.coordinate();
    let mut bounds = AuthoritativeMapBounds {
        minimum_q: first_coordinate.q(),
        maximum_q: first_coordinate.q(),
        minimum_r: first_coordinate.r(),
        maximum_r: first_coordinate.r(),
        minimum_elevation: first.elevation(),
        maximum_elevation: first.elevation(),
    };

    for tile in tiles {
        let coordinate = tile.coordinate();
        bounds.minimum_q = bounds.minimum_q.min(coordinate.q());
        bounds.maximum_q = bounds.maximum_q.max(coordinate.q());
        bounds.minimum_r = bounds.minimum_r.min(coordinate.r());
        bounds.maximum_r = bounds.maximum_r.max(coordinate.r());
        bounds.minimum_elevation = bounds.minimum_elevation.min(tile.elevation());
        bounds.maximum_elevation = bounds.maximum_elevation.max(tile.elevation());
    }

    Some(bounds)
}

/// Converts authoritative hundredths of an elevation unit to Bevy world height.
///
/// This is deliberately a presentation-boundary conversion; `ech_core` stores
/// only the integer [`Elevation`] value.
pub(crate) fn elevation_to_world_height(elevation: Elevation) -> f32 {
    elevation.units() as f32 / Elevation::UNITS_PER_ELEVATION as f32
}

pub(crate) struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(AuthoritativeMapResource::demonstration())
            .insert_resource(ClearColor(Color::srgb(0.08, 0.11, 0.14)))
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.72, 0.78, 0.9),
                brightness: 250.0,
                ..default()
            })
            .add_systems(Startup, setup_terrain);
    }
}

struct TerrainMaterials {
    plains: Handle<StandardMaterial>,
    hills: Handle<StandardMaterial>,
    mountains: Handle<StandardMaterial>,
}

#[derive(Clone, Debug, Component)]
pub(crate) struct TerrainTile {
    coord: MicroHexCoord,
    base_material: Handle<StandardMaterial>,
}

impl TerrainTile {
    pub(crate) fn new(tile: MicroHexTile, base_material: Handle<StandardMaterial>) -> Self {
        Self {
            coord: tile.coordinate(),
            base_material,
        }
    }

    pub(crate) const fn coord(&self) -> MicroHexCoord {
        self.coord
    }

    pub(crate) fn base_material(&self) -> Handle<StandardMaterial> {
        self.base_material.clone()
    }
}

impl TerrainMaterials {
    fn for_kind(&self, kind: TerrainClass) -> Handle<StandardMaterial> {
        match kind {
            TerrainClass::Plains => self.plains.clone(),
            TerrainClass::Hills => self.hills.clone(),
            TerrainClass::Mountains => self.mountains.clone(),
        }
    }
}

fn setup_terrain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    authoritative_map: Res<AuthoritativeMapResource>,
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

    for tile in authoritative_map.iter() {
        let center = micro_hex_center_xz(tile.coordinate());
        let height = elevation_to_world_height(tile.elevation());
        let base_material = terrain_materials.for_kind(tile.terrain());
        commands.spawn((
            Mesh3d(hex_mesh.clone()),
            MeshMaterial3d(base_material.clone()),
            Transform::from_xyz(center.x, 0.0, center.y).with_scale(Vec3::new(1.0, height, 1.0)),
            TerrainTile::new(*tile, base_material),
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
    use super::{MAX_SYNTHETIC_TERRAIN_HEIGHT, elevation_to_world_height};
    use ech_core::Elevation;

    #[test]
    fn fixed_point_elevation_converts_to_existing_world_heights() {
        assert_eq!(elevation_to_world_height(Elevation::new(35)), 0.35);
        assert_eq!(elevation_to_world_height(Elevation::new(115)), 1.15);
        assert_eq!(
            elevation_to_world_height(Elevation::new(220)),
            MAX_SYNTHETIC_TERRAIN_HEIGHT
        );
    }
}
