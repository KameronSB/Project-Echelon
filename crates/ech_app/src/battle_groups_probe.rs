//! Opt-in rendered framework evidence. No OS input and no authoritative writes.
use std::{fs, path::PathBuf, time::Instant};

use crate::ui_button::UiInteraction as Interaction;
use bevy::{
    ecs::system::RunSystemOnce,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_sim::{
    FactionId, FormationId, FrozenSimulation, GameState, HexDirection, RelocationRequest,
    TerritorialControl, UnitId,
};

use super::{Action, BattleGroupUi};
use crate::simulation::SimulationResource;

const HOST: FormationId = FormationId::new(112);
const SAVE_NAME: &str = "Temporary Battle Group Native";

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    load: bool,
    frame: u32,
    stage: u32,
    wait: u32,
    started: Instant,
    pointer: Option<(Vec2, MouseButton, u8)>,
    scroll: Option<(Vec2, f32)>,
    scroll_attempts: u8,
    loans: Vec<UnitId>,
    baseline: Option<GameState>,
    checkpoint: Option<GameState>,
    destination: Option<ech_core::MicroHexCoord>,
    checks: String,
    idle: Option<(u64, u64, Instant)>,
}

pub(super) fn install(app: &mut App, directory: PathBuf) {
    app.insert_resource(Probe { directory, load: std::env::var("ECH_BATTLE_GROUP_MODE").as_deref() == Ok("load"), frame:0, stage:0, wait:0, started:Instant::now(), pointer:None, scroll:None, scroll_attempts:0, loans:Vec::new(), baseline:None, checkpoint:None, destination:None, checks:"Project Echelon Temporary Battle Groups native evidence\nInput: framework cursor/ButtonInput and rendered widget actions through production handlers; canonical Ctrl selection adapter. No OS input. No authoritative writes by probe.\n".into(), idle:None })
        .insert_resource(bevy::winit::WinitSettings::continuous())
        .add_systems(PreUpdate, input.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus).before(crate::ui_theme::route_ui_input))
        .add_systems(Last, route.in_set(crate::timing_capture::ProbeFrameComplete));
}

fn input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    let pointer = world.resource::<Probe>().pointer;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(pointer.map(|(point, _, _)| point));
    }
    if let Some((point, button, phase)) = pointer {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(button);
        if phase > 0 {
            mouse.clear();
        }
        if phase == 2 {
            mouse.release(button);
        }
        world.resource_mut::<Probe>().pointer = (phase < 2).then_some((point, button, phase + 1));
    }
    if let Some((point, lines)) = world.resource_mut::<Probe>().scroll.take() {
        for mut window in world.query::<&mut Window>().iter_mut(world) {
            window
                .bypass_change_detection()
                .set_cursor_position(Some(point));
        }
        world
            .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
            .delta
            .y = lines;
    }
}

fn click<T: Component + PartialEq>(world: &mut World, action: T) {
    let entity = world
        .query::<(Entity, &T)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("production action exists");
    assert!(
        crate::hud_probe::rendered_entity(world, entity),
        "native action must be rendered at stage {}",
        world.resource::<Probe>().stage
    );
    let translation = world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .affine()
        .translation;
    let scale = world
        .query::<&Window>()
        .single(world)
        .unwrap()
        .scale_factor();
    let point = translation / scale;
    world.resource_mut::<Probe>().pointer = Some((point, MouseButton::Left, 0));
}

fn create_button(world: &mut World) -> bool {
    let entity = world
        .query::<(Entity, &crate::toolbar::ToolbarAction)>()
        .iter(world)
        .find_map(|(entity, action)| {
            (*action == crate::toolbar::ToolbarAction::CreateBattleGroup).then_some(entity)
        })
        .unwrap();
    if crate::hud_probe::rendered_entity(world, entity) {
        world.resource_mut::<Probe>().scroll_attempts = 0;
        click(world, crate::toolbar::ToolbarAction::CreateBattleGroup);
        return true;
    }
    assert!(
        world.resource::<Probe>().scroll_attempts < 8,
        "battle group toolbar action unavailable after bounded scroll"
    );
    assert!(
        world
            .get::<crate::ui_theme::UiButtonEnabled>(entity)
            .is_some_and(|enabled| enabled.0)
    );
    let rect = world
        .resource::<crate::hud::HudLayout>()
        .rect(crate::hud::HudPanel::Toolbar)
        .expect("visible toolbar scroll face");
    let scale = world
        .query::<&Window>()
        .single(world)
        .unwrap()
        .scale_factor()
        * world.resource::<UiScale>().0;
    let target_y = world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .affine()
        .translation
        .y
        / scale;
    let lines = ((rect.center().y - target_y) / 28.).clamp(-2., 2.);
    let point = rect.center() * world.resource::<UiScale>().0;
    let mut probe = world.resource_mut::<Probe>();
    probe.scroll = Some((point, lines));
    probe.scroll_attempts += 1;
    probe.wait = 20;
    false
}

