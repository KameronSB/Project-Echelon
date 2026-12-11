//! Opt-in native evidence via rendered controls, physical selection adapters and
//! framework mouse input. Simulation time and outcomes come from normal play.
use std::{fs, path::PathBuf, time::Instant};

use bevy::{
    app::AppExit,
    ecs::system::RunSystemOnce,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_sim::{FactionId, GameCommand, GameState, UnitId};

// A clear staging hex west of the mission. The occupied objective is often
// covered by an interactive counter in the opening macro view.
const STAGING_HEX: ech_core::MicroHexCoord = ech_core::MicroHexCoord::new(-4, -1);

use crate::{
    clock::{ClockButtonAction, ClockControl, SpeedLevel},
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
};

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    ux_viewport: Option<UVec2>,
    reinforce: bool,
    fortify: bool,
    stage: u8,
    frame: u64,
    stage_frame: u64,
    pointer: Option<Vec2>,
    baseline: Option<GameState>,
    terminal: Option<GameState>,
    last_tick: u64,
    battle_captured: bool,
    hold_captured: bool,
    trace: String,
    started: Instant,
}

pub(crate) fn install(app: &mut App, directory: PathBuf) {
    let ux_viewport = std::env::var("ECH_ENCOUNTER_UX_VIEWPORT")
        .ok()
        .map(|value| match value.as_str() {
            "1280x720" => UVec2::new(1280, 720),
            "1920x1080" => UVec2::new(1920, 1080),
            _ => panic!("encounter UX evidence requires 1280x720 or 1920x1080"),
        });
    app.insert_resource(Probe {
        directory, ux_viewport,
        reinforce: std::env::var_os("ECH_ENCOUNTER_REINFORCE").is_some(),
        fortify: std::env::var_os("ECH_ENCOUNTER_FORTIFY").is_some(),
        stage: 0, frame: 0, stage_frame: 0, pointer: None,
        baseline: None, terminal: None, last_tick: u64::MAX,
        battle_captured: false, hold_captured: false,
        trace: "Project Echelon playable encounter native evidence\nFramework controls and map input; optional player-queue reinforcements. No manual OS gestures.\n".into(),
        started: Instant::now(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_systems(PreUpdate, input.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus).before(crate::ui_theme::route_ui_input))
    .add_systems(Last, route.in_set(crate::timing_capture::ProbeFrameComplete));
}

fn button_point(world: &mut World, entity: Entity) -> Option<Vec2> {
    if !crate::hud_probe::rendered_entity(world, entity) {
        return None;
    }
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    let node = world.get::<ComputedNode>(entity)?;
    if node.size().min_element() <= 0.0 {
        return None;
    }
    Some(world.get::<UiGlobalTransform>(entity)?.affine().translation / scale)
}

fn input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    let probe = world.resource::<Probe>();
    let stage = probe.stage;
    let offset = probe.frame.saturating_sub(probe.stage_frame);
    if stage == 9 && (38..=43).contains(&offset) {
        // Let normal hover settle before pressing Right over the staging hex.
        let point = probe.pointer.expect("projected staging hex");
        world
            .query::<&mut Window>()
            .single_mut(world)
            .unwrap()
            .bypass_change_detection()
            .set_cursor_position(Some(point));
        if offset == 41 {
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Right);
        }
        return;
    }
    // The accepted HUD puts restart in Menu. Wait for its ordinary layout.
    let offset = if stage == 6 {
        offset.saturating_sub(20)
    } else {
        offset
    };
    let active = matches!(stage, 2 | 3 | 6) && (8..=10).contains(&offset);
    if active && offset == 8 {
        let entity = if stage == 6 {
            crate::session::encounter_restart_button(world)
        } else {
            let wanted = if stage == 2 {
                ClockButtonAction::SelectSpeed(SpeedLevel::Three)
            } else {
                ClockButtonAction::PauseToggle
            };
            world
                .query::<(Entity, &ClockButtonAction)>()
                .iter(world)
                .find_map(|(entity, action)| (*action == wanted).then_some(entity))
        };
        let point = entity.and_then(|entity| button_point(world, entity));
        assert!(
            point.is_some(),
            "encounter probe requires visible production button"
        );
        world.resource_mut::<Probe>().pointer = point;
    }
    let point = active.then(|| world.resource::<Probe>().pointer).flatten();
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|point| point * scale));
    }
    if active && point.is_some() {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        if offset != 8 {
            mouse.clear();
        }
        if offset == 10 {
            mouse.release(MouseButton::Left);
        }
    }
}

