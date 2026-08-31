use std::collections::BTreeMap;

use bevy::prelude::*;
use ech_core::MicroHexCoord;
use ech_sim::{FactionId, PhysicalBoundaryEdge, TerritorialControl};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz},
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};

const OVERLAY_INSET: f32 = 0.94;
const BOUNDARY_WIDTH: f32 = 0.035;

pub(crate) struct TerritorialControlPresentationPlugin;

impl Plugin for TerritorialControlPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ControlPresentationConfig>()
            .init_resource::<ControlLayers>()
            .init_resource::<ControlRenderCache>()
            .add_systems(Startup, setup_control_materials)
            .add_systems(
                Update,
                update_control_rendering.after(crate::clock::AuthoritativeTick),
            );
    }
}

/// Client-local styling for authoritative territorial ownership.
#[derive(Clone, Resource)]
pub(crate) struct ControlPresentationConfig {
    side_a: Color,
    side_b: Color,
    opacity: f32,
    height_offset: f32,
    boundary_offset: f32,
    revision: u64,
}

impl Default for ControlPresentationConfig {
    fn default() -> Self {
        Self {
            side_a: Color::srgb(0.16, 0.48, 0.95),
            side_b: Color::srgb(0.92, 0.2, 0.14),
            opacity: 0.18,
            height_offset: 0.022,
            boundary_offset: 0.055,
            revision: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum ControlLayerKind {
    SideA,
    SideB,
    Boundary,
}

#[derive(Default, Resource)]
struct ControlLayers(BTreeMap<ControlLayerKind, ManagedMeshLayer>);

#[derive(Resource)]
struct ControlMaterials(BTreeMap<ControlLayerKind, Handle<StandardMaterial>>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ControlRenderStamp {
    control_revision: u64,
    map_revision: u64,
    config_revision: u64,
}

#[derive(Default, Resource)]
struct ControlRenderCache {
    stamp: Option<ControlRenderStamp>,
    #[cfg(test)]
    rebuild_count: u64,
}

#[derive(Component)]
struct ControlLayer;

fn setup_control_materials(
    mut commands: Commands,
    config: Res<ControlPresentationConfig>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let layer_material = |colour: Color, opacity: f32| StandardMaterial {
        base_color: colour.with_alpha(opacity.clamp(0.0, 1.0)),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    };
    commands.insert_resource(ControlMaterials(BTreeMap::from([
        (
            ControlLayerKind::SideA,
            materials.add(layer_material(config.side_a, config.opacity)),
        ),
        (
            ControlLayerKind::SideB,
            materials.add(layer_material(config.side_b, config.opacity)),
        ),
        (
            ControlLayerKind::Boundary,
            materials.add(layer_material(Color::srgb(0.9, 0.92, 0.95), 0.82)),
        ),
    ])));
}

#[allow(clippy::too_many_arguments)]
fn update_control_rendering(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    config: Res<ControlPresentationConfig>,
    materials: Res<ControlMaterials>,
    mut cache: ResMut<ControlRenderCache>,
    mut layers: ResMut<ControlLayers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<&mut Visibility, With<ControlLayer>>,
) {
    let stamp = ControlRenderStamp {
        control_revision: simulation.state().control_revision(),
        map_revision: simulation.state().map_revision(),
        config_revision: config.revision,
    };
    if cache.stamp == Some(stamp) {
        return;
    }
    let geometry = [
        (
            ControlLayerKind::SideA,
            territorial_overlay_geometry(
                simulation.state(),
                FactionId::SideA,
                config.height_offset,
            ),
        ),
        (
            ControlLayerKind::SideB,
            territorial_overlay_geometry(
                simulation.state(),
                FactionId::SideB,
                config.height_offset,
            ),
        ),
        (
            ControlLayerKind::Boundary,
            control_boundary_geometry(simulation.state(), config.boundary_offset),
        ),
    ];
    for (kind, geometry) in geometry {
        let change = layers
            .0
            .entry(kind)
            .or_default()
            .apply(geometry, &mut meshes);
        match change {
            ManagedMeshChange::None => {}
            ManagedMeshChange::Hide(entity) => {
                if let Ok(mut visibility) = query.get_mut(entity) {
                    *visibility = Visibility::Hidden;
                }
            }
            ManagedMeshChange::Show(entity) => {
                if let Ok(mut visibility) = query.get_mut(entity) {
                    *visibility = Visibility::Visible;
                }
            }
            ManagedMeshChange::Spawn(handle) => {
                let entity = commands
                    .spawn((
                        Name::new(format!("Territorial control {kind:?}")),
                        Mesh3d(handle),
                        MeshMaterial3d(materials.0[&kind].clone()),
                        Transform::IDENTITY,
                        Visibility::Visible,
                        ControlLayer,
                    ))
                    .id();
                if let Some(layer) = layers.0.get_mut(&kind) {
                    layer.set_entity(entity);
                }
            }
        }
    }
    cache.stamp = Some(stamp);
    #[cfg(test)]
    {
        cache.rebuild_count = cache.rebuild_count.saturating_add(1);
    }
}

fn territorial_overlay_geometry(
    state: &ech_sim::GameState,
    faction: FactionId,
    offset: f32,
) -> GeneratedGeometry {
    let mut data = MeshData::default();
    for (coordinate, control) in state.control() {
        if control != TerritorialControl::Controlled(faction) {
            continue;
        }
        let Some(tile) = state.map().get(coordinate) else {
            continue;
        };
        let center = micro_hex_center_xz(coordinate);
        let height = elevation_to_world_height(tile.elevation()) + offset.max(0.0);
        let Ok(base) = u32::try_from(data.positions.len()) else {
            break;
        };
        data.positions.push([center.x, height, center.y]);
        data.normals.push([0.0, 1.0, 0.0]);
        for index in 0..6 {
            let angle = std::f32::consts::PI / 3.0 * index as f32;
            data.positions.push([
                center.x + angle.cos() * HEX_SIDE * OVERLAY_INSET,
                height,
                center.y + angle.sin() * HEX_SIDE * OVERLAY_INSET,
            ]);
            data.normals.push([0.0, 1.0, 0.0]);
        }
        for index in 0_u32..6 {
            data.indices
                .extend([base, base + 1 + index, base + 1 + (index + 1) % 6]);
        }
    }
    GeneratedGeometry::from_mesh_data(data)
}

fn control_boundary_geometry(state: &ech_sim::GameState, offset: f32) -> GeneratedGeometry {
    let mut data = MeshData::default();
    let mut physical_edges = BTreeMap::<PhysicalBoundaryEdge, ech_sim::FrontLineEdge>::new();
    for faction in [FactionId::SideA, FactionId::SideB] {
        for edge in state.territorial_boundary(faction).edges() {
            if let Some(physical) = edge.physical_edge() {
                physical_edges.entry(physical).or_insert(*edge);
            }
        }
    }
    for edge in physical_edges.values() {
        append_boundary_segment(state, edge.friendly(), edge.opposing(), offset, &mut data);
    }
    GeneratedGeometry::from_mesh_data(data)
}

fn append_boundary_segment(
    state: &ech_sim::GameState,
    first: MicroHexCoord,
    second: MicroHexCoord,
    offset: f32,
    data: &mut MeshData,
) {
    let Some((first_tile, second_tile)) = state.map().get(first).zip(state.map().get(second))
    else {
        return;
    };
    let first = micro_hex_center_xz(first);
    let second = micro_hex_center_xz(second);
    let across = (second - first).normalize_or_zero();
    if across == Vec2::ZERO {
        return;
    }
    let tangent = Vec2::new(-across.y, across.x);
    let midpoint = (first + second) * 0.5;
    let start = midpoint - tangent * (SQRT_3 * 0.5);
    let end = midpoint + tangent * (SQRT_3 * 0.5);
    let side = across * BOUNDARY_WIDTH * 0.5;
    let height = elevation_to_world_height(first_tile.elevation())
        .max(elevation_to_world_height(second_tile.elevation()))
        + offset.max(0.0);
    let Ok(base) = u32::try_from(data.positions.len()) else {
        return;
    };
    for point in [start - side, start + side, end + side, end - side] {
        data.positions.push([point.x, height, point.y]);
        data.normals.push([0.0, 1.0, 0.0]);
    }
    data.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{build_provisional_scenario, install_provisional_front_lines};

    fn state() -> ech_sim::GameState {
        build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn territorial_tints_derive_from_control_without_touching_terrain_materials() {
        let state = state();
        for faction in [FactionId::SideA, FactionId::SideB] {
            let controlled = state
                .control()
                .filter(|(_, control)| *control == TerritorialControl::Controlled(faction))
                .count();
            let GeneratedGeometry::NonEmpty(data) =
                territorial_overlay_geometry(&state, faction, 0.02)
            else {
                panic!("each provisional faction should have overlay geometry");
            };
            assert_eq!(data.positions.len(), controlled * 7);
        }
    }

    #[test]
    fn each_shared_control_edge_is_emitted_once_and_changes_with_control() {
        let mut state = state();
        let GeneratedGeometry::NonEmpty(before) = control_boundary_geometry(&state, 0.05) else {
            panic!("the provisional split should have a boundary");
        };
        let expected_before = [FactionId::SideA, FactionId::SideB]
            .into_iter()
            .flat_map(|faction| {
                state
                    .territorial_boundary(faction)
                    .edges()
                    .iter()
                    .filter_map(|edge| edge.physical_edge())
                    .collect::<Vec<_>>()
            })
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        assert_eq!(before.positions.len(), expected_before * 4);
        state
            .set_control(
                MicroHexCoord::new(1, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        let GeneratedGeometry::NonEmpty(after) = control_boundary_geometry(&state, 0.05) else {
            panic!("the changed split should retain a boundary");
        };
        assert_ne!(before, after);
    }

    #[test]
    fn demonstration_frontlines_are_deterministic_valid_and_opposing() {
        let mut first = state();
        let mut second = state();
        let first_ids = install_provisional_front_lines(&mut first).unwrap();
        let second_ids = install_provisional_front_lines(&mut second).unwrap();
        assert_eq!(first_ids, second_ids);
        assert_eq!(first.front_line_orders().count(), 2);
        assert_eq!(
            first
                .front_line_orders()
                .map(|order| order.edges().to_vec())
                .collect::<Vec<_>>(),
            second
                .front_line_orders()
                .map(|order| order.edges().to_vec())
                .collect::<Vec<_>>()
        );
    }
}
