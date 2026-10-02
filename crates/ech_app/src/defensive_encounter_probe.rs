//! Optional renderer smoke/capture route; never supplies simulation decisions.
use crate::{
    clock::{ClockButtonAction, ClockControl, SpeedLevel, apply_clock_button},
    simulation::SimulationResource,
};
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::PrimaryWindow,
};

pub(crate) struct DefensiveEncounterProbePlugin;
impl Plugin for DefensiveEncounterProbePlugin {
    fn build(&self, app: &mut App) {
        if let Some(directory) = std::env::var_os("ECH_DEFENCE_ENCOUNTER_CAPTURE") {
            app.insert_resource(Probe {
                directory: directory.into(),
                frame: 0,
                stage: 0,
                stage_frame: 0,
                baseline: None,
            })
            .insert_resource(bevy::winit::WinitSettings::continuous())
            .add_systems(Last, capture_route);
        }
    }
}

#[derive(Resource)]
struct Probe {
    directory: std::path::PathBuf,
    frame: u32,
    stage: u8,
    stage_frame: u32,
    baseline: Option<ech_sim::GameState>,
}

fn capture_route(world: &mut World) {
    world.resource_mut::<Probe>().frame += 1;
    let frame = world.resource::<Probe>().frame;
    assert!(
        frame < 4000,
        "defensive encounter native route did not complete"
    );
    if !crate::session::playing_encounter(world) {
        return;
    }
    let tick = world
        .resource::<SimulationResource>()
        .clock()
        .elapsed()
        .value();
    let stage = world.resource::<Probe>().stage;
    match stage {
        0 => {
            if let Ok(mut window) = world
                .query_filtered::<&mut Window, With<PrimaryWindow>>()
                .single_mut(world)
            {
                window.resolution.set(1920.0, 1080.0);
            }
            let baseline = world.resource::<SimulationResource>().state().clone();
            let mut probe = world.resource_mut::<Probe>();
            probe.baseline = Some(baseline);
            probe.stage = 1;
            probe.stage_frame = frame;
        }
        1 if frame >= world.resource::<Probe>().stage_frame + 40 => {
            assert_eq!(tick, 0);
            capture(world, "01-paused");
            let mut clock = world.resource_mut::<ClockControl>();
            apply_clock_button(&mut clock, ClockButtonAction::SelectSpeed(SpeedLevel::Five));
            apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
            world.resource_mut::<Probe>().stage = 2;
        }
        2 if tick >= 60 => {
            capture(world, "02-under-pressure");
            world.resource_mut::<Probe>().stage = 3;
        }
        3 if tick >= 320 => {
            capture(world, "03-outcome");
            let state = world.resource::<SimulationResource>().state();
            assert!(state.validate_combat_indexes().is_ok());
            eprintln!(
                "Project Echelon defensive encounter native: normal ticks={tick}; work={:?}",
                state.work_diagnostics()
            );
            // Stop presentation's clock, then use the same restart path as the button.
            apply_clock_button(
                &mut world.resource_mut::<ClockControl>(),
                ClockButtonAction::PauseToggle,
            );
            world.resource_mut::<Probe>().stage = 4;
            world.resource_mut::<Probe>().stage_frame = frame;
        }
        4 if frame >= world.resource::<Probe>().stage_frame + 30 => {
            crate::session::restart_encounter(world);
            world.resource_mut::<Probe>().stage = 5;
        }
        5 => {
            assert_eq!(tick, 0);
            assert!(world.resource::<ClockControl>().is_paused());
            assert_eq!(
                Some(world.resource::<SimulationResource>().state()),
                world.resource::<Probe>().baseline.as_ref()
            );
            eprintln!(
                "Project Echelon defensive encounter restart: exact authoritative equality; paused tick zero"
            );
            world.resource_mut::<Probe>().stage = 6;
            world.resource_mut::<Probe>().stage_frame = frame;
        }
        6 if frame >= world.resource::<Probe>().stage_frame + 30 => {
            capture(world, "04-restarted");
            world.resource_mut::<Probe>().stage = 7;
            world.resource_mut::<Probe>().stage_frame = frame;
        }
        7 if frame >= world.resource::<Probe>().stage_frame + 30 => {
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

fn capture(world: &mut World, name: &str) {
    let directory = world.resource::<Probe>().directory.clone();
    if let Err(error) = std::fs::create_dir_all(&directory) {
        panic!("cannot create encounter capture directory: {error}");
    }
    let path = directory.join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("native screenshot format")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            std::fs::write(&path, bytes).expect("native screenshot output");
        });
}
