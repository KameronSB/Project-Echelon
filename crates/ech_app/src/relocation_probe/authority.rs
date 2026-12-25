//! Ordinary Free Play acceptance gate. The setup uses the live command tray
//! and toolbar. In passive mode the HQ and all later input belong to the OS.
use super::*;
use crate::{
    command_tray as tray,
    counter_access::AccessAction,
    counter_ui_probe::command_input::{access_point, unit_group},
    hierarchy_input::HierarchyAction,
    selection::ContextualOrderFeedback,
    simulation::CommandOutcome,
};
use ech_core::MicroHexCoord as Cell;
use ech_sim::{CommandResult, FrontLineEdge, HexDirection};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Warmup,
    Open,
    FirstDivision,
    SecondDivision,
    Corps,
    Confirm,
    Close,
    Draw,
    Stroke,
    Commit,
    OpenStack,
    StackGroup,
    CloseStack,
    SelectOne,
    Rectangle,
    Clear,
    Hq,
    Redeploy,
    Target,
    Speed,
    Resume,
    Observe,
    HandBack,
    Finish,
}

#[derive(Resource)]
struct Gate {
    steps: VecDeque<Step>,
    phase: u32,
    started: Instant,
    directory: PathBuf,
    passive: bool,
    assigned: bool,
    stacked: bool,
    redeploy: bool,
    point: Option<Vec2>,
    before: Option<GameState>,
    contact: bool,
    admitted: Vec<UnitId>,
    captured: Option<u64>,
}

