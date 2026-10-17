//! Opt-in rendered logistics-menu and supply-view evidence through production handlers.
//! Framework interactions establish no desktop/OS-input claim.
use super::*;
use crate::ui_button::UiInteraction as Interaction;
use bevy::{
    app::AppExit,
    ecs::system::RunSystemOnce,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::{fs, path::PathBuf, time::Instant};

pub(crate) struct SupplyViewProbePlugin;
#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    phase: u8,
    age: u64,
    started: Instant,
    baseline: Option<ech_sim::GameState>,
    fresh: Option<Vec<u8>>,
    loaded: Option<ech_sim::GameState>,
    work: Option<ech_sim::SupplyWorkDiagnostics>,
    cache_work: Option<(u64, u64, u64)>,
    last_frame: Option<Instant>,
    idle_milliseconds: [Vec<f64>; 2],
    trace: String,
}
impl Plugin for SupplyViewProbePlugin {
    fn build(&self, app: &mut App) {
        let Some(directory) = std::env::var_os("ECH_SUPPLY_VIEW_CAPTURE") else {
            return;
        };
        for name in ["ECH_SAVE_DIRECTORY", "ECH_HUD_PREFS_DIRECTORY"] {
            let path =
                PathBuf::from(std::env::var_os(name).expect("isolated supply-view probe paths"));
            assert!(
                path.starts_with(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .parent()
                        .and_then(std::path::Path::parent)
                        .expect("workspace layout")
                        .join("target/logistics-encounter-v1")
                ),
                "probe must not write normal saves/preferences"
            );
        }
        let directory = PathBuf::from(directory);
        fs::create_dir_all(&directory).expect("task-owned supply view evidence");
        app.insert_resource(Probe { directory, phase: 0, age: 0, started: Instant::now(), baseline: None, fresh: None, loaded: None, work: None, cache_work: None, last_frame: None, idle_milliseconds: Default::default(), trace: "Project Echelon logistics supply view native evidence\nMain Menu > Scenarios > Playable > Logistics Encounter v1 > Start. Framework retained widgets and production handlers; no OS gesture claim, authority injection, direct stock/control/position writes or tick injection.\n".into() })
            .insert_resource(bevy::winit::WinitSettings::continuous())
            .add_systems(Last, route.in_set(crate::timing_capture::ProbeFrameComplete));
    }
}
fn next(world: &mut World, phase: u8) {
    let mut probe = world.resource_mut::<Probe>();
    probe.phase = phase;
    probe.age = 0;
}
fn session_action(world: &mut World, action: crate::session::Action) {
    let entity = world
        .query::<(Entity, &crate::session::Action)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("retained scenario/menu widget");
    assert!(crate::hud_probe::rendered_entity(world, entity));
    world.entity_mut(entity).insert(Interaction::Pressed);
    crate::session::interact(world);
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.insert(Interaction::None);
    }
}
fn hud_label(world: &mut World, label: &str) {
    let entity = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .find_map(|(text, parent)| (text.as_str() == label).then_some(parent.parent()))
        .expect("retained labelled HUD widget");
    assert!(crate::hud_probe::rendered_entity(world, entity));
    world.entity_mut(entity).insert(Interaction::Pressed);
    crate::hud::handle_actions(world);
    world.entity_mut(entity).insert(Interaction::None);
}
fn clock(world: &mut World) {
    let entity = world
        .query::<(Entity, &crate::clock::ClockButtonAction)>()
        .iter(world)
        .find_map(|(entity, action)| {
            (*action == crate::clock::ClockButtonAction::PauseToggle).then_some(entity)
        })
        .expect("retained clock widget");
    assert!(crate::hud_probe::rendered_entity(world, entity));
    world.entity_mut(entity).insert(Interaction::Pressed);
    world
        .run_system_once(crate::clock::handle_clock_click)
        .expect("production clock handler");
    world.entity_mut(entity).insert(Interaction::None);
}
fn select(world: &mut World, unit: ech_sim::UnitId) {
    world
        .run_system_once(
            move |simulation: Res<SimulationResource>,
                  policy: Res<crate::combat::CombatVisibilityPolicy>,
                  mut selection: ResMut<crate::selection::MapSelection>,
                  mut inspector: ResMut<crate::operational_ui::InspectorState>,
                  mut context: crate::selection::SelectionContext| {
                assert!(context.select_physical_unit(
                    unit,
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    crate::selection::UnitSelectionAction::Replace
                ));
            },
        )
        .expect("production physical-unit selection");
}
fn capture(world: &mut World, label: &str) {
    let path = world
        .resource::<Probe>()
        .directory
        .join(format!("{label}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("rendered supply view")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("task-owned rendered evidence");
        });
}
fn record(world: &mut World, label: &str) {
    let simulation = world.resource::<SimulationResource>();
    let cache = world.resource::<SupplyViewCache>();
    let line = format!(
        "{label}: tick {}; sources {:?}; {} occupied-cell access markers; cache rebuilds {}; unit visits {}; generation {}; supply work {:?}\n",
        simulation.clock().elapsed().value(),
        cache
            .sources
            .iter()
            .map(|(source, _)| (
                source.id.value(),
                source.faction,
                source.location,
                source.reason
            ))
            .collect::<Vec<_>>(),
        cache.access.len(),
        cache.rebuilds,
        cache.unit_visits,
        cache.rendered_generation,
        simulation.state().supply_work_diagnostics()
    );
    world.resource_mut::<Probe>().trace.push_str(&line);
}
fn route(world: &mut World) {
    {
        let mut probe = world.resource_mut::<Probe>();
        probe.age += 1;
        let now = Instant::now();
        let phase = probe.phase;
        if (9..=10).contains(&phase)
            && let Some(previous) = probe.last_frame
        {
            probe.idle_milliseconds[usize::from(phase - 9)]
                .push(now.duration_since(previous).as_secs_f64() * 1_000.);
        }
        probe.last_frame = Some(now);
        assert!(
            probe.started.elapsed().as_secs() < 180,
            "bounded logistics supply view route"
        );
    }
    let (phase, age) = {
        let probe = world.resource::<Probe>();
        (probe.phase, probe.age)
    };
    if age < 15 {
        return;
    }
    match phase {
        0 => {
            capture(world, "01-main-menu");
            next(world, 40);
        }
        40 => {
            session_action(world, crate::session::Action::Scenarios);
            next(world, 1);
        }
        1 => {
            session_action(
                world,
                crate::session::Action::Group(crate::scenario_catalogue::ScenarioGroup::Playable),
            );
            next(world, 2);
        }
        2 => {
            session_action(
                world,
                crate::session::Action::SelectScenario(crate::session::Scenario::ItalyV3Logistics),
            );
            next(world, 3);
        }
        3 => {
            capture(world, "02-playable-catalogue");
            next(world, 41);
        }
        41 => {
            session_action(
                world,
                crate::session::Action::Start(crate::session::Scenario::ItalyV3Logistics),
            );
            next(world, 4);
        }
        // Allow initial terrain mesh/shader preparation before retaining the
        // fresh paused scene. Later captures use the already warmed renderer.
        4 if age >= 90
            && !crate::session::menu_visible(world)
            && world.contains_resource::<SimulationResource>() =>
        {
            assert_eq!(
                crate::session::active_scenario(world),
                Some(crate::session::Scenario::ItalyV3Logistics)
            );
            assert_eq!(
                world
                    .resource::<SimulationResource>()
                    .clock()
                    .elapsed()
                    .value(),
                0
            );
            assert!(!world.resource::<SupplyView>().enabled);
            let fresh =
                ech_sim::FrozenSimulation::capture(world.resource::<SimulationResource>().state())
                    .unwrap()
                    .canonical_bytes()
                    .unwrap();
            world.resource_mut::<Probe>().fresh = Some(fresh);
            capture(world, "03-fresh-paused");
            next(world, 42);
        }
        42 => {
            hud_label(world, "Supply: off");
            select(world, ech_sim::UnitId::new(1001));
            let source = world
                .resource::<SimulationResource>()
                .state()
                .supply_sources_status()
                .find(|source| source.faction == FactionId::SideA)
                .expect("player source");
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
                crate::offensive::world_cell(
                    world.resource::<SimulationResource>().state(),
                    source.location,
                );
            next(world, 5);
        }
        5 => {
            assert!(
                world
                    .resource::<SupplyViewCache>()
                    .sources
                    .iter()
                    .all(|(source, _)| source.faction == FactionId::SideA
                        && source.reason == SupplyAccessReason::Pending)
            );
            record(world, "paused pending");
            capture(world, "04-own-pending-access-inspector");
            next(world, 43);
        }
        43 => {
            select(world, ech_sim::UnitId::new(2001));
            next(world, 6);
        }
        6 => {
            let texts = world
                .query::<&Text>()
                .iter(world)
                .map(|text| text.as_str())
                .collect::<Vec<_>>();
            assert!(
                texts
                    .iter()
                    .any(|text| text.contains("Supply details unavailable for opposing units."))
            );
            assert!(
                !texts
                    .iter()
                    .any(|text| text.contains("Supply stock 120/120"))
            );
            capture(world, "05-enemy-supply-filtered");
            next(world, 44);
        }
        44 => {
            select(world, ech_sim::UnitId::new(1001));
            clock(world);
            next(world, 7);
        }
        7 if world
            .resource::<SimulationResource>()
            .clock()
            .elapsed()
            .value()
            >= 4 =>
        {
            clock(world);
            next(world, 8);
        }
        8 => {
            assert!(
                world
                    .resource::<SupplyViewCache>()
                    .sources
                    .iter()
                    .all(|(source, _)| source.faction == FactionId::SideA
                        && source.reason != SupplyAccessReason::Pending)
            );
            record(world, "completed-tick access");
            capture(world, "06-completed-access-inspector");
            let state = world.resource::<SimulationResource>().state().clone();
            let work = state.supply_work_diagnostics();
            let cache = world.resource::<SupplyViewCache>();
            let cache_work = (cache.rebuilds, cache.unit_visits, cache.rendered_generation);
            let mut probe = world.resource_mut::<Probe>();
            probe.baseline = Some(state);
            probe.work = Some(work);
            probe.cache_work = Some(cache_work);
            next(world, 45);
        }
        45 => {
            hud_label(world, "Supply: on");
            next(world, 9);
        }
        9 if age >= 60 => {
            hud_label(world, "Supply: off");
            next(world, 10);
        }
        10 if age >= 120 => {
            let simulation = world.resource::<SimulationResource>();
            let probe = world.resource::<Probe>();
            assert_eq!(simulation.state(), probe.baseline.as_ref().unwrap());
            assert_eq!(
                simulation.state().supply_work_diagnostics(),
                probe.work.unwrap()
            );
            let cache = world.resource::<SupplyViewCache>();
            assert_eq!(
                (cache.rebuilds, cache.unit_visits, cache.rendered_generation),
                probe.cache_work.unwrap()
            );
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            record(
                world,
                "180 paused frames and off/on: zero solver/order/cache churn",
            );
            for index in 0..2 {
                let mut samples = world.resource::<Probe>().idle_milliseconds[index].clone();
                samples.sort_by(f64::total_cmp);
                let count = samples.len();
                let line = format!(
                    "Native paused Supply {}: {count} whole-frame samples, median {:.3} ms, p95 {:.3} ms. Observational frame intervals include renderer/OS/other workload; no isolated CPU/GPU or performance guarantee.\n",
                    if index == 0 { "off" } else { "on" },
                    samples[count / 2],
                    samples[(count * 95 / 100).min(count - 1)]
                );
                world.resource_mut::<Probe>().trace.push_str(&line);
            }
            capture(world, "07-idle-access-view");
            next(world, 11);
        }
        11 => {
            hud_label(world, "Menu");
            next(world, 12);
        }
        12 => {
            session_action(world, crate::session::Action::Save);
            crate::save_load::probe_enter_save_name(world, "Logistics Supply View Native");
            next(world, 13);
        }
        13 => {
            crate::save_load::probe_assert_save_rendered(world);
            capture(world, "08-save-dialog");
            next(world, 14);
        }
        14 => {
            crate::save_load::probe_submit_save(world);
            next(world, 15);
        }
        15 if crate::save_load::probe_saved_notice(world) => {
            crate::save_load::probe_assert_notice_rendered(world);
            capture(world, "09-saved-notice");
            next(world, 16);
        }
        16 => {
            crate::save_load::probe_close_notice(world);
            next(world, 17);
        }
        17 => {
            session_action(world, crate::session::Action::Load);
            next(world, 18);
        }
        18 => {
            if crate::save_load::probe_select_named_load(world, "Logistics Supply View Native") {
                next(world, 19);
            }
        }
        19 => {
            capture(world, "10-load-confirmation");
            next(world, 46);
        }
        46 => {
            crate::save_load::probe_submit_load(world);
            next(world, 20);
        }
        20 if crate::save_load::probe_loaded_notice(world) => {
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            assert!(!world.resource::<SupplyView>().enabled);
            let state = world.resource::<SimulationResource>().state().clone();
            let saved = world.resource::<Probe>().baseline.as_ref().unwrap();
            assert_eq!(
                ech_sim::FrozenSimulation::capture(&state)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap(),
                ech_sim::FrozenSimulation::capture(saved)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap()
            );
            assert!(
                state
                    .supply_sources_status()
                    .all(|source| source.reason == SupplyAccessReason::Pending)
            );
            world.resource_mut::<Probe>().loaded = Some(state);
            crate::save_load::probe_assert_notice_rendered(world);
            capture(world, "11-loaded-paused");
            next(world, 21);
        }
        21 => {
            crate::save_load::probe_close_notice(world);
            next(world, 22);
        }
        22 => {
            hud_label(world, "Supply: off");
            select(world, ech_sim::UnitId::new(1001));
            clock(world);
            next(world, 23);
        }
        23 if world
            .resource::<SimulationResource>()
            .clock()
            .elapsed()
            .value()
            >= world
                .resource::<Probe>()
                .loaded
                .as_ref()
                .unwrap()
                .clock()
                .elapsed()
                .value()
                + 3 =>
        {
            clock(world);
            next(world, 24);
        }
        24 => {
            let state = world.resource::<SimulationResource>().state();
            let mut expected = world.resource::<Probe>().loaded.as_ref().unwrap().clone();
            while expected.clock().elapsed() < state.clock().elapsed() {
                expected.advance_one_tick();
            }
            assert_eq!(
                ech_sim::FrozenSimulation::capture(state)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap(),
                ech_sim::FrozenSimulation::capture(&expected)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap()
            );
            record(
                world,
                "normal load paused and ordinary resumed canonical continuation",
            );
            capture(world, "12-loaded-resumed-access");
            next(world, 47);
        }
        47 => {
            hud_label(world, "Menu");
            next(world, 25);
        }
        25 => {
            session_action(world, crate::session::Action::RestartEncounter);
            next(world, 26);
        }
        26 if !crate::session::menu_visible(world) => {
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            assert!(!world.resource::<SupplyView>().enabled);
            let state = world.resource::<SimulationResource>().state();
            assert_eq!(state.clock().elapsed().value(), 0);
            assert_eq!(
                ech_sim::FrozenSimulation::capture(state)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap(),
                *world.resource::<Probe>().fresh.as_ref().unwrap()
            );
            assert!(
                state
                    .supply_sources_status()
                    .all(|source| source.reason == SupplyAccessReason::Pending)
            );
            assert!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .units()
                    .is_empty()
            );
            assert!(world.resource::<SupplyViewCache>().stamp.is_none());
            capture(world, "13-exact-fresh-restart");
            world.resource_mut::<Probe>().trace.push_str("Normal restart: exact fresh canonical bytes, tick0 paused, client view/selection/cache cleared, source access pending.\n");
            next(world, 27);
        }
        27 => {
            let probe = world.resource::<Probe>();
            fs::write(probe.directory.join("trace.txt"), &probe.trace).expect("task-owned trace");
            eprintln!(
                "Project Echelon native logistics menu/supply view/enemy filter/idle/save/load/restart PASS"
            );
            world.write_message(AppExit::Success);
            next(world, 28);
        }
        _ => {}
    }
}