fn select(world: &mut World, ids: &[UnitId]) {
    let ids = ids.to_vec();
    world
        .run_system_once(
            move |mut context: crate::selection::SelectionContext,
                  simulation: Res<SimulationResource>,
                  mut selection: ResMut<crate::selection::MapSelection>,
                  mut inspector: ResMut<crate::operational_ui::InspectorState>| {
                selection.clear_units();
                for id in &ids {
                    assert!(
                        context.select_physical_unit(
                            *id,
                            &simulation,
                            crate::combat::CombatVisibilityPolicy::default(),
                            &mut selection,
                            &mut inspector,
                            crate::selection::SelectionModifiers {
                                control: true,
                                shift: false
                            }
                            .counter_unit_action(false)
                        )
                    );
                }
            },
        )
        .expect("production Ctrl selection adapter");
}

fn session_button(world: &mut World, save: bool) {
    let entity =
        crate::session::persistence_button(world, save).expect("session persistence control");
    assert!(crate::hud_probe::rendered_entity(world, entity));
    world.entity_mut(entity).insert(Interaction::Pressed);
    crate::session::interact(world);
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.insert(Interaction::None);
    }
}

fn clock(world: &mut World, action: crate::clock::ClockButtonAction) {
    let entity = world
        .query::<(Entity, &crate::clock::ClockButtonAction)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("clock action");
    world.entity_mut(entity).insert(Interaction::Pressed);
    world
        .run_system_once(crate::clock::handle_clock_click)
        .expect("production clock action");
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.insert(Interaction::None);
    }
}