pub(super) fn install(app: &mut App, directory: PathBuf, mode: &str) {
    use Step::*;
    assert!(matches!(
        mode,
        "assigned" | "unassigned" | "stacked" | "selection" | "redeploy"
    ));
    let redeploy = mode == "redeploy";
    let stacked = mode == "stacked";
    let assigned = mode == "assigned" || stacked;
    let passive = std::env::var_os("ECH_AUTHORITY_PASSIVE").is_some();
    let mut steps = VecDeque::from([Warmup]);
    if assigned {
        steps.extend([
            Open,
            FirstDivision,
            SecondDivision,
            Corps,
            Confirm,
            Close,
            Draw,
            Stroke,
            Commit,
        ]);
    }
    if stacked {
        steps.extend([OpenStack, StackGroup, Hq, CloseStack]);
    } else {
        if mode == "selection" {
            steps.extend([SelectOne, Rectangle, Clear]);
        }
        steps.push_back(Hq);
    }
    if redeploy {
        steps.push_back(Redeploy);
    }
    steps.extend([Target, Speed, Resume, Observe]);
    if mode == "selection" || redeploy {
        steps.push_back(HandBack);
    }
    steps.push_back(Finish);
    fs::create_dir_all(&directory).unwrap();
    app.insert_resource(Gate {
        steps,
        phase: 0,
        started: Instant::now(),
        directory,
        passive,
        assigned,
        stacked,
        redeploy,
        point: None,
        before: None,
        contact: false,
        admitted: vec![],
        captured: None,
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, setup)
    .add_session_systems(
        PreUpdate,
        pointer
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    )
    .add_session_systems(Last, verify);
}

fn game(world: &World) -> &GameState {
    world.resource::<SimulationResource>().state()
}

fn subjects(world: &World) -> (FormationId, UnitId, Cell) {
    let side = world
        .resource::<SimulationResource>()
        .player_faction()
        .unwrap();
    let (division, defender) = match side {
        // The deterministic Corps site overlaps the westernmost eligible
        // Division HQ. On Side A that is the second Division, on B the first.
        FactionId::SideA if world.resource::<Gate>().stacked => (130, 2004),
        FactionId::SideA => (110, 2004),
        FactionId::SideB => (210, 1004),
    };
    let owner = FormationId::new(division);
    let hq = game(world)
        .oob()
        .formation(owner)
        .unwrap()
        .hq_unit()
        .unwrap();
    if world.resource::<Gate>().redeploy {
        let target = match side {
            FactionId::SideA => Cell::new(-13, 7),
            FactionId::SideB => Cell::new(13, -7),
        };
        return (owner, hq, target);
    }
    let target = world
        .resource::<Gate>()
        .before
        .as_ref()
        .unwrap_or_else(|| game(world))
        .unit(UnitId::new(defender))
        .unwrap()
        .position();
    (owner, hq, target)
}

fn setup(world: &mut World, mut first: Local<bool>) {
    if !*first {
        *first = true;
        assert_eq!(
            crate::session::active_scenario(world),
            Some(crate::session::Scenario::ItalyFreePlay)
        );
        assert!(world.resource::<crate::session::ActiveReview>().0.is_none());
        assert!(game(world).opponent().is_none());
        assert_eq!(game(world).clock().elapsed().value(), 0);
        assert_eq!(game(world).front_line_orders().count(), 0);
        assert!(world.resource::<ClockControl>().is_paused());
        if !world.resource::<Gate>().passive {
            resize(world, 1920., 1080., 1.);
        }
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
        focus(world, Cell::new(0, 0));
    }
    let gate = world.resource::<Gate>();
    let step = gate.steps[0];
    if gate.phase != 0 {
        return;
    }
    if matches!(step, Step::Hq | Step::OpenStack | Step::SelectOne) && gate.before.is_none() {
        let (owner, hq, target) = subjects(world);
        let state = game(world);
        let side = state.unit(hq).unwrap().faction();
        assert_eq!(
            state.control_at(target),
            Some(TerritorialControl::Controlled(if gate.redeploy {
                side
            } else {
                side.opposite()
            }))
        );
        assert_eq!(
            state.front_line_orders().count(),
            usize::from(gate.assigned)
        );
        if gate.assigned {
            let line = state.front_line_orders().next().unwrap();
            assert_eq!(
                state
                    .oob()
                    .effective_parent(owner, state.clock().elapsed())
                    .unwrap()
                    .id(),
                line.commanding_formation()
            );
            let members = state.effective_operational_manoeuvre_battalion_ids(owner);
            assert_eq!(members.len(), 9);
            assert!(
                members
                    .iter()
                    .all(|u| line.deployment().unit_ids().contains(u))
            );
        }
        eprintln!(
            "Project Echelon gate assigned={} passive={} side={side:?} owner={owner} hq={hq} target={target:?}",
            gate.assigned, gate.passive
        );
        let position = state.unit(hq).unwrap().position();
        let before = state.clone();
        world.resource_mut::<Gate>().before = Some(before);
        focus(world, position);
    } else if step == Step::Target {
        focus(world, subjects(world).2);
    } else if step == Step::Draw {
        focus(world, Cell::new(0, 0));
    }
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
    let pos = crate::frontline::probe_midpoint(game(world), edge);
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .unwrap();
    camera.world_to_viewport(transform, pos).unwrap() / world.resource::<UiScale>().0
}

// Project the same local drag and empty starting cell for the mirrored
// deployment. Using A's cells on B puts the gesture behind the lower HUD.
fn selection_area(world: &World) -> (Cell, Cell) {
    if world.resource::<SimulationResource>().player_faction() == Some(FactionId::SideB) {
        (Cell::new(3, 6), Cell::new(7, -2))
    } else {
        (Cell::new(-3, -6), Cell::new(-7, 2))
    }
}

fn locate(world: &mut World, step: Step) -> Option<Vec2> {
    use Step::*;
    let (owner, hq, target) = subjects(world);
    match step {
        Open => tray::probe_badge(world),
        FirstDivision => tray::probe_row(world, owner),
        SecondDivision => {
            let partner = match owner.value() {
                110 => 130,
                130 => 110,
                210 if world.resource::<Gate>().stacked => 230,
                210 => 240,
                _ => return None,
            };
            tray::probe_row(world, FormationId::new(partner))
        }
        Corps => tray::probe_create(world, HierarchyAction::CreateCorps),
        Confirm => {
            let entity = crate::hud_probe::rendered_button(world, "Confirm")?;
            let scale = world.query::<&Window>().single(world).ok()?.scale_factor()
                * world.resource::<UiScale>().0;
            Some(world.get::<UiGlobalTransform>(entity)?.affine().translation / scale)
        }
        Close => tray::probe_close(world),
        Draw => button_point(world, ToolbarAction::FrontLine),
        Commit => button_point(world, ToolbarAction::ConfirmFrontLine),
        OpenStack => {
            let key = unit_group(world, hq)?;
            access_point(world, AccessAction::Open(key))
        }
        StackGroup => {
            let key = unit_group(world, hq)?;
            access_point(world, AccessAction::Group(key))
        }
        CloseStack => access_point(world, AccessAction::Close),
        Hq if world.resource::<Gate>().stacked => access_point(world, AccessAction::Unit(hq)),
        SelectOne | Hq => world
            .resource::<MicroCounterDiagnostics>()
            .counters
            .iter()
            .find(|c| c.headquarters == Some(hq))
            .map(|c| c.rect.center()),
        Redeploy => button_point(world, ToolbarAction::Redeploy),
        Target => map_point(world, target),
        Clear => map_point(world, selection_area(world).0),
        HandBack => button_point(world, ToolbarAction::ResumePlan),
        Speed => button_point(world, ClockButtonAction::SelectSpeed(SpeedLevel::Three)),
        Resume => button_point(world, ClockButtonAction::PauseToggle),
        _ => None,
    }
}

fn pointer(world: &mut World) {
    use Step::*;
    let gate = world.resource::<Gate>();
    let (step, phase) = (gate.steps[0], gate.phase);
    if gate.passive && gate.before.is_some() {
        return;
    }
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    if step == Close && tray::probe_open(world).is_none()
        || matches!(step, Warmup | Observe | Finish)
    {
        return;
    }
    if step == StackGroup && access_point(world, AccessAction::Unit(subjects(world).1)).is_some() {
        return;
    }
    let stroke = matches!(step, Stroke | Rectangle);
    let press = phase == 8 || step == Hq && phase == 10;
    let release = phase == 9 && !stroke || step == Hq && phase == 11 || stroke && phase == 16;
    let point = if step == Rectangle && (8..=16).contains(&phase) {
        let (start, end) = selection_area(world);
        let start = map_point(world, start).unwrap();
        let end = map_point(world, end).unwrap();
        Some(start.lerp(end, (phase - 8) as f32 / 8.))
    } else if step == Stroke && (8..=16).contains(&phase) {
        Some(boundary(world, -4, -1).lerp(boundary(world, 3, 0), (phase - 8) as f32 / 8.))
    } else if press {
        let point = locate(world, step).unwrap_or_else(|| panic!("missing rendered {step:?}"));
        world.resource_mut::<Gate>().point = Some(point);
        Some(point)
    } else if release {
        world.resource::<Gate>().point
    } else {
        None
    };
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.bypass_change_detection().focused = true;
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|p| p * scale));
    }
    if let Some(p) = point {
        if step == SecondDivision {
            world
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
        }
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        let button = if step == Target {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        mouse.press(button);
        if !press {
            mouse.clear();
        }
        if release {
            mouse.release(button);
        }
        eprintln!(
            "Project Echelon {step:?} phase={phase} pointer={p:?} press={press} release={release}"
        );
    }
}

