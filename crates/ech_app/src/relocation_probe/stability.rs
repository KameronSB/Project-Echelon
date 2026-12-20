//! Manual Free Play pointer routes. Only the view and framework input are
//! supplied by the harness. Every order travels through a rendered control.
use super::*;
use ech_core::MicroHexCoord as Cell;
use ech_sim::{FormationKind, FrontLineEdge, HexDirection};

const FIRST: FormationId = FormationId::new(110);
const SECOND: FormationId = FormationId::new(130);
const THIRD: FormationId = FormationId::new(140);
const ASSEMBLY: Cell = Cell::new(-7, 6);
const SECOND_ASSEMBLY: Cell = Cell::new(-5, 1);

#[derive(Clone, Copy, Debug)]
enum Step {
    Hq(FormationId, bool),
    Card(FormationId, bool),
    Root(FormationKind),
    Oob(FormationId, bool),
    OobArmy,
    CloseAssignment,
    Assign,
    VerifyTransfer,
    AcceptMarch,
    Withdraw,
    VerifyWithdrawal,
    Pending,
    Cancelled,
    CloseReports,
    Button(&'static str),
    Move(Cell),
    Speed,
    Pause,
    Arrive,
    Draw,
    Stroke,
    Commit,
    WaitFront(usize),
    CheckPair(FormationId, FormationId),
    CheckMarch(usize),
    Snapshot(&'static str),
    Finish,
}

#[derive(Resource)]
struct Run {
    steps: Vec<Step>,
    index: usize,
    phase: u32,
    frame: u32,
    directory: PathBuf,
    start: Instant,
    point: Option<Vec2>,
    stroke: Option<(Vec2, Vec2)>,
    before: Option<GameState>,
}

pub(super) fn install(app: &mut App, directory: PathBuf, route: &str) {
    use Step::*;
    let mut steps = Vec::new();
    let transfer = [
        Assign,
        Snapshot("transfer-review"),
        Button("Confirm"),
        VerifyTransfer,
        Snapshot("transfer"),
    ];
    let travel = [Speed, Pause, Arrive, Pause, Snapshot("04-hold")];
    match route {
        "ux-active-transfer" | "ux-held-transfer" => {
            steps.extend([Snapshot("opening"), Button("Panels"), Snapshot("shelf")]);
            steps.extend(transfer);
            steps.extend(travel);
        }
        "ux-idle-army" => {
            steps.extend([
                Button("OOB"),
                OobArmy,
                Snapshot("oob"),
                Button("OOB"),
                Move(SECOND_ASSEMBLY),
                Snapshot("army"),
                AcceptMarch,
                CheckMarch(1),
            ]);
            steps.extend(travel);
        }
        "march-pending" => steps.extend([
            Pending,
            Button("Organise"),
            Snapshot("pending"),
            Button("Cancel pending handoff"),
            Cancelled,
            Snapshot("cancelled"),
        ]),
        "ux-hold-front" => steps.extend([Snapshot("04-hold"), Button("Panels")]),
        _ => {
            let pair = if route == "flow" {
                (SECOND, THIRD)
            } else {
                (FIRST, SECOND)
            };
            match route {
                "multi" => steps.extend([Hq(FIRST, false), Hq(SECOND, true)]),
                "ctrl" => steps.extend([Card(FIRST, false), Hq(SECOND, true)]),
                "ux-multi" => steps.push(Hq(SECOND, true)),
                "oob" => steps.extend([Button("OOB"), Oob(FIRST, false), Oob(SECOND, true)]),
                "cards" | "corps" | "army" | "flow" => {
                    steps.extend([Card(pair.0, false), Card(pair.1, true)])
                }
                _ => panic!("unknown stability route {route}"),
            }
            steps.extend([Snapshot("01-selected"), CheckPair(pair.0, pair.1)]);
            let command = matches!(route, "corps" | "army" | "flow");
            if command {
                let army = route == "army";
                steps.extend([
                    Button(if army { "+  New Army" } else { "+  New Corps" }),
                    Button("Confirm"),
                    Root(if army {
                        FormationKind::Army
                    } else {
                        FormationKind::ArmyCorps
                    }),
                    Snapshot("02-command"),
                ]);
            }
            if route == "flow" {
                steps.extend([CloseReports, Card(FIRST, false)]);
            }
            steps.extend([
                Move(ASSEMBLY),
                Snapshot("03-order"),
                CheckMarch(if command { 1 } else { 2 }),
            ]);
            steps.extend(travel);
            if route == "flow" {
                steps.extend(transfer);
                steps.push(Root(FormationKind::ArmyCorps));
            }
        }
    }
    if matches!(route, "corps" | "flow" | "ux-hold-front") {
        steps.extend([
            CloseReports,
            Draw,
            Stroke,
            Snapshot("05-review"),
            Commit,
            Speed,
            Pause,
            WaitFront(if route == "flow" { 27 } else { 18 }),
            Pause,
            Snapshot("06-held"),
        ]);
    }
    if route == "flow" {
        steps.extend([
            Withdraw,
            Snapshot("07-withdraw"),
            Button("Confirm"),
            VerifyWithdrawal,
            CloseAssignment,
            Root(FormationKind::ArmyCorps),
            CloseReports,
            Snapshot("07-ready"),
            Move(SECOND_ASSEMBLY),
            Snapshot("07-ordered"),
            CheckMarch(1),
            Pause,
            Arrive,
            Pause,
            Snapshot("08-remarch"),
        ]);
    }
    steps.push(Finish);
    fs::create_dir_all(&directory).unwrap();
    app.insert_resource(Run {
        steps,
        index: 0,
        phase: 0,
        frame: 0,
        directory,
        start: Instant::now(),
        point: None,
        stroke: None,
        before: None,
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, prepare_view)
    .add_session_systems(Last, verify)
    .add_systems(
        PreUpdate,
        inject
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    );
}

fn state(world: &World) -> &GameState {
    world.resource::<SimulationResource>().state()
}

fn hq(world: &World, id: FormationId) -> UnitId {
    state(world).oob().formation(id).unwrap().hq_unit().unwrap()
}

fn command(world: &World, kind: FormationKind) -> FormationId {
    state(world)
        .oob()
        .formations()
        .filter(|f| f.faction() == FactionId::SideA && f.kind() == kind)
        .map(|f| f.id())
        .max()
        .expect("formed command")
}

fn prepare_view(world: &mut World) {
    let mut run = world.resource_mut::<Run>();
    run.frame += 1;
    if run.frame == 1 {
        resize(world, 1920., 1080., 1.);
        world
            .resource_mut::<crate::overview::Overview>()
            .force_micro();
        world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
        for mut projection in world
            .query_filtered::<&mut Projection, With<Camera3d>>()
            .iter_mut(world)
        {
            if let Projection::Orthographic(ref mut ortho) = *projection {
                ortho.scale = 0.60;
            }
        }
    }
    let run = world.resource::<Run>();
    if run.phase != 0 || run.index == 0 && run.frame != 2 {
        return;
    }
    let step = run.steps[run.index];
    if matches!(step, Step::OobArmy | Step::Oob(..)) {
        let id = if let Step::Oob(id, _) = step {
            id
        } else {
            command(world, FormationKind::Army)
        };
        let name = state(world)
            .oob()
            .formation(id)
            .unwrap()
            .technical_label()
            .to_owned();
        world
            .resource_mut::<crate::oob_panel::OobPanelState>()
            .configure_hierarchy_probe_view(&name);
    }
    if matches!(step, Step::Assign | Step::Draw | Step::Pending) {
        let before = state(world).clone();
        world.resource_mut::<Run>().before = Some(before);
    }
    let point = match step {
        Step::Hq(id, _) => state(world).unit(hq(world, id)).unwrap().position(),
        Step::Move(c) => c,
        Step::Draw => Cell::new(0, 0),
        _ => return,
    };
    focus(world, point);
}

fn center(world: &mut World, entity: Entity) -> Vec2 {
    let ratio = world
        .query::<&Window>()
        .single(world)
        .unwrap()
        .scale_factor()
        * world.resource::<UiScale>().0;
    world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .affine()
        .translation
        / ratio
}

fn boundary(world: &mut World, r: i32, dr: i32) -> Vec2 {
    let edge = FrontLineEdge::new(
        Cell::new(0, r),
        Cell::new(1, r + dr),
        if dr == 0 {
            HexDirection::East
        } else {
            HexDirection::NorthEast
        },
    );
    let pos = crate::frontline::probe_midpoint(state(world), edge);
    let (cam, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .unwrap();
    cam.world_to_viewport(transform, pos).unwrap() / world.resource::<UiScale>().0
}

fn locate(world: &mut World, step: Step) -> Vec2 {
    let entity = match step {
        Step::Hq(id, _) => {
            let unit = hq(world, id);
            return world
                .resource::<MicroCounterDiagnostics>()
                .counters
                .iter()
                .find(|c| c.headquarters == Some(unit))
                .expect("visible physical HQ")
                .rect
                .center();
        }
        Step::Card(id, _) => crate::command_cards::card_entity(world, id),
        Step::Root(kind) => crate::command_cards::card_entity(world, command(world, kind)),
        Step::Assign => {
            crate::command_cards::card_entity(world, command(world, FormationKind::ArmyCorps))
        }
        Step::OobArmy => {
            return crate::oob_panel::probe_formation_row_point(
                world,
                command(world, FormationKind::Army),
            )
            .unwrap();
        }
        Step::AcceptMarch => return button_point(world, RelocationAction::Confirm).unwrap(),
        Step::Oob(id, _) => return crate::oob_panel::probe_formation_row_point(world, id).unwrap(),
        Step::CloseAssignment => crate::hud_probe::rendered_button(world, "Panels"),
        Step::Button(text) => crate::hud_probe::rendered_button(world, text),
        Step::Move(cell) => return map_point(world, cell).unwrap(),
        Step::Speed => {
            return button_point(world, ClockButtonAction::SelectSpeed(SpeedLevel::Five)).unwrap();
        }
        Step::Pause => return button_point(world, ClockButtonAction::PauseToggle).unwrap(),
        Step::CloseReports => return crate::command_tray::probe_close(world).unwrap(),
        Step::Draw => return button_point(world, ToolbarAction::FrontLine).unwrap(),
        Step::Commit => return button_point(world, ToolbarAction::ConfirmFrontLine).unwrap(),
        _ => unreachable!(),
    }
    .unwrap_or_else(|| panic!("missing visible action {step:?}"));
    center(world, entity)
}

fn inject(world: &mut World) {
    let run = world.resource::<Run>();
    let (step, phase, frame) = (run.steps[run.index], run.phase, run.frame);
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    if frame < 70 {
        return;
    }
    let double = matches!(step, Step::Hq(..));
    let press = phase == 8 || double && phase == 10;
    if press && matches!(step, Step::Withdraw) {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyV);
    }
    let release = if matches!(step, Step::Stroke) {
        phase == 16
    } else {
        phase == 9 || double && phase == 11
    };
    let cursor = match step {
        Step::CloseAssignment
            if !world
                .resource::<crate::hud::HudLayout>()
                .visible(crate::hud::HudPanel::Assignment) =>
        {
            None
        }
        Step::CloseReports if crate::command_tray::probe_open(world).is_none() => None,
        Step::Stroke if (8..=16).contains(&phase) => {
            if press {
                let ends = (boundary(world, -4, -1), boundary(world, 3, 0));
                world.resource_mut::<Run>().stroke = Some(ends);
            }
            let (start, end) = world.resource::<Run>().stroke.unwrap();
            Some(start.lerp(end, (phase - 8) as f32 / 8.))
        }
        Step::Hq(..)
        | Step::Card(..)
        | Step::Root(_)
        | Step::Assign
        | Step::OobArmy
        | Step::Oob(..)
        | Step::CloseAssignment
        | Step::AcceptMarch
        | Step::Button(_)
        | Step::Move(_)
        | Step::Speed
        | Step::Pause
        | Step::Draw
        | Step::CloseReports
        | Step::Commit
            if press || release =>
        {
            if press {
                let pos = locate(world, step);
                world.resource_mut::<Run>().point = Some(pos);
            }
            world.resource::<Run>().point
        }
        _ => None,
    };
    let scale = world.resource::<UiScale>().0;
    for mut w in world.query::<&mut Window>().iter_mut(world) {
        w.bypass_change_detection().focused = true;
        w.bypass_change_detection()
            .set_cursor_position(cursor.map(|p| p * scale));
    }
    if cursor.is_some() {
        if double && release {
            eprintln!(
                "HQ release {step:?} {:.4} s at {cursor:?}",
                world.resource::<Time>().elapsed_secs_f64()
            );
        }
        if matches!(
            step,
            Step::Hq(_, true) | Step::Card(_, true) | Step::Oob(_, true) | Step::Assign
        ) {
            world
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
        }
        let button = if matches!(step, Step::Move(_) | Step::Assign) {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(button);
        if !press {
            mouse.clear();
        }
        if release {
            mouse.release(button);
        }
    }
}

fn live_plans(game: &GameState) -> impl Iterator<Item = &ech_sim::RelocationPlan> {
    game.relocation_plans().filter(|p| {
        p.participants
            .iter()
            .any(|u| game.relocation_owner(u.unit_id) == Some(p.id))
    })
}

fn verify(world: &mut World) {
    let run = world.resource::<Run>();
    assert!(
        run.start.elapsed().as_secs() < 240,
        "native workflow timed out"
    );
    if run.frame < 70 {
        return;
    }
    let (step, phase) = (run.steps[run.index], run.phase);
    let game = state(world);
    let tick = game.clock().elapsed().value();
    if matches!(step, Step::Arrive) {
        assert!(live_plans(game).next().is_some());
        assert!(
            live_plans(game).all(|p| tick < p.issued_at.value() + 750),
            "march did not complete"
        );
        if !live_plans(game).all(|plan| plan.status == RelocationStatus::Completed) {
            return;
        }
        for plan in live_plans(game) {
            for p in &plan.participants {
                assert_eq!(game.unit(p.unit_id).unwrap().position(), p.destination);
                assert_eq!(game.relocation_owner(p.unit_id), Some(plan.id));
            }
        }
    } else if let Step::WaitFront(expected) = step {
        let before = run.before.as_ref().unwrap();
        assert!(
            tick < before.clock().elapsed().value() + 1000,
            "front never physically deployed"
        );
        let line = game.front_line_orders().next().expect("authored line");
        if game
            .physical_frontage_observation(line.id())
            .is_none_or(|o| o.occupied() < 8)
        {
            return;
        }
        assert_eq!(line.deployment().unit_ids().len(), expected);
        assert!(live_plans(game).next().is_none());
        let moved = before
            .effective_operational_manoeuvre_battalion_ids(FIRST)
            .into_iter()
            .filter(|&id| before.unit(id).unwrap().position() != game.unit(id).unwrap().position())
            .count();
        eprintln!(
            "Physical frontage held={} assigned={expected} First Division moved={moved} live marches=0",
            game.physical_frontage_observation(line.id())
                .unwrap()
                .occupied()
        );
        assert!(moved > 0);
        assert!(
            line.deployment()
                .unit_ids()
                .iter()
                .all(|&id| game.relocation_owner(id).is_none())
        );
    } else if phase < if matches!(step, Step::Stroke) { 23 } else { 16 } {
        world.resource_mut::<Run>().phase += 1;
        return;
    }
    let selected = world
        .resource::<FormationSelection>()
        .iter()
        .collect::<Vec<_>>();
    eprintln!(
        "Project Echelon {step:?} t{tick} selected={selected:?}, physical={:?} plans={} {}",
        world.resource::<MapSelection>().units(),
        game.relocation_plans().count(),
        world.resource::<RelocationUi>().feedback
    );
    match step {
        Step::Snapshot(name) => {
            crate::hud_probe::save_screenshot(world, run.directory.join(format!("{name}.ppm")))
        }
        Step::CheckPair(a, b) => {
            assert_eq!(selected, [a, b]);
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert!(world.resource::<CommandQueue>().is_empty());
        }
        Step::CheckMarch(n) => {
            let roots = live_plans(game)
                .map(|p| p.preview.request.formation)
                .collect::<Vec<_>>();
            assert_eq!(roots.len(), n);
            assert_eq!(roots, selected);
            assert_eq!(
                live_plans(game)
                    .map(|p| p.preview.request.hq_destination)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                n
            );
            for plan in live_plans(game) {
                assert!(
                    plan.participants
                        .iter()
                        .all(|p| game.relocation_owner(p.unit_id) == Some(plan.id))
                );
            }
        }
        Step::OobArmy => assert_eq!(selected, [command(world, FormationKind::Army)]),
        Step::VerifyTransfer => {
            let before = run.before.as_ref().unwrap();
            let corps = command(world, FormationKind::ArmyCorps);
            assert_eq!(
                game.oob()
                    .effective_parent(FIRST, game.clock().elapsed())
                    .unwrap()
                    .id(),
                corps
            );
            assert_eq!(
                game.handoff_for(FIRST).unwrap().status,
                ech_sim::HandoffStatus::Completed
            );
            let plan = before.formation_relocation(FIRST).unwrap();
            assert_eq!(game.formation_relocation(FIRST), Some(plan));
            for p in &plan.participants {
                assert_eq!(game.relocation_owner(p.unit_id), Some(plan.id));
                assert_eq!(
                    game.unit(p.unit_id).unwrap().position(),
                    before.unit(p.unit_id).unwrap().position()
                );
                assert_eq!(game.order(p.unit_id), before.order(p.unit_id));
            }
        }
        Step::VerifyWithdrawal => {
            let corps = command(world, FormationKind::ArmyCorps);
            assert_eq!(
                game.oob()
                    .effective_parent(FIRST, game.clock().elapsed())
                    .unwrap()
                    .id(),
                corps
            );
            assert_eq!(game.front_line_orders().count(), 0);
            assert_eq!(
                game.handoff_for(corps).unwrap().status,
                ech_sim::HandoffStatus::Completed
            );
        }
        Step::Pending => {
            assert_eq!(
                game.handoff_for(FIRST).unwrap().status,
                ech_sim::HandoffStatus::Waiting(ech_sim::HandoffWait::Relocation)
            );
        }
        Step::Cancelled => {
            assert_eq!(
                game.handoff_for(FIRST).unwrap().status,
                ech_sim::HandoffStatus::Cancelled
            );
            let before = run.before.as_ref().unwrap();
            assert!(game.relocation_plans().eq(before.relocation_plans()));
            for p in &live_plans(before).next().unwrap().participants {
                assert_eq!(
                    game.relocation_owner(p.unit_id),
                    before.relocation_owner(p.unit_id)
                );
                assert_eq!(game.order(p.unit_id), before.order(p.unit_id));
            }
        }
        Step::Finish => {
            assert!(world.resource::<ClockControl>().is_paused());
            eprintln!("Project Echelon stability route PASS");
            world.write_message(AppExit::Success);
            return;
        }
        _ => {}
    }
    let mut run = world.resource_mut::<Run>();
    run.phase = 0;
    run.index += 1;
}
