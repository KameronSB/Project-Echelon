use crate::session::SessionAppExt;
use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use ech_core::{Elevation, MicroHexCoord, MicroHexTile, TerrainClass};

use crate::{
    map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz},
    simulation::SimulationResource,
};

const HALF_SQRT_3: f32 = SQRT_3 * 0.5;
const INV_SQRT_3: f32 = 0.577_350_26;
pub(crate) const MAX_SYNTHETIC_TERRAIN_HEIGHT: f32 = 2.2;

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
        app.insert_resource(ClearColor(crate::ui_theme::GRAPHITE))
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.72, 0.78, 0.9),
                brightness: 250.0,
                ..default()
            })
            .add_session_systems(Startup, (setup_terrain, crate::rivers::setup_rivers));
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
    simulation: Res<SimulationResource>,
    imported: Option<Res<crate::session::ImportedTerrain>>,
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

    let cover_materials = ech_core::imported_map::LandCover::ALL.map(|cover| {
        materials.add(StandardMaterial {
            base_color: land_cover_color(cover),
            perceptual_roughness: 0.95,
            ..default()
        })
    });
    let mut hybrid_materials = std::collections::BTreeMap::new();
    for tile in simulation.state().map().iter() {
        let center = micro_hex_center_xz(tile.coordinate());
        let height = elevation_to_world_height(tile.elevation());
        let base_material = imported
            .as_deref()
            .and_then(|i| i.0.as_ref())
            .and_then(|i| i.cells.get(&tile.coordinate()))
            .map_or_else(
                || terrain_materials.for_kind(tile.terrain()),
                |cell| {
                    if let Some(hybrid) = &cell.hybrid {
                        // Eight presentation bands retain the measured cropland channel
                        // beneath open landforms without inventing field locations.
                        let crop_band = if hybrid.terrain_id <= 2 {
                            (hybrid.cover_fractions[1] * 8.0).round() as u8
                        } else {
                            0
                        };
                        hybrid_materials
                            .entry((hybrid.terrain_id, crop_band))
                            .or_insert_with(|| {
                                materials.add(StandardMaterial {
                                    base_color: hybrid_terrain_color(
                                        hybrid.terrain_id,
                                        f32::from(crop_band) / 8.0,
                                    ),
                                    perceptual_roughness: 0.95,
                                    ..default()
                                })
                            })
                            .clone()
                    } else {
                        cover_materials[cell.land_cover() as usize].clone()
                    }
                },
            );
        commands.spawn((
            Mesh3d(hex_mesh.clone()),
            MeshMaterial3d(base_material.clone()),
            Transform::from_xyz(center.x, 0.0, center.y).with_scale(Vec3::new(1.0, height, 1.0)),
            TerrainTile::new(*tile, base_material),
        ));
    }

    commands.spawn((
        DirectionalLight {
            // Linear presentation previously clipped pale cropland and urban
            // relief to bright yellow. Leave headroom for selected orders.
            illuminance: 5_400.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(24.0, 32.0, 28.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

pub(crate) fn land_cover_color(cover: ech_core::imported_map::LandCover) -> Color {
    use ech_core::imported_map::LandCover::*;
    match cover {
        Built => Color::srgb(0.60, 0.43, 0.38),
        Farmland => Color::srgb(0.64, 0.60, 0.27),
        Forest => Color::srgb(0.16, 0.34, 0.20),
        GrassShrub => Color::srgb(0.42, 0.52, 0.30),
        Wetland => Color::srgb(0.27, 0.48, 0.47),
        Water => Color::srgb(0.19, 0.40, 0.64),
        Bare => Color::srgb(0.53, 0.49, 0.43),
        Snow => Color::srgb(0.88, 0.91, 0.94),
    }
}

/// Source catalogue IDs retain cover + landform + settlement distinctions.
/// Cropland is a measured fraction, not an invented road or field network.
pub(crate) fn hybrid_terrain_color(terrain_id: u8, cropland: f32) -> Color {
    const PALETTE: [[f32; 3]; 20] = [
        [0.43, 0.55, 0.30],
        [0.50, 0.49, 0.28],
        [0.57, 0.53, 0.45],
        [0.20, 0.41, 0.24],
        [0.17, 0.34, 0.21],
        [0.12, 0.26, 0.18],
        [0.30, 0.49, 0.46],
        [0.25, 0.42, 0.41],
        [0.21, 0.36, 0.36],
        [0.62, 0.58, 0.49],
        [0.57, 0.53, 0.48],
        [0.50, 0.49, 0.47],
        [0.64, 0.45, 0.32],
        [0.57, 0.36, 0.26],
        [0.49, 0.29, 0.23],
        [0.55, 0.30, 0.34],
        [0.48, 0.23, 0.29],
        [0.40, 0.19, 0.25],
        [0.19, 0.40, 0.64],
        [0.88, 0.91, 0.94],
    ];
    let mut rgb = PALETTE[usize::from(terrain_id.min(19))];
    if terrain_id <= 2 {
        let farmland = [0.68, 0.61, 0.28];
        let amount = cropland.clamp(0.0, 1.0) * 0.8;
        for i in 0..3 {
            rgb[i] = rgb[i] * (1.0 - amount) + farmland[i] * amount;
        }
    }
    Color::srgb(rgb[0], rgb[1], rgb[2])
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
