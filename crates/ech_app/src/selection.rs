use bevy::{prelude::*, transform::TransformSystems, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::UnitId;

use crate::{
    picking::pick_visible_micro_hex,
    simulation::SimulationResource,
    terrain::{TerrainTile, elevation_to_world_height},
};

pub(crate) struct MapSelectionPlugin;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct SelectionResolved;

impl Plugin for MapSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapSelection>()
            .add_systems(Startup, setup_selection)
            .add_systems(
                PostUpdate,
                (
                    update_hovered_hex,
                    update_selected_hex.run_if(primary_click_requires_selection_change),
                    apply_selection_materials,
                    update_selection_readout,
                )
                    .chain()
                    .after(TransformSystems::Propagate)
                    .in_set(SelectionResolved),
            );
    }
}

/// Presentation state for the synthetic map pointer and current selection.
#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct MapSelection {
    hovered: Option<MicroHexCoord>,
    selected: Option<MicroHexCoord>,
    selected_unit: Option<UnitId>,
}

impl MapSelection {
    pub(crate) const fn selected_unit(self) -> Option<UnitId> {
        self.selected_unit
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TileHighlight {
    Base,
    Hovered,
    Selected,
}

fn apply_primary_click(selection: &mut MapSelection, simulation: &SimulationResource) {
    selection.selected = selection.hovered;
    selection.selected_unit = selection
        .hovered
        .and_then(|coord| simulation.state().occupant_at(coord));
}

fn apply_hover_result(selection: &mut MapSelection, hovered: Option<MicroHexCoord>) {
    selection.hovered = hovered;
}

fn tile_highlight(selection: MapSelection, coord: MicroHexCoord) -> TileHighlight {
    if selection.selected == Some(coord) {
        TileHighlight::Selected
    } else if selection.hovered == Some(coord) {
        TileHighlight::Hovered
    } else {
        TileHighlight::Base
    }
}

#[derive(Resource)]
struct SelectionMaterials {
    hovered: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

#[derive(Component)]
struct SelectionReadout;

fn setup_selection(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(SelectionMaterials {
        hovered: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.72, 0.12),
            unlit: true,
            ..default()
        }),
        selected: materials.add(StandardMaterial {
            base_color: Color::srgb(0.1, 0.82, 0.95),
            unlit: true,
            ..default()
        }),
    });

    commands.spawn((
        Name::new("Micro hex selection readout"),
        Text::new(selection_readout(None, None)),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            left: px(12),
            ..default()
        },
        SelectionReadout,
    ));
}

fn update_hovered_hex(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
) {
    let hovered = windows.single().ok().zip(cameras.single().ok()).and_then(
        |(window, (camera, camera_transform))| {
            let cursor = window.cursor_position()?;
            let ray = camera.viewport_to_world(camera_transform, cursor).ok()?;
            pick_visible_micro_hex(ray.origin, *ray.direction, &simulation)
        },
    );

    if selection.hovered != hovered {
        apply_hover_result(&mut selection, hovered);
    }
}

fn primary_click_requires_selection_change(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
) -> bool {
    let hovered_unit = selection
        .hovered
        .and_then(|coord| simulation.state().occupant_at(coord));
    mouse_buttons.just_pressed(MouseButton::Left)
        && (selection.selected != selection.hovered || selection.selected_unit != hovered_unit)
}

fn update_selected_hex(mut selection: ResMut<MapSelection>, simulation: Res<SimulationResource>) {
    apply_primary_click(&mut selection, &simulation);
}

