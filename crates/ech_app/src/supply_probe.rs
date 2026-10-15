//! Opt-in native supply evidence through production movement, clock and save controls.
//! Framework events are not OS gestures. No positions, control or results are injected.
use crate::ui_button::UiInteraction as Interaction;
use std::{fs, path::PathBuf, time::Instant};

use bevy::{
    app::AppExit,
    ecs::system::RunSystemOnce,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_core::MicroHexCoord;
use ech_sim::{SupplyAccessReason, UnitId};

use crate::{clock::ClockButtonAction, simulation::SimulationResource};

const UNIT: UnitId = UnitId::new(1010);
const HOME: MicroHexCoord = MicroHexCoord::new(-5, 1);
const ISOLATED: MicroHexCoord = MicroHexCoord::new(0, 20);

pub(crate) struct SupplyProbePlugin;

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    phase: u8,
    age: u64,
    click: Option<Vec2>,
    started: Instant,
    baseline: Option<ech_sim::GameState>,
    checkpoint: Option<ech_sim::GameState>,
    last_observation: Option<(u64, u32, SupplyAccessReason, u32)>,
    restoration_seen: bool,
    trace: String,
}

impl Plugin for SupplyProbePlugin {
    fn build(&self, app: &mut App) {
        let Some(directory) = std::env::var_os("ECH_SUPPLY_CAPTURE") else {
            return;
        };
        let directory = PathBuf::from(directory);
        fs::create_dir_all(&directory).expect("isolated supply evidence directory");
        app.insert_resource(Probe {
            directory, phase: 0, age: 0, click: None, started: Instant::now(),
            baseline: None, checkpoint: None, last_observation: None,
            restoration_seen: false,
            trace: "Project Echelon Basic Supply and Isolation v1 native evidence\nFramework physical selection, cursor/right-button map picking, retained clock/Menu/Save controls. No OS input, authoritative result writes or tick injection.\nUnit A-I01 (1010) moves from (-5,1) to friendly (0,20), beyond source range16, then returns normally.\n".into(),
        })
        .insert_resource(bevy::winit::WinitSettings::continuous())
        .add_systems(PreUpdate, input.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus).before(crate::ui_theme::route_ui_input))
        .add_systems(Last, route.in_set(crate::timing_capture::ProbeFrameComplete));
    }
}

fn input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    let click = world.resource_mut::<Probe>().click.take();
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(click.map(|point| point * scale));
    }
    if click.is_some() {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
    }
}

fn next(world: &mut World, phase: u8) {
    let mut probe = world.resource_mut::<Probe>();
    probe.phase = phase;
    probe.age = 0;
}

fn select(world: &mut World) {
    world
        .run_system_once(
            |simulation: Res<SimulationResource>,
             policy: Res<crate::combat::CombatVisibilityPolicy>,
             mut selection: ResMut<crate::selection::MapSelection>,
             mut inspector: ResMut<crate::operational_ui::InspectorState>,
             mut context: crate::selection::SelectionContext| {
                assert!(context.select_physical_unit(
                    UNIT,
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    crate::selection::UnitSelectionAction::Replace,
                ));
            },
        )
        .expect("production physical selection adapter");
}

fn select_formation(world: &mut World) {
    world
        .run_system_once(
            |simulation: Res<SimulationResource>,
             policy: Res<crate::combat::CombatVisibilityPolicy>,
             mut selection: ResMut<crate::selection::MapSelection>,
             mut inspector: ResMut<crate::operational_ui::InspectorState>,
             mut context: crate::selection::SelectionContext| {
                assert!(context.select_explicit_formation(
                    ech_sim::FormationId::new(112),
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    false,
                ));
            },
        )
        .expect("production explicit formation selection adapter");
}

fn clock(world: &mut World, action: ClockButtonAction) {
    let entity = world
        .query::<(Entity, &ClockButtonAction)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("retained clock widget");
    assert!(
        crate::hud_probe::rendered_entity(world, entity),
        "visible clock widget"
    );
    world.entity_mut(entity).insert(Interaction::Pressed);
    world
        .run_system_once(crate::clock::handle_clock_click)
        .expect("production clock handler");
    world.entity_mut(entity).insert(Interaction::None);
}

fn focus(world: &mut World, cell: MicroHexCoord) {
    let position =
        crate::offensive::world_cell(world.resource::<SimulationResource>().state(), cell);
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = position;
}

