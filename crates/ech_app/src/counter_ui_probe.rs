//! Opt-in production-renderer route for counter UI verification and comparison.
//! This probe observes ordinary frames; its paused camera route never issues orders.
use crate::ui_button::UiInteraction as Interaction;
use std::{fs, path::PathBuf, time::Instant};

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

#[path = "command_input_probe.rs"]
pub(crate) mod command_input;
#[path = "force_presentation_probe.rs"]
mod force_presentation;
#[cfg(debug_assertions)]
#[path = "frontline_participation_probe.rs"]
mod frontline_participation;
#[path = "inspector_macro_probe.rs"]
mod inspector_macro;
#[path = "counter_readability_probe.rs"]
mod readability;
#[path = "relocation_probe.rs"]
mod relocation;

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u32,
    started: Instant,
    previous: Instant,
    interval_ns: u128,
    csv: String,
    baseline: Option<ech_sim::GameState>,
    anchor: Vec3,
    selected: Option<ech_sim::UnitId>,
    generation: u64,
    micro_generation: u64,
}

pub(crate) struct CounterUiProbePlugin;

impl Plugin for CounterUiProbePlugin {
    fn build(&self, app: &mut App) {
        if let Some(directory) = std::env::var_os("ECH_FORMATION_MARCH_CAPTURE") {
            relocation::install_march(app, directory.into());
            return;
        }
        if let Some(directory) = std::env::var_os("ECH_RELOCATION_CAPTURE") {
            relocation::install(app, directory.into());
            return;
        }
        if let Some(directory) = std::env::var_os("ECH_COMMAND_INPUT_CAPTURE") {
            command_input::install(app, directory.into());
            return;
        }
        if let Some(directory) = std::env::var_os("ECH_FORCE_PRESENTATION_CAPTURE") {
            force_presentation::install(app, directory.into());
            return;
        }
        #[cfg(debug_assertions)]
        if let Some(directory) = std::env::var_os("ECH_FRONTLINE_PARTICIPATION_CAPTURE") {
            frontline_participation::install(app, directory.into());
            return;
        }
        if let Some(directory) = std::env::var_os("ECH_INSPECTOR_CAPTURE") {
            inspector_macro::install(app, directory.into());
            return;
        }
        if let Some(directory) = std::env::var_os("ECH_COUNTER_READABILITY_CAPTURE") {
            readability::install(app, directory.into());
            return;
        }
        let Some(directory) = std::env::var_os("ECH_COUNTER_CAPTURE") else {
            return;
        };
        assert!(std::env::var_os("ECH_OVERVIEW_CAPTURE").is_none());
        let now = Instant::now();
        app.insert_resource(bevy::winit::WinitSettings::continuous())
            .insert_resource(Probe {
                directory: directory.into(),
                frame: 0,
                started: now,
                previous: now,
                interval_ns: 0,
                csv: "frame,stage,inter_frame_ns,schedule_wall_ns,macro_generation,tick,micro_generation,micro_source_visits,micro_last_update_us\n".into(),
                baseline: None,
                anchor: Vec3::ZERO,
                selected: None,
                generation: 0,
                micro_generation: 0,
            })
            .add_session_systems(First, begin)
            .add_session_systems(Last, capture)
            .add_systems(
                PreUpdate,
                isolate_input
                    .after(bevy::input::InputSystems)
                    .after(bevy::ui::UiSystems::Focus)
                    .before(crate::ui_theme::route_ui_input),
            );
    }
}

fn begin(mut probe: ResMut<Probe>) {
    let now = Instant::now();
    probe.interval_ns = now.duration_since(probe.previous).as_nanos();
    probe.previous = now;
    probe.started = now;
    probe.frame += 1;
}

fn isolate_input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    for mut interaction in world.query::<&mut Interaction>().iter_mut(world) {
        if *interaction == Interaction::Pressed {
            *interaction = Interaction::None;
        }
    }
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.set_cursor_position(None);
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

fn focus(world: &mut World, offset: Vec3) {
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(world.resource::<Probe>().anchor + offset);
}

fn screenshot(world: &mut World, name: &str) {
    let path = world
        .resource::<Probe>()
        .directory
        .join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("probe image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("write probe screenshot");
        });
    eprintln!("Project Echelon counter capture: {name}");
}

fn stage(frame: u32) -> &'static str {
    match frame {
        35..=115 => "tactical-paused",
        155..=235 => "operational-paused",
        275..=355 => "pan-away",
        395..=475 => "pan-restored",
        515..=595 => "resized-ui125",
        635..=715 => "micro-override",
        965..=1065 => "accelerated-five",
        _ => "transition",
    }
}

