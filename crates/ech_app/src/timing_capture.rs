//! Opt-in bounded, buffered observations of normal gameplay. No simulation inputs.
use std::{
    fs::{self, OpenOptions},
    io::{self, BufWriter, Write},
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use bevy::{prelude::*, time::TimeSystems, window::PrimaryWindow};

use crate::{clock::SpeedLevel, simulation::SimulationResource};

const MAX_FRAMES: usize = 20_000;
const MAX_DURATION: Duration = Duration::from_secs(60);

pub(crate) struct TimingCapturePlugin;

/// Opt-in evidence routes publish exit only after their final observed frame.
#[derive(SystemSet, Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ProbeFrameComplete;

impl Plugin for TimingCapturePlugin {
    fn build(&self, app: &mut App) {
        let Some(directory) = std::env::var_os("ECH_TIMING_CAPTURE") else {
            return;
        };
        app.insert_resource(TimingCapture {
            directory: directory.into(),
            first_playing_frame: None,
            autostart: std::env::var("ECH_TIMING_AUTOSTART").as_deref() == Ok("1"),
            started: None,
            previous_frame: None,
            previous_clock_change: None,
            current: None,
            frames: Vec::new(),
            metadata: String::new(),
        })
        .add_systems(
            First,
            begin_frame
                .after(TimeSystems)
                .run_if(crate::session::playing),
        )
        .add_systems(Last, end_frame.after(ProbeFrameComplete));
        if std::env::var_os("ECH_ROOM_BENCH").is_some() {
            app.insert_resource(bevy::winit::WinitSettings::continuous())
                .add_systems(
                    Last,
                    room_benchmark
                        .in_set(ProbeFrameComplete)
                        .run_if(crate::session::playing),
                );
        }
        eprintln!("Timing capture enabled: F11 starts/stops a buffered capture (maximum 60 s).");
    }
}

/// Exercise equal-length presentation workloads with the regular native
/// renderer and fixed-step driver. Frame 0 follows the five-second warmup.
fn room_benchmark(world: &mut World) {
    use crate::clock::{ClockButtonAction as Action, ClockControl, apply_clock_button};
    let timing = world.resource::<TimingCapture>();
    if timing.started.is_none() {
        let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
        if window.physical_width() != 1920
            || window.physical_height() != 1080
            || window.scale_factor() != 1.0
        {
            window.resolution.set_scale_factor_override(Some(1.));
            window.resolution.set(1920., 1080.);
        }
        return;
    }
    let next = timing.frames.len() + 1;
    match next {
        60..120 => {
            let pan = (next as f32 * 0.105).sin();
            let target = world
                .resource::<crate::camera::OperationalCameraSettings>()
                .initial_target;
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
                Some(target + Vec3::X * pan * 8.);
        }
        120..180 if next.is_multiple_of(4) => {
            let query = ["Division", "Regiment", "Brigade", ""][(next / 4) % 4];
            world
                .resource_mut::<crate::oob_panel::OobPanelState>()
                .configure_hierarchy_probe_view(query);
            world.resource_mut::<crate::hud::HudLayout>().open_browser();
        }
        180 => {
            world
                .resource_mut::<crate::oob_panel::OobPanelState>()
                .configure_hierarchy_probe_view("");
            let mut clock = world.resource_mut::<ClockControl>();
            apply_clock_button(&mut clock, Action::SelectSpeed(SpeedLevel::Four));
            if clock.is_paused() {
                apply_clock_button(&mut clock, Action::PauseToggle);
            }
        }
        240 => {
            world.write_message(bevy::app::AppExit::Success);
        }
        _ => {}
    }
}

#[derive(Default)]
struct Frame {
    started: Option<Instant>,
    elapsed_ns: u128,
    inter_frame_ns: u128,
    real_delta_ns: u128,
    virtual_delta_ns: u128,
    schedule_wall_ns: u128,
    paused: bool,
    speed: u8,
    requested_ticks_per_second: u32,
    tick_start: u64,
    tick_end: u64,
    batch_ns: u128,
    tick_durations_ns: Vec<u128>,
    accumulator_ns: u128,
    backlog_ticks: u128,
    accumulator_discard_ns: u128,
    clock_changed: bool,
    clock_change_interval_ns: Option<u128>,
}

#[derive(Resource)]
pub(crate) struct TimingCapture {
    directory: PathBuf,
    first_playing_frame: Option<Instant>,
    autostart: bool,
    started: Option<Instant>,
    previous_frame: Option<Instant>,
    previous_clock_change: Option<Instant>,
    current: Option<Frame>,
    frames: Vec<Frame>,
    metadata: String,
}

impl TimingCapture {
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self {
            directory: PathBuf::new(),
            first_playing_frame: None,
            autostart: false,
            started: Some(Instant::now()),
            previous_frame: None,
            previous_clock_change: None,
            current: Some(Frame::default()),
            frames: Vec::new(),
            metadata: String::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn captured_tick_count_for_test(&self) -> usize {
        self.current
            .as_ref()
            .map_or(0, |frame| frame.tick_durations_ns.len())
    }

    pub(crate) fn begin_driver(
        &mut self,
        paused: bool,
        speed: SpeedLevel,
        tick: u64,
    ) -> Option<Instant> {
        let frame = self.current.as_mut()?;
        frame.paused = paused;
        frame.speed = speed.index();
        frame.requested_ticks_per_second = if paused { 0 } else { speed.ticks_per_second() };
        frame.tick_start = tick;
        Some(Instant::now())
    }

    pub(crate) fn finish_tick(&mut self, started: Instant) {
        if let Some(frame) = &mut self.current {
            frame.tick_durations_ns.push(started.elapsed().as_nanos());
        }
    }

    pub(crate) fn finish_driver(
        &mut self,
        started: Instant,
        tick: u64,
        accumulator_ns: u128,
        discarded_ns: u128,
    ) {
        if let Some(frame) = &mut self.current {
            frame.batch_ns = started.elapsed().as_nanos();
            frame.tick_end = tick;
            frame.accumulator_ns = accumulator_ns;
            frame.accumulator_discard_ns = discarded_ns;
            // The selected speed still defines whole retained ticks while paused.
            let rate = SpeedLevel::from_index(frame.speed).map_or(1, SpeedLevel::ticks_per_second);
            frame.backlog_ticks = accumulator_ns / (1_000_000_000 / u128::from(rate));
        }
    }

    pub(crate) fn clock_changed(&mut self) {
        if let Some(frame) = &mut self.current {
            let now = Instant::now();
            frame.clock_changed = true;
            frame.clock_change_interval_ns = self
                .previous_clock_change
                .map(|previous| now.duration_since(previous).as_nanos());
            self.previous_clock_change = Some(now);
        }
    }
}

fn begin_frame(world: &mut World) {
    world.resource_scope(|world, mut capture: Mut<TimingCapture>| {
        let now = Instant::now();
        let inter_frame_ns = capture
            .previous_frame
            .replace(now)
            .map_or(0, |previous| now.duration_since(previous).as_nanos());
        // First observes the preceding frame's input, deliberately outside gameplay controls.
        let key = world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|keys| keys.just_pressed(KeyCode::F11));
        if key && capture.started.is_some() {
            finish(world, &mut capture);
            return;
        }
        let first_playing_frame = *capture.first_playing_frame.get_or_insert(now);
        let automatic =
            capture.autostart && first_playing_frame.elapsed() >= Duration::from_secs(5);
        if capture.started.is_none() && (key || automatic) {
            capture.autostart = false;
            capture.started = Some(now);
            capture.previous_clock_change = None;
            capture.frames = Vec::with_capacity(MAX_FRAMES);
            capture.metadata = metadata(world, "start");
            eprintln!("Timing capture started (F11 to stop, automatic stop at 60 s).");
        }
        let Some(started) = capture.started else {
            return;
        };
        capture.current = Some(Frame {
            started: Some(now),
            elapsed_ns: now.duration_since(started).as_nanos(),
            inter_frame_ns,
            real_delta_ns: world.resource::<Time<Real>>().delta().as_nanos(),
            virtual_delta_ns: world.resource::<Time>().delta().as_nanos(),
            ..default()
        });
    });
}

fn end_frame(world: &mut World) {
    world.resource_scope(|world, mut capture: Mut<TimingCapture>| {
        if let Some(mut frame) = capture.current.take() {
            frame.schedule_wall_ns = frame
                .started
                .map_or(0, |started| started.elapsed().as_nanos());
            capture.frames.push(frame);
        }
        if capture.frames.len() >= MAX_FRAMES
            || capture
                .started
                .is_some_and(|started| started.elapsed() >= MAX_DURATION)
            || (capture.started.is_some()
                && world
                    .get_resource::<Messages<bevy::app::AppExit>>()
                    .is_some_and(|messages| !messages.is_empty()))
        {
            finish(world, &mut capture);
        }
    });
}

fn metadata(world: &mut World, boundary: &str) -> String {
    let mut value = format!(
        "[{boundary}]\nproject=Project Echelon\nexecutable={:?}\ndebug_assertions={}\nargs={:?}\nos={}\narch={}\n",
        std::env::current_exe(),
        cfg!(debug_assertions),
        std::env::args_os().collect::<Vec<_>>(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    for key in [
        "ECH_OVERVIEW_CAPTURE",
        "ECH_BATTLE_PROBE",
        "ECH_BATTLE_DEMO",
        "ECH_COHERENT_RESERVE_PROBE",
        "ECH_UNIT_DUTY_PROBE",
        "ECH_OOB_PROBE",
        "ECH_DEFENCE_UI_PROBE",
        "ECH_COMMAND_STABILISATION_PROBE",
        "ECH_COMMAND_UI_PROBE",
        "ECH_COHESION_UI_PROBE",
        "ECH_SCENARIO_PROBE",
        "ECH_TIMING_AUTOSTART",
        "PROCESSOR_IDENTIFIER",
        "NUMBER_OF_PROCESSORS",
    ] {
        value.push_str(&format!("{key}={:?}\n", std::env::var_os(key)));
    }
    if let Some(simulation) = world.get_resource::<SimulationResource>() {
        let state = simulation.state();
        value.push_str(&format!(
            "clock={}\ntick={}\ntiles={}\nunits={}\nwork={:?}\n",
            crate::clock::clock_readout_text(state.clock()),
            state.clock().elapsed().value(),
            state.map().iter().count(),
            state.units().len(),
            state.work_diagnostics(),
        ));
    }
    if let Some(overview) = world.get_resource::<crate::overview::Overview>() {
        value.push_str(&format!(
            "view_override={:?}\nmacro_enabled={}\nterrain_only={}\n",
            overview.view_override, overview.enabled, overview.terrain_only
        ));
    }
    if let Some(cache) = world.get_resource::<crate::macro_units::MacroUnitCache>() {
        value.push_str(&format!("macro_cache_generation={}\n", cache.generation));
    }
    if let Some(rendering) = world.get_resource::<crate::frontline::FrontLineRenderDiagnostics>() {
        value.push_str(&format!("frontline_rendering={rendering:?}\n"));
    }
    for window in world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .iter(world)
    {
        value.push_str(&format!(
            "resolution={:?}\npresent_mode={:?}\nwindow_focused={}\n",
            window.resolution, window.present_mode, window.focused
        ));
    }
    for (transform, projection) in world
        .query_filtered::<(&Transform, &Projection), With<Camera3d>>()
        .iter(world)
    {
        value.push_str(&format!(
            "camera={transform:?}\nprojection={projection:?}\n"
        ));
    }
    for (name, node) in world.query::<(&Name, &Node)>().iter(world) {
        if name.as_str() == "Macro presence breakdown" {
            value.push_str(&format!("breakdown_display={:?}\n", node.display));
        }
    }
    value
}

fn finish(world: &mut World, capture: &mut TimingCapture) {
    capture.started = None;
    capture.metadata.push_str(&metadata(world, "end"));
    match write_capture(capture) {
        Ok(path) => eprintln!("Timing capture written: {}", path.display()),
        Err(error) => eprintln!("Timing capture write failed: {error}"),
    }
    capture.frames.clear();
}

fn write_capture(capture: &TimingCapture) -> io::Result<PathBuf> {
    fs::create_dir_all(&capture.directory)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = capture
        .directory
        .join(format!("ech-timing-{}-{stamp}.csv", std::process::id()));
    let mut output = BufWriter::new(
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?,
    );
    writeln!(
        output,
        "frame,elapsed_ns,inter_frame_ns,real_delta_ns,virtual_delta_ns,schedule_wall_ns,paused,speed,requested_ticks_per_second,tick_start,tick_end,ticks,batch_ns,tick_durations_ns,accumulator_ns,backlog_ticks,real_minus_virtual_ns,accumulator_discard_ns,clock_changed,clock_change_interval_ns"
    )?;
    for (index, frame) in capture.frames.iter().enumerate() {
        let ticks = frame
            .tick_durations_ns
            .iter()
            .map(u128::to_string)
            .collect::<Vec<_>>()
            .join(";");
        writeln!(
            output,
            "{index},{},{},{},{},{},{},{},{},{},{},{},{},\"{ticks}\",{},{},{},{},{},{}",
            frame.elapsed_ns,
            frame.inter_frame_ns,
            frame.real_delta_ns,
            frame.virtual_delta_ns,
            frame.schedule_wall_ns,
            frame.paused,
            frame.speed,
            frame.requested_ticks_per_second,
            frame.tick_start,
            frame.tick_end,
            frame.tick_durations_ns.len(),
            frame.batch_ns,
            frame.accumulator_ns,
            frame.backlog_ticks,
            frame.real_delta_ns.saturating_sub(frame.virtual_delta_ns),
            frame.accumulator_discard_ns,
            frame.clock_changed,
            frame
                .clock_change_interval_ns
                .map_or_else(String::new, |ns| ns.to_string()),
        )?;
    }
    output.flush()?;
    let mut metadata = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.with_extension("txt"))?;
    writeln!(
        metadata,
        "First-to-Last wall time is main-world schedule duration, not GPU time or present latency.\nF11 is read on the next First boundary. Blank clock interval is the first change.\n{}",
        capture.metadata
    )?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_capture_records_actual_tick_ids_backlog_and_clock_changes() {
        let mut capture = TimingCapture::for_test();
        let started = capture.begin_driver(false, SpeedLevel::Three, 17).unwrap();
        for _ in 0..3 {
            capture.finish_tick(Instant::now());
        }
        capture.finish_driver(started, 20, 250_000_000, 123);
        capture.clock_changed();
        assert!(
            capture
                .current
                .as_ref()
                .unwrap()
                .clock_change_interval_ns
                .is_none()
        );
        capture.clock_changed();
        let frame = capture.current.as_ref().unwrap();
        assert_eq!((frame.tick_start, frame.tick_end), (17, 20));
        assert_eq!(frame.requested_ticks_per_second, 12);
        assert_eq!(frame.backlog_ticks, 3);
        assert_eq!(frame.accumulator_discard_ns, 123);
        assert_eq!(capture.captured_tick_count_for_test(), 3);
        assert!(frame.clock_change_interval_ns.is_some());
    }

    #[test]
    fn timing_capture_does_not_record_when_enabled_but_stopped() {
        let mut capture = TimingCapture::for_test();
        capture.started = None;
        capture.current = None;
        assert!(capture.begin_driver(false, SpeedLevel::Three, 10).is_none());
        capture.clock_changed();
        assert!(capture.previous_clock_change.is_none());
        assert_eq!(capture.captured_tick_count_for_test(), 0);
    }
}
