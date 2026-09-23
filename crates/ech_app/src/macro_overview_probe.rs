//! Opt-in native presentation verification; no scenario or map data is changed.
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

use crate::{
    overview::{Overview, ViewOverride},
    session::SessionAppExt,
    simulation::SimulationResource,
};

#[derive(Default, Resource)]
struct Capture {
    frame: u32,
    baseline: Option<ech_sim::GameState>,
    generation: u64,
}

pub(crate) struct MacroOverviewProbePlugin;

impl Plugin for MacroOverviewProbePlugin {
    fn build(&self, app: &mut App) {
        if std::env::var_os("ECH_OVERVIEW_CAPTURE").is_none() {
            return;
        }
        app.insert_resource(bevy::winit::WinitSettings::continuous())
            .init_resource::<Capture>()
            .add_session_systems(Last, capture);
    }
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

fn screenshot(world: &mut World, name: &str) {
    let directory = std::path::Path::new("artifacts/zoom-macro-overview-v1");
    if let Err(error) = std::fs::create_dir_all(directory) {
        panic!("native overview capture directory: {error}");
    }
    let path = directory.join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("native screenshot image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            std::fs::write(&path, bytes).expect("write native overview screenshot");
        });
    eprintln!("Project Echelon overview capture: {name}");
}

fn capture(world: &mut World) {
    world.resource_mut::<Capture>().frame += 1;
    let frame = world.resource::<Capture>().frame;
    match frame {
        1 => {
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            let baseline = world.resource::<SimulationResource>().state().clone();
            world.resource_mut::<Capture>().baseline = Some(baseline);
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920.0, 1080.0);
            }
            zoom(world, 0.9);
        }
        35 => {
            assert!(!world.resource::<Overview>().enabled);
            screenshot(world, "01-close-auto");
        }
        50 => zoom(world, 4.0),
        85 => {
            assert!(world.resource::<Overview>().enabled);
            assert_eq!(
                world.resource::<Overview>().view_override,
                ViewOverride::Auto
            );
            world.resource_mut::<Capture>().generation = world
                .resource::<crate::macro_units::MacroUnitCache>()
                .generation;
            screenshot(world, "02-dense-overview-auto");
        }
        95 => {
            let key = world
                .resource::<crate::macro_units::MacroUnitCache>()
                .summaries
                .keys()
                .next()
                .copied();
            if let Some(key) = key {
                world
                    .resource_mut::<crate::macro_overview_ui::MacroOverviewState>()
                    .show_macro(key);
            }
        }
        125 => screenshot(world, "03-local-breakdown"),
        140 => world.resource_mut::<Overview>().terrain_only = true,
        170 => screenshot(world, "04-terrain-only"),
        185 => {
            world.resource_mut::<Overview>().terrain_only = false;
            zoom(world, 0.9);
        }
        215 => {
            assert!(!world.resource::<Overview>().enabled);
            screenshot(world, "05-close-restored");
        }
        235 => {
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                world
                    .resource::<Capture>()
                    .baseline
                    .as_ref()
                    .expect("capture baseline")
            );
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            assert_eq!(
                world
                    .resource::<crate::macro_units::MacroUnitCache>()
                    .generation,
                world.resource::<Capture>().generation
            );
            eprintln!(
                "Project Echelon overview capture: PASS automatic close/overview/close, idle cache, terrain-only, unchanged authoritative state and empty command queue"
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
