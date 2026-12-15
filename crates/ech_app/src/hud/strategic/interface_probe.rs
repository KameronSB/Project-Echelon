//! Opt-in Free Play route using the reinforcement probe's native input driver.
//! Run with ECH_INTERFACE_CAPTURE, ECH_STRATEGIC_WIDTH and ECH_INTERFACE_SCALE.
use super::*;
use crate::command_tray;

#[path = "assignment_probe.rs"]
mod assignment;
#[path = "interface_probe/browser.rs"]
mod browser;
#[path = "group_probe.rs"]
mod groups;
#[path = "identity_probe.rs"]
mod identity;
#[path = "loan_probe.rs"]
mod loan;

pub(super) fn install(app: &mut App) {
    if std::env::var("ECH_GROUP_ROUTE").as_deref() == Ok("1") {
        groups::install(app);
    }
    if std::env::var("ECH_BROWSER_ROUTE").as_deref() == Ok("1")
        && std::env::var("ECH_IDENTITY_ROUTE").as_deref() != Ok("1")
    {
        browser::install(app);
    }
    app.add_systems(Last, advance);
}

fn advance(world: &mut World) {
    if session::active_scenario(world) != Some(session::Scenario::ItalyFreePlay) {
        return;
    }
    let mut run = world.resource_mut::<Run>();
    run.frame += 1;
    let step = run.step;
    assert!(run.frame < 1600, "interface capture timed out at {step}");
    // Wait for the previous press, release, deferred actions and layout pass.
    if !run.frame.is_multiple_of(7) {
        return;
    }
    run.waiting += 1;
    assert!(run.waiting <= 16, "interface capture blocked at {step}");
    let done = if step > 0 && world.contains_resource::<browser::BrowserRun>() {
        browser::route(world, step)
    } else {
        route(world, step)
    };
    if done {
        eprintln!("Interface step {step} completed");
        let mut run = world.resource_mut::<Run>();
        run.step += 1;
        run.waiting = 0;
    }
}

fn configure_capture(world: &mut World) {
    let width = std::env::var("ECH_STRATEGIC_WIDTH")
        .unwrap_or_else(|_| "1920".into())
        .parse::<u32>()
        .expect("capture width");
    let height = match width {
        1280 => 720,
        1920 => 1080,
        2560 | 3440 => 1440,
        _ => panic!("unsupported interface capture width {width}"),
    };
    let scale = std::env::var("ECH_INTERFACE_SCALE")
        .or_else(|_| std::env::var("ECH_REINFORCEMENT_SCALE"))
        .unwrap_or_else(|_| "1".into())
        .parse::<f32>()
        .expect("capture scale");
    assert!((0.5..=2.).contains(&scale));
    world.resource_mut::<OperationalUiTheme>().configured_scale = scale;
    let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
    window.resizable = false;
    window.resolution.set_scale_factor_override(Some(1.));
    window.resolution.set(width as f32, height as f32);
    eprintln!("Project Echelon interface capture {width}x{height}, scale {scale}");
}

fn expose_shelf(world: &mut World) {
    if let Some(close) = command_tray::probe_close(world) {
        click_tray(world, close, false);
    } else {
        click_label(world, "Panels");
    }
}

/// Traverse real pages, including when a constrained window fits just one row.
fn tray_row(world: &mut World, id: FormationId, ctrl: Option<bool>) -> bool {
    if let Some(point) = command_tray::probe_row(world, id) {
        if let Some(ctrl) = ctrl {
            click_tray(world, point, ctrl);
        }
        return true;
    }
    let next = command_tray::probe_next(world)
        .unwrap_or_else(|| panic!("tray missing {id:?} and no next page"));
    click_tray(world, next, false);
    false
}

fn named_control(world: &mut World, name: &str) -> Option<Entity> {
    let entity = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find_map(|(entity, label)| (label.as_str() == name).then_some(entity))?;
    rendered_entity(world, entity).then_some(entity)
}

fn open_independents(world: &mut World) {
    let key = StrategicControl::Notification(NotificationKind::IndependentCommands);
    let notification = world
        .query::<(Entity, &StrategicControl)>()
        .iter(world)
        .find_map(|(entity, control)| (*control == key).then_some(entity));
    let entity = notification
        .filter(|&entity| rendered_entity(world, entity))
        .or_else(|| named_control(world, "Commander shelf Independent"))
        .expect("independent commands entry");
    click(world, entity, MouseButton::Left, false);
}

/// Browse horizontally to the requested level without changing selection.
fn select_card(world: &mut World, choices: &[FormationId], screenshot: &str) -> bool {
    for &id in choices {
        if let Some(card) = command_cards::card_entity(world, id)
            && rendered_entity(world, card)
        {
            capture_frame(world, screenshot);
            click(world, card, MouseButton::Left, false);
            return true;
        }
    }
    if let Some(next) = named_control(world, "Commander shelf >") {
        click(world, next, MouseButton::Left, false);
    } else {
        expose_shelf(world);
    }
    false
}

fn children(world: &World, parent: FormationId) -> Vec<FormationId> {
    let state = game(world);
    state
        .oob()
        .effective_children(parent, state.clock().elapsed())
        .iter()
        .map(|child| child.id())
        .collect()
}

fn assert_presentation_only(world: &World) {
    assert!(
        world.resource::<Run>().before.as_ref() == Some(game(world)),
        "an interface gesture changed the paused simulation"
    );
    assert!(world.resource::<CommandQueue>().is_empty());
}

