//! Paused, opt-in readability evidence using ordinary map counters and widgets.
//! The specimen has no gameplay identity, commands or authoritative entities.
use std::{fs, path::PathBuf, time::Instant};

use crate::{
    counter_style::{
        CounterContent, CounterSymbol, OPERATIONAL_SIZE, TACTICAL_SIZE, spawn_counter,
    },
    overview::{Overview, ViewOverride},
    session::SessionAppExt,
    simulation::SimulationResource,
};
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

#[derive(Resource)]
struct ReadabilityProbe {
    directory: PathBuf,
    frame: u32,
    previous: Instant,
    started: Instant,
    interval_ns: u128,
    csv: String,
    baseline: Option<ech_sim::GameState>,
    anchor: Vec3,
    selected: Option<ech_sim::UnitId>,
    macro_generation: u64,
    micro_generation: u64,
}

#[derive(Component)]
struct SpecimenBackdrop;

pub(super) fn install(app: &mut App, directory: PathBuf) {
    assert!(std::env::var_os("ECH_COUNTER_CAPTURE").is_none());
    assert!(std::env::var_os("ECH_OVERVIEW_CAPTURE").is_none());
    assert!(std::env::var_os("ECH_DEFENCE_ENCOUNTER_CAPTURE").is_none());
    let now = Instant::now();
    app.insert_resource(ReadabilityProbe {
        directory,
        frame: 0,
        previous: now,
        started: now,
        interval_ns: 0,
        csv: "frame,stage,inter_frame_ns,schedule_wall_ns,macro_generation,tick,micro_generation,micro_source_visits,micro_last_update_us\n".into(),
        baseline: None,
        anchor: Vec3::ZERO,
        selected: None,
        macro_generation: 0,
        micro_generation: 0,
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, begin)
    .add_session_systems(Last, route)
    .add_systems(
        PreUpdate,
        super::isolate_input
            .after(bevy::input::InputSystems)
            .after(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    );
}

fn begin(mut probe: ResMut<ReadabilityProbe>) {
    let now = Instant::now();
    probe.interval_ns = now.duration_since(probe.previous).as_nanos();
    probe.previous = now;
    probe.started = now;
    probe.frame += 1;
}

fn stage(frame: u32) -> &'static str {
    match frame {
        45..=105 => "tactical-paused",
        165..=225 => "operational-paused",
        330..=345 => "pan-away",
        405..=465 => "pan-restored",
        525..=585 => "tactical-ui125",
        645..=705 => "operational-ui125",
        765..=825 => "resized-terrain-only",
        885..=945 => "local-membership",
        1005..=1065 => "specimen-ui100",
        1125..=1185 => "specimen-ui125",
        _ => "transition",
    }
}

fn focus(world: &mut World, offset: Vec3) {
    let anchor = world.resource::<ReadabilityProbe>().anchor;
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(anchor + offset);
}

fn capture(world: &mut World, name: &str) {
    let path = world
        .resource::<ReadabilityProbe>()
        .directory
        .join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("readability image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("write readability screenshot");
        });
    eprintln!("Project Echelon counter readability capture: {name}");
}

