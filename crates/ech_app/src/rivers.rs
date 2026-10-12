//! Fitted river presentation. Simulation uses independently indexed validated
//! canonical edges in the explicit river-enabled scenario, never this mesh.
use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::{HEX_SIDE, micro_hex_center_xz},
    session::ImportedTerrain,
    terrain::elevation_to_world_height,
};
use bevy::prelude::*;
use ech_core::{MicroHexCoord, imported_map::ImportedMap};

#[derive(Component)]
pub(crate) struct RiverOverlay;

pub(crate) fn setup_rivers(
    mut commands: Commands,
    imported: Option<Res<ImportedTerrain>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(data) = imported.as_deref().and_then(|data| data.0.as_ref()) else {
        return;
    };
    if let Some(warning) = &data.rivers.warning {
        warn!("Northern Italy river overlay: {warning}");
    }
    let mut layer = ManagedMeshLayer::default();
    if let ManagedMeshChange::Spawn(mesh) = layer.apply(
        GeneratedGeometry::from_mesh_data(river_geometry(data)),
        &mut meshes,
    ) {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgb(0.19, 0.66, 0.85),
                unlit: true,
                cull_mode: None,
                ..default()
            })),
            Transform::default(),
            RiverOverlay,
        ));
    }
}

/// Shared corners of two adjacent flat-top hexes, never a centre-to-centre line.
fn shared_edge(cells: [MicroHexCoord; 2]) -> [Vec2; 2] {
    let a = micro_hex_center_xz(cells[0]);
    let b = micro_hex_center_xz(cells[1]);
    let across = (b - a).normalize();
    let tangent = Vec2::new(-across.y, across.x) * HEX_SIDE * 0.5;
    let midpoint = (a + b) * 0.5;
    [midpoint - tangent, midpoint + tangent]
}

fn corner_height(data: &ImportedMap, anchor: MicroHexCoord, corner: Vec2) -> f32 {
    // A shared corner may touch a third, higher tile. Use the same maximum at
    // every incident segment so stepped terrain never splits or buries a join.
    std::iter::once(anchor)
        .chain(anchor.checked_neighbours().into_iter().flatten())
        .filter(|&c| (micro_hex_center_xz(c).distance(corner) - HEX_SIDE).abs() < 0.001)
        .filter_map(|c| data.map.get(c))
        .map(|tile| elevation_to_world_height(tile.elevation()))
        .fold(0.0, f32::max)
        + 0.105
}

fn river_geometry(data: &ImportedMap) -> MeshData {
    // Constant symbolic thickness: source width/depth may be unknown, and no
    // crossing effect is inferred. Coordinates remain on the validated edge.
    const HALF_WIDTH: f32 = 0.037;
    let mut mesh = MeshData::default();
    for edge in &data.rivers.edges {
        let [start, end] = shared_edge(edge.cells);
        let tangent = (end - start).normalize();
        let width = Vec2::new(-tangent.y, tangent.x) * HALF_WIDTH;
        let heights = [
            corner_height(data, edge.cells[0], start),
            corner_height(data, edge.cells[0], end),
        ];
        let base = mesh.positions.len() as u32;
        for (point, height) in [
            (start - width, heights[0]),
            (start + width, heights[0]),
            (end + width, heights[1]),
            (end - width, heights[1]),
        ] {
            mesh.positions.push([point.x, height, point.y]);
            mesh.normals.push([0.0, 1.0, 0.0]);
        }
        mesh.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        // Round joins hide small gaps at hex corners, including branch points.
        for (point, height) in [(start, heights[0]), (end, heights[1])] {
            let base = mesh.positions.len() as u32;
            mesh.positions.push([point.x, height, point.y]);
            mesh.normals.push([0.0, 1.0, 0.0]);
            for i in 0..6 {
                let angle = i as f32 * std::f32::consts::TAU / 6.0;
                mesh.positions.push([
                    point.x + angle.cos() * HALF_WIDTH,
                    height,
                    point.y + angle.sin() * HALF_WIDTH,
                ]);
                mesh.normals.push([0.0, 1.0, 0.0]);
            }
            for i in 0..6 {
                mesh.indices
                    .extend([base, base + 1 + i, base + 1 + (i + 1) % 6]);
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_directions_use_shared_corners_not_cell_centres() {
        for a in [MicroHexCoord::new(0, 0), MicroHexCoord::new(-12, 9)] {
            for b in a.checked_neighbours().unwrap() {
                let points = shared_edge([a, b]);
                assert!((points[0].distance(points[1]) - HEX_SIDE).abs() < 0.00001);
                for point in points {
                    for cell in [a, b] {
                        assert!(
                            (point.distance(micro_hex_center_xz(cell)) - HEX_SIDE).abs() < 0.00001
                        );
                    }
                }
                let reversed = shared_edge([b, a]);
                assert!(points[0].distance(reversed[1]) < 0.00001);
                assert!(points[1].distance(reversed[0]) < 0.00001);
            }
        }
    }

    #[test]
    fn imported_rivers_render_valid_edge_geometry_and_share_corner_heights() {
        let data = ImportedMap::load(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy")
                .as_path(),
        )
        .unwrap();
        assert!(!data.rivers.edges.is_empty(), "{:?}", data.rivers.warning);
        let geometry = river_geometry(&data);
        assert!(geometry.is_valid());
        for edge in &data.rivers.edges {
            assert_eq!(edge.cells[0].distance_to(edge.cells[1]), 1);
            for corner in shared_edge(edge.cells) {
                assert!(
                    (corner_height(&data, edge.cells[0], corner)
                        - corner_height(&data, edge.cells[1], corner))
                    .abs()
                        < 0.00001
                );
                // No ribbon vertex lies anywhere near the centre of either tile.
                for cell in edge.cells {
                    assert!(corner.distance(micro_hex_center_xz(cell)) > 0.9);
                }
            }
        }
    }
}
