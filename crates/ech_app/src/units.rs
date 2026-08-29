use bevy::prelude::*;
use ech_sim::{FactionId, GameState, Unit, UnitId, UnitRole};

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
const COUNTER_MARKING_RAISE: f32 = 0.02;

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CounterMarking {
    InfantryCross,
    HeadquartersLabel,
}

#[derive(Component)]
struct InfantryCounterMark;

#[derive(Component)]
struct HeadquartersCounterMark;

#[derive(Resource)]
struct UnitMaterials {
    side_a: Handle<StandardMaterial>,
    side_b: Handle<StandardMaterial>,
    side_a_hq: Handle<StandardMaterial>,
    side_b_hq: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

impl UnitMaterials {
    fn for_unit(&self, faction: FactionId, role: UnitRole) -> Handle<StandardMaterial> {
        match (faction, role) {
            (FactionId::SideA, UnitRole::Battalion) => self.side_a.clone(),
            (FactionId::SideB, UnitRole::Battalion) => self.side_b.clone(),
            (FactionId::SideA, UnitRole::Headquarters) => self.side_a_hq.clone(),
            (FactionId::SideB, UnitRole::Headquarters) => self.side_b_hq.clone(),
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
    let hq_mesh = meshes.add(Cuboid::new(0.68, 0.34, 0.68));
    let infantry_line_mesh = meshes.add(Cuboid::new(0.78, 0.025, 0.045));
    let marking_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.96, 0.9),
        unlit: true,
        ..default()
    });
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
        side_a_hq: materials.add(StandardMaterial {
            base_color: Color::srgb(0.35, 0.72, 1.0),
            unlit: true,
            ..default()
        }),
        side_b_hq: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.48, 0.35),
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
        let marking = match unit.role() {
            UnitRole::Battalion => CounterMarking::InfantryCross,
            UnitRole::Headquarters => CounterMarking::HeadquartersLabel,
        };
        let mut marker = commands.spawn((
            Name::new(format!("Provisional unit {}", unit.technical_label())),
            Mesh3d(if unit.role() == UnitRole::Headquarters {
                hq_mesh.clone()
            } else {
                marker_mesh.clone()
            }),
            MeshMaterial3d(unit_materials.for_unit(unit.faction(), unit.role())),
            Transform::from_translation(position),
            UnitMarker(unit.id()),
        ));
        marker.with_children(|parent| match marking {
            CounterMarking::InfantryCross => {
                let angle = (UNIT_MARKER_DEPTH / UNIT_MARKER_WIDTH).atan();
                for rotation in [angle, -angle] {
                    parent.spawn((
                        Name::new("Provisional infantry counter marking"),
                        Mesh3d(infantry_line_mesh.clone()),
                        MeshMaterial3d(marking_material.clone()),
                        Transform::from_xyz(
                            0.0,
                            UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE,
                            0.0,
                        )
                        .with_rotation(Quat::from_rotation_y(rotation)),
                        InfantryCounterMark,
                    ));
                }
            }
            CounterMarking::HeadquartersLabel => {
                parent.spawn((
                    Name::new("Provisional headquarters counter marking"),
                    Text2d::new("HQ"),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    Transform::from_xyz(0.0, 0.19, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                        .with_scale(Vec3::splat(0.025)),
                    HeadquartersCounterMark,
                ));
            }
        });
    }

    commands.insert_resource(unit_materials);
    commands.spawn((
        Name::new("Selected unit readout"),
        Text::new(selected_unit_readout(None, 0, None)),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(54),
            left: px(404),
            ..default()
        },
        crate::operational_ui::DevelopmentReadout,
        Visibility::Hidden,
        SelectedUnitReadout,
    ));
}

pub(crate) fn unit_world_position(unit: &Unit, state: &GameState) -> Option<Vec3> {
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
        let desired = if selection.units().contains(marker.0) {
            unit_materials.selected.clone()
        } else if let Some(unit) = simulation.unit(marker.0) {
            unit_materials.for_unit(unit.faction(), unit.role())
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
    **text = selected_unit_readout(
        selected,
        selection.units().len(),
        selection.units().faction(),
    );
}

fn selected_unit_readout(
    unit: Option<&Unit>,
    count: usize,
    selection_faction: Option<FactionId>,
) -> String {
    let Some(unit) = unit else {
        return "Selected unit: none\nFaction: --\nMicro hex: --".to_owned();
    };
    let position = unit.position();
    format!(
        "Selected unit: {}\nSelected count: {count}\nFaction: {}\nMicro hex: q={}, r={}",
        unit.technical_label(),
        selection_faction.unwrap_or(unit.faction()),
        position.q(),
        position.r()
    )
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{
        FactionId, GameState, MovementProfile, Unit, UnitId, build_provisional_scenario,
    };

    use super::{
        UNIT_MARKER_CLEARANCE, UNIT_MARKER_HEIGHT, selected_unit_readout, unit_world_position,
    };
    use crate::{map_layout::micro_hex_center_xz, terrain::elevation_to_world_height};
    use crate::{selection::MapSelection, simulation::SimulationResource};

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
            selected_unit_readout(Some(&unit), 1, Some(FactionId::SideA)),
            "Selected unit: A-01\nSelected count: 1\nFaction: A\nMicro hex: q=-4, r=7"
        );
        assert_eq!(
            selected_unit_readout(None, 0, None),
            "Selected unit: none\nFaction: --\nMicro hex: --"
        );
    }

    #[test]
    fn non_spatial_formations_do_not_create_bevy_entities() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let formation_count = state.oob().formations().count();
        let unit_count = state.units().len();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.update();
        let marker_count = app
            .world_mut()
            .query::<&super::UnitMarker>()
            .iter(app.world())
            .count();
        assert_eq!(marker_count, unit_count);
        assert!(formation_count > marker_count);
    }

    #[test]
    fn provisional_counters_use_role_driven_markings() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let battalions = state
            .units()
            .filter(|unit| unit.role() == ech_sim::UnitRole::Battalion)
            .count();
        let headquarters = state
            .units()
            .filter(|unit| unit.role() == ech_sim::UnitRole::Headquarters)
            .count();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.update();

        let crossed_lines = app
            .world_mut()
            .query::<&super::InfantryCounterMark>()
            .iter(app.world())
            .count();
        let hq_labels = app
            .world_mut()
            .query::<(&super::HeadquartersCounterMark, &Text2d)>()
            .iter(app.world())
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(crossed_lines, battalions * 2);
        assert_eq!(hq_labels, vec!["HQ"; headquarters]);
    }

    #[test]
    fn unit_highlighting_is_idle_until_selection_changes() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(MapSelection::default());
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(Update, super::apply_unit_highlighting);
        app.update();
        app.world_mut().clear_trackers();
        app.update();
        let unchanged = app
            .world_mut()
            .query_filtered::<Entity, Changed<MeshMaterial3d<StandardMaterial>>>()
            .iter(app.world())
            .count();
        assert_eq!(unchanged, 0);

        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        app.update();
        let selected_material = app
            .world()
            .resource::<super::UnitMaterials>()
            .selected
            .clone();
        let selected_marker_material = app
            .world_mut()
            .query::<(&super::UnitMarker, &MeshMaterial3d<StandardMaterial>)>()
            .iter(app.world())
            .find_map(|(marker, material)| {
                (marker.0 == UnitId::new(1001)).then_some(material.0.clone())
            })
            .unwrap();
        assert_eq!(selected_marker_material, selected_material);
    }
}
