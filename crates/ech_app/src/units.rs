use bevy::prelude::*;
use ech_sim::{FactionId, GameState, Unit, UnitId};

use crate::{
    map_layout::micro_hex_center_xz,
    selection::{MapSelection, SelectionResolved},
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};

const UNIT_MARKER_WIDTH: f32 = 0.85;
const UNIT_MARKER_HEIGHT: f32 = 0.22;
const UNIT_MARKER_DEPTH: f32 = 0.65;
const UNIT_MARKER_CLEARANCE: f32 = 0.08;

pub(crate) struct UnitPresentationPlugin;

impl Plugin for UnitPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_unit_presentation)
            .add_systems(
                PostUpdate,
                (
                    sync_unit_markers,
                    apply_unit_highlighting,
                    update_selected_unit_readout,
                )
                    .chain()
                    .after(SelectionResolved),
            );
    }
}

/// Presentation reference to one authoritative unit.
///
/// Position, faction, and gameplay data remain in `ech_sim::GameState`.
#[derive(Clone, Copy, Debug, Component, Eq, PartialEq)]
struct UnitMarker(UnitId);

#[derive(Resource)]
struct UnitMaterials {
    side_a: Handle<StandardMaterial>,
    side_b: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

impl UnitMaterials {
    fn for_faction(&self, faction: FactionId) -> Handle<StandardMaterial> {
        match faction {
            FactionId::SideA => self.side_a.clone(),
            FactionId::SideB => self.side_b.clone(),
        }
    }
}

#[derive(Component)]
struct SelectedUnitReadout;

fn setup_unit_presentation(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    simulation: Res<SimulationResource>,
) {
    let marker_mesh = meshes.add(Cuboid::new(
        UNIT_MARKER_WIDTH,
        UNIT_MARKER_HEIGHT,
        UNIT_MARKER_DEPTH,
    ));
    let unit_materials = UnitMaterials {
        side_a: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.4, 0.92),
            unlit: true,
            ..default()
        }),
        side_b: materials.add(StandardMaterial {
            base_color: Color::srgb(0.88, 0.2, 0.16),
            unlit: true,
            ..default()
        }),
        selected: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.86, 0.12),
            unlit: true,
            ..default()
        }),
    };

    for unit in simulation.state().units() {
        let Some(position) = unit_world_position(unit, simulation.state()) else {
            error!(
                "authoritative unit {} has no matching map tile; marker was not spawned",
                unit.id()
            );
            continue;
        };
        commands.spawn((
            Name::new(format!("Provisional unit {}", unit.technical_label())),
            Mesh3d(marker_mesh.clone()),
            MeshMaterial3d(unit_materials.for_faction(unit.faction())),
            Transform::from_translation(position),
            UnitMarker(unit.id()),
        ));
    }

    commands.insert_resource(unit_materials);
    commands.spawn((
        Name::new("Selected unit readout"),
        Text::new(selected_unit_readout(None)),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(76),
            left: px(12),
            ..default()
        },
        SelectedUnitReadout,
    ));
}

fn unit_world_position(unit: &Unit, state: &GameState) -> Option<Vec3> {
    let tile = state.map().get(unit.position())?;
    let center = micro_hex_center_xz(unit.position());
    let top = elevation_to_world_height(tile.elevation());
    Some(Vec3::new(
        center.x,
        top + UNIT_MARKER_CLEARANCE + UNIT_MARKER_HEIGHT * 0.5,
        center.y,
    ))
}

/// Snaps each unit marker's transform to its authoritative position.
///
/// Movement changes the authoritative coordinate only when a route edge
/// completes; this system reads that coordinate and sets the marker's world
/// transform. Snapping (no interpolation) is deliberate for this milestone.
fn sync_unit_markers(
    simulation: Res<SimulationResource>,
    mut markers: Query<(&UnitMarker, &mut Transform)>,
) {
    if !simulation.is_changed() {
        return;
    }
    for (marker, mut transform) in &mut markers {
        let Some(unit) = simulation.unit(marker.0) else {
            continue;
        };
        if let Some(position) = unit_world_position(unit, simulation.state())
            && transform.translation != position
        {
            transform.translation = position;
        }
    }
}

fn apply_unit_highlighting(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    unit_materials: Res<UnitMaterials>,
    mut markers: Query<(&UnitMarker, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !selection.is_changed() && !unit_materials.is_changed() {
        return;
    }

    for (marker, mut material) in &mut markers {
        let desired = if selection.selected_unit() == Some(marker.0) {
            unit_materials.selected.clone()
        } else if let Some(unit) = simulation.unit(marker.0) {
            unit_materials.for_faction(unit.faction())
        } else {
            continue;
        };
        if material.0 != desired {
            material.0 = desired;
        }
    }
}

fn update_selected_unit_readout(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut readouts: Query<&mut Text, With<SelectedUnitReadout>>,
) {
    if !selection.is_changed() {
        return;
    }
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    let selected = selection.selected_unit().and_then(|id| simulation.unit(id));
    **text = selected_unit_readout(selected);
}

fn selected_unit_readout(unit: Option<&Unit>) -> String {
    let Some(unit) = unit else {
        return "Selected unit: none\nFaction: --\nMicro hex: --".to_owned();
    };
    let position = unit.position();
    format!(
        "Selected unit: {}\nFaction: {}\nMicro hex: q={}, r={}",
        unit.technical_label(),
        unit.faction(),
        position.q(),
        position.r()
    )
}

#[cfg(test)]
mod tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{FactionId, GameState, MovementProfile, Unit, UnitId};

    use super::{
        UNIT_MARKER_CLEARANCE, UNIT_MARKER_HEIGHT, selected_unit_readout, unit_world_position,
    };
    use crate::{map_layout::micro_hex_center_xz, terrain::elevation_to_world_height};

    fn state_and_unit(elevation: Elevation) -> (GameState, Unit) {
        let coordinate = MicroHexCoord::new(-4, 7);
        let mut map = MicroHexMap::new();
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Hills,
            elevation,
            true,
        ))
        .unwrap();
        let unit = Unit::new(
            UnitId::new(1001),
            FactionId::SideA,
            "A-01",
            coordinate,
            MovementProfile::ProvisionalGround,
        );
        let mut state = GameState::new(map);
        state.insert_unit(unit.clone()).unwrap();
        (state, unit)
    }

    #[test]
    fn unit_presentation_height_includes_authoritative_terrain_elevation() {
        let elevation = Elevation::new(115);
        let (state, unit) = state_and_unit(elevation);

        let position = unit_world_position(&unit, &state).unwrap();
        let center = micro_hex_center_xz(unit.position());

        assert_eq!(position.x, center.x);
        assert_eq!(position.z, center.y);
        assert_eq!(
            position.y,
            elevation_to_world_height(elevation) + UNIT_MARKER_CLEARANCE + UNIT_MARKER_HEIGHT * 0.5
        );
    }

    #[test]
    fn selected_unit_readout_contains_only_current_authoritative_fields() {
        let (_, unit) = state_and_unit(Elevation::new(35));

        assert_eq!(
            selected_unit_readout(Some(&unit)),
            "Selected unit: A-01\nFaction: A\nMicro hex: q=-4, r=7"
        );
        assert_eq!(
            selected_unit_readout(None),
            "Selected unit: none\nFaction: --\nMicro hex: --"
        );
    }
}
