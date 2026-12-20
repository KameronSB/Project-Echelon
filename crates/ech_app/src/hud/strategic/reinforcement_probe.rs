//! Optional native route. Pointers go through ordinary Bevy input, hit tests,
//! gesture recognition, the live review and the player command queue. Only map
//! strokes, country setup and the save browser use existing probe helpers.
use super::*;
use crate::{
    command_cards,
    hud_probe::{rendered_button, rendered_entity, save_screenshot},
    operational_ui::FormationSelection,
    personnel_ui,
    selection::MapSelection,
    simulation::CommandQueue,
    toolbar::ToolbarAction,
};
use ech_core::MicroHexCoord;
use ech_sim::{FactionId, FormationId, FormationKind, GameState};

#[path = "reinforcement_case.rs"]
mod case;
#[path = "reinforcement_probe/frontline.rs"]
mod frontline;
#[path = "reinforcement_probe/handoff.rs"]
mod handoff;
#[path = "reinforcement_probe/intelligence.rs"]
mod intelligence;
#[path = "interface_probe.rs"]
mod interface;
#[path = "reinforcement_probe/milan.rs"]
mod milan;
#[path = "reinforcement_probe/operational_v3.rs"]
mod operational_v3;
#[path = "reinforcement_probe/opponent.rs"]
mod opponent;
#[path = "reinforcement_probe/rapid.rs"]
mod rapid;
#[cfg(test)]
#[path = "reinforcement_tests.rs"]
mod tests;

#[derive(Resource)]
struct Run {
    path: PathBuf,
    side: FactionId,
    corps_first: bool,
    handoff: bool,
    production: bool,
    hover: Option<Vec2>,
    intelligence: bool,
    frontline: bool,
    miss_release: bool,
    pending: bool,
    frame: u32,
    step: u8,
    waiting: u8,
    gesture: Option<Gesture>,
    escape: bool,
    chord: Option<KeyCode>,
    released_chord: Option<KeyCode>,
    retained: Option<FormationId>,
    before: Option<GameState>,
    destination: Option<FormationId>,
    digest: String,
}

struct Gesture {
    start: Vec2,
    end: Vec2,
    button: MouseButton,
    ctrl: bool,
    frame: u8,
}

