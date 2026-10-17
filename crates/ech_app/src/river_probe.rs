//! Opt-in native evidence through production physical selection, map right-click,
//! clock widgets and battle marker. Framework input, never OS gestures or state writes.
use crate::ui_button::UiInteraction as Interaction;
use std::{fs, path::PathBuf, time::Instant};

use bevy::{
    app::AppExit,
    ecs::system::RunSystemOnce,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_core::{MicroHexCoord, imported_rivers::RiverPresence};
use ech_sim::{CombatStatus, UnitId};

use crate::{clock::ClockButtonAction, simulation::SimulationResource};

pub(crate) struct RiverProbePlugin;

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u64,
    phase: u8,
    age: u64,
    step: usize,
    click: Option<(Vec2, MouseButton)>,
    crossing_seen: bool,
    trace: String,
    frame_ns: Vec<u128>,
    previous: Instant,
    started: Instant,
}

const A: MicroHexCoord = MicroHexCoord::new(0, 8);
const B: MicroHexCoord = MicroHexCoord::new(1, 7);
const STEPS: [(u32, MicroHexCoord); 5] = [(1010, A), (1010, B), (1010, A), (2010, B), (1010, B)];

impl Plugin for RiverProbePlugin {
    fn build(&self, app: &mut App) {
        let Some(directory) = std::env::var_os("ECH_RIVER_CAPTURE") else {
            return;
        };
        let directory = PathBuf::from(directory);
        fs::create_dir_all(&directory).expect("ignored river capture directory");
        let now = Instant::now();
        app.insert_resource(Probe {
            directory, frame: 0, phase: 0, age: 0, step: 0,
            click: None, crossing_seen: false,
            trace: "Project Echelon River Crossing Mechanics v1 native evidence\nFramework physical-selection adapter, cursor/right-button map picking, rendered clock widgets and battle marker. No OS gestures, authoritative position/control/result writes or tick injection.\nCanonical Po side e:5193:5819:5194:5818: (0,8) <-> (1,7).\n".into(),
            frame_ns: Vec::new(), previous: now, started: now,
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
            .set_cursor_position(click.map(|(p, _)| p * scale));
    }
    if let Some((_, button)) = click {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(button);
    }
}

fn next(world: &mut World, phase: u8) {
    let mut probe = world.resource_mut::<Probe>();
    probe.phase = phase;
    probe.age = 0;
}

fn select(world: &mut World, id: UnitId) {
    world
        .run_system_once(
            move |simulation: Res<SimulationResource>,
                  policy: Res<crate::combat::CombatVisibilityPolicy>,
                  mut selection: ResMut<crate::selection::MapSelection>,
                  mut inspector: ResMut<crate::operational_ui::InspectorState>,
                  mut context: crate::selection::SelectionContext| {
                assert!(context.select_physical_unit(
                    id,
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    crate::selection::UnitSelectionAction::Replace
                ));
            },
        )
        .expect("production physical selection adapter");
}

fn clock(world: &mut World, action: ClockButtonAction) {
    let entity = world
        .query::<(Entity, &ClockButtonAction)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("retained clock widget");
    assert!(
        crate::hud_probe::rendered_entity(world, entity),
        "visible clock control"
    );
    world.entity_mut(entity).insert(Interaction::Pressed);
    world
        .run_system_once(crate::clock::handle_clock_click)
        .expect("production clock handler");
    world.entity_mut(entity).insert(Interaction::None);
}

fn cell_point(world: &mut World, cell: MicroHexCoord) -> Vec2 {
    let position =
        crate::offensive::world_cell(world.resource::<SimulationResource>().state(), cell)
            .expect("loaded traversal target");
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .expect("operational camera");
    camera
        .world_to_viewport(transform, position)
        .expect("visible target")
}

fn capture(world: &mut World, name: &str) {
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
                .expect("river screenshot")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("write river screenshot");
        });
}

