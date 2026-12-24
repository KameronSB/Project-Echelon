//! A fixed number of retained mesh layers for the whole map. Batches sharing
//! track contribute one route highlight per edge, independent of camera scale.
use super::RailView;
use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    offensive::world_cell,
    simulation::SimulationResource,
};
use bevy::prelude::*;
use ech_sim::{FactionId, GameState, RailEdgeId};
use std::collections::BTreeSet;

#[derive(Default, Resource)]
pub(super) struct Layers {
    stamp: Option<(FactionId, u64, u64, u64, u64, u64)>,
    open: BTreeSet<RailEdgeId>,
    selected: BTreeSet<RailEdgeId>,
    route_revision: u64,
    mesh: [ManagedMeshLayer; 5],
}

const INK: usize = 0;
const TRACK: usize = 1;
const BLOCKED: usize = 2;
const STATION: usize = 3;
const ROUTE: usize = 4;
const COLORS: [Color; 5] = [
    Color::srgb_u8(18, 29, 38),
    Color::srgb_u8(255, 250, 224),
    Color::srgb_u8(240, 88, 68),
    Color::srgb_u8(255, 194, 55),
    Color::srgb_u8(72, 246, 246),
];

fn strip(mesh: &mut MeshData, start: Vec3, end: Vec3, width: f32, elevation: f32) {
    let Some(normal) = (end - start).cross(Vec3::Y).try_normalize() else {
        return;
    };
    let half = normal * width * 0.5;
    let Ok(i) = u32::try_from(mesh.positions.len()) else {
        return;
    };
    for corner in [start + half, start - half, end - half, end + half] {
        mesh.positions
            .push((corner + Vec3::Y * elevation).to_array());
        mesh.normals.push(Vec3::Y.to_array());
    }
    mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
}

fn geometry(
    state: &GameState,
    open: &BTreeSet<RailEdgeId>,
    selected: &BTreeSet<RailEdgeId>,
) -> [MeshData; 5] {
    let mut data: [MeshData; 5] = Default::default();
    for edge in state.railway().edges() {
        let permitted = open.contains(&edge.id);
        let active = selected.contains(&edge.id);
        for cells in edge.path.windows(2) {
            let (Some(a), Some(b)) = (world_cell(state, cells[0]), world_cell(state, cells[1]))
            else {
                continue;
            };
            let Some(n) = (b - a).cross(Vec3::Y).try_normalize() else {
                continue;
            };
            strip(&mut data[INK], a, b, 0.25, 0.);
            for t in [0.125, 0.375, 0.625, 0.875] {
                let p = a.lerp(b, t);
                strip(&mut data[INK], p - n * 0.18, p + n * 0.18, 0.078, 0.);
            }
            if permitted {
                for offset in [-0.068, 0.068] {
                    strip(
                        &mut data[TRACK],
                        a + n * offset,
                        b + n * offset,
                        0.052,
                        0.014,
                    );
                }
            } else {
                for t in [0., 0.5] {
                    strip(
                        &mut data[BLOCKED],
                        a.lerp(b, t),
                        a.lerp(b, t + 0.37),
                        0.15,
                        0.015,
                    );
                }
            }
            if active && permitted {
                strip(&mut data[ROUTE], a, b, 0.18, 0.027);
            }
        }
    }
    for node in state.railway().nodes() {
        let Some(p) = world_cell(state, node.coord) else {
            continue;
        };
        let axis = if node.station {
            Vec3::X
        } else {
            (Vec3::X + Vec3::Z).normalize()
        };
        let size = if node.station { 0.72 } else { 0.41 };
        for (layer, width, offset) in [
            (INK, size, 0.04),
            (
                if node.station { STATION } else { TRACK },
                size - 0.15,
                0.056,
            ),
        ] {
            let end = axis * width * 0.5;
            strip(&mut data[layer], p - end, p + end, width, offset);
        }
        if node.station {
            strip(&mut data[INK], p - axis * 0.14, p + axis * 0.14, 0.28, 0.07);
        }
    }
    data
}

pub(super) fn publish(
    mut commands: Commands,
    sim: Res<SimulationResource>,
    view: Res<RailView>,
    mut layers: ResMut<Layers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut visibility: Query<&mut Visibility>,
) {
    let state = sim.state();
    let stamp = view.side.map(|side| {
        (
            side,
            state.railway().revision(),
            state.map_revision(),
            state.control_revision(),
            state.occupancy_revision(),
            state.combat_revision(),
        )
    });
    let rebuilt = match (stamp, layers.stamp) {
        (None, None) => return,
        (Some(now), Some(old)) if now == old && view.route_revision == layers.route_revision => {
            return;
        }
        (Some(now), Some(old)) => now.0 != old.0 || now.1 != old.1 || now.2 != old.2,
        _ => true,
    };
    layers.stamp = stamp;
    layers.route_revision = view.route_revision;
    let data = if let Some(side) = view.side {
        let open: BTreeSet<_> = state
            .railway()
            .edges()
            .filter(|e| state.rail_edge_open(side, e.id))
            .map(|e| e.id)
            .collect();
        if !rebuilt && open == layers.open && view.routes == layers.selected {
            return;
        }
        layers.open = open;
        layers.selected.clone_from(&view.routes);
        geometry(state, &layers.open, &layers.selected)
    } else {
        layers.open.clear();
        layers.selected.clear();
        Default::default()
    };
    for ((layer, mesh), color) in layers.mesh.iter_mut().zip(data).zip(COLORS) {
        let change = layer.apply(GeneratedGeometry::from_mesh_data(mesh), &mut meshes);
        match change {
            ManagedMeshChange::None => {}
            ManagedMeshChange::Hide(entity) | ManagedMeshChange::Show(entity) => {
                if let Ok(mut v) = visibility.get_mut(entity) {
                    *v = if matches!(change, ManagedMeshChange::Hide(_)) {
                        Visibility::Hidden
                    } else {
                        Visibility::Visible
                    };
                }
            }
            ManagedMeshChange::Spawn(handle) => {
                let entity = commands
                    .spawn((
                        Name::new("Railway layer"),
                        Mesh3d(handle),
                        MeshMaterial3d(materials.add(StandardMaterial {
                            base_color: color,
                            unlit: true,
                            cull_mode: None,
                            ..default()
                        })),
                        bevy::light::NotShadowCaster,
                        Transform::default(),
                        Visibility::Visible,
                    ))
                    .id();
                layer.set_entity(entity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sloped_rail_strips_keep_both_heights_and_ignore_degenerate_segments() {
        let mut mesh = MeshData::default();
        let a = Vec3::new(-1., 2., -3.);
        let b = Vec3::new(1., 3., -4.);
        strip(&mut mesh, a, a, 0.2, 0.);
        assert!(mesh.positions.is_empty());
        strip(&mut mesh, a, b, 0.2, 0.);
        assert!(mesh.is_valid());
        assert_eq!(mesh.positions.len(), 4);
        assert_eq!(mesh.positions[0][1], a.y);
        assert_eq!(mesh.positions[3][1], b.y);
    }
}
