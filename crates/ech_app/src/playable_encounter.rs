//! Encounter-only objective presentation; all decisions and timers live in ech_sim.
use bevy::prelude::*;

use crate::{session::SessionAppExt, simulation::SimulationResource};

pub(crate) struct PlayableEncounterPlugin;

#[derive(Component)]
struct ObjectiveLabel(Vec3);

impl Plugin for PlayableEncounterPlugin {
    fn build(&self, app: &mut App) {
        app.add_session_systems(Startup, setup_objective_marker);
        app.add_session_systems(
            PostUpdate,
            project_objective_label
                .after(bevy::camera::CameraUpdateSystems)
                .before(bevy::ui::UiSystems::Layout),
        );
        if let Some(directory) = std::env::var_os("ECH_PLAYABLE_ENCOUNTER_CAPTURE") {
            crate::playable_encounter_probe::install(app, directory.into());
        }
    }
}

/// One static six-sided ring created with the session, independent of ownership or view.
fn setup_objective_marker(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    font: Res<crate::oob_panel::BrowserFont>,
    named: Option<Res<crate::session::V3PlayablePresentation>>,
) {
    let Some(encounter) = simulation.state().playable_encounter() else {
        return;
    };
    let objective = encounter.rules.objective;
    let Some(tile) = simulation.tile(objective) else {
        return;
    };
    let center = crate::map_layout::micro_hex_center_xz(objective);
    let height = crate::terrain::elevation_to_world_height(tile.elevation()) + 0.11;
    let mesh = meshes.add(Cuboid::new(0.91, 0.035, 0.075));
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.8, 0.05),
        unlit: true,
        ..default()
    });
    commands.spawn((
        ObjectiveLabel(Vec3::new(center.x, height, center.y)),
        Text::new(
            named
                .as_deref()
                .and_then(|cache| cache.0.as_ref())
                .map_or_else(
                    || "OBJECTIVE".to_owned(),
                    |binding| format!("{} · ({}, {})", binding.name, objective.q(), objective.r()),
                ),
        ),
        TextFont {
            font: font.0.clone().into(),
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.85, 0.1)),
        BackgroundColor(Color::srgba(0.035, 0.045, 0.055, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(5), px(2)),
            ..default()
        },
        GlobalZIndex(7),
        bevy::ui::FocusPolicy::Pass,
    ));
    for side in 0..6 {
        let angle = (side as f32 + 0.5) * std::f32::consts::TAU / 6.0;
        let offset = Vec2::new(angle.cos(), angle.sin()) * (0.91 * 3.0_f32.sqrt() / 2.0);
        commands.spawn((
            Name::new("Encounter objective - gold ring"),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(center.x + offset.x, height, center.y + offset.y)
                .with_rotation(Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2)),
        ));
    }
}

fn project_objective_label(
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    scale: Res<UiScale>,
    mut labels: Query<(&ObjectiveLabel, &mut Node, &mut Visibility)>,
) {
    let Ok((camera, transform)) = cameras.single() else {
        return;
    };
    for (label, mut node, mut visibility) in &mut labels {
        if let Ok(point) = camera.world_to_viewport(transform, label.0) {
            let point = point / scale.0;
            node.left = px(point.x - 50.0);
            node.top = px(point.y - 52.0);
            *visibility = Visibility::Visible;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}