fn snapshot(world: &mut World, name: &str) {
    let path = world
        .resource::<Gate>()
        .directory
        .join(format!("{name}.ppm"));
    crate::hud_probe::save_screenshot(world, path);
}

fn observe(world: &mut World) -> bool {
    let gate = world.resource::<Gate>();
    let state = game(world);
    let (_, hq, target) = subjects(world);
    let before = gate.before.as_ref().unwrap();
    let tick = state.clock().elapsed().value();
    let faction = state.unit(hq).unwrap().faction();
    let contact = state.combats().any(|c| {
        c.target() == target && c.attackers().any(|p| gate.admitted.contains(&p.unit_id()))
    });
    let holder = state
        .occupants_at(target)
        .iter()
        .copied()
        .find(|id| gate.admitted.contains(id));
    let captured = holder.is_some()
        && state.control_at(target) == Some(TerritorialControl::Controlled(faction));
    assert_eq!(
        state.front_line_orders().count(),
        before.front_line_orders().count()
    );
    assert!(
        before
            .front_line_orders()
            .all(|o| state.front_line_order(o.id()).is_some())
    );
    assert_eq!(state.offensive_plans().count(), 0);
    if gate.redeploy {
        assert!(tick < 1000 && !contact);
        assert!(gate.admitted.iter().all(|&id| state.has_player_order(id)));
        let assembled = gate.admitted.iter().all(|&id| {
            state.redeployment(id).is_some_and(|s| {
                s.phase == ech_sim::RedeploymentPhase::Arrived
                    && s.completed_edges == s.total_edges
                    && s.total_edges > 0
                    && state.occupants_at(s.destination).contains(&id)
            })
        });
        if let Some(arrival) = gate.captured {
            assert!(assembled && captured);
            if tick >= arrival + 48 {
                eprintln!("Project Echelon manual hold tick={tick} HQ={hq} side={faction:?}");
                snapshot(world, "06-held");
                return true;
            }
        } else if assembled {
            assert!(state.occupants_at(target).contains(&hq));
            eprintln!(
                "Project Echelon reassembled tick={tick} members={}",
                gate.admitted.len()
            );
            world.resource_mut::<Gate>().captured = Some(tick);
        }
        return false;
    }
    assert!(
        tick < 1000,
        "no durable occupied capture at {target:?}, contact={} holder={holder:?}",
        gate.contact
    );
    if contact && !gate.contact {
        eprintln!("Project Echelon contact at {target:?} tick={tick}");
        world.resource_mut::<Gate>().contact = true;
        snapshot(world, "04-combat");
    } else if captured && gate.captured.is_none() {
        let id = holder.unwrap();
        assert_ne!(
            before.unit(id).unwrap().position(),
            state.unit(id).unwrap().position()
        );
        assert!(gate.contact, "target fell without observed combat");
        eprintln!("Project Echelon capture tick={tick} holder={id} control={faction:?}");
        world.resource_mut::<Gate>().captured = Some(tick);
        snapshot(world, "05-capture");
    } else if let Some(t) = gate.captured
        && tick >= t + 48
    {
        assert!(captured, "manual target abandoned");
        eprintln!("Project Echelon hold tick={tick} holder={holder:?} control={faction:?}");
        snapshot(world, "06-held");
        return true;
    }
    false
}

