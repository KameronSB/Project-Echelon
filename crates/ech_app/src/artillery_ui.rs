//! Read-only physical range of the one selected, player-controlled artillery Battalion.
use crate::{
    combat::CombatVisibilityPolicy,
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz},
    operational_ui::FormationSelection,
    selection::{MapSelection, SelectionResolved},
    session::SessionAppExt,
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};
use bevy::{camera::visibility::VisibilitySystems, prelude::*};
use ech_core::{MicroHexCoord, MicroHexMap};
use ech_sim::{ArtilleryDefinition, UnitId};
use std::collections::BTreeSet;

pub(crate) struct ArtilleryUiPlugin;

impl Plugin for ArtilleryUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<RangeLayer>()
            .add_session_systems(
                PostUpdate,
                update_range
                    .after(SelectionResolved)
                    .before(bevy::asset::AssetEventSystems)
                    .before(VisibilitySystems::VisibilityPropagate)
                    .before(VisibilitySystems::CalculateBounds),
            );
    }
}

/// Explicit country sessions cannot use allied selection as authority.
pub(crate) fn controlled_guns(
    sim: &SimulationResource,
    id: UnitId,
) -> Option<&'static ArtilleryDefinition> {
    let unit = sim.unit(id)?;
    let definition = unit.battalion_type()?.artillery()?;
    (unit.is_on_map()
        && sim.can_command_faction(unit.faction())
        && (!sim.state().uses_explicit_countries() || sim.can_inspect_unit_personnel(id)))
    .then_some(definition)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RangeKey {
    id: UnitId,
    origin: MicroHexCoord,
    metres: u32,
}

#[derive(Component)]
struct RangeOverlay;

#[derive(Resource, Default)]
struct RangeLayer {
    key: Option<RangeKey>,
    managed: ManagedMeshLayer,
}

#[allow(clippy::too_many_arguments)]
fn update_range(
    mut commands: Commands,
    selection: Res<MapSelection>,
    formations: Res<FormationSelection>,
    simulation: Res<SimulationResource>,
    visibility: Res<CombatVisibilityPolicy>,
    mut layer: ResMut<RangeLayer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut overlays: Query<&mut Visibility, With<RangeOverlay>>,
) {
    let key = selection
        .single_selected_unit()
        .filter(|_| formations.is_empty())
        .and_then(|id| {
            let unit = simulation.unit(id)?;
            let definition = controlled_guns(&simulation, id)?;
            visibility.permits(unit.faction()).then_some(RangeKey {
                id,
                origin: unit.position(),
                metres: definition.range_metres,
            })
        });
    if key == layer.key {
        return;
    }
    layer.key = key;
    let map = simulation.state().map();
    let geometry = key.map_or(GeneratedGeometry::Empty, |key| {
        outline(map, map.cells_within_metres(key.origin, key.metres))
    });
    match layer.managed.apply(geometry, &mut meshes) {
        ManagedMeshChange::Spawn(mesh) => {
            let material = materials.add(StandardMaterial {
                base_color: Color::srgb_u8(255, 191, 64),
                unlit: true,
                cull_mode: None,
                ..default()
            });
            let entity = commands
                .spawn((
                    Name::new("Selected artillery range"),
                    RangeOverlay,
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    bevy::light::NotShadowCaster,
                    Transform::IDENTITY,
                    Visibility::Visible,
                ))
                .id();
            layer.managed.set_entity(entity);
        }
        ManagedMeshChange::Hide(entity) => {
            if let Ok(mut visible) = overlays.get_mut(entity) {
                *visible = Visibility::Hidden;
            }
        }
        ManagedMeshChange::Show(entity) => {
            if let Ok(mut visible) = overlays.get_mut(entity) {
                *visible = Visibility::Visible;
            }
        }
        ManagedMeshChange::None => {}
    }
}

