//! Opt-in native V3 registration audit. It only changes client presentation.
use crate::ui_button::UiInteraction as Interaction;
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_core::MicroHexCoord;

use crate::{session::SessionAppExt, simulation::SimulationResource};

#[derive(Resource)]
struct Capture {
    phase: String,
    frame: u32,
    baseline: Option<ech_sim::GameState>,
    ordinary: Option<Transform>,
    override_transform: Option<Transform>,
    target: Vec3,
    controls: Vec<(String, MicroHexCoord, Vec3)>,
    click: Option<(Vec2, MicroHexCoord)>,
    release_click: bool,
    completed_clicks: usize,
    completed_screenshots: usize,
}

#[derive(Component)]
struct AnchorMarker(Vec3);

pub(crate) struct GeographicProbePlugin;

impl Plugin for GeographicProbePlugin {
    fn build(&self, app: &mut App) {
        let Ok(phase) = std::env::var("ECH_GEOGRAPHIC_CAPTURE") else {
            return;
        };
        assert!(matches!(phase.as_str(), "before" | "after"));
        assert!(std::env::args().any(|arg| arg == "--scenario=italy-v3"));
        assert!(std::env::var_os("ECH_OVERVIEW_CAPTURE").is_none());
        assert!(std::env::var_os("ECH_SCENARIO_PROBE").is_none());
        app.insert_resource(bevy::winit::WinitSettings::continuous())
            .insert_resource(Capture {
                phase,
                frame: 0,
                baseline: None,
                ordinary: None,
                override_transform: None,
                target: Vec3::ZERO,
                controls: Vec::new(),
                click: None,
                release_click: false,
                completed_clicks: 0,
                completed_screenshots: 0,
            })
            .add_systems(
                PreUpdate,
                isolate_and_click
                    .after(bevy::input::InputSystems)
                    .after(bevy::ui::UiSystems::Focus)
                    .before(crate::ui_theme::route_ui_input),
            )
            .add_session_systems(
                PostUpdate,
                apply_view.before(bevy::transform::TransformSystems::Propagate),
            )
            .add_session_systems(
                PostUpdate,
                project_markers
                    .after(bevy::camera::CameraUpdateSystems)
                    .after(bevy::transform::TransformSystems::Propagate)
                    .before(bevy::ui::UiSystems::Layout),
            )
            .add_session_systems(Last, capture);
    }
}

fn isolate_and_click(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    for mut interaction in world.query::<&mut Interaction>().iter_mut(world) {
        if *interaction == Interaction::Pressed {
            *interaction = Interaction::None;
        }
    }
    let click = world.resource::<Capture>().click;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.set_cursor_position(click.map(|(point, _)| point));
    }
    if click.is_some() {
        let release = world.resource::<Capture>().release_click;
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        if release {
            mouse.clear_just_pressed(MouseButton::Left);
            mouse.release(MouseButton::Left);
        }
    }
}

fn apply_view(capture: Res<Capture>, mut cameras: Query<&mut Transform, With<Camera3d>>) {
    if let Some(transform) = capture.override_transform {
        for mut camera in &mut cameras {
            *camera = transform;
        }
    }
}