fn verify(world: &mut World) {
    use Step::*;
    let gate = world.resource::<Gate>();
    let (step, phase, passive) = (
        gate.steps[0],
        gate.phase,
        gate.passive && gate.before.is_some(),
    );
    assert!(
        gate.started.elapsed().as_secs() < if passive { 1800 } else { 360 },
        "gate timed out: {step:?}"
    );
    world.resource_mut::<Gate>().phase += 1;
    if phase == 6 && matches!(step, Hq | Target) {
        let point = locate(world, step);
        let scale = world
            .query::<&Window>()
            .single(world)
            .unwrap()
            .scale_factor()
            * world.resource::<UiScale>().0;
        eprintln!(
            "Project Echelon {step:?} physical client pixels={:?}",
            point.map(|p| p * scale)
        );
        snapshot(
            world,
            if step == Hq {
                "01-physical-hq"
            } else {
                "02-selected"
            },
        );
    }
    if step == Warmup && phase < 70 {
        return;
    }
    if step == Observe {
        if !observe(world) {
            return;
        }
    } else if passive && matches!(step, Hq | Redeploy | Target | Speed | Resume | HandBack) {
        let mouse = world.resource::<ButtonInput<MouseButton>>();
        if mouse.just_released(MouseButton::Left) || mouse.just_released(MouseButton::Right) {
            eprintln!(
                "Project Echelon OS release expected={step:?}, selection={:?} map={:?} message={}",
                world.resource::<FormationSelection>(),
                world.resource::<MapSelection>(),
                world.resource::<ContextualOrderFeedback>().message()
            );
        }
        match step {
            Hq if world.resource::<FormationSelection>().selected() != Some(subjects(world).0) => {
                return;
            }
            Redeploy
                if *world.resource::<crate::toolbar::ActiveMapTool>()
                    != crate::toolbar::ActiveMapTool::Redeploy =>
            {
                return;
            }
            Target if !mouse.just_released(MouseButton::Right) => return,
            HandBack
                if !matches!(
                    world.resource::<CommandOutcome>().result,
                    Some(CommandResult::PlanResumed { .. })
                ) =>
            {
                return;
            }
            Speed if phase < 12 => return,
            Resume if world.resource::<ClockControl>().is_paused() => return,
            _ => {}
        }
    } else if phase < 20 {
        return;
    }
    if step == SelectOne {
        assert_eq!(
            world.resource::<MapSelection>().single_selected_unit(),
            Some(subjects(world).1)
        );
        assert!(world.resource::<FormationSelection>().is_empty());
        snapshot(world, "00-single");
    } else if step == Rectangle {
        let map = world.resource::<MapSelection>();
        assert!(map.box_revision() > 0 && map.units().len() > 1, "{map:?}");
        eprintln!("Project Echelon box selection {map:?}");
        snapshot(world, "00-box");
    } else if step == Clear {
        assert!(world.resource::<MapSelection>().units().is_empty());
        assert!(world.resource::<FormationSelection>().is_empty());
    } else if step == HandBack {
        let result = &world.resource::<CommandOutcome>().result;
        assert!(
            matches!(result, Some(CommandResult::PlanResumed {unit_ids}) if !unit_ids.is_empty()),
            "{result:?}"
        );
        assert!(
            world
                .resource::<Gate>()
                .admitted
                .iter()
                .all(|&id| !game(world).has_player_order(id))
        );
        snapshot(world, "07-resumed");
    } else if step == Hq {
        let selected = world.resource::<FormationSelection>();
        assert!(
            selected.iter().eq([subjects(world).0]),
            "HQ double-click selected {selected:?}"
        );
        assert!(world.resource::<MapSelection>().units().is_empty());
        assert!(world.resource::<Gate>().before.as_ref() == Some(game(world)));
    } else if step == Target {
        eprintln!(
            "Project Echelon released target hover={:?} receipt={:?} message={} front count={}",
            world.resource::<MapSelection>().hovered(),
            world.resource::<CommandOutcome>().result,
            world.resource::<ContextualOrderFeedback>().message(),
            game(world).front_line_orders().count()
        );
        snapshot(world, "03-receipt");
    } else if step == Speed && world.resource::<Gate>().redeploy {
        let (owner, hq, target) = subjects(world);
        let outcome = world.resource::<CommandOutcome>();
        assert!(outcome.player_order_redeploy && !outcome.player_order_append);
        assert_eq!(outcome.player_order_target, Some(target));
        let group = outcome.player_order.as_ref().unwrap();
        let admitted = group.assigned.iter().map(|a| a.unit_id).collect::<Vec<_>>();
        assert_eq!(admitted, game(world).player_order_units(owner));
        assert_eq!(admitted.len(), 10);
        assert!(group.unassigned.is_empty());
        assert_eq!(game(world).redeployment(hq).unwrap().destination, target);
        let before = world.resource::<Gate>().before.as_ref().unwrap();
        for &id in &admitted {
            assert!(game(world).has_player_order(id));
            assert_eq!(
                before.unit(id).unwrap().position(),
                game(world).unit(id).unwrap().position()
            );
        }
        eprintln!("Project Echelon transport admission {admitted:?} target={target:?}");
        world.resource_mut::<Gate>().admitted = admitted;
    } else if step == Speed {
        let (owner, _, target) = subjects(world);
        let members = game(world).effective_operational_manoeuvre_battalion_ids(owner);
        let outcome = world.resource::<CommandOutcome>();
        let Some(CommandResult::GroupAreaAdvance(group)) = &outcome.result else {
            panic!(
                "ordinary right-click did not admit a direct advance: {:?}, feedback={}, fronts={}",
                outcome.result,
                world.resource::<ContextualOrderFeedback>().message(),
                game(world).front_line_orders().count()
            )
        };
        assert!(
            group
                .assigned
                .iter()
                .any(|a| a.destination == target && members.contains(&a.unit_id))
        );
        let mut admitted = group.assigned.iter().map(|a| a.unit_id).collect::<Vec<_>>();
        admitted.sort_unstable();
        assert_eq!(admitted.len(), 10);
        assert_eq!(admitted, game(world).player_order_units(owner));
        assert!(group.unassigned.is_empty());
        assert_eq!(outcome.player_order_target, Some(target));
        let before = world.resource::<Gate>().before.as_ref().unwrap();
        assert!(admitted.iter().all(|&id| game(world).has_player_order(id)
            && before.unit(id).unwrap().position() == game(world).unit(id).unwrap().position()));
        eprintln!("Project Echelon admission {admitted:?} target={target:?}");
        world.resource_mut::<Gate>().admitted = admitted;
    } else if step == Finish {
        eprintln!("Project Echelon gate PASS");
        world.write_message(AppExit::Success);
        return;
    }
    let mut gate = world.resource_mut::<Gate>();
    gate.phase = 0;
    gate.steps.pop_front();
}