fn apply_selection_materials(
    selection: Res<MapSelection>,
    selection_materials: Res<SelectionMaterials>,
    mut tiles: Query<(&TerrainTile, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !selection.is_changed() && !selection_materials.is_changed() {
        return;
    }

    for (tile, mut material) in &mut tiles {
        let desired = match tile_highlight(*selection, tile.coord()) {
            TileHighlight::Base => tile.base_material(),
            TileHighlight::Hovered => selection_materials.hovered.clone(),
            TileHighlight::Selected => selection_materials.selected.clone(),
        };
        if material.0 != desired {
            material.0 = desired;
        }
    }
}

fn update_selection_readout(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut readouts: Query<&mut Text, With<SelectionReadout>>,
) {
    if !selection.is_changed() {
        return;
    }
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    let elevation = selection
        .selected
        .and_then(|selected| simulation.tile(selected))
        .map(|tile| elevation_to_world_height(tile.elevation()));
    **text = selection_readout(selection.selected, elevation);
}

fn selection_readout(selected: Option<MicroHexCoord>, elevation: Option<f32>) -> String {
    match (selected, elevation) {
        (Some(coord), Some(elevation)) => format!(
            "Selected micro hex: q={}, r={}\nSynthetic elevation: {elevation:.2} world units",
            coord.q(),
            coord.r()
        ),
        _ => "Selected micro hex: none\nSynthetic elevation: --".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{FactionId, GameState, MovementPoints, Unit, UnitId};

    use crate::{simulation::SimulationResource, terrain::TerrainTile};

    use super::{
        MapSelection, SelectionMaterials, TileHighlight, apply_hover_result, apply_primary_click,
        apply_selection_materials, primary_click_requires_selection_change, selection_readout,
        tile_highlight, update_selected_hex,
    };

    #[derive(Default, Resource)]
    struct SelectionChangeCount(usize);

    fn count_selection_changes(
        selection: Res<MapSelection>,
        mut changes: ResMut<SelectionChangeCount>,
    ) {
        if selection.is_changed() {
            changes.0 += 1;
        }
    }

    fn simulation_with_unit(unit_coordinate: MicroHexCoord) -> SimulationResource {
        let mut map = MicroHexMap::new();
        for coordinate in [unit_coordinate, MicroHexCoord::new(2, -3)] {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(35),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        state
            .insert_unit(Unit::new(
                UnitId::new(1001),
                FactionId::SideA,
                "A-01",
                unit_coordinate,
                MovementPoints::new(6),
            ))
            .unwrap();
        SimulationResource::new(state)
    }

    #[test]
    fn click_selects_hovered_hex_persists_and_clears_outside() {
        let first = MicroHexCoord::new(-4, 7);
        let second = MicroHexCoord::new(2, -3);
        let simulation = simulation_with_unit(first);
        let mut selection = MapSelection {
            hovered: Some(first),
            selected: None,
            selected_unit: None,
        };

        apply_primary_click(&mut selection, &simulation);
        assert_eq!(selection.selected, Some(first));
        assert_eq!(selection.selected_unit, Some(UnitId::new(1001)));

        selection.hovered = Some(second);
        assert_eq!(selection.selected, Some(first));

        selection.hovered = None;
        apply_primary_click(&mut selection, &simulation);
        assert_eq!(selection.selected, None);
        assert_eq!(selection.selected_unit, None);
    }

    #[test]
    fn no_hit_clears_hover_without_corrupting_selection() {
        let selected = MicroHexCoord::new(-4, 7);
        let mut selection = MapSelection {
            hovered: Some(selected),
            selected: Some(selected),
            selected_unit: Some(UnitId::new(1001)),
        };

        apply_hover_result(&mut selection, None);

        assert_eq!(selection.hovered, None);
        assert_eq!(selection.selected, Some(selected));
        assert_eq!(selection.selected_unit, Some(UnitId::new(1001)));
    }

    #[test]
    fn click_selects_exactly_the_current_height_aware_hover_result() {
        let hovered = MicroHexCoord::new(-2, -5);
        let simulation = simulation_with_unit(hovered);
        let mut selection = MapSelection::default();

        apply_hover_result(&mut selection, Some(hovered));
        apply_primary_click(&mut selection, &simulation);

        assert_eq!(selection.hovered, Some(hovered));
        assert_eq!(selection.selected, selection.hovered);
        assert_eq!(selection.selected_unit, Some(UnitId::new(1001)));
    }

    #[test]
    fn clicking_an_occupied_hex_selects_the_authoritative_unit() {
        let occupied = MicroHexCoord::new(-4, 7);
        let simulation = simulation_with_unit(occupied);
        let mut selection = MapSelection {
            hovered: Some(occupied),
            ..default()
        };

        apply_primary_click(&mut selection, &simulation);

        assert_eq!(selection.selected, Some(occupied));
        assert_eq!(selection.selected_unit, Some(UnitId::new(1001)));
    }

    #[test]
    fn clicking_an_empty_hex_clears_unit_selection() {
        let occupied = MicroHexCoord::new(-4, 7);
        let empty = MicroHexCoord::new(2, -3);
        let simulation = simulation_with_unit(occupied);
        let mut selection = MapSelection {
            hovered: Some(empty),
            selected: Some(occupied),
            selected_unit: Some(UnitId::new(1001)),
        };

        apply_primary_click(&mut selection, &simulation);

        assert_eq!(selection.selected, Some(empty));
        assert_eq!(selection.selected_unit, None);
    }

    #[test]
    fn presentation_selection_does_not_mutate_authoritative_state() {
        let occupied = MicroHexCoord::new(-4, 7);
        let simulation = simulation_with_unit(occupied);
        let original_state = simulation.state().clone();
        let mut selection = MapSelection {
            hovered: Some(occupied),
            ..default()
        };

        apply_primary_click(&mut selection, &simulation);

        assert_eq!(simulation.state(), &original_state);
    }

    #[test]
    fn selection_only_changes_for_an_effective_primary_click() {
        let selected = MicroHexCoord::new(-4, 7);
        let next = MicroHexCoord::new(2, -3);
        let mut app = App::new();
        app.insert_resource(simulation_with_unit(MicroHexCoord::new(-4, 7)));
        app.insert_resource(MapSelection {
            hovered: Some(selected),
            selected: Some(selected),
            selected_unit: Some(UnitId::new(1001)),
        });
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.init_resource::<SelectionChangeCount>();
        app.add_systems(
            Update,
            (
                update_selected_hex.run_if(primary_click_requires_selection_change),
                count_selection_changes,
            )
                .chain(),
        );

        app.update();
        app.world_mut().resource_mut::<SelectionChangeCount>().0 = 0;
        app.world_mut().clear_trackers();
        app.update();
        assert_eq!(app.world().resource::<SelectionChangeCount>().0, 0);

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(app.world().resource::<SelectionChangeCount>().0, 0);

        app.world_mut().resource_mut::<MapSelection>().hovered = Some(next);
        {
            let mut mouse_buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            *mouse_buttons = ButtonInput::default();
            mouse_buttons.press(MouseButton::Left);
        }
        app.world_mut().clear_trackers();
        app.update();

        let selection = app.world().resource_ref::<MapSelection>();
        assert_eq!(selection.selected, Some(next));
        assert_eq!(app.world().resource::<SelectionChangeCount>().0, 1);
    }

    #[test]
    fn selected_highlight_wins_and_cleared_state_restores_base() {
        let selected = MicroHexCoord::new(-4, 7);
        let hovered = MicroHexCoord::new(2, -3);
        let unrelated = MicroHexCoord::new(0, 0);
        let selection = MapSelection {
            hovered: Some(selected),
            selected: Some(selected),
            selected_unit: None,
        };

        assert_eq!(tile_highlight(selection, selected), TileHighlight::Selected);

        let selection = MapSelection {
            hovered: Some(hovered),
            selected: Some(selected),
            selected_unit: None,
        };
        assert_eq!(tile_highlight(selection, selected), TileHighlight::Selected);
        assert_eq!(tile_highlight(selection, hovered), TileHighlight::Hovered);
        assert_eq!(tile_highlight(selection, unrelated), TileHighlight::Base);
        assert_eq!(
            tile_highlight(MapSelection::default(), selected),
            TileHighlight::Base
        );
    }

    #[test]
    fn material_system_prioritises_selection_and_restores_base_handle() {
        let coord = MicroHexCoord::new(-4, 7);
        let mut assets = Assets::<StandardMaterial>::default();
        let base = assets.add(StandardMaterial::default());
        let hovered = assets.add(StandardMaterial::default());
        let selected = assets.add(StandardMaterial::default());
        let mut app = App::new();
        app.insert_resource(MapSelection {
            hovered: Some(coord),
            selected: Some(coord),
            selected_unit: None,
        });
        app.insert_resource(SelectionMaterials {
            hovered: hovered.clone(),
            selected: selected.clone(),
        });
        let tile = app
            .world_mut()
            .spawn((
                TerrainTile::new(
                    ech_core::MicroHexTile::new(
                        coord,
                        ech_core::TerrainClass::Hills,
                        ech_core::Elevation::new(115),
                        true,
                    ),
                    base.clone(),
                ),
                MeshMaterial3d(base.clone()),
            ))
            .id();
        app.add_systems(Update, apply_selection_materials);

        app.update();
        assert_eq!(
            app.world()
                .entity(tile)
                .get::<MeshMaterial3d<StandardMaterial>>()
                .unwrap()
                .0,
            selected
        );

        *app.world_mut().resource_mut::<MapSelection>() = MapSelection::default();
        app.update();
        assert_eq!(
            app.world()
                .entity(tile)
                .get::<MeshMaterial3d<StandardMaterial>>()
                .unwrap()
                .0,
            base
        );
    }

    #[test]
    fn readout_reports_no_selection() {
        assert_eq!(
            selection_readout(None, None),
            "Selected micro hex: none\nSynthetic elevation: --"
        );
    }

    #[test]
    fn readout_reports_negative_axial_coordinate_and_elevation() {
        assert_eq!(
            selection_readout(Some(MicroHexCoord::new(-4, 7)), Some(1.15)),
            "Selected micro hex: q=-4, r=7\nSynthetic elevation: 1.15 world units"
        );
    }
}