fn text(world: &mut World, value: &str) {
    use bevy::input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    };
    for _ in 0..64 {
        world.write_message(KeyboardInput {
            key_code: KeyCode::Backspace,
            logical_key: Key::Backspace,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    world.write_message(KeyboardInput {
        key_code: KeyCode::KeyA,
        logical_key: Key::Character(value.into()),
        state: ButtonState::Pressed,
        text: Some(value.into()),
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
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
                .expect("native image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("native image file");
        });
}

fn advance(world: &mut World) {
    let mut probe = world.resource_mut::<Probe>();
    probe.stage += 1;
    probe.wait = 18;
}

fn record(world: &mut World, text: String) {
    eprintln!("Project Echelon battle group probe: {text}");
    let mut probe = world.resource_mut::<Probe>();
    probe.checks.push_str(&text);
    probe.checks.push('\n');
    fs::write(
        probe.directory.join(if probe.load {
            "load-checks.txt"
        } else {
            "save-checks.txt"
        }),
        &probe.checks,
    )
    .expect("native check log");
}

fn map_position(world: &World, coordinate: ech_core::MicroHexCoord) -> Vec3 {
    let center = crate::map_layout::micro_hex_center_xz(coordinate);
    let height = world
        .resource::<SimulationResource>()
        .tile(coordinate)
        .map_or(0., |tile| {
            crate::terrain::elevation_to_world_height(tile.elevation())
        });
    Vec3::new(center.x, height + 0.02, center.y)
}

fn map_click(world: &mut World, coordinate: ech_core::MicroHexCoord, button: MouseButton) {
    let position = map_position(world, coordinate);
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .unwrap();
    let point = camera
        .world_to_viewport(transform, position)
        .expect("visible map target");
    world.resource_mut::<Probe>().pointer = Some((point, button, 0));
}

fn physical_stock(state: &GameState) -> Vec<(UnitId, u32)> {
    state
        .units()
        .filter_map(|unit| {
            state
                .unit_supply_status(unit.id())
                .map(|s| (unit.id(), s.stock))
        })
        .collect()
}

fn route(world: &mut World) {
    {
        let mut probe = world.resource_mut::<Probe>();
        probe.frame += 1;
        assert!(
            probe.started.elapsed().as_secs() < 300,
            "native battle group stage {} timed out",
            probe.stage
        );
        if probe.frame < 120 || probe.pointer.is_some() {
            return;
        }
        if probe.wait > 0 {
            probe.wait -= 1;
            return;
        }
        fs::create_dir_all(&probe.directory).expect("isolated evidence directory");
    }
    if world.resource::<Probe>().load {
        load_route(world);
    } else {
        save_route(world);
    }
}

fn save_route(world: &mut World) {
    match world.resource::<Probe>().stage {
        0 => {
            let state = world.resource::<SimulationResource>().state();
            assert!(
                state.supply_config().is_some(),
                "use existing Supply and Isolation sandbox"
            );
            let loans = [130, 140]
                .into_iter()
                .map(|id| {
                    *state
                        .effective_operational_manoeuvre_battalion_ids(FormationId::new(id))
                        .first()
                        .expect("donor Battalion")
                })
                .collect::<Vec<_>>();
            let baseline = state.clone();
            let placements = loans
                .iter()
                .chain(std::iter::once(&UnitId::new(1190)))
                .map(|id| (*id, baseline.unit(*id).unwrap().position()))
                .collect::<Vec<_>>();
            record(
                world,
                format!(
                    "Five-check sources: host112; donor Battalion IDs {loans:?}; starting positions {placements:?}; expiry20 simulation ticks."
                ),
            );
            select(world, &loans);
            let mut probe = world.resource_mut::<Probe>();
            probe.loans = loans;
            probe.baseline = Some(baseline);
            advance(world);
        }
        1 => {
            assert!(crate::hud_probe::click_hud_button(world, "Inspect"));
            capture(world, "00-selected-battalions");
            advance(world);
        }
        2 => {
            if create_button(world) {
                advance(world);
            }
        }
        3 => {
            if world.resource::<BattleGroupUi>().host == Some(HOST) {
                advance(world);
            } else {
                click(world, Action::NextHost);
                world.resource_mut::<Probe>().wait = 18;
            }
        }
        4 => {
            click(world, Action::EditName);
            advance(world);
        }
        5 => {
            text(world, "Birch Group");
            advance(world);
        }
        6 => {
            click(world, Action::EditDuration);
            advance(world);
        }
        7 => {
            text(world, "20");
            advance(world);
        }
        8 => {
            click(world, Action::Preview);
            advance(world);
        }
        9 => {
            let ui = world.resource::<BattleGroupUi>();
            let preview = ui.preview.as_ref().expect("valid create preview");
            assert_eq!(preview.roster.iter().filter(|m| m.loan).count(), 2);
            let approve = !preview.required_handoffs.is_empty();
            capture(world, "01-preview-two-sources");
            if approve {
                click(world, Action::ApproveHandoffs);
            }
            advance(world);
        }
        10 => {
            click(world, Action::Confirm);
            advance(world);
        }
        11 => {
            let state = world.resource::<SimulationResource>().state();
            let group = state.battle_group_for_host(HOST).expect("created group");
            assert_eq!(group.loans.len(), 2);
            let baseline = world.resource::<Probe>().baseline.as_ref().unwrap();
            assert_eq!(
                state.units().collect::<Vec<_>>(),
                baseline.units().collect::<Vec<_>>()
            );
            assert_eq!(physical_stock(state), physical_stock(baseline));
            let counts = {
                let ui = world.resource::<BattleGroupUi>();
                (ui.preview_runs, ui.dialog_rebuilds)
            };
            world.resource_mut::<Probe>().idle = Some((counts.0, counts.1, Instant::now()));
            world.resource_mut::<Probe>().wait = 120;
            advance(world);
            world.resource_mut::<Probe>().wait = 120;
        }
        12 => {
            let ui = world.resource::<BattleGroupUi>();
            let (previews, rebuilds, started) = world.resource::<Probe>().idle.unwrap();
            assert_eq!((ui.preview_runs, ui.dialog_rebuilds), (previews, rebuilds));
            record(
                world,
                format!(
                    "PASS create: two donor sources, exact physical stock unchanged. Idle120 frames {}ms: zero preview solves and zero dialog rebuilds; tick unchanged.",
                    started.elapsed().as_millis()
                ),
            );
            click(world, Action::Close);
            advance(world);
        }
        13 => {
            if !world
                .resource::<crate::hud::HudLayout>()
                .visible(crate::hud::HudPanel::Menu)
            {
                assert!(crate::hud_probe::click_hud_button(world, "Menu"));
                return;
            }
            assert!(crate::hud_probe::click_hud_button(
                world,
                "Relocate formation"
            ));
            advance(world);
        }
        14 => {
            click(world, crate::relocation::RelocationAction::Begin);
            advance(world);
        }
        15 => {
            let state = world.resource::<SimulationResource>().state();
            let hq = state.oob().formation(HOST).unwrap().hq_unit().unwrap();
            let origin = state.unit(hq).unwrap().position();
            let destination = state
                .map()
                .iter()
                .map(|tile| tile.coordinate())
                .filter(|cell| {
                    (1..=5).contains(&origin.distance_to(*cell))
                        && state.control_at(*cell)
                            == Some(TerritorialControl::Controlled(FactionId::SideA))
                })
                .find(|cell| {
                    state
                        .preview_formation_relocation(RelocationRequest {
                            issuing_faction: FactionId::SideA,
                            formation: HOST,
                            hq_destination: *cell,
                            facing: HexDirection::East,
                        })
                        .is_ok()
                })
                .expect("bounded friendly relocation destination");
            world.resource_mut::<Probe>().destination = Some(destination);
            record(
                world,
                format!(
                    "Host operation target: {destination:?}, facing East; normal Reposition Formation preview and confirm."
                ),
            );
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
                Some(map_position(world, destination));
            advance(world);
        }
        16 => {
            let destination = world.resource::<Probe>().destination.unwrap();
            map_click(world, destination, MouseButton::Right);
            advance(world);
        }
        17 => {
            assert!(
                world
                    .resource::<crate::relocation::RelocationUi>()
                    .preview
                    .is_some()
            );
            click(world, crate::relocation::RelocationAction::Confirm);
            advance(world);
        }
        18 => {
            let tick = world
                .resource::<SimulationResource>()
                .clock()
                .elapsed()
                .value();
            if tick == 0 && world.resource::<crate::clock::ClockControl>().is_paused() {
                clock(
                    world,
                    crate::clock::ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::One),
                );
                clock(world, crate::clock::ClockButtonAction::PauseToggle);
                return;
            }
            if tick < 2 {
                return;
            }
            clock(world, crate::clock::ClockButtonAction::PauseToggle);
            let state = world.resource::<SimulationResource>().state();
            let loans = &world.resource::<Probe>().loans;
            assert!(loans.iter().all(|id| state.relocation_owner(*id).is_some()));
            let baseline = world.resource::<Probe>().baseline.as_ref().unwrap();
            for id in loans {
                assert!(
                    state.unit(*id).unwrap().position() != baseline.unit(*id).unwrap().position()
                        || state
                            .order(*id)
                            .and_then(ech_sim::MovementOrder::active_route)
                            .is_some_and(|route| route.progress_ticks().value() > 0),
                    "loan must execute ordinary relocation work"
                );
            }
            let plan = world
                .resource::<crate::relocation::RelocationUi>()
                .tracked_plan
                .unwrap();
            assert_eq!(state.relocation_plan(plan).unwrap().participants.len(), 6);
            let movement = loans
                .iter()
                .map(|id| {
                    (
                        *id,
                        state.unit(*id).unwrap().position(),
                        state
                            .order(*id)
                            .and_then(ech_sim::MovementOrder::active_route)
                            .map(|route| route.progress_ticks().value()),
                    )
                })
                .collect::<Vec<_>>();
            capture(world, "02-host-relocation");
            record(
                world,
                format!(
                    "PASS host operation: existing Reposition Formation admits full6 physical participants; both loans execute ordinary movement through tick{tick}: {movement:?}."
                ),
            );
            assert!(crate::hud_probe::click_hud_button(world, "Inspect"));
            advance(world);
        }
        19 => {
            click(world, Action::Manage);
            advance(world);
        }
        20 => {
            let id = world.resource::<Probe>().loans[0];
            click(world, Action::Toggle(id));
            advance(world);
        }
        21 => {
            click(world, Action::Preview);
            advance(world);
        }
        22 => {
            click(world, Action::Confirm);
            advance(world);
        }
        23 => {
            let state = world.resource::<SimulationResource>().state();
            let id = world.resource::<Probe>().loans[0];
            assert_eq!(state.battle_group_for_host(HOST).unwrap().loans.len(), 1);
            assert!(state.relocation_owner(id).is_none());
            assert_eq!(
                physical_stock(state),
                physical_stock(world.resource::<Probe>().baseline.as_ref().unwrap())
            );
            capture(world, "03-detached-one");
            record(world,"PASS detach: one current loan returned; other loan remains under host; no physical stock debit or refill.".into());
            click(world, Action::Close);
            advance(world);
        }
        24 => {
            let id = world.resource::<Probe>().loans[1];
            select(world, &[id]);
            let origin = world
                .resource::<SimulationResource>()
                .unit(id)
                .unwrap()
                .position();
            let destination = origin
                .checked_neighbours()
                .expect("bounded coordinates")
                .into_iter()
                .find(|cell| {
                    world
                        .resource::<SimulationResource>()
                        .tile(*cell)
                        .is_some_and(|tile| tile.is_traversable())
                        && world
                            .resource::<SimulationResource>()
                            .state()
                            .control_at(*cell)
                            == Some(TerritorialControl::Controlled(FactionId::SideA))
                })
                .expect("friendly manual destination");
            world.resource_mut::<Probe>().destination = Some(destination);
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
                Some(map_position(world, destination));
            advance(world);
        }
        25 => {
            let destination = world.resource::<Probe>().destination.unwrap();
            map_click(world, destination, MouseButton::Right);
            advance(world);
        }
        26 => {
            let state = world.resource::<SimulationResource>().state();
            let id = world.resource::<Probe>().loans[1];
            assert!(state.relocation_owner(id).is_none());
            assert!(state.order(id).is_some());
            let message = format!(
                "PASS later manual supersession before save: unit{id}, destination {:?}, order {:?}",
                world.resource::<Probe>().destination,
                state.order(id)
            );
            record(world, message);
            assert!(crate::hud_probe::click_hud_button(world, "Menu"));
            advance(world);
        }
        27 => {
            session_button(world, true);
            crate::save_load::probe_enter_save_name(world, SAVE_NAME);
            advance(world);
        }
        28 => {
            crate::save_load::probe_assert_save_rendered(world);
            let snapshot =
                FrozenSimulation::capture(world.resource::<SimulationResource>().state())
                    .expect("frozen checkpoint");
            fs::write(
                world
                    .resource::<Probe>()
                    .directory
                    .join("checkpoint.digest"),
                snapshot.canonical_digest().unwrap(),
            )
            .unwrap();
            crate::save_load::probe_submit_save(world);
            advance(world);
        }
        29 => {
            if crate::save_load::probe_saved_notice(world) {
                capture(world, "04-disk-save");
                record(world,"PASS disk save through production controls; exiting process with one active loan, retained manual order, and unchanged absolute expiry20.".into());
                advance(world);
                world.resource_mut::<Probe>().wait = 60;
            }
        }
        _ => {
            world.write_message(bevy::app::AppExit::Success);
        }
    }
}

fn load_route(world: &mut World) {
    if world.resource::<Probe>().stage >= 15
        && crate::session::active_scenario(world)
            == Some(crate::session::Scenario::BattleGroupSupply)
    {
        guided_readouts(world);
        return;
    }
    match world.resource::<Probe>().stage {
        0 => {
            assert!(crate::session::active_scenario(world).is_none());
            session_button(world, false);
            advance(world);
        }
        1 => {
            if crate::save_load::probe_select_named_load(world, SAVE_NAME) {
                advance(world);
            }
        }
        2 => {
            crate::save_load::probe_submit_load(world);
            advance(world);
        }
        3 => {
            if !crate::save_load::probe_loaded_notice(world) {
                return;
            }
            // Loading publishes authority before the Last-stage notice widgets.
            // Wait for the actual rendered close control before interacting.
            if crate::hud_probe::rendered_button(world, "Close [Esc]").is_none() {
                return;
            }
            let state = world.resource::<SimulationResource>().state();
            let digest = fs::read_to_string(
                world
                    .resource::<Probe>()
                    .directory
                    .join("checkpoint.digest"),
            )
            .unwrap();
            assert_eq!(
                FrozenSimulation::capture(state)
                    .unwrap()
                    .canonical_digest()
                    .unwrap(),
                digest
            );
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            let group = state.battle_group_for_host(HOST).unwrap();
            assert_eq!(group.loans.len(), 1);
            assert_eq!(group.expires_at, Some(ech_sim::SimTick::new(20)));
            let checkpoint = state.clone();
            world.resource_mut::<Probe>().checkpoint = Some(checkpoint);
            record(world,"PASS fresh-process load: exact canonical state, names/IDs/stock/manual order/deadline retained; restored clock paused.".into());
            crate::save_load::probe_close_notice(world);
            advance(world);
            // Let the recreated scene reach extraction before capturing it.
            world.resource_mut::<Probe>().wait = 60;
        }
        4 => {
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            capture(world, "05-fresh-process-loaded");
            advance(world);
        }
        5 => {
            clock(
                world,
                crate::clock::ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::Three),
            );
            clock(world, crate::clock::ClockButtonAction::PauseToggle);
            advance(world);
        }
        6 => {
            let actual = world.resource::<SimulationResource>().state();
            if actual.clock().elapsed().value() < 21 {
                return;
            }
            let mut expected = world
                .resource::<Probe>()
                .checkpoint
                .as_ref()
                .unwrap()
                .clone();
            while expected.clock().elapsed() < actual.clock().elapsed() {
                expected.advance_one_tick();
            }
            assert_eq!(
                FrozenSimulation::capture(actual)
                    .unwrap()
                    .canonical_digest()
                    .unwrap(),
                FrozenSimulation::capture(&expected)
                    .unwrap()
                    .canonical_digest()
                    .unwrap()
            );
            assert!(actual.battle_group_for_host(HOST).is_none());
            assert!(actual.oob().formation(HOST).is_some());
            let tick = actual.clock().elapsed();
            clock(world, crate::clock::ClockButtonAction::PauseToggle);
            capture(world, "06-expired-current-membership");
            record(
                world,
                format!(
                    "PASS expiry at20: tick{tick}, host/HQ survive; same-input continuation exactly equals uninterrupted clone including physical stock and later manual execution."
                ),
            );
            advance(world);
        }
        7 => {
            let id = *world
                .resource::<SimulationResource>()
                .state()
                .effective_operational_manoeuvre_battalion_ids(FormationId::new(130))
                .first()
                .unwrap();
            select(world, &[id]);
            advance(world);
        }
        8 => {
            if create_button(world) {
                advance(world);
            }
        }
        9 => {
            if world.resource::<BattleGroupUi>().host == Some(HOST) {
                advance(world);
            } else {
                click(world, Action::NextHost);
                world.resource_mut::<Probe>().wait = 18;
            }
        }
        10 => {
            let preview = world
                .resource::<BattleGroupUi>()
                .preview
                .as_ref()
                .expect("post-expiry new group preview");
            if !preview.required_handoffs.is_empty() {
                click(world, Action::ApproveHandoffs);
            }
            advance(world);
        }
        11 => {
            click(world, Action::Confirm);
            advance(world);
        }
        12 => {
            let checkpoint = world.resource::<SimulationResource>().state().clone();
            assert!(checkpoint.battle_group_for_host(HOST).is_some());
            world.resource_mut::<Probe>().checkpoint = Some(checkpoint);
            click(world, Action::Dissolve);
            advance(world);
        }
        13 => {
            click(world, Action::Confirm);
            advance(world);
        }
        14 => {
            let state = world.resource::<SimulationResource>().state();
            let before = world.resource::<Probe>().checkpoint.as_ref().unwrap();
            assert!(state.battle_group_for_host(HOST).is_none());
            assert_eq!(
                state.units().collect::<Vec<_>>(),
                before.units().collect::<Vec<_>>()
            );
            assert_eq!(physical_stock(state), physical_stock(before));
            capture(world, "07-explicit-dissolve");
            record(world,"PASS explicit dissolve via host manager: newly borrowed loan returns, host/HQ/organic members and physical stock remain unchanged.".into());
            advance(world);
            world.resource_mut::<Probe>().wait = 60;
        }
        _ => {
            world.write_message(bevy::app::AppExit::Success);
        }
    }
}

/// Extra presentation evidence belongs only to the focused guided sandbox.
/// Every step is paused and uses selection/HUD controls; authority stays fixed.
fn guided_readouts(world: &mut World) {
    match world.resource::<Probe>().stage {
        15 => {
            click(world, Action::Close);
            let checkpoint = world.resource::<SimulationResource>().state().clone();
            world.resource_mut::<Probe>().checkpoint = Some(checkpoint);
            advance(world);
        }
        16 => {
            assert!(crate::hud_probe::click_hud_button(
                world,
                "Objectives / status"
            ));
            advance(world);
        }
        17 => {
            assert!(world.query::<&Text>().iter(world).any(|text| {
                text.0.contains("1. Ctrl-select donor Battalions:")
                    && text.0.contains("North 1020 at (-8,-2)")
                    && text.0.contains("12/120 stock")
            }));
            capture(world, "08-guided-objectives");
            record(world, "PASS guided Objectives: rendered host/donor coordinates, existing group controls, supply examples and save/expiry instructions.".into());
            select(world, &[ech_sim::BATTLE_GROUP_SUPPLY_DEMO_CONNECTED]);
            assert!(crate::hud_probe::click_hud_button(world, "Inspect"));
            if !world.resource::<crate::supply_view::SupplyView>().enabled {
                assert!(crate::hud_probe::click_hud_button(
                    world,
                    "Supply overlay · off"
                ));
            }
            advance(world);
        }
        18 => {
            capture_supply_readout(world, ech_sim::BATTLE_GROUP_SUPPLY_DEMO_CONNECTED, true);
            capture(world, "09-connected-supply-inspector");
            select(world, &[ech_sim::BATTLE_GROUP_SUPPLY_DEMO_ISOLATED]);
            advance(world);
        }
        19 => {
            capture_supply_readout(world, ech_sim::BATTLE_GROUP_SUPPLY_DEMO_ISOLATED, false);
            capture(world, "10-isolated-supply-inspector");
            advance(world);
            world.resource_mut::<Probe>().wait = 60;
        }
        _ => {
            let state = world.resource::<SimulationResource>().state();
            let before = world.resource::<Probe>().checkpoint.as_ref().unwrap();
            assert_eq!(
                FrozenSimulation::capture(state)
                    .unwrap()
                    .canonical_digest()
                    .unwrap(),
                FrozenSimulation::capture(before)
                    .unwrap()
                    .canonical_digest()
                    .unwrap()
            );
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            record(world, "PASS guided inspection: Objectives, Supply view and two physical unit inspector selections leave authoritative state, tick and queued commands unchanged.".into());
            world.write_message(bevy::app::AppExit::Success);
        }
    }
}

fn capture_supply_readout(world: &mut World, unit: UnitId, connected: bool) {
    let state = world.resource::<SimulationResource>().state();
    let status = state.unit_supply_status(unit).unwrap();
    let expected = crate::supply::unit_text(state, unit, Some(FactionId::SideA));
    assert_eq!(
        status.reason,
        if connected {
            ech_sim::SupplyAccessReason::Connected
        } else {
            ech_sim::SupplyAccessReason::NoConnection
        }
    );
    if !connected {
        assert_eq!(status.last_refill, 0);
        assert!(status.stock < 12);
    }
    let report = format!(
        "PASS guided supply inspector unit{unit}: stock {}/{}, access {:?}, last consumed {}, last refill {}.",
        status.stock, status.capacity, status.reason, status.last_consumed, status.last_refill
    );
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.0.contains(&expected))
    );
    record(world, report);
}