fn route(world: &mut World) {
    if !world.contains_resource::<SimulationResource>() || crate::session::menu_visible(world) {
        return;
    }
    {
        let mut probe = world.resource_mut::<Probe>();
        let now = Instant::now();
        let elapsed = now.duration_since(probe.previous).as_nanos();
        probe.previous = now;
        probe.frame_ns.push(elapsed);
        probe.frame += 1;
        probe.age += 1;
        assert!(
            probe.started.elapsed().as_secs() < 180,
            "bounded native river route"
        );
    }
    let (phase, age, step) = {
        let probe = world.resource::<Probe>();
        (probe.phase, probe.age, probe.step)
    };
    let (raw_id, destination) = STEPS[step.min(STEPS.len() - 1)];
    let id = UnitId::new(raw_id);
    match phase {
        0 if age >= 30 => {
            let state = world.resource::<SimulationResource>().state();
            assert_eq!(
                state.river_crossings().presence(A, B),
                RiverPresence::Present { class: 3 }
            );
            assert!(state.river_crossings().enabled());
            select(world, id);
            let position = crate::offensive::world_cell(
                world.resource::<SimulationResource>().state(),
                destination,
            )
            .expect("loaded target");
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(position);
            next(world, 1);
        }
        1 if age == 35 => {
            let point = cell_point(world, destination);
            world.resource_mut::<Probe>().click = Some((point, MouseButton::Right));
        }
        1 if age >= 42 => {
            let outcome = world.resource::<crate::simulation::CommandOutcome>();
            let text = format!(
                "STEP {step} unit {id} -> ({},{}), paused admission: {outcome:?}\n",
                destination.q(),
                destination.r()
            );
            let state = world.resource::<SimulationResource>().state();
            if step == 4 {
                assert!(
                    state.engagement_for_unit(id).is_some(),
                    "normal across-river attack admitted: {outcome:?}"
                );
                next(world, 5);
            } else {
                let order = state.order(id).expect("ordinary movement admitted");
                assert_eq!(order.destination(), Some(destination));
                if matches!(step, 1 | 2) {
                    let leg = order.active_route().expect("crossing route");
                    let expected = if step == 1 { [A, B] } else { [B, A] };
                    assert_eq!(leg.route().path(), &expected);
                    let cost = state
                        .adjacent_travel_cost(id, expected[0], expected[1])
                        .expect("legal crossing");
                    assert_eq!(cost.river_crossing.value(), 12);
                }
                clock(
                    world,
                    ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::Three),
                );
                clock(world, ClockButtonAction::PauseToggle);
                next(world, 2);
            }
            world.resource_mut::<Probe>().trace.push_str(&text);
        }
        2 => {
            let state = world.resource::<SimulationResource>().state();
            if matches!(step, 1 | 2)
                && !world.resource::<Probe>().crossing_seen
                && let Some(leg) = state
                    .order(id)
                    .and_then(ech_sim::MovementOrder::active_route)
                && leg.ticks_remaining_on_edge().value() > 0
            {
                let text = format!(
                    "MID CROSSING tick {}: {:?}, edge remaining {} ticks\n",
                    state.clock().elapsed(),
                    state.order(id),
                    leg.ticks_remaining_on_edge()
                );
                world.resource_mut::<Probe>().trace.push_str(&text);
                world.resource_mut::<Probe>().crossing_seen = true;
                capture(
                    world,
                    if step == 1 {
                        "outward-crossing"
                    } else {
                        "return-crossing"
                    },
                );
            }
            if world
                .resource::<SimulationResource>()
                .unit(id)
                .is_some_and(|unit| unit.position() == destination)
            {
                clock(world, ClockButtonAction::PauseToggle);
                let state = world.resource::<SimulationResource>().state();
                let text = format!(
                    "ARRIVED step {step} tick {} position {destination:?}; order {:?}\n",
                    state.clock().elapsed(),
                    state.order(id)
                );
                world.resource_mut::<Probe>().trace.push_str(&text);
                let mut probe = world.resource_mut::<Probe>();
                probe.step += 1;
                probe.crossing_seen = false;
                next(world, 0);
            }
        }
        5 if age == 20 => {
            let combat = world
                .resource::<SimulationResource>()
                .state()
                .engagement_for_unit(id)
                .expect("real battle");
            let point =
                crate::combat::probe_marker_point(world, combat).expect("rendered battle marker");
            world.resource_mut::<Probe>().click = Some((point, MouseButton::Left));
        }
        5 if age >= 35 => {
            let state = world.resource::<SimulationResource>().state();
            let combat = state
                .engagement_for_unit(id)
                .and_then(|combat| state.combat(combat))
                .expect("active attack");
            assert_eq!(combat.status(), CombatStatus::Active);
            assert_eq!(combat.target(), B);
            assert_eq!(state.unit(id).expect("attacker").position(), A);
            assert_eq!(
                state.river_crossings().attack_remaining_basis_points(A, B),
                5500
            );
            assert_eq!(
                world
                    .resource::<crate::combat::CombatPanelState>()
                    .selected(),
                Some(combat.id())
            );
            let text = format!(
                "COMBAT tick {}: {combat:?}; per-attacker attack retained 55%; defender has no river tile bonus\n",
                state.clock().elapsed()
            );
            world.resource_mut::<Probe>().trace.push_str(&text);
            capture(world, "across-edge-combat");
            clock(world, ClockButtonAction::PauseToggle);
            next(world, 6);
        }
        6 if age >= 25 => {
            clock(world, ClockButtonAction::PauseToggle);
            let state = world.resource::<SimulationResource>().state();
            state.validate_combat_indexes().expect("combat indexes");
            let text = format!(
                "REAL COMBAT ADVANCED to tick {}; work {:?}\n",
                state.clock().elapsed(),
                state.work_diagnostics()
            );
            world.resource_mut::<Probe>().trace.push_str(&text);
            next(world, 7);
        }
        7 if age >= 35 => {
            let probe = world.resource::<Probe>();
            fs::create_dir_all(&probe.directory).expect("ignored capture directory");
            fs::write(probe.directory.join("native-trace.txt"), &probe.trace)
                .expect("evidence trace");
            let csv = probe
                .frame_ns
                .iter()
                .enumerate()
                .map(|(frame, ns)| format!("{frame},{ns}\n"))
                .collect::<String>();
            fs::write(
                probe.directory.join("frame-ns.csv"),
                format!("frame,inter_frame_ns\n{csv}"),
            )
            .expect("frame samples");
            eprintln!("Project Echelon native river movement/combat PASS");
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