/// Draw only the perimeter of returned cells. World coordinates never determine reach.
fn outline(map: &MicroHexMap, coords: Vec<MicroHexCoord>) -> GeneratedGeometry {
    let cells = coords.into_iter().collect::<BTreeSet<_>>();
    let mut mesh = MeshData::default();
    for &coord in &cells {
        let Some(tile) = map.get(coord) else {
            return GeneratedGeometry::Empty;
        };
        let centre = micro_hex_center_xz(coord);
        let y = elevation_to_world_height(tile.elevation()) + 0.09;
        // Axial neighbour order, starting at (+1, 0). Keep the band inside its own tile.
        let corners = [
            Vec2::X,
            Vec2::new(0.5, -SQRT_3 * 0.5),
            Vec2::new(-0.5, -SQRT_3 * 0.5),
            Vec2::NEG_X,
            Vec2::new(-0.5, SQRT_3 * 0.5),
            Vec2::new(0.5, SQRT_3 * 0.5),
            Vec2::X,
        ];
        let neighbours = coord.checked_neighbours();
        for (i, edge) in corners.windows(2).enumerate() {
            if neighbours
                .as_ref()
                .and_then(|n| n.get(i))
                .is_some_and(|n| cells.contains(n))
            {
                continue;
            }
            let Ok(base) = u32::try_from(mesh.positions.len()) else {
                return GeneratedGeometry::Empty;
            };
            let [a, b] = edge else {
                return GeneratedGeometry::Empty;
            };
            for point in [*a * 0.98, *b * 0.98, *b * 0.87, *a * 0.87] {
                let pos = centre + point * HEX_SIDE;
                mesh.positions.push([pos.x, y, pos.y]);
                mesh.normals.push([0., 1., 0.]);
            }
            mesh.indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    GeneratedGeometry::from_mesh_data(mesh)
}

#[cfg(test)]
pub(crate) fn fixture() -> ech_sim::GameState {
    use ech_sim::{BattalionType::*, FactionId::*, GameState, Unit};
    let mut state = GameState::new(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    );
    for (id, q, side, kind) in [
        (1, -3, SideA, LightArtillery),
        (2, -2, SideA, MediumArtillery),
        (3, 1, SideB, HeavyArtillery),
        (4, 2, SideB, SuperHeavyArtillery),
        (5, -1, SideA, Infantry),
    ] {
        state
            .insert_unit(Unit::new_battalion(
                UnitId::new(id),
                side,
                "Test",
                MicroHexCoord::new(q, 0),
                kind,
            ))
            .unwrap();
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_sim::FactionId;

    #[test]
    fn artillery_range_excludes_shared_edges_and_uses_one_mesh_until_selection_changes() {
        let state = fixture();
        let c = MicroHexCoord::new(-3, 0);
        let adjacent = MicroHexCoord::new(-2, 0);
        let GeneratedGeometry::NonEmpty(mesh) = outline(state.map(), vec![c, adjacent]) else {
            panic!("expected adjacent cells to have a perimeter")
        };
        assert_eq!(mesh.positions.len(), 10 * 4);
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(
            state.clone(),
            FactionId::SideA,
        ))
        .init_resource::<MapSelection>()
        .init_resource::<FormationSelection>()
        .init_resource::<CombatVisibilityPolicy>()
        .init_resource::<RangeLayer>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update, update_range);
        let select = |app: &mut App, id, side, additive| {
            app.world_mut().resource_mut::<MapSelection>().select_unit(
                UnitId::new(id),
                side,
                additive,
            );
            app.update();
        };
        let key = |app: &App| app.world().resource::<RangeLayer>().key;
        app.update();
        assert_eq!(key(&app), None);
        select(&mut app, 1, FactionId::SideA, false);
        let layer = app.world().resource::<RangeLayer>();
        let entity = layer.managed.entity().unwrap();
        let handle = layer.managed.mesh().unwrap().id();
        assert_eq!(key(&app).unwrap().origin, c);
        app.update();
        assert!(!app.world().is_resource_changed::<RangeLayer>());
        select(&mut app, 2, FactionId::SideA, true);
        assert_eq!(key(&app), None);
        assert_eq!(
            *app.world().get::<Visibility>(entity).unwrap(),
            Visibility::Hidden
        );
        select(&mut app, 2, FactionId::SideA, false);
        assert_eq!(key(&app).unwrap().origin, adjacent);
        assert_eq!(
            app.world()
                .resource::<RangeLayer>()
                .managed
                .mesh()
                .unwrap()
                .id(),
            handle
        );
        assert_eq!(
            *app.world().get::<Visibility>(entity).unwrap(),
            Visibility::Visible
        );
        app.insert_resource(CombatVisibilityPolicy::for_factions(false, true));
        app.update();
        assert_eq!(key(&app), None);
        app.insert_resource(CombatVisibilityPolicy::default());
        select(&mut app, 3, FactionId::SideB, false);
        assert_eq!(key(&app), None);
        select(&mut app, 5, FactionId::SideA, false);
        assert_eq!(key(&app), None);
        assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    }
}
