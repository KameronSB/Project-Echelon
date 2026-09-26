//! Opt-in native measurements of the same real battle with its panel closed/open.
//! Wall intervals include Update, then SpawnScene + PostUpdate, not UI alone.
use std::{fmt::Write as _, path::PathBuf, time::Instant};

use bevy::{
    app::MainScheduleOrder,
    ecs::schedule::ScheduleLabel,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{PresentMode, PrimaryWindow},
    winit::WinitSettings,
};
use ech_sim::{CombatId, GameState, UnitId};

use crate::{
    clock::{ClockButtonAction, ClockControl, SpeedLevel, apply_clock_button},
    combat::{CombatOverlaySettings, CombatPanelState},
    simulation::{PresentationInvalidations, SimulationResource},
};

const WARMUP_FRAMES: u32 = 120;
const WARMUP_SECONDS: f64 = 5.0;
const SETTLE_FRAMES: u32 = 30;
const SETTLE_SECONDS: f64 = 1.0;
const SAMPLE_SECONDS: f64 = 5.0;

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    width: u32,
    height: u32,
    scale: f32,
    open: bool,
}

const CASES: [Case; 6] = [
    Case {
        name: "01-1920-closed",
        width: 1920,
        height: 1080,
        scale: 1.0,
        open: false,
    },
    Case {
        name: "02-1920-open",
        width: 1920,
        height: 1080,
        scale: 1.0,
        open: true,
    },
    Case {
        name: "03-1366-closed",
        width: 1366,
        height: 768,
        scale: 1.0,
        open: false,
    },
    Case {
        name: "04-1366-open",
        width: 1366,
        height: 768,
        scale: 1.0,
        open: true,
    },
    Case {
        name: "05-1366-scale125-closed",
        width: 1366,
        height: 768,
        scale: 1.25,
        open: false,
    },
    Case {
        name: "06-1366-scale125-open",
        width: 1366,
        height: 768,
        scale: 1.25,
        open: true,
    },
];

#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BeforeUpdate;
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AfterUpdate;
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AfterPostUpdate;

#[derive(Resource)]
struct Probe {
    baseline: GameState,
    battle: CombatId,
    output: PathBuf,
    case: usize,
    frame: u32,
    warmup_elapsed: f64,
    capture_sent: bool,
    settle_frames: u32,
    settle_elapsed: f64,
    measuring: bool,
    elapsed: f64,
    tick_start: u64,
    started: Instant,
    update_ms: f64,
    samples: Vec<[f64; 3]>,
    summary: String,
    raw: String,
    all_equal: bool,
}

pub(super) fn install(app: &mut App) -> bool {
    let Some(output) = std::env::var_os("ECH_STACK_BATTLE_PROBE") else {
        return false;
    };
    let output = PathBuf::from(output);
    let mut baseline = app.world().resource::<SimulationResource>().state().clone();
    let battle = match super::prepare_battle(&mut baseline) {
        Ok(battle) => battle,
        Err(error) => {
            eprintln!("Project Echelon stack/battle probe preparation failed: {error}");
            return true;
        }
    };
    if let Err(error) = std::fs::create_dir_all(&output) {
        eprintln!("Project Echelon stack/battle probe output failed: {error}");
        return true;
    }
    let focus = baseline
        .unit(UnitId::new(2001))
        .and_then(|unit| crate::units::unit_world_position(unit, &baseline));
    app.world_mut()
        .resource_mut::<crate::camera::CameraFocusRequest>()
        .0 = focus;
    app.world_mut()
        .resource_mut::<crate::overview::Overview>()
        .force_micro();
    app.insert_resource(SimulationResource::new(baseline.clone()));
    app.insert_resource(WinitSettings::continuous());
    app.insert_resource(Probe {
        baseline, battle, output, case: 0, frame: 0, measuring: false,
        warmup_elapsed: 0.0, capture_sent: false, settle_frames: 0, settle_elapsed: 0.0,
        elapsed: 0.0, tick_start: 0, started: Instant::now(), update_ms: 0.0,
        samples: Vec::with_capacity(4096),
        summary: String::from("case,requested_width,requested_height,width,height,configured_scale,effective_scale,speed,frames,seconds,mean_ms,p50_ms,p95_ms,p99_ms,update_mean_ms,update_p95_ms,post_update_mean_ms,post_update_p95_ms,ticks,ticks_per_second,ui_nodes,entities,authoritative_equal\n"),
        raw: String::from("case,frame,frame_ms,update_ms,post_update_ms\n"),
        all_equal: true,
    });
    app.init_schedule(BeforeUpdate)
        .init_schedule(AfterUpdate)
        .init_schedule(AfterPostUpdate)
        .add_systems(BeforeUpdate, before_update)
        .add_systems(AfterUpdate, after_update)
        .add_systems(AfterPostUpdate, after_post_update);
    let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
    order.insert_before(Update, BeforeUpdate);
    order.insert_after(Update, AfterUpdate);
    order.insert_after(PostUpdate, AfterPostUpdate);
    eprintln!(
        "Project Echelon stack/battle probe: optimized={}, Speed 1, >=5 s/120 frozen warmup frames, capture, >=1 s/30 settling frames, then 5 s running per case; Update includes simulation, PostUpdate interval includes SpawnScene/UI/layout/transform/visibility.",
        !cfg!(debug_assertions)
    );
    true
}

