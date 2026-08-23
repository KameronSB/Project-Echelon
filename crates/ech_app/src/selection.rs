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
    if mouse_buttons.just_pressed(MouseButton::Left) {
        selection.selected = selection.hovered;
    }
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
        let desired = if selection.selected == Some(tile.coord()) {
            selection_materials.selected.clone()
        } else if selection.hovered == Some(tile.coord()) {
            selection_materials.hovered.clone()
        } else {
            tile.base_material()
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
    use ech_core::MicroHexCoord;

    use super::selection_readout;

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