fn capture(world: &mut World) {
    let frame = world.resource::<Probe>().frame;
    let interval = world.resource::<Probe>().interval_ns;
    let wall = world.resource::<Probe>().started.elapsed().as_nanos();
    let generation = world
        .resource::<crate::macro_units::MacroUnitCache>()
        .generation;
    let tick = world
        .resource::<SimulationResource>()
        .clock()
        .elapsed()
        .value();
    let micro = world.resource::<crate::units::micro_stacks::MicroStackCache>();
    let micro_generation = micro.content_generation;
    let visits = micro.last_source_visits;
    let update_us = micro.last_update_micros;
    world.resource_mut::<Probe>().csv.push_str(&format!(
        "{frame},{},{interval},{wall},{generation},{tick},{micro_generation},{visits},{update_us}\n",
        stage(frame)
    ));
    match frame {
        1 => {
            fs::create_dir_all(&world.resource::<Probe>().directory).expect("probe directory");
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            let baseline = world.resource::<SimulationResource>().state().clone();
            let unit = baseline
                .units()
                .find(|u| u.role() == ech_sim::UnitRole::Battalion)
                .expect("probe scenario has battalions");
            let coordinate = unit.position();
            let center = crate::map_layout::micro_hex_center_xz(coordinate);
            let height = crate::terrain::elevation_to_world_height(
                baseline
                    .map()
                    .get(coordinate)
                    .expect("unit terrain")
                    .elevation(),
            );
            let id = unit.id();
            let faction = unit.faction();
            let mut probe = world.resource_mut::<Probe>();
            probe.anchor = Vec3::new(center.x, height, center.y);
            probe.selected = Some(id);
            probe.baseline = Some(baseline);
            world
                .resource_mut::<crate::selection::MapSelection>()
                .select_unit(id, faction, false);
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920.0, 1080.0);
            }
            focus(world, Vec3::ZERO);
            zoom(world, 0.9);
            eprintln!(
                "Project Echelon counter probe: debug={} units={} coordinate={coordinate:?} CPU={:?}",
                cfg!(debug_assertions),
                world.resource::<SimulationResource>().state().units().len(),
                std::env::var_os("PROCESSOR_IDENTIFIER")
            );
        }
        30 => {
            assert!(!world.resource::<Overview>().enabled);
            screenshot(world, "01-tactical");
        }
        120 => zoom(world, 4.0),
        150 => {
            assert!(world.resource::<Overview>().enabled);
            world.resource_mut::<Probe>().generation = generation;
            world.resource_mut::<Probe>().micro_generation = micro_generation;
            screenshot(world, "02-operational");
        }
        240 => focus(world, Vec3::new(1000.0, 0.0, 1000.0)),
        360 => focus(world, Vec3::ZERO),
        390 => screenshot(world, "03-pan-restored"),
        480 => {
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1280.0, 800.0);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.25;
            world.resource_mut::<Overview>().terrain_only = true;
        }
        510 => screenshot(world, "04-resized-ui125-terrain-only"),
        600 => {
            world.resource_mut::<Overview>().terrain_only = false;
            world.resource_mut::<Overview>().view_override = ViewOverride::Micro;
        }
        630 => screenshot(world, "05-micro-override"),
        720 => {
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.0;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920.0, 1080.0);
            }
            world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
            zoom(world, 0.9);
        }
        750 | 810 | 870 => {
            assert!(!world.resource::<Overview>().enabled);
            zoom(world, 4.0);
        }
        780 | 840 => {
            assert!(world.resource::<Overview>().enabled);
            zoom(world, 0.9);
        }
        900 => {
            assert!(world.resource::<Overview>().enabled);
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .selected_unit(),
                world.resource::<Probe>().selected
            );
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                world
                    .resource::<Probe>()
                    .baseline
                    .as_ref()
                    .expect("baseline")
            );
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            assert_eq!(generation, world.resource::<Probe>().generation);
            assert_eq!(micro_generation, world.resource::<Probe>().micro_generation);
            assert_eq!(visits, 0, "camera-only frame must not visit source units");
            eprintln!(
                "Project Echelon counter probe: PASS paused authoritative equality, empty command queue, stable macro cache, selection retained across pan/zoom/resize/scale/terrain"
            );
            let mut clock = world.resource_mut::<crate::clock::ClockControl>();
            crate::clock::apply_clock_button(
                &mut clock,
                crate::clock::ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::Five),
            );
            crate::clock::apply_clock_button(
                &mut clock,
                crate::clock::ClockButtonAction::PauseToggle,
            );
        }
        1080 => {
            assert!(tick > 0, "accelerated simulation advanced");
            let probe = world.resource::<Probe>();
            fs::write(probe.directory.join("frame-times.csv"), &probe.csv)
                .expect("write probe timing");
            eprintln!(
                "Project Echelon counter probe: PASS accelerated speed five, tick={tick}; timings are main-world wall intervals, not GPU timings"
            );
            if std::env::var_os("ECH_COUNTER_DETAIL_CAPTURE").is_some() {
                prepare_details(world);
            } else {
                world.write_message(AppExit::Success);
            }
        }
        1110 => screenshot(world, "06-actual-local-stack"),
        1140 => spawn_fixture(world),
        1170 => screenshot(world, "07-crowded-view-model-fixture"),
        1200 => {
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                world
                    .resource::<Probe>()
                    .baseline
                    .as_ref()
                    .expect("detail baseline")
            );
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            eprintln!(
                "Project Echelon counter details: PASS unchanged authority after local browser and display-only fixture"
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

fn prepare_details(world: &mut World) {
    crate::clock::apply_clock_button(
        &mut world.resource_mut::<crate::clock::ClockControl>(),
        crate::clock::ClockButtonAction::PauseToggle,
    );
    let baseline = world.resource::<SimulationResource>().state().clone();
    let mut occupied = std::collections::BTreeMap::new();
    for unit in baseline.units() {
        *occupied.entry(unit.position()).or_insert(0usize) += 1;
    }
    let coordinate = occupied
        .into_iter()
        .max_by_key(|(coord, count)| (*count, *coord))
        .map(|(coord, _)| coord)
        .expect("probe has units");
    let center = crate::map_layout::micro_hex_center_xz(coordinate);
    let height = crate::terrain::elevation_to_world_height(
        baseline
            .map()
            .get(coordinate)
            .expect("occupied terrain")
            .elevation(),
    );
    world.resource_mut::<Probe>().baseline = Some(baseline);
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(Vec3::new(center.x, height, center.y));
    world
        .resource_mut::<crate::selection::MapSelection>()
        .set_selected(Some(coordinate));
    world.resource_mut::<Overview>().view_override = ViewOverride::Micro;
    zoom(world, 0.9);
    eprintln!("Project Echelon counter details: actual local stack {coordinate:?}");
}

/// Explicit renderer-only fixture. These widgets have no gameplay IDs or input
/// actions; they never enter the authoritative unit list or command queue.
fn spawn_fixture(world: &mut World) {
    use crate::counter_style::{CounterContent, CounterSymbol, TACTICAL_SIZE, spawn_counter};
    let mut commands = world.commands();
    commands.spawn((
        Name::new("Counter verification fixture"),
        Node {
            position_type: PositionType::Absolute,
            left: px(620.0),
            top: px(210.0),
            width: px(490.0),
            height: px(278.0),
            padding: UiRect::all(px(16.0)),
            ..default()
        },
        BackgroundColor(Color::srgb(0.035, 0.055, 0.065)),
        GlobalZIndex(600),
        Text::new("UI FIXTURE | display only\n7 combat battalions in 3 activity/type rows"),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::WHITE),
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(640.0),
            top: px(440.0),
            ..default()
        },
        GlobalZIndex(601),
        Text::new("HQ is a separate physical marker; not in 7.\nOverflow example: +2 rows / 5 BN"),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(Color::WHITE),
    ));
    for (row, symbol, count, activity, echelon, description) in [
        (
            0,
            CounterSymbol::Infantry,
            "4",
            "D",
            None,
            "4 infantry defending",
        ),
        (
            1,
            CounterSymbol::Mixed,
            "2",
            "D",
            None,
            "2 unknown-profile battalions defending",
        ),
        (
            2,
            CounterSymbol::Infantry,
            "1",
            "R",
            Some("II"),
            "1 infantry retreating (routed)",
        ),
        (
            3,
            CounterSymbol::Headquarters,
            "1",
            "-",
            Some("XX"),
            "1 physical Division HQ",
        ),
    ] {
        let top = 276.0 + row as f32 * 35.0;
        let entity = spawn_counter(&mut commands, TACTICAL_SIZE);
        commands.entity(entity).insert((
            Node {
                position_type: PositionType::Absolute,
                left: px(640.0),
                top: px(top),
                width: px(TACTICAL_SIZE.x),
                height: px(TACTICAL_SIZE.y),
                display: Display::Flex,
                border: UiRect::all(px(1.0)),
                ..default()
            },
            Visibility::Visible,
            GlobalZIndex(601),
            CounterContent {
                faction: ech_sim::FactionId::SideA,
                symbol,
                echelon,
                count: count.into(),
                activity,
                supplement: String::new(),
                bars: (symbol != CounterSymbol::Headquarters).then_some((0.78, 0.64)),
                selected: row == 2,
            },
        ));
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(714.0),
                top: px(top + 8.0),
                ..default()
            },
            GlobalZIndex(601),
            Text::new(description),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
    }
}