fn stage(world: &mut World, stage: u8) {
    let mut probe = world.resource_mut::<Probe>();
    probe.stage = stage;
    probe.stage_frame = probe.frame;
}

fn queue_reinforcement(world: &mut World, units: std::ops::RangeInclusive<u32>) {
    let state = world.resource::<SimulationResource>().state();
    let tick = state.clock().elapsed().value();
    let target = state
        .playable_encounter()
        .expect("encounter")
        .rules
        .objective;
    let command = GameCommand::IssueGroupAreaAdvance {
        unit_ids: units.map(UnitId::new).collect(),
        target,
        append: false,
    };
    assert!(state.command_belongs_to_faction(FactionId::SideA, &command));
    world
        .resource_mut::<Probe>()
        .trace
        .push_str(&format!("PLAYER INPUT at tick {tick}: {command:?}\n"));
    world.resource_mut::<CommandQueue>().push(command);
}

fn verify_reinforcement(world: &mut World) {
    let result = world.resource::<CommandOutcome>();
    assert!(
        matches!(result.result.as_ref(), Some(ech_sim::CommandResult::GroupAreaAdvance(result)) if !result.assigned.is_empty()),
        "ordinary reinforcement must be admitted: {result:?}"
    );
    let message = format!("PLAYER ADMISSION: {result:?}\n");
    world.resource_mut::<Probe>().trace.push_str(&message);
}