fn cell_point(world: &mut World, cell: MicroHexCoord) -> Vec2 {
    let position =
        crate::offensive::world_cell(world.resource::<SimulationResource>().state(), cell)
            .expect("loaded traversable target");
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .expect("operational camera");
    camera
        .world_to_viewport(transform, position)
        .expect("visible target")
}

fn session_action(world: &mut World, action: crate::session::Action) {
    let entity = world
        .query::<(Entity, &crate::session::Action)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("retained session action");
    assert!(
        crate::hud_probe::rendered_entity(world, entity),
        "visible session action"
    );
    world.entity_mut(entity).insert(Interaction::Pressed);
    crate::session::interact(world);
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.insert(Interaction::None);
    }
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
                .expect("supply renderer capture")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("supply screenshot");
        });
}

fn observe(world: &mut World) {
    let state = world.resource::<SimulationResource>().state();
    let status = state.unit_supply_status(UNIT).expect("supply unit status");
    let observation = (
        state.clock().elapsed().value(),
        status.stock,
        status.reason,
        status.last_refill,
    );
    if world.resource::<Probe>().last_observation == Some(observation) {
        return;
    }
    assert!(status.stock <= status.capacity);
    assert!(status.last_refill <= 8, "limited physical Battalion refill");
    let line = format!(
        "tick {} position {:?} stock {}/{} demand {} consumed {} refill {} access {:?} source {:?} attack {} recovery {}\n",
        observation.0,
        state.unit(UNIT).expect("physical Battalion").position(),
        status.stock,
        status.capacity,
        status.demand_per_cycle,
        status.last_consumed,
        status.last_refill,
        status.reason,
        status.source,
        status.attack_basis_points,
        status.recovery_basis_points,
    );
    let mut probe = world.resource_mut::<Probe>();
    probe.last_observation = Some(observation);
    probe.trace.push_str(&line);
}