fn route(world: &mut World) {
    let frame = world.resource::<ReadabilityProbe>().frame;
    let interval = world.resource::<ReadabilityProbe>().interval_ns;
    let wall = world
        .resource::<ReadabilityProbe>()
        .started
        .elapsed()
        .as_nanos();
    let generation = world
        .resource::<crate::macro_units::MacroUnitCache>()
        .generation;
    let micro = world.resource::<crate::units::micro_stacks::MicroStackCache>();
    let micro_generation = micro.content_generation;
    let visits = micro.last_source_visits;
    let update_us = micro.last_update_micros;
    let tick = world
        .resource::<SimulationResource>()
        .clock()
        .elapsed()
        .value();
    world.resource_mut::<ReadabilityProbe>().csv.push_str(&format!(
        "{frame},{},{interval},{wall},{generation},{tick},{micro_generation},{visits},{update_us}\n", stage(frame)
    ));
    match frame {
        1 => {
            assert!(
                crate::session::playing_encounter(world),
                "use an existing V3 defensive encounter"
            );
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            fs::create_dir_all(&world.resource::<ReadabilityProbe>().directory)
                .expect("readability directory");
            let baseline = world.resource::<SimulationResource>().state().clone();
            let unit = baseline
                .units()
                .find(|u| {
                    u.role() == ech_sim::UnitRole::Battalion
                        && u.faction() == ech_sim::FactionId::SideA
                })
                .expect("encounter battalion");
            let selected = unit.id();
            let faction = unit.faction();
            let coordinate = ech_core::MicroHexCoord::new(0, -3);
            let center = crate::map_layout::micro_hex_center_xz(coordinate);
            let height = crate::terrain::elevation_to_world_height(
                baseline
                    .map()
                    .get(coordinate)
                    .expect("encounter focus terrain")
                    .elevation(),
            );
            let mut probe = world.resource_mut::<ReadabilityProbe>();
            probe.anchor = Vec3::new(center.x, height, center.y);
            probe.selected = Some(selected);
            probe.baseline = Some(baseline);
            world
                .resource_mut::<crate::selection::MapSelection>()
                .select_unit(selected, faction, false);
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920., 1080.);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.;
            world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
            focus(world, Vec3::ZERO);
            super::zoom(world, 0.9);
            eprintln!(
                "Project Echelon readability route: paused V3 encounter; anchor={coordinate:?}; selected={selected:?}; debug={}; CPU={:?}",
                cfg!(debug_assertions),
                std::env::var_os("PROCESSOR_IDENTIFIER")
            );
        }
        35 => {
            assert!(!world.resource::<Overview>().enabled);
            world.resource_mut::<ReadabilityProbe>().macro_generation = generation;
            world.resource_mut::<ReadabilityProbe>().micro_generation = micro_generation;
            capture(world, "01-tactical-ui100");
        }
        120 => super::zoom(world, 4.),
        155 => {
            assert!(world.resource::<Overview>().enabled);
            capture(world, "02-operational-ui100");
        }
        240 => {
            let key = world
                .resource::<crate::macro_units::MacroUnitCache>()
                .summaries
                .keys()
                .find(|key| key.faction == ech_sim::FactionId::SideA)
                .copied()
                .expect("friendly macro presence");
            world
                .resource_mut::<crate::macro_overview_ui::MacroOverviewState>()
                .show_macro(key);
        }
        275 => capture(world, "03-operational-membership"),
        300 => {
            *world.resource_mut::<crate::macro_overview_ui::MacroOverviewState>() = default();
            focus(world, Vec3::new(1000., 0., 1000.));
        }
        325 => capture(world, "03b-pan-away"),
        360 => focus(world, Vec3::ZERO),
        395 => capture(world, "04-pan-restored"),
        480 => {
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.25;
            super::zoom(world, 0.9);
        }
        515 => {
            assert!(!world.resource::<Overview>().enabled);
            capture(world, "05-tactical-ui125");
        }
        600 => super::zoom(world, 4.),
        635 => {
            assert!(world.resource::<Overview>().enabled);
            capture(world, "06-operational-ui125");
        }
        720 => {
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1280., 800.);
            }
            world.resource_mut::<Overview>().terrain_only = true;
        }
        755 => capture(world, "07-resized-terrain-only"),
        840 => {
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920., 1080.);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.;
            world.resource_mut::<Overview>().terrain_only = false;
            world.resource_mut::<Overview>().view_override = ViewOverride::Micro;
            super::zoom(world, 0.9);
            let mut occupied = std::collections::BTreeMap::new();
            for unit in world.resource::<SimulationResource>().state().units() {
                *occupied.entry(unit.position()).or_insert(0usize) += 1;
            }
            let coordinate = occupied
                .into_iter()
                .max_by_key(|(coord, count)| (*count, *coord))
                .map(|(coord, _)| coord)
                .expect("occupied encounter");
            world
                .resource_mut::<crate::selection::MapSelection>()
                .set_selected(Some(coordinate));
            eprintln!("Project Echelon readability local membership: {coordinate:?}");
        }
        875 => capture(world, "08-actual-local-membership"),
        960 => spawn_specimen(world),
        995 => capture(world, "09-production-widget-specimen-ui100"),
        1080 => {
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.25
        }
        1115 => capture(world, "10-production-widget-specimen-ui125"),
        1200 => {
            for mut background in world
                .query_filtered::<&mut BackgroundColor, With<SpecimenBackdrop>>()
                .iter_mut(world)
            {
                background.0 = crate::terrain::hybrid_terrain_color(5, 0.);
            }
        }
        1235 => capture(world, "11-production-widget-specimen-dark-terrain"),
        1280 => {
            for mut background in world
                .query_filtered::<&mut BackgroundColor, With<SpecimenBackdrop>>()
                .iter_mut(world)
            {
                background.0 = crate::terrain::hybrid_terrain_color(12, 0.);
            }
        }
        1315 => capture(world, "12-production-widget-specimen-urban"),
        1360 => {
            assert_eq!(tick, 0);
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                world
                    .resource::<ReadabilityProbe>()
                    .baseline
                    .as_ref()
                    .expect("readability baseline")
            );
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .selected_unit(),
                world.resource::<ReadabilityProbe>().selected
            );
            assert_eq!(
                generation,
                world.resource::<ReadabilityProbe>().macro_generation
            );
            assert_eq!(
                micro_generation,
                world.resource::<ReadabilityProbe>().micro_generation
            );
            assert_eq!(visits, 0);
            let probe = world.resource::<ReadabilityProbe>();
            fs::write(probe.directory.join("frame-times.csv"), &probe.csv)
                .expect("readability timings");
            eprintln!(
                "Project Echelon counter readability: PASS paused authoritative equality, empty command queue, stable membership caches, stable selection across camera, zoom, resize, UI scale and specimen"
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

fn spawn_specimen(world: &mut World) {
    let mut commands = world.commands();
    commands.spawn((
        Name::new("Readability specimen: presentation only"),
        Node { position_type: PositionType::Absolute, left: px(310.), top: px(90.), width: px(1120.), height: px(700.), padding: UiRect::all(px(18.)), ..default() },
        BackgroundColor(Color::srgb(0.035, 0.045, 0.055)), GlobalZIndex(20_000),
        Text::new("PRODUCTION COUNTER WIDGETS | Display-only specimen\nNo gameplay IDs or commands. Backdrops use the existing V3 terrain palette."),
        TextFont { font_size: FontSize::Px(17.), ..default() }, TextColor(Color::WHITE),
    ));
    for (column, faction) in [
        (0, ech_sim::FactionId::SideA),
        (1, ech_sim::FactionId::SideB),
    ] {
        let x = 334. + column as f32 * 550.;
        commands.spawn((
            SpecimenBackdrop,
            Node {
                position_type: PositionType::Absolute,
                left: px(x - 4.),
                top: px(168.),
                width: px(116.),
                height: px(620.),
                ..default()
            },
            BackgroundColor(crate::terrain::hybrid_terrain_color(0, 0.6)),
            GlobalZIndex(20_000),
        ));
        for (row, symbol, count, activity, echelon, bars, selected, description) in [
            (
                0,
                CounterSymbol::Infantry,
                "1",
                "D",
                Some("II"),
                Some((0.95, 0.90)),
                false,
                "Single infantry battalion",
            ),
            (
                1,
                CounterSymbol::Infantry,
                "4",
                "D",
                None,
                Some((0.86, 0.76)),
                false,
                "Four defending; no formation echelon",
            ),
            (
                2,
                CounterSymbol::Infantry,
                "1",
                "R",
                Some("II"),
                Some((0.29, 0.12)),
                false,
                "Depleted / routed infantry",
            ),
            (
                3,
                CounterSymbol::Infantry,
                "1",
                "D",
                Some("II"),
                Some((0.71, 0.68)),
                true,
                "Selected infantry",
            ),
            (
                4,
                CounterSymbol::Headquarters,
                "REG HQ",
                "-",
                Some("III"),
                None,
                false,
                "Physical Regiment HQ",
            ),
            (
                5,
                CounterSymbol::Headquarters,
                "BDE HQ",
                "-",
                Some("X"),
                None,
                false,
                "Physical Brigade HQ",
            ),
            (
                6,
                CounterSymbol::Headquarters,
                "DIV HQ",
                "-",
                Some("XX"),
                None,
                false,
                "Physical Division HQ",
            ),
            (
                7,
                CounterSymbol::Headquarters,
                "CORPS HQ",
                "-",
                Some("XXX"),
                None,
                true,
                "Selected physical Corps HQ",
            ),
            (
                8,
                CounterSymbol::Headquarters,
                "ARMY HQ",
                "-",
                Some("XXXX"),
                None,
                false,
                "Physical Army HQ",
            ),
            (
                9,
                CounterSymbol::Headquarters,
                "ARMY GP HQ",
                "-",
                None,
                None,
                false,
                "Physical Army Group HQ",
            ),
            (
                10,
                CounterSymbol::Headquarters,
                "HQ",
                "-",
                None,
                None,
                false,
                "Physical HQ; echelon unknown",
            ),
            (
                11,
                CounterSymbol::Infantry,
                "2/9",
                "*",
                Some("XX"),
                Some((0.73, 0.61)),
                false,
                "Local presence: 2 of 9 effective BN",
            ),
            (
                12,
                CounterSymbol::Mixed,
                "2",
                "D",
                None,
                Some((0.62, 0.59)),
                false,
                "Unknown / mixed type fallback",
            ),
            (
                13,
                CounterSymbol::Mixed,
                "5B/2R",
                "+",
                None,
                None,
                false,
                "Overflow: 5 battalions / 2 rows",
            ),
        ] {
            let y = 172. + row as f32 * 44.;
            let size = if row >= 11 {
                OPERATIONAL_SIZE
            } else {
                TACTICAL_SIZE
            };
            let counter = spawn_counter(&mut commands, size);
            commands.entity(counter).insert((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(x),
                    top: px(y),
                    width: px(size.x),
                    height: px(size.y),
                    display: Display::Flex,
                    border: UiRect::all(px(1.)),
                    ..default()
                },
                Visibility::Visible,
                GlobalZIndex(20_001),
                CounterContent {
                    faction,
                    symbol,
                    echelon,
                    count: count.into(),
                    activity,
                    supplement: String::new(),
                    bars,
                    selected,
                },
            ));
            commands.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(x + 120.),
                    top: px(y + 9.),
                    ..default()
                },
                GlobalZIndex(20_001),
                Text::new(description),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        }
    }
}