fn select_physical(world: &mut World, id: UnitId) {
    world
        .run_system_once(
            move |mut context: crate::selection::SelectionContext,
                  simulation: Res<SimulationResource>,
                  policy: Res<crate::combat::CombatVisibilityPolicy>,
                  mut selection: ResMut<crate::selection::MapSelection>,
                  mut inspector: ResMut<crate::operational_ui::InspectorState>| {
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
        .expect("normal physical selection adapter");
}

fn route(world: &mut World) {
    world.resource_mut::<Probe>().frame += 1;
    assert!(
        world.resource::<Probe>().started.elapsed().as_secs() < 240,
        "playable encounter probe timed out"
    );
    if world.resource::<Probe>().ux_viewport.is_some()
        && crate::session::menu_visible(world)
        && world.resource::<Probe>().stage == 0
    {
        use crate::session::{Action, Scenario};
        let action = match world.resource::<Probe>().frame {
            20 => Action::Scenarios,
            30 => Action::Group(crate::scenario_catalogue::ScenarioGroup::DeveloperLegacy),
            40 => Action::SelectScenario(Scenario::ItalyEncounter),
            60 => Action::Start(Scenario::ItalyEncounter),
            _ => return,
        };
        let button = world
            .query::<(Entity, &Action)>()
            .iter(world)
            .find_map(|(entity, actual)| (*actual == action).then_some(entity))
            .expect("legacy objective encounter is accessible in the scenario browser");
        assert!(
            crate::hud_probe::rendered_entity(world, button),
            "legacy encounter control visible and enabled at frame {}",
            world.resource::<Probe>().frame
        );
        world
            .entity_mut(button)
            .insert(crate::ui_button::UiInteraction::Pressed);
        crate::session::interact(world);
        if let Ok(mut retained) = world.get_entity_mut(button) {
            retained.insert(crate::ui_button::UiInteraction::None);
        }
        return;
    }
    let Some(encounter) = world
        .resource::<SimulationResource>()
        .state()
        .playable_encounter()
    else {
        return;
    };
    let state = world.resource::<SimulationResource>().state();
    let tick = state.clock().elapsed().value();
    let progress = encounter.hold_progress;
    let finished = encounter.terminal();
    let battle = state
        .combats()
        .any(|combat| combat.status() == ech_sim::CombatStatus::Active);
    if tick != world.resource::<Probe>().last_tick {
        let line = format!(
            "tick={tick} hold={progress} outcome={:?} objective_control={:?} occupants={:?} active_combat={battle}\n",
            encounter.outcome,
            state.control_at(encounter.rules.objective),
            state.occupants_at(encounter.rules.objective)
        );
        let mut probe = world.resource_mut::<Probe>();
        probe.trace.push_str(&line);
        probe.last_tick = tick;
    }
    let probe = world.resource::<Probe>();
    let (current, elapsed) = (probe.stage, probe.frame - probe.stage_frame);
    match current {
        0 => {
            assert_eq!(tick, 0);
            assert!(world.resource::<ClockControl>().is_paused());
            assert!(world.resource::<CommandQueue>().is_empty());
            let baseline = world.resource::<SimulationResource>().state().clone();
            let directory = world.resource::<Probe>().directory.clone();
            fs::create_dir_all(directory).expect("native evidence directory");
            world.resource_mut::<Probe>().baseline = Some(baseline);
            if let Some(viewport) = world.resource::<Probe>().ux_viewport {
                assert_eq!(
                    crate::session::active_scenario(world),
                    Some(crate::session::Scenario::ItalyEncounter)
                );
                world
                    .query::<&mut Window>()
                    .single_mut(world)
                    .expect("primary window")
                    .resolution
                    .set_physical_resolution(viewport.x, viewport.y);
            }
            stage(world, 1);
        }
        1 if elapsed == 20 && probe.ux_viewport.is_some() => {
            assert!(
                crate::hud_probe::click_hud_button(world, "Locate objective"),
                "fresh V2 mission briefing must expose the complete Locate control"
            );
        }
        1 if elapsed >= 40 => {
            if let Some(viewport) = probe.ux_viewport {
                let window = world.query::<&Window>().single(world).unwrap();
                assert_eq!(
                    UVec2::new(window.physical_width(), window.physical_height()),
                    viewport
                );
                crate::playable_encounter::assert_located_for_probe(world);
                let state = world.resource::<SimulationResource>().state();
                assert_eq!(Some(state), world.resource::<Probe>().baseline.as_ref());
                assert!(world.resource::<CommandQueue>().is_empty());
                assert_eq!(
                    world
                        .resource::<crate::operational_ui::FormationSelection>()
                        .selected(),
                    Some(state.playable_encounter().unwrap().player_formation)
                );
            }
            capture(world, "01-paused");
            if world.resource::<Probe>().ux_viewport.is_some() {
                assert!(crate::hud_probe::click_hud_button(world, "Inspect"));
                stage(world, 9);
                return;
            }
            if world.resource::<Probe>().fortify {
                assert_eq!(tick, 0);
                queue_reinforcement(world, 1002..=1009);
            }
            stage(world, 2);
        }
        9 if elapsed == 12 => {
            capture(world, "01b-formation");
            select_physical(world, UnitId::new(1090));
        }
        9 if elapsed == 24 => {
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .units()
                    .single(),
                Some(UnitId::new(1090))
            );
            capture(world, "01c-physical-hq");
            select_physical(world, UnitId::new(1002));
        }
        9 if elapsed == 36 => {
            let pos = crate::offensive::world_cell(
                world.resource::<SimulationResource>().state(),
                STAGING_HEX,
            )
            .expect("objective terrain");
            let (camera, transform) = world
                .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
                .single(world)
                .unwrap();
            let point = camera
                .world_to_viewport(transform, pos)
                .expect("staging hex visible beside the located mission");
            world.resource_mut::<Probe>().pointer = Some(point);
        }
        9 if elapsed == 41 => {
            assert_eq!(
                world.resource::<crate::selection::MapSelection>().hovered(),
                Some(STAGING_HEX),
                "the normal terrain picker must see the staging hex before the press"
            );
        }
        9 if elapsed == 50 => {
            let id = UnitId::new(1002);
            assert!(
                matches!(world.resource::<CommandOutcome>().result.as_ref(), Some(ech_sim::CommandResult::DestinationIntentSet {unit_id, destination, ..}) if *unit_id == id && *destination == STAGING_HEX),
                "framework right-click must admit the selected Battalion's actual geographic order: {:?}",
                world.resource::<CommandOutcome>().result
            );
            let receipt = world.resource::<crate::selection::ContextualOrderFeedback>();
            assert!(
                receipt.message().starts_with("Accepted") && receipt.message().contains("1002")
            );
            assert!(receipt.receipt_detail().contains("paused"));
            assert_eq!(tick, 0);
            capture(world, "01d-admitted-order");
        }
        9 if elapsed >= 60 => {
            if world.resource::<Probe>().fortify {
                queue_reinforcement(world, 1002..=1009);
            }
            stage(world, 2);
        }
        2 if elapsed == 1 && world.resource::<Probe>().fortify => verify_reinforcement(world),
        2 if elapsed >= 22 => stage(world, 3),
        3 if elapsed >= 22 => {
            assert!(!world.resource::<ClockControl>().is_paused());
            stage(world, 4);
        }
        4 if tick >= 8 => {
            if world.resource::<Probe>().reinforce && !world.resource::<Probe>().fortify {
                queue_reinforcement(world, 1002..=1004);
            }
            stage(world, 5);
        }
        5 => {
            if elapsed == 1
                && world.resource::<Probe>().reinforce
                && !world.resource::<Probe>().fortify
            {
                verify_reinforcement(world);
            }
            if battle && !world.resource::<Probe>().battle_captured {
                capture(world, "02-contact");
                world.resource_mut::<Probe>().battle_captured = true;
            }
            if progress > 0 && !world.resource::<Probe>().hold_captured {
                capture(world, "03-objective-hold");
                world.resource_mut::<Probe>().hold_captured = true;
            }
            if finished {
                assert!(world.resource::<ClockControl>().is_paused());
                let state = world.resource::<SimulationResource>().state();
                assert!(state.validate_combat_indexes().is_ok());
                assert!(state.validate_movement_order_index().is_ok());
                let report = format!(
                    "FINAL ENCOUNTER: {:#?}\nSIMULATION WORK: {:?}\n",
                    state.playable_encounter(),
                    state.work_diagnostics()
                );
                let terminal = state.clone();
                world.resource_mut::<Probe>().trace.push_str(&report);
                world.resource_mut::<Probe>().terminal = Some(terminal);
                capture(world, "04-outcome");
                stage(world, 6);
            }
        }
        6 if elapsed == 1 => {
            assert!(crate::hud_probe::click_hud_button(world, "Menu"));
        }
        6 if elapsed < 28 => {
            assert_eq!(
                Some(world.resource::<SimulationResource>().state()),
                world.resource::<Probe>().terminal.as_ref()
            );
        }
        6 if tick == 0 && elapsed >= 32 => {
            assert!(world.resource::<ClockControl>().is_paused());
            assert!(world.resource::<CommandQueue>().is_empty());
            assert_eq!(
                Some(world.resource::<SimulationResource>().state()),
                world.resource::<Probe>().baseline.as_ref()
            );
            world.resource_mut::<Probe>().trace.push_str("PASS rendered Restart encounter button: exact initial authoritative state restored; paused tick zero, empty queue.\n");
            stage(world, 7);
        }
        7 if elapsed >= 30 => {
            capture(world, "05-restarted");
            stage(world, 8);
        }
        8 if elapsed >= 20 => {
            let probe = world.resource::<Probe>();
            fs::write(probe.directory.join("native-trace.txt"), &probe.trace)
                .expect("native trace");
            eprintln!(
                "Project Echelon playable encounter native PASS: normal clock/outcome/restart; reinforced={}; fortified={}; active_combat_seen={}; objective_hold_seen={}; elapsed={:?}",
                probe.reinforce,
                probe.fortify,
                probe.battle_captured,
                probe.hold_captured,
                probe.started.elapsed()
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

fn capture(world: &mut World, name: &str) {
    let probe = world.resource::<Probe>();
    fs::write(probe.directory.join("native-trace.txt"), &probe.trace)
        .expect("native trace checkpoint");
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
                .expect("screenshot format")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("native screenshot");
        });
}