fn project_markers(
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    scale: Res<bevy::ui::UiScale>,
    mut markers: Query<(&AnchorMarker, &mut Node, &mut Visibility)>,
) {
    let Ok((camera, transform)) = cameras.single() else {
        return;
    };
    for (marker, mut node, mut visibility) in &mut markers {
        if let Ok(point) = camera.world_to_viewport(transform, marker.0) {
            node.left = px(point.x / scale.0 - 5.0);
            node.top = px(point.y / scale.0 - 12.0);
            *visibility = Visibility::Visible;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}

/// These axes come from the imported row/column mapping, not the camera.
/// Row +2 is geographic north. Column +1 is geographic east.
fn geographic_axes() -> (Vec3, Vec3) {
    let origin = crate::map_layout::micro_hex_center_xz(MicroHexCoord::new(0, 0));
    let north = crate::map_layout::micro_hex_center_xz(MicroHexCoord::new(2, -1)) - origin;
    let east = crate::map_layout::micro_hex_center_xz(MicroHexCoord::new(0, -1)) - origin;
    (
        Vec3::new(north.x, 0.0, north.y).normalize(),
        Vec3::new(east.x, 0.0, east.y).normalize(),
    )
}

fn marker(world: &mut World, anchor: Vec3, text: &str, color: Color) {
    world.spawn((
        AnchorMarker(anchor),
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(20.0),
            ..default()
        },
        TextColor(color),
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        GlobalZIndex(30),
        bevy::ui::FocusPolicy::Pass,
    ));
}

fn initialize(world: &mut World) {
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    let baseline = world.resource::<SimulationResource>().state().clone();
    let terrain = world
        .resource::<crate::session::ImportedTerrain>()
        .0
        .as_ref()
        .expect("geographic probe requires loaded V3 terrain");
    assert_eq!(terrain.metadata["candidate"]["scenario_version"], 3);
    let controls = crate::geographic_labels::diagnostic_control_anchors(world)
        .into_iter()
        .filter(|(name, _, _)| {
            matches!(
                name.as_str(),
                "Turin"
                    | "Torino"
                    | "Milan"
                    | "Milano"
                    | "Bergamo"
                    | "Brescia"
                    | "Verona"
                    | "Novara"
                    | "Pavia"
                    | "Como"
                    | "Lake Garda"
                    | "Lake Como"
                    | "Lake Maggiore"
                    | "Garda"
                    | "Lago di Garda"
                    | "Lago di Como"
                    | "Lago Maggiore"
            )
        })
        .collect::<Vec<_>>();
    let target = controls
        .iter()
        .find(|(name, _, _)| matches!(name.as_str(), "Milan" | "Milano"))
        .expect("Milan control place")
        .2;
    for (_, coord, point) in &controls {
        marker(world, *point, "+", Color::srgb(1.0, 0.2, 0.8));
        let center = crate::map_layout::micro_hex_center_xz(*coord);
        marker(
            world,
            Vec3::new(center.x, point.y, center.y),
            ".",
            Color::WHITE,
        );
    }
    let (north, east) = geographic_axes();
    for (axis, letter, color) in [
        (north, "N", Color::srgb(1.0, 0.9, 0.2)),
        (east, "E", Color::srgb(0.2, 1.0, 1.0)),
    ] {
        for step in 1..=8 {
            marker(world, target + axis * step as f32, ".", color);
        }
        marker(world, target + axis * 9.0, letter, color);
    }
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.resolution.set(1920.0, 1080.0);
    }
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(target);
    zoom(world, 1.25);
    let mut capture = world.resource_mut::<Capture>();
    capture.baseline = Some(baseline);
    capture.controls = controls;
    capture.target = target;
}

fn zoom(world: &mut World, scale: f32) {
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale = scale;
        }
    }
}

fn capture_view(world: &mut World, name: &str) {
    let labels = crate::geographic_labels::diagnostic_snapshot(world);
    let capture = world.resource::<Capture>();
    let directory = std::path::Path::new("map-generation/output/northern-italy-v3/registration")
        .join(&capture.phase);
    std::fs::create_dir_all(&directory).expect("geographic audit directory");
    let target = capture.target;
    let controls = capture.controls.clone();
    let mut cameras = world.query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>();
    let (camera, transform) = cameras.single(world).expect("probe camera");
    let (north, east) = geographic_axes();
    let origin = camera
        .world_to_viewport(transform, target)
        .expect("target projects");
    let north_screen = camera
        .world_to_viewport(transform, target + north)
        .expect("north projects")
        - origin;
    let east_screen = camera
        .world_to_viewport(transform, target + east)
        .expect("east projects")
        - origin;
    let matrix = transform.to_matrix().to_cols_array();
    let mut picks = Vec::new();
    for (place, coord, anchor) in controls {
        let Ok(screen) = camera.world_to_viewport(transform, anchor) else {
            continue;
        };
        let ray = camera
            .viewport_to_world(transform, screen)
            .expect("control ray");
        let picked = crate::picking::pick_visible_micro_hex(
            ray.origin,
            *ray.direction,
            world.resource::<SimulationResource>(),
        );
        assert_eq!(
            picked,
            Some(coord),
            "{name}: displayed {place} anchor must pick its cell"
        );
        let center = crate::map_layout::micro_hex_center_xz(coord);
        let cell_world = Vec3::new(center.x, anchor.y, center.y);
        let cell_screen = camera
            .world_to_viewport(transform, cell_world)
            .expect("cell centre projects");
        picks.push(format!(
            "{{\"name\":\"{place}\",\"coord\":[{},{}],\"screen\":[{},{}],\"anchor_world\":{:?},\"cell_center_world\":{:?},\"cell_center_screen\":[{},{}],\"picked\":[{},{}]}}",
            coord.q(),
            coord.r(),
            screen.x,
            screen.y,
            anchor.to_array(),
            cell_world.to_array(),
            cell_screen.x,
            cell_screen.y,
            coord.q(),
            coord.r()
        ));
    }
    let document = format!(
        "{{\"view\":\"{name}\",\"camera_matrix\":{matrix:?},\"north_screen_delta\":[{},{}],\"east_screen_delta\":[{},{}],\"picking\":[{}],\"labels\":{labels}}}",
        north_screen.x,
        north_screen.y,
        east_screen.x,
        east_screen.y,
        picks.join(",")
    );
    std::fs::write(directory.join(format!("{name}.json")), document)
        .expect("write geographic audit");
    let path = directory.join(format!("{name}.ppm"));
    world.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut capture: ResMut<Capture>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("geographic screenshot")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            std::fs::write(&path, bytes).expect("write geographic screenshot");
            capture.completed_screenshots += 1;
        },
    );
    eprintln!(
        "Project Echelon geographic capture {name}: N={north_screen:?}; E={east_screen:?}; native cell ray picks pass"
    );
}