fn before_update(world: &mut World) {
    world.resource_scope(|world, mut probe: Mut<Probe>| {
        let Some(case) = CASES.get(probe.case).copied() else {
            return;
        };
        if probe.frame == 0 {
            world.insert_resource(SimulationResource::new(probe.baseline.clone()));
            world.insert_resource(ClockControl::default());
            let ids = probe
                .baseline
                .units()
                .map(|unit| unit.id())
                .collect::<Vec<_>>();
            world
                .resource_mut::<PresentationInvalidations>()
                .mark_units(&ids);
            let mut window_query = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
            if let Ok(mut window) = window_query.single_mut(world) {
                window.present_mode = PresentMode::AutoNoVsync;
                window.resolution.set_scale_factor_override(Some(1.0));
                window.resolution.set(case.width as f32, case.height as f32);
                window.set_physical_cursor_position(None);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = case.scale;
            let mut projection_query = world.query_filtered::<&mut Projection, With<Camera3d>>();
            for mut projection in projection_query.iter_mut(world) {
                if let Projection::Orthographic(projection) = &mut *projection {
                    projection.scale = 0.7;
                }
            }
            world.resource_mut::<CombatOverlaySettings>().enabled = true;
            let mut panel = world.resource_mut::<CombatPanelState>();
            if case.open {
                panel.select(probe.battle);
            } else {
                panel.close();
            }
            let mut selection = world.resource_mut::<crate::selection::MapSelection>();
            selection.select_unit(UnitId::new(1001), ech_sim::FactionId::SideA, false);
            selection.set_selected(Some(ech_core::MicroHexCoord::new(0, 0)));
            probe.samples.clear();
            probe.elapsed = 0.0;
            probe.warmup_elapsed = 0.0;
            probe.capture_sent = false;
            probe.settle_frames = 0;
            probe.settle_elapsed = 0.0;
            probe.measuring = false;
            eprintln!("Project Echelon stack/battle probe starting {}", case.name);
        }
        if !probe.measuring
            && probe.capture_sent
            && probe.settle_frames >= SETTLE_FRAMES
            && probe.settle_elapsed >= SETTLE_SECONDS
        {
            let mut clock = world.resource_mut::<ClockControl>();
            apply_clock_button(&mut clock, ClockButtonAction::SelectSpeed(SpeedLevel::One));
            apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
            probe.tick_start = world
                .resource::<SimulationResource>()
                .clock()
                .elapsed()
                .value();
            probe.measuring = true;
        }
        probe.started = Instant::now();
    });
}

fn after_update(mut probe: ResMut<Probe>) {
    probe.update_ms = probe.started.elapsed().as_secs_f64() * 1000.0;
    probe.started = Instant::now();
}

fn after_post_update(world: &mut World) {
    world.resource_scope(|world, mut probe: Mut<Probe>| {
        let Some(case) = CASES.get(probe.case).copied() else { return; };
        let post_update_ms = probe.started.elapsed().as_secs_f64() * 1000.0;
        let delta = world.resource::<Time<Real>>().delta_secs_f64();
        if probe.measuring {
            let update_ms = probe.update_ms;
            probe.samples.push([delta * 1000.0, update_ms, post_update_ms]);
            probe.elapsed += delta;
        }
        probe.frame += 1;
        if !probe.measuring {
            if probe.capture_sent {
                probe.settle_frames += 1;
                probe.settle_elapsed += delta;
            } else {
                probe.warmup_elapsed += delta;
                if probe.frame >= WARMUP_FRAMES && probe.warmup_elapsed >= WARMUP_SECONDS {
                    capture(world, probe.output.join(format!("{}.ppm", case.name)));
                    probe.capture_sent = true;
                }
            }
        }
        if !probe.measuring || probe.elapsed < SAMPLE_SECONDS { return; }
        let state = world.resource::<SimulationResource>().state();
        let ticks = state.clock().elapsed().value().saturating_sub(probe.tick_start);
        let mut expected = probe.baseline.clone();
        expected.advance_ticks(ticks);
        let equal = state == &expected;
        probe.all_equal &= equal;
        let mut window_query = world.query_filtered::<&Window, With<PrimaryWindow>>();
        let (width, height) = window_query.single(world).map_or((0.0, 0.0), |w| (w.width(), w.height()));
        let scale = world.resource::<UiScale>().0;
        let nodes = world.query_filtered::<(), With<Node>>().iter(world).count();
        let entities = world.entities().len();
        let frame = statistics(probe.samples.iter().map(|s| s[0]));
        let update = statistics(probe.samples.iter().map(|s| s[1]));
        let post = statistics(probe.samples.iter().map(|s| s[2]));
        let result = format!("{},{},{},{},{},{},{},1,{},{:.6},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{},{:.4},{},{},{}\n", case.name, case.width, case.height, width, height, case.scale, scale, probe.samples.len(), probe.elapsed, frame[0], frame[1], frame[2], frame[3], update[0], update[2], post[0], post[2], ticks, ticks as f64 / probe.elapsed, nodes, entities, equal);
        eprintln!("Project Echelon stack/battle result: {}", result.trim());
        probe.summary.push_str(&result);
        let mut raw = String::new();
        for (index, sample) in probe.samples.iter().enumerate() {
            let _ = writeln!(raw, "{},{},{:.6},{:.6},{:.6}", case.name, index, sample[0], sample[1], sample[2]);
        }
        probe.raw.push_str(&raw);
        let mut clock = world.resource_mut::<ClockControl>();
        if !clock.is_paused() { apply_clock_button(&mut clock, ClockButtonAction::PauseToggle); }
        probe.case += 1;
        probe.frame = 0;
        probe.measuring = false;
        if probe.case == CASES.len() {
            let mut writes_succeeded = true;
            for (name, content) in [("summary.csv", &probe.summary), ("frames.csv", &probe.raw)] {
                if let Err(error) = std::fs::write(probe.output.join(name), content) {
                    eprintln!("Project Echelon stack/battle probe write failed: {error}");
                    writes_succeeded = false;
                    break;
                }
            }
            let success = probe.all_equal && writes_succeeded;
            world.write_message(if success { AppExit::Success } else { AppExit::error() });
        }
    });
}

fn statistics(values: impl Iterator<Item = f64>) -> [f64; 4] {
    let mut values = values.collect::<Vec<_>>();
    values.sort_by(f64::total_cmp);
    if values.is_empty() {
        return [0.0; 4];
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    [
        mean,
        values[(values.len() - 1) / 2],
        values[(values.len() - 1) * 95 / 100],
        values[(values.len() - 1) * 99 / 100],
    ]
}

fn capture(world: &mut World, path: PathBuf) {
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            if let Ok(image) = event.image.clone().try_into_dynamic() {
                let rgb = image.to_rgb8();
                let mut bytes = format!("P6\n{} {}\n255\n", rgb.width(), rgb.height()).into_bytes();
                bytes.extend_from_slice(rgb.as_raw());
                if let Err(error) = std::fs::write(&path, bytes) {
                    eprintln!("Project Echelon stack/battle capture failed: {error}");
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measurement_scene_remains_an_active_dense_battle_through_five_running_ticks() {
        let mut state = SimulationResource::provisional().state().clone();
        let battle = super::super::prepare_battle(&mut state).unwrap();
        for _ in 0..=5 {
            let combat = state.combat(battle).unwrap();
            assert_eq!(combat.status(), ech_sim::CombatStatus::Active);
            assert_eq!(combat.active_attackers().count(), 4);
            assert_eq!(combat.active_defenders().count(), 2);
            assert_eq!(
                state.occupants_at(ech_core::MicroHexCoord::new(0, 0)).len(),
                4
            );
            assert_eq!(
                state.occupants_at(ech_core::MicroHexCoord::new(1, 0)).len(),
                2
            );
            state.advance_one_tick();
        }
    }
}