fn route(world: &mut World) {
    if !world.contains_resource::<SimulationResource>() || crate::session::menu_visible(world) {
        return;
    }
    {
        let mut probe = world.resource_mut::<Probe>();
        probe.age += 1;
        assert!(
            probe.started.elapsed().as_secs() < 300,
            "bounded native supply route"
        );
    }
    let (phase, age) = {
        let probe = world.resource::<Probe>();
        (probe.phase, probe.age)
    };
    observe(world);
    match phase {
        0 if age >= 30 => {
            assert_eq!(
                crate::session::active_scenario(world),
                Some(crate::session::Scenario::ItalyV3Supply)
            );
            let state = world.resource::<SimulationResource>().state();
            assert_eq!(
                state.unit(UNIT).expect("sandbox Battalion").position(),
                HOME
            );
            assert_eq!(state.unit_supply_status(UNIT).expect("stock").stock, 120);
            assert!(state.river_crossings().enabled());
            let baseline = state.clone();
            world.resource_mut::<Probe>().baseline = Some(baseline);
            select(world);
            focus(world, HOME);
            next(world, 1);
        }
        1 if age >= 35 => {
            capture(world, "01-full-stock");
            select_formation(world);
            next(world, 15);
        }
        15 if age >= 35 => {
            let baseline = world
                .resource::<Probe>()
                .baseline
                .as_ref()
                .expect("paused baseline");
            assert_eq!(world.resource::<SimulationResource>().state(), baseline);
            capture(world, "01-formation-demand-summary");
            select(world);
            focus(world, ISOLATED);
            next(world, 2);
        }
        2 if age == 35 => {
            let point = cell_point(world, ISOLATED);
            world.resource_mut::<Probe>().click = Some(point);
        }
        2 if age >= 42 => {
            let state = world.resource::<SimulationResource>().state();
            assert_eq!(
                state
                    .order(UNIT)
                    .expect("ordinary movement admitted")
                    .destination(),
                Some(ISOLATED)
            );
            clock(
                world,
                ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::Five),
            );
            clock(world, ClockButtonAction::PauseToggle);
            next(world, 3);
        }
        3 => {
            let state = world.resource::<SimulationResource>().state();
            let status = state.unit_supply_status(UNIT).expect("isolated stock");
            if state.unit(UNIT).expect("normal travel").position() == ISOLATED && status.stock <= 20
            {
                assert_eq!(status.reason, SupplyAccessReason::NoConnection);
                assert_eq!(status.last_refill, 0);
                assert!(status.attack_basis_points < 10_000 && status.attack_basis_points >= 5_000);
                assert!(state.unit(UNIT).expect("surviving unit").strength().value() > 0);
                clock(world, ClockButtonAction::PauseToggle);
                focus(world, ISOLATED);
                next(world, 4);
            }
        }
        4 if age >= 30 => {
            capture(world, "02-isolated-depleted");
            assert!(crate::hud_probe::click_hud_button(world, "Menu"));
            next(world, 5);
        }
        5 if age >= 20 => {
            session_action(world, crate::session::Action::Save);
            crate::save_load::probe_enter_save_name(world, "Supply Isolation Native");
            next(world, 6);
        }
        6 if age >= 20 => {
            crate::save_load::probe_assert_save_rendered(world);
            capture(world, "03-save-isolation");
            // Capture the complete unchanged dialog before replacing its root.
            // Screenshot extraction is asynchronous with the next render frame.
            next(world, 16);
        }
        16 if age >= 12 => {
            let checkpoint = world.resource::<SimulationResource>().state().clone();
            world.resource_mut::<Probe>().checkpoint = Some(checkpoint);
            crate::save_load::probe_submit_save(world);
            next(world, 7);
        }
        7 if crate::save_load::probe_saved_notice(world) => {
            let checkpoint = world
                .resource::<Probe>()
                .checkpoint
                .as_ref()
                .expect("save boundary");
            assert_eq!(world.resource::<SimulationResource>().state(), checkpoint);
            let digest = ech_sim::FrozenSimulation::capture(checkpoint)
                .expect("valid native isolation snapshot")
                .canonical_digest()
                .expect("saved digest");
            fs::write(
                world.resource::<Probe>().directory.join("checkpoint.txt"),
                format!("{}\n{digest}\n", checkpoint.clock().elapsed().value()),
            )
            .expect("fresh-process checkpoint");
            next(world, 8);
        }
        8 if age >= 20 => {
            crate::save_load::probe_assert_notice_rendered(world);
            capture(world, "04-saved-notice");
            next(world, 17);
        }
        17 if age >= 30 => {
            crate::save_load::probe_close_notice(world);
            assert!(crate::hud_probe::click_hud_button(world, "Menu"));
            select(world);
            focus(world, HOME);
            next(world, 9);
        }
        9 if age == 35 => {
            let point = cell_point(world, HOME);
            world.resource_mut::<Probe>().click = Some(point);
        }
        9 if age >= 42 => {
            assert_eq!(
                world
                    .resource::<SimulationResource>()
                    .state()
                    .order(UNIT)
                    .expect("return movement admitted")
                    .destination(),
                Some(HOME)
            );
            clock(world, ClockButtonAction::PauseToggle);
            next(world, 10);
        }
        10 => {
            let state = world.resource::<SimulationResource>().state();
            let status = state.unit_supply_status(UNIT).expect("restored supply");
            if status.reason == SupplyAccessReason::Connected && status.last_refill > 0 {
                world.resource_mut::<Probe>().restoration_seen = true;
            }
            if world
                .resource::<SimulationResource>()
                .state()
                .unit(UNIT)
                .expect("return unit")
                .position()
                == HOME
            {
                assert!(
                    world.resource::<Probe>().restoration_seen,
                    "restored access refills within limit"
                );
                clock(world, ClockButtonAction::PauseToggle);
                next(world, 11);
            }
        }
        11 if age >= 30 => {
            capture(world, "05-restored-access");
            assert!(crate::hud_probe::click_hud_button(world, "Menu"));
            next(world, 12);
        }
        12 if age >= 20 => {
            session_action(world, crate::session::Action::RestartEncounter);
            next(world, 13);
        }
        13 if age >= 30 => {
            let baseline = world
                .resource::<Probe>()
                .baseline
                .as_ref()
                .expect("fresh sandbox baseline");
            assert_eq!(world.resource::<SimulationResource>().state(), baseline);
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            capture(world, "06-fresh-restart");
            world.resource_mut::<Probe>().trace.push_str("Restart restored full initial authority, stock and paused clock; movement and selection reset.\n");
            next(world, 14);
        }
        14 if age >= 30 => {
            let probe = world.resource::<Probe>();
            fs::write(probe.directory.join("native-trace.txt"), &probe.trace)
                .expect("native supply evidence trace");
            eprintln!("Project Echelon native supply movement/isolation/refill/save/restart PASS");
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