fn queue_click(world: &mut World) {
    let capture = world.resource::<Capture>();
    let (_, coord, anchor) = capture
        .controls
        .iter()
        // Milan is deliberately covered by a Battalion counter in the frozen
        // scenario. Respect that blocker and exercise an unobscured control.
        .find(|(name, _, _)| name == "Bergamo")
        .expect("Bergamo click control");
    let (coord, anchor) = (*coord, *anchor);
    let mut cameras = world.query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>();
    let (camera, transform) = cameras.single(world).expect("probe camera");
    let screen = camera
        .world_to_viewport(transform, anchor)
        .expect("Bergamo click screen");
    world.resource_mut::<Capture>().click = Some((screen, coord));
    world.resource_mut::<Capture>().release_click = false;
}

fn capture(world: &mut World) {
    world.resource_mut::<Capture>().frame += 1;
    let frame = world.resource::<Capture>().frame;
    if let Some((_, coordinate)) = world.resource::<Capture>().click {
        let selection = world.resource::<crate::selection::MapSelection>();
        assert_eq!(
            selection.hovered(),
            Some(coordinate),
            "native hover must select displayed cell"
        );
        if world.resource::<Capture>().release_click {
            assert_eq!(
                selection.selected(),
                Some(coordinate),
                "native left click release must select displayed cell"
            );
            let mut capture = world.resource_mut::<Capture>();
            capture.click = None;
            capture.release_click = false;
            capture.completed_clicks += 1;
        } else {
            world.resource_mut::<Capture>().release_click = true;
        }
    }
    match frame {
        1 => initialize(world),
        30 => {
            let transform = *world
                .query_filtered::<&Transform, With<Camera3d>>()
                .single(world)
                .expect("ordinary camera");
            world.resource_mut::<Capture>().ordinary = Some(transform);
            capture_view(world, "01-ordinary-normal");
            crate::geographic_labels::set_diagnostic_mode(world, true);
        }
        50 => {
            capture_view(world, "02-ordinary-anchors");
            queue_click(world);
        }
        60 => {
            let target = world.resource::<Capture>().target;
            let (north, _) = geographic_axes();
            world.resource_mut::<Capture>().override_transform = Some(
                Transform::from_translation(target + Vec3::Y * 300.0).looking_at(target, north),
            );
        }
        80 => {
            capture_view(world, "03-north-up-topdown");
            queue_click(world);
        }
        90 => {
            let target = world.resource::<Capture>().target + Vec3::new(5.0, 0.0, 3.0);
            let (north, _) = geographic_axes();
            world.resource_mut::<Capture>().override_transform = Some(
                Transform::from_translation(target + Vec3::Y * 300.0).looking_at(target, north),
            );
            zoom(world, 0.75);
            world.resource_mut::<bevy::ui::UiScale>().0 = 1.25;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1600.0, 900.0);
            }
        }
        115 => capture_view(world, "04-zoom-pan-resize-scale"),
        125 => {
            let target = world.resource::<Capture>().target;
            let mut transform = world
                .resource::<Capture>()
                .ordinary
                .expect("ordinary camera saved");
            transform.rotate_around(target, Quat::from_rotation_y(0.6));
            world.resource_mut::<Capture>().override_transform = Some(transform);
            zoom(world, 1.25);
            world.resource_mut::<bevy::ui::UiScale>().0 = 1.0;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920.0, 1080.0);
            }
        }
        150 => capture_view(world, "05-rotated-anchors"),
        160 => {
            let transform = world.resource::<Capture>().ordinary;
            world.resource_mut::<Capture>().override_transform = transform;
            crate::geographic_labels::set_diagnostic_mode(world, false);
        }
        185 => capture_view(world, "06-ordinary-restored"),
        220 => {
            let capture = world.resource::<Capture>();
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                capture.baseline.as_ref().expect("baseline")
            );
            assert_eq!(capture.completed_clicks, 2);
            assert_eq!(capture.completed_screenshots, 6);
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            let path = std::path::Path::new("map-generation/output/northern-italy-v3/registration")
                .join(&capture.phase)
                .join("verification.json");
            std::fs::write(path, "{\"simulation_unchanged\":true,\"command_queue_empty\":true,\"actual_hover_and_click_passes\":2,\"completed_screenshots\":6}")
                .expect("write geographic probe verification");
            eprintln!(
                "Project Echelon geographic capture PASS: six native views, actual hover/click, unchanged simulation, empty command queue"
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