pub(super) fn install(app: &mut App) {
    let Some(path) = std::env::var_os("ECH_REINFORCEMENT_CAPTURE")
        .or_else(|| std::env::var_os("ECH_INTERFACE_CAPTURE"))
    else {
        return;
    };
    assert!(
        std::env::var_os("ECH_SAVE_DIRECTORY").is_some()
            && std::env::var_os("ECH_HUD_PREFS_DIRECTORY").is_some(),
        "use separate saves and preferences for reinforcement capture"
    );
    let path = PathBuf::from(path);
    std::fs::create_dir_all(&path).expect("capture directory");
    let side = match std::env::var("ECH_REINFORCEMENT_COUNTRY").as_deref() {
        Ok("B") => FactionId::SideB,
        Err(_) | Ok("A") => FactionId::SideA,
        Ok(other) => panic!("unsupported country {other}"),
    };
    app.insert_resource(Run {
        path,
        side,
        frontline: std::env::var("ECH_FRONTLINE_ROUTE").as_deref() == Ok("1"),
        production: std::env::var("ECH_PRODUCTION_ROUTE").as_deref() == Ok("1"),
        hover: None,
        miss_release: false,
        corps_first: std::env::var("ECH_REINFORCEMENT_CORPS_FIRST").as_deref() == Ok("1"),
        handoff: std::env::var("ECH_HANDOFF_ROUTE").as_deref() == Ok("1"),
        intelligence: std::env::var("ECH_INTELLIGENCE_ROUTE").as_deref() == Ok("1"),
        pending: std::env::var("ECH_HANDOFF_PENDING").as_deref() == Ok("1"),
        frame: 0,
        step: 0,
        waiting: 0,
        gesture: None,
        escape: false,
        chord: None,
        released_chord: None,
        retained: None,
        before: None,
        destination: None,
        digest: String::new(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_systems(
        PreUpdate,
        inject
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    );
    if std::env::var("ECH_OPERATIONAL_V3_ROUTE").as_deref() == Ok("recovery") {
        operational_v3::install(app);
    }
    if std::env::var_os("ECH_INTERFACE_CAPTURE").is_some() {
        interface::install(app);
    } else {
        if std::env::var("ECH_OPPONENT_ROUTE").as_deref() == Ok("1") {
            opponent::install(app);
        } else if std::env::var("ECH_MILAN_ROUTE").as_deref() == Ok("1") {
            assert_eq!(side, FactionId::SideA);
            milan::install(app);
        }
        app.add_systems(Last, advance_route);
    }
}

fn inject(
    mut run: ResMut<Run>,
    mut windows: Query<&mut Window>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    buttons.clear();
    keys.clear();
    if std::mem::take(&mut run.escape) {
        keys.press(KeyCode::Escape);
    } else {
        keys.release(KeyCode::Escape);
    }
    if let Some(code) = run.released_chord.take() {
        keys.release(code);
        keys.release(KeyCode::ShiftLeft);
    }
    if let Some(code) = run.chord.take() {
        if code == KeyCode::Enter {
            keys.press(KeyCode::ShiftLeft);
        }
        keys.press(code);
        run.released_chord = Some(code);
    }
    let mut point = run.hover;
    if let Some(mut gesture) = run.gesture.take() {
        let drag = gesture.start != gesture.end;
        let finish = if drag { 4 } else { 1 };
        point = Some(if gesture.frame == 0 {
            gesture.start
        } else {
            gesture.end
        });
        if gesture.frame == 0 {
            if gesture.ctrl {
                keys.press(KeyCode::ControlLeft);
            }
            buttons.press(gesture.button);
        }
        if gesture.frame == finish {
            if std::mem::take(&mut run.miss_release) {
                let drift = if run.side == FactionId::SideA {
                    Vec2::X
                } else {
                    Vec2::Y
                };
                point = Some(gesture.end + drift * 120.);
            }
            buttons.release(gesture.button);
        } else {
            gesture.frame += 1;
            run.gesture = Some(gesture);
        }
    } else {
        keys.release(KeyCode::ControlLeft);
    }
    for mut window in &mut windows {
        // Model an active window during injected gestures. The Windows runner
        // can leave a newly created window behind another foreground process.
        // This modifies only Bevy input in opt-in capture sessions.
        if (point.is_some() || keys.just_pressed(KeyCode::KeyU)) && !window.focused {
            eprintln!("Injecting WindowFocused for the native probe");
            window.bypass_change_detection().focused = true;
        }
        window
            .bypass_change_detection()
            .set_physical_cursor_position(point.map(|p| p.as_dvec2()));
    }
}

fn game(world: &World) -> &GameState {
    world.resource::<SimulationResource>().state()
}

fn capture_frame(world: &mut World, name: &str) {
    let path = world.resource::<Run>().path.join(format!("{name}.ppm"));
    save_screenshot(world, path);
}

fn centre(world: &mut World, entity: Entity) -> Vec2 {
    assert!(
        rendered_entity(world, entity),
        "not a complete enabled button {entity:?}"
    );
    world.get::<UiGlobalTransform>(entity).unwrap().translation
}

fn click(world: &mut World, entity: Entity, button: MouseButton, ctrl: bool) {
    let start = centre(world, entity);
    click_at(world, start, button, ctrl);
}

fn click_tray(world: &mut World, logical: Vec2, ctrl: bool) {
    let point = physical_point(world, logical);
    click_at(world, point, MouseButton::Left, ctrl);
}

fn click_at(world: &mut World, start: Vec2, button: MouseButton, ctrl: bool) {
    world.resource_mut::<Run>().gesture = Some(Gesture {
        start,
        end: start,
        button,
        ctrl,
        frame: 0,
    });
}

fn click_label(world: &mut World, label: &str) {
    let entity =
        rendered_button(world, label).unwrap_or_else(|| panic!("missing visible '{label}'"));
    click(world, entity, MouseButton::Left, false);
}

fn open_roster(world: &mut World) {
    let entity = button(
        world,
        StrategicControl::Notification(NotificationKind::IndependentCommands),
    );
    click(world, entity, MouseButton::Left, false);
}

/// Scroll clipped rows into view, then wait for the next real layout pass.
fn reveal(world: &mut World, entity: Entity, panel: HudPanel) -> bool {
    if rendered_entity(world, entity) {
        return true;
    }
    let bounds = world
        .resource::<HudLayout>()
        .rect(panel)
        .expect("visible panel");
    let scale = world
        .query::<&Window>()
        .single(world)
        .unwrap()
        .scale_factor()
        * world.resource::<UiScale>().0;
    let y = world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .translation
        .y
        / scale;
    let enabled = world.get::<UiButtonEnabled>(entity).map(|b| b.0);
    eprintln!("Scrolling {panel:?} to {entity:?} at y={y}, enabled={enabled:?}");
    for (role, mut pos) in world
        .query::<(&HudPanel, &mut ScrollPosition)>()
        .iter_mut(world)
    {
        if *role == panel {
            pos.y = (pos.y + y - bounds.center().y).max(0.);
        }
    }
    false
}

fn select_row(world: &mut World, id: FormationId, ctrl: bool) -> bool {
    // The alert first opens the upward roster. Keep exercising the original
    // Organisation workflow through its visible Manage control.
    if crate::command_tray::probe_open(world) == Some(None) {
        let point = crate::command_tray::probe_manage(world).expect("tray Manage button");
        click_tray(world, point, false);
        return false;
    }
    assert!(world.resource::<HudLayout>().visible(HudPanel::Assignment));
    let row = personnel_ui::independent_row_entity(world, id)
        .unwrap_or_else(|| panic!("missing independent {id:?}"));
    if !reveal(world, row, HudPanel::Assignment) {
        return false;
    }
    click(world, row, MouseButton::Left, ctrl);
    true
}

fn assert_selection(world: &World, ids: &[FormationId]) {
    let selection = world.resource::<FormationSelection>();
    let actual = selection.iter().collect::<Vec<_>>();
    assert!(
        actual.len() == ids.len() && ids.iter().all(|&id| selection.contains(id)),
        "selection {actual:?}, expected {ids:?}"
    );
    assert!(world.resource::<MapSelection>().units().is_empty());
    assert!(world.resource::<CommandQueue>().is_empty());
}

fn action(world: &mut World, action: ToolbarAction) -> bool {
    let id = world
        .query::<(Entity, &ToolbarAction)>()
        .iter(world)
        .find_map(|(id, a)| (*a == action).then_some(id))
        .unwrap();
    if !reveal(world, id, HudPanel::Operations) {
        return false;
    }
    click(world, id, MouseButton::Left, false);
    true
}

fn configure(world: &mut World) {
    let width = std::env::var("ECH_STRATEGIC_WIDTH")
        .unwrap_or_else(|_| "1920".into())
        .parse::<u32>()
        .unwrap();
    assert!(matches!(width, 1280 | 1920 | 2560));
    let scale = std::env::var("ECH_REINFORCEMENT_SCALE")
        .unwrap_or_else(|_| "1".into())
        .parse::<f32>()
        .unwrap();
    assert!((0.5..=2.).contains(&scale));
    world.resource_mut::<OperationalUiTheme>().configured_scale = scale;
    let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
    window.resizable = false;
    window.resolution.set_scale_factor_override(Some(1.));
    window.resolution.set(width as f32, width as f32 * 9. / 16.);
    let run = world.resource::<Run>();
    eprintln!(
        "Project Echelon reinforcement capture {width}px, scale {scale}, {:?}, Corps-first {}",
        run.side, run.corps_first
    );
}

fn stage_line(world: &mut World, side: FactionId) {
    let edges = if world.contains_resource::<milan::Trace>() {
        case::front_rows(side, -6..=1)
    } else {
        case::front(side)
    };
    world.resource_scope(
        |world, mut tool: Mut<crate::frontline::FrontLineToolState>| {
            tool.stage_frontline_stroke(game(world), edges);
        },
    );
    focus_boundary(world);
}

fn focus_boundary(world: &mut World) {
    let at = crate::offensive::world_cell(game(world), MicroHexCoord::new(0, -2)).unwrap();
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(at);
    if let Projection::Orthographic(projection) = &mut *world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .single_mut(world)
        .unwrap()
    {
        projection.scale = 0.68;
    }
}

fn drag_to_card(world: &mut World, source: FormationId, army: FormationId) -> bool {
    let row = personnel_ui::independent_row_entity(world, source).unwrap();
    if !reveal(world, row, HudPanel::Assignment) {
        return false;
    }
    let card = command_cards::card_entity(world, army).expect("Army card drop target");
    let gesture = Gesture {
        start: centre(world, row),
        end: centre(world, card),
        button: MouseButton::Left,
        ctrl: false,
        frame: 0,
    };
    world.resource_mut::<Run>().gesture = Some(gesture);
    true
}

fn advance_route(world: &mut World) {
    if session::active_scenario(world) != Some(session::Scenario::ItalyFreePlay) {
        return;
    }
    let mut run = world.resource_mut::<Run>();
    run.frame += 1;
    let step = run.step;
    assert!(run.frame < 1600, "reinforcement probe timed out at {step}");
    if !run.frame.is_multiple_of(7) {
        return;
    }
    run.waiting += 1;
    assert!(run.waiting <= 20, "reinforcement probe blocked at {step}");
    if route_step(world, step) {
        eprintln!("Reinforcement step {step} completed");
        let mut run = world.resource_mut::<Run>();
        run.step += 1;
        run.waiting = 0;
    }
}

fn route_step(world: &mut World, step: u8) -> bool {
    use ToolbarAction as A;
    if let Ok(route) = std::env::var("ECH_OPERATIONAL_V3_ROUTE") {
        return operational_v3::advance(world, step, &route);
    }
    if let Ok(name) = std::env::var("ECH_FRONTAGE_REVIEW") {
        return milan::review(world, step, &name);
    }
    if world.contains_resource::<opponent::Trace>() {
        return opponent::advance(world, step);
    }
    let run = world.resource::<Run>();
    let side = run.side;
    if step >= 15 && std::env::var("ECH_RAPID_ROUTE").as_deref() == Ok("1") {
        return rapid::advance(world, step, side);
    }
    if run.production {
        return production_route(world, step);
    }
    if run.intelligence {
        return intelligence::advance(world, step);
    }
    if run.frontline && step >= 16 {
        return frontline::advance(world, step);
    }
    if world.contains_resource::<milan::Trace>() && step >= 23 {
        return milan::advance(world, step);
    }
    let corps_first = run.corps_first;
    let retained = run.retained;
    let [first, second, third, fourth, division] = case::roots(side);
    let army = |world: &World| case::unique(game(world), side, FormationKind::Army);
    match step {
        0 => configure(world),
        1 if side == FactionId::SideB => {
            open(world, StrategicControl::Resource(ResourceKind::Country))
        }
        2 if side == FactionId::SideB => return commands::switch_to_b(world),
        1 | 2 => {}
        3 => {
            assert_eq!(
                world.resource::<SimulationResource>().player_faction(),
                Some(side)
            );
            assert_eq!(game(world).clock().elapsed().value(), 0);
            open_roster(world);
        }
        4 => return select_row(world, first, false),
        5 => {
            assert_selection(world, &[first]);
            return select_row(world, second, true);
        }
        6 => {
            assert_selection(world, &[first, second]);
            if corps_first {
                click_label(world, "+  New Corps");
            }
        }
        7 if corps_first => {
            capture_frame(world, "01-corps-review");
            click_label(world, "Confirm");
        }
        8 if corps_first => {
            let corps = case::unique(game(world), side, FormationKind::ArmyCorps);
            assert_eq!(case::battalions(game(world), corps), 12);
            world.resource_mut::<Run>().retained = Some(corps);
            open_roster(world);
        }
        7 | 8 => {}
        9 => return select_row(world, third, !corps_first),
        10 => return select_row(world, fourth, true),
        11 => {
            if let Some(corps) = retained {
                return select_row(world, corps, true);
            }
        }
        12 => {
            if let Some(corps) = retained {
                assert_selection(world, &[third, fourth, corps]);
            } else {
                assert_selection(world, &[first, second, third, fourth]);
            }
            capture_frame(world, "02-selection");
            click_label(world, "+  New Army");
        }
        13 => {
            capture_frame(world, "03-army-review");
            click_label(world, "Confirm");
        }
        14 => {
            let id = case::army_with_two_corps(game(world), side, retained);
            let card = command_cards::card_entity(world, id).expect("Army card");
            click(world, card, MouseButton::Left, false);
        }
        15 => {
            assert_selection(world, &[army(world)]);
            capture_frame(world, "04-army-25");
            return action(world, A::FrontLine);
        }
        16 => stage_line(world, side),
        17 => return action(world, A::ConfirmFrontLine),
        18 => {
            let state = game(world);
            let line = state.front_line_order_for_formation(army(world)).unwrap();
            assert_eq!(state.army_delegation(line.id()).unwrap().children.len(), 2);
            capture_frame(world, "05-sectors");
            return action(world, A::OffensiveLine);
        }
        19 => world.resource_scope(|world, mut tool: Mut<crate::offensive::OffensiveTool>| {
            let cells = if world.contains_resource::<milan::Trace>() {
                milan::objective()
            } else {
                case::objective(side)
            };
            tool.stage_offensive_stroke(game(world), &cells);
        }),
        20 => return action(world, A::ConfirmOffensive),
        21 => return action(world, A::AggressivePosture),
        22 => return action(world, A::TenPercentReserve),
        23 => return action(world, A::ExecuteOffensive),
        24 => {
            for _ in 0..2 {
                world
                    .resource_mut::<SimulationResource>()
                    .advance_one_tick();
            }
        }
        25 => {
            let before = game(world).clone();
            let destination = case::target(&before, side);
            let mut run = world.resource_mut::<Run>();
            run.before = Some(before);
            run.destination = Some(destination);
            capture_frame(world, "06-execution");
            open_roster(world);
        }
        26 => return select_row(world, division, false),
        27 => {
            assert_selection(world, &[division]);
            let id = army(world);
            if corps_first {
                return drag_to_card(world, division, id);
            }
        }
        28 if corps_first => {
            assert_selection(world, &[division]);
            let destination = run.destination.unwrap();
            assert!(personnel_ui::destination_row_entity(world, destination).is_some());
            capture_frame(world, "07-drop");
            world.resource_mut::<Run>().escape = true;
        }
        28 => {}
        29 if corps_first => {
            assert_selection(world, &[division]);
            let destination = run.destination.unwrap();
            assert!(
                personnel_ui::destination_row_entity(world, destination).is_none(),
                "Escape did not cancel"
            );
            assert!(world.resource::<HudLayout>().visible(HudPanel::Assignment));
            click_label(world, "Panels");
        }
        29 => {}
        30 => {
            assert_selection(world, &[division]);
            if corps_first {
                assert!(!world.resource::<HudLayout>().visible(HudPanel::Assignment));
            }
            let id = army(world);
            let card = command_cards::card_entity(world, id).expect("right-click target");
            capture_frame(world, "08-ready-to-reinforce");
            click(world, card, MouseButton::Right, false);
        }
        31 => {
            assert_selection(world, &[division]);
            assert!(
                run.before.as_ref() == Some(game(world)),
                "right click leaked an order"
            );
            let target = run.destination.unwrap();
            let row = personnel_ui::destination_row_entity(world, target).expect("Army chooser");
            if !reveal(world, row, HudPanel::Assignment) {
                return false;
            }
            capture_frame(world, "09-corps-chooser");
            click(world, row, MouseButton::Left, false);
        }
        32 => {
            assert_selection(world, &[division]);
            assert!(
                run.before.as_ref() == Some(game(world)),
                "preview leaked an order"
            );
            capture_frame(world, "10-review");
            click_label(world, "Confirm");
        }
        33 => {
            case::verify(
                run.before.as_ref().unwrap(),
                game(world),
                side,
                run.destination.unwrap(),
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            capture_frame(world, "11-joined");
        }
        34 => {
            let id = army(world);
            let card = command_cards::selection_entity(world, id)
                .expect("reinforced Army card or ancestor link");
            click(world, card, MouseButton::Left, false);
        }
        35 => {
            assert_selection(world, &[army(world)]);
            capture_frame(world, "12-army-34");
            let hash = digest(world);
            world.resource_mut::<Run>().digest = hash;
            save_load::open_save(world);
            save_load::probe_enter_save_name(world, "Reinforcement");
        }
        36 => save_load::probe_submit_save(world),
        37 if !save_load::probe_saved_notice(world) => return false,
        37 => {
            save_load::probe_close_notice(world);
            save_load::open_load(world);
        }
        38 => return save_load::probe_select_named_load(world, "Reinforcement"),
        39 => save_load::probe_submit_load(world),
        40 if !save_load::probe_loaded_notice(world) => return false,
        40 => save_load::probe_close_notice(world),
        41 => {
            assert_eq!(run.digest, digest(world));
            assert_eq!(
                world.resource::<SimulationResource>().player_faction(),
                Some(side)
            );
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            case::assert_held_out(game(world), side, run.destination.unwrap());
            capture_frame(world, "13-reloaded");
        }
        42 => personnel_ui::inspect(world, division),
        43 => {
            assert_selection(world, &[division]);
            capture_frame(world, "14-outside");
        }
        44.. if run.handoff => return handoff::advance(world, step),
        44 => click_label(world, "Join frontline"),
        45 => {
            let state = game(world);
            let source = state
                .front_line_order_for_formation(run.destination.unwrap())
                .unwrap();
            assert!(source.participating_formations().contains(&division));
            assert!(state.reinforcement_front(division).is_none());
            for plan in run.before.as_ref().unwrap().offensive_plans() {
                assert_eq!(
                    plan.execution.participants,
                    state
                        .offensive_plan(plan.id)
                        .unwrap()
                        .execution
                        .participants
                );
            }
            capture_frame(world, "15-explicit-frontline");
        }
        _ => {
            eprintln!(
                "Project Echelon reinforcement PASS {side:?}, Corps-first={corps_first}, identical reload {}. Framework pointer input, sampled map strokes and save handlers. No physical mouse acceptance.",
                run.digest
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}

fn production_route(world: &mut World, step: u8) -> bool {
    let supply = StrategicControl::Resource(ResourceKind::Supply);
    let owner = world
        .resource::<SimulationResource>()
        .strategic_country()
        .unwrap();
    let report = game(world).production_report(owner).unwrap();
    match step {
        0 => configure(world),
        1 => {
            let entity = button(world, supply);
            let position = centre(world, entity);
            world.resource_mut::<Run>().hover = Some(position);
        }
        2..=6 => {}
        7 => {
            inspect_tooltip(world, &["32,000", "Produced", "Delivered"]);
            capture_frame(world, "01-supply");
        }
        8 => {
            world.resource_mut::<Run>().hover = None;
            let entity = button(world, supply);
            click(world, entity, MouseButton::Left, false);
        }
        9 | 10 | 11 | 12 | 16 => {
            let add = step == 16;
            assert_eq!(report.assigned, 13_u32.saturating_sub(u32::from(step)));
            let entity = commands::factory_button(world, add);
            if !reveal(world, entity, HudPanel::Personnel) {
                return false;
            }
            if step == 9 {
                capture_frame(world, "02-production");
            }
            if step == 10 {
                capture_frame(world, "03-unassigned");
            }
            click(world, entity, MouseButton::Left, false);
        }
        13 | 14 => {
            assert_eq!(report.assigned, 0);
            if step == 14 {
                capture_frame(world, "04-critical");
            }
            let ticks = if step == 13 { 16 * 96 } else { 3 * 96 };
            for _ in 0..ticks {
                world
                    .resource_mut::<SimulationResource>()
                    .advance_one_tick();
            }
        }
        15 => {
            assert_eq!(game(world).country(owner).unwrap().national_supply, 0);
            capture_frame(world, "05-exhausted");
        }
        17 => {
            assert_eq!(report.assigned, 1);
            for _ in 0..96 {
                world
                    .resource_mut::<SimulationResource>()
                    .advance_one_tick();
            }
        }
        18 => {
            assert_eq!(
                (report.recent.produced, report.recent.delivered),
                (600, 600)
            );
            capture_frame(world, "06-limited-delivery");
        }
        19..=22 => {}
        _ => {
            world.write_message(AppExit::Success);
        }
    }
    true
}
