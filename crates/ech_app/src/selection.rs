use bevy::{prelude::*, transform::TransformSystems, window::PrimaryWindow};
use ech_core::MicroHexCoord;

use crate::{map_layout::micro_hex_at_world_xz, terrain::TerrainTile};

const MAP_PLANE_Y: f32 = 0.0;

pub(crate) struct MapSelectionPlugin;

impl Plugin for MapSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapSelection>()
            .add_systems(Startup, setup_selection)
            .add_systems(
                PostUpdate,
                (
                    update_hovered_hex,
                    update_selected_hex,
                    apply_selection_materials,
                    update_selection_readout,
                )
                    .chain()
                    .after(TransformSystems::Propagate),
            );
    }
}

/// Presentation state for the synthetic map pointer and current selection.
#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct MapSelection {
    hovered: Option<MicroHexCoord>,
    selected: Option<MicroHexCoord>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TileHighlight {
    Base,
    Hovered,
    Selected,
}

fn apply_primary_click(selection: &mut MapSelection, just_pressed: bool) {
    if just_pressed {
        selection.selected = selection.hovered;
    }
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
    mut selection: ResMut<MapSelection>,
) {
    let hovered = windows.single().ok().zip(cameras.single().ok()).and_then(
        |(window, (camera, camera_transform))| {
            let cursor = window.cursor_position()?;
            let ray = camera.viewport_to_world(camera_transform, cursor).ok()?;
            let point = ray.plane_intersection_point(
                Vec3::new(0.0, MAP_PLANE_Y, 0.0),
                InfinitePlane3d::new(Vec3::Y),
            )?;
            micro_hex_at_world_xz(point.xz())
        },
    );

    if selection.hovered != hovered {
        selection.hovered = hovered;
    }
}

fn update_selected_hex(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut selection: ResMut<MapSelection>,
) {
    apply_primary_click(
        &mut selection,
        mouse_buttons.just_pressed(MouseButton::Left),
    );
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
    tiles: Query<&TerrainTile>,
    mut readouts: Query<&mut Text, With<SelectionReadout>>,
) {
    if !selection.is_changed() {
        return;
    }
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    let elevation = selection.selected.and_then(|selected| {
        tiles
            .iter()
            .find(|tile| tile.coord() == selected)
            .map(TerrainTile::elevation)
    });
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
    use ech_core::MicroHexCoord;

    use crate::terrain::TerrainTile;

    use super::{
        MapSelection, SelectionMaterials, TileHighlight, apply_primary_click,
        apply_selection_materials, selection_readout, tile_highlight,
    };

    #[test]
    fn click_selects_hovered_hex_persists_and_clears_outside() {
        let first = MicroHexCoord::new(-4, 7);
        let second = MicroHexCoord::new(2, -3);
        let mut selection = MapSelection {
            hovered: Some(first),
            selected: None,
        };

        apply_primary_click(&mut selection, true);
        assert_eq!(selection.selected, Some(first));

        selection.hovered = Some(second);
        apply_primary_click(&mut selection, false);
        assert_eq!(selection.selected, Some(first));

        selection.hovered = None;
        apply_primary_click(&mut selection, true);
        assert_eq!(selection.selected, None);
    }

    #[test]
    fn selected_highlight_wins_and_cleared_state_restores_base() {
        let selected = MicroHexCoord::new(-4, 7);
        let hovered = MicroHexCoord::new(2, -3);
        let unrelated = MicroHexCoord::new(0, 0);
        let selection = MapSelection {
            hovered: Some(selected),
            selected: Some(selected),
        };

        assert_eq!(tile_highlight(selection, selected), TileHighlight::Selected);

        let selection = MapSelection {
            hovered: Some(hovered),
            selected: Some(selected),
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
        });
        app.insert_resource(SelectionMaterials {
            hovered: hovered.clone(),
            selected: selected.clone(),
        });
        let tile = app
            .world_mut()
            .spawn((
                TerrainTile::new(coord, 1.15, base.clone()),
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