fn route(world: &mut World, step: u8) -> bool {
    if step >= 15 && std::env::var("ECH_SHELF_ROUTE").as_deref() == Ok("1") {
        return sibling_route(world, step);
    }
    if step > 0 && std::env::var("ECH_LOAN_ROUTE").as_deref() == Ok("1") {
        return loan::route(world, step);
    }
    if step > 0 && world.contains_resource::<groups::GroupRun>() {
        return groups::route(world, step);
    }
    if step >= 15 && std::env::var("ECH_ASSIGNMENT_ROUTE").as_deref() == Ok("1") {
        return assignment::route(world, step);
    }
    if step >= 15 && std::env::var("ECH_IDENTITY_ROUTE").as_deref() == Ok("1") {
        return identity::route(world, step);
    }
    let side = FactionId::SideA;
    let roots = case::roots(side);
    let founders = &roots[..4];
    let division = roots[4];
    let army = |world: &World| case::army_with_two_corps(game(world), side, None);
    match step {
        0 => configure_capture(world),
        1 => {
            let sim = world.resource::<SimulationResource>();
            assert_eq!(sim.player_faction(), Some(side));
            assert_eq!(game(world).clock().elapsed().value(), 0);
            let actual = game(world).independent_commands(sim.controlled_country());
            assert_eq!(actual.len(), roots.len());
            for id in roots {
                assert!(actual.iter().any(|r| r.formation == id));
            }
            world.resource_mut::<Run>().before = Some(game(world).clone());
            capture_frame(world, "00-free-play");
            open_independents(world);
        }
        2 => {
            assert_eq!(command_tray::probe_open(world), Some(None));
            if world.resource::<Run>().waiting == 1 {
                capture_frame(world, "01-independent");
            }
            // Prove the fifth root is reachable too, then replace selection.
            return tray_row(world, division, Some(false));
        }
        3..=6 => {
            assert_eq!(command_tray::probe_open(world), Some(None));
            let index = usize::from(step - 3);
            if index == 0 {
                assert_selection(world, &[division]);
            } else {
                assert_selection(world, &founders[..index]);
            }
            return tray_row(world, founders[index], Some(index != 0));
        }
        7 => {
            assert_selection(world, founders);
            assert_presentation_only(world);
            if rendered_button(world, "+  New Army").is_none() {
                expose_shelf(world);
                return false;
            }
            capture_frame(world, "02-founders");
            click_label(world, "+  New Army");
        }
        8 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Assignment));
            assert_presentation_only(world);
            capture_frame(world, "03-army-review");
            click_label(world, "Confirm");
        }
        9 => {
            let id = army(world);
            let mut members: Vec<_> = children(world, id)
                .into_iter()
                .flat_map(|corps| children(world, corps))
                .collect();
            members.sort_unstable();
            assert_eq!(members, founders);
            if world.resource::<Run>().waiting == 1 {
                world.resource_mut::<Run>().before = Some(game(world).clone());
            }
            return select_card(world, &[id], "04-army-25");
        }
        10 => {
            let id = army(world);
            assert_selection(world, &[id]);
            let corps = children(world, id);
            return select_card(world, &corps, "05-expanded-army");
        }
        11..=14 => {
            let corps = world.resource::<FormationSelection>().selected().unwrap();
            assert!(children(world, army(world)).contains(&corps));
            assert_eq!(command_tray::probe_open(world), Some(Some(corps)));
            assert_selection(world, &[corps]);
            if step == 11 && world.resource::<Run>().waiting == 1 {
                capture_frame(world, "06-direct-reports");
            }
            let reports = children(world, corps);
            assert!(!reports.is_empty());
            if let Some(&id) = reports.get(usize::from(step - 11)) {
                return tray_row(world, id, None);
            }
        }
        _ => {
            assert_presentation_only(world);
            eprintln!(
                "Project Echelon interface PASS. Five roots, 25 Bn Army, two Corps and direct reports. Instrumented framework pointer input."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}

/// Exercise actual card faces at full width. A breadcrumb must never satisfy
/// the parent check, nor should a presentation gesture issue a command.
fn sibling_route(world: &mut World, step: u8) -> bool {
    assert_presentation_only(world);
    let army = case::army_with_two_corps(game(world), FactionId::SideA, None);
    let corps = children(world, army);
    let parent = command_cards::card_entity(world, army).expect("pinned Army face");
    assert!(rendered_entity(world, parent));
    let parent_point = centre(world, parent);
    assert_eq!(
        command_cards::card_at_point(world, parent_point),
        Some(army)
    );
    if step == 17 {
        assert_selection(world, &corps[1..]);
        assert!(
            corps
                .iter()
                .all(|&id| command_cards::card_entity(world, id).is_none())
        );
        let show = named_control(world, "Commander shelf Show Corps").expect("expand Army");
        click(world, show, MouseButton::Left, false);
        return true;
    }
    let hide = named_control(world, "Commander shelf Hide Corps").expect("expanded Army");
    let mut x = parent_point.x;
    for &id in &corps {
        let entity = command_cards::card_entity(world, id).expect("Corps face");
        let point = centre(world, entity);
        assert!(point.x > x && rendered_entity(world, entity));
        assert_eq!(command_cards::card_at_point(world, point), Some(id));
        x = point.x;
    }
    match step {
        15 => {
            assert_selection(world, &corps[..1]);
            return select_card(world, &corps[1..], "07-first-corps");
        }
        16 => {
            assert_selection(world, &corps[1..]);
            assert_eq!(command_tray::probe_open(world), Some(Some(corps[1])));
            capture_frame(world, "08-second-corps");
            click(world, hide, MouseButton::Left, false);
        }
        18 => {
            assert_selection(world, &corps[1..]);
            return select_card(world, &corps[..1], "09-reopened");
        }
        _ => {
            assert_selection(world, &corps[..1]);
            eprintln!(
                "Project Echelon shelf PASS. Army pinned through sibling selection and collapse."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}
