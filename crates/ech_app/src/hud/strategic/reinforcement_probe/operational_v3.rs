//! Rendered Operations widgets, driven through the native pointer state.
use super::*;
use crate::operational_ui::dossier::{Page, visible_page};
use ech_sim::{
    CommandResult, FrontageMissionResult, FrontageMissionStatus, OffensiveRecoveryResult,
};

fn widget(world: &mut World, label: &str) -> Option<Entity> {
    world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .find_map(|(text, parent)| {
            let id = parent.parent();
            (text.as_str() == label
                && world
                    .get::<crate::ui_theme::UiButtonEnabled>(id)
                    .is_some_and(|enabled| enabled.0))
            .then_some(id)
        })
}

fn press(world: &mut World, label: &str) -> bool {
    let id = widget(world, label).unwrap_or_else(|| panic!("missing enabled control {label}"));
    if !reveal(world, id, HudPanel::Inspector) {
        return false;
    }
    click(world, id, MouseButton::Left, false);
    true
}

fn unchanged(world: &World) {
    assert_eq!(world.resource::<Run>().digest, digest(world));
    assert!(world.resource::<CommandQueue>().is_empty());
}

fn finish(world: &mut World, route: &str) {
    assert!(world.resource::<CommandQueue>().is_empty());
    eprintln!(
        "Project Echelon {route} pointer route PASS {}",
        digest(world)
    );
    world.write_message(AppExit::Success);
}

pub(super) fn advance(world: &mut World, step: u8, route: &str) -> bool {
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    if step > 0 {
        match route {
            "inspect" => return inspect(world, step),
            "adaptive" => return adaptive(world, step),
            "strength" => return strength(world, step),
            _ => {}
        }
    }
    match step {
        0 => {
            configure(world);
            let before = digest(world);
            world.resource_mut::<Run>().digest = before;
        }
        1 if visible_page(world) != Some(Page::Operations) => return press(world, "Operations"),
        1 => {}
        _ => match route {
            "mission" => return mission(world, step),
            "mission-state" => return mission_state(world, step),
            "recovery" => return recovery(world, step),
            _ => panic!("unknown Operations pointer route {route}"),
        },
    }
    true
}

fn strength(world: &mut World, step: u8) -> bool {
    let review = std::env::var("ECH_FRONTAGE_REVIEW").expect("strength review key");
    let owner = world
        .resource::<crate::operational_ui::FormationSelection>()
        .selected()
        .expect("strength review selects its Army");
    let report = game(world)
        .strength_report(owner)
        .expect("retained Army report");
    let tick = game(world).clock().elapsed().value();
    assert!(!report.is_stale_at(tick));
    assert_eq!(visible_page(world), Some(Page::Operations));
    if step != 8 || review != "weak" {
        unchanged(world);
    }
    match step {
        1 => {
            capture_frame(world, &format!("strength-{review}"));
            assert!(
                world
                    .query::<&Text>()
                    .iter(world)
                    .any(|label| label.0.contains("Major offensive"))
            );
        }
        2 if !report.sectors.is_empty() => return press(world, "Compare sectors"),
        2 => finish(world, &format!("strength-{review}")),
        3 => {
            capture_frame(world, &format!("strength-{review}-sector"));
            if widget(world, "Locate sector").is_some() {
                return press(world, "Locate sector");
            }
        }
        4 => return press(world, "Back to force assessment"),
        5 => return press(world, "Set force posture"),
        6 => capture_frame(world, &format!("strength-{review}-posture")),
        7 if review == "weak" => return press(world, "Defensive"),
        8 if review == "weak" => {
            assert_eq!(
                game(world).force_posture(owner),
                ech_sim::ForcePosture::Defensive
            );
            assert_eq!(
                game(world).commander_policy(owner).mode,
                ech_sim::CommanderMode::Manual
            );
            assert_ne!(world.resource::<Run>().digest, digest(world));
            capture_frame(world, "strength-weak-posture-changed");
            let current = digest(world);
            world.resource_mut::<Run>().digest = current;
        }
        7 if matches!(review.as_str(), "contact" | "reserve") => {
            return press(world, "Back to force assessment");
        }
        8 if review == "reserve" => return press(world, "Review reserve commands"),
        9 if review == "reserve" => {
            capture_frame(world, "strength-reserve-command");
            return press(world, "Inspect reserve command");
        }
        10 if review == "reserve" => {
            assert!(matches!(
                crate::strength::Ratio::read(game(world), owner),
                Some(crate::strength::Ratio::HeldReserve),
            ));
            capture_frame(world, "strength-reserve-corps");
        }
        8 if review == "contact" => {
            let before = report.enemy.deployed;
            while game(world).clock().elapsed().value() < tick + 144 {
                let outcome = world
                    .resource_mut::<SimulationResource>()
                    .advance_one_tick();
                world
                    .resource_mut::<crate::simulation::PresentationInvalidations>()
                    .mark_units(outcome.changed_units());
                if game(world)
                    .strength_report(owner)
                    .is_some_and(|report| report.enemy.deployed != before)
                {
                    let current = digest(world);
                    world.resource_mut::<Run>().digest = current;
                    return true;
                }
            }
            panic!("contact opening did not change its deployed estimate");
        }
        9 if review == "contact" => capture_frame(world, "strength-contact-changed"),
        _ => finish(world, &format!("strength-{review}")),
    }
    true
}

fn inspect(world: &mut World, step: u8) -> bool {
    let side = world.resource::<Run>().side;
    let target = case::roots(side)[0];
    assert_eq!(
        world.resource::<SimulationResource>().player_faction(),
        Some(side)
    );
    unchanged(world);
    match step {
        1 => open_roster(world),
        2 => return select_row(world, target, false),
        3 => {
            assert_selection(world, &[target]);
            click_label(world, "Inspect");
        }
        4 => return press(world, "Operations"),
        5 => {
            assert_eq!(visible_page(world), Some(Page::Operations));
            capture_frame(world, "operations-other-country");
        }
        _ => finish(world, "inspect"),
    }
    true
}

fn adaptive(world: &mut World, step: u8) -> bool {
    unchanged(world);
    match step {
        1 => {
            let button = world
                .query::<(Entity, &crate::hud::HudAction)>()
                .iter(world)
                .find_map(|(id, action)| {
                    matches!(action, crate::hud::HudAction::Mission).then_some(id)
                })
                .expect("AI header control");
            click(world, button, MouseButton::Left, false);
        }
        2 => {
            let state = game(world);
            let opponent = state.opponent().expect("adaptive opponent");
            assert_ne!(
                Some(opponent.faction),
                world.resource::<SimulationResource>().player_faction()
            );
            let review = format!("Next review at tick {}", opponent.next_review);
            let country = format!("AI COUNTRY {}", opponent.faction);
            assert!(world.resource::<HudLayout>().visible(HudPanel::Encounter));
            assert!(
                world
                    .query::<&Text>()
                    .iter(world)
                    .any(|text| { text.contains(&country) && text.contains(&review) })
            );
            capture_frame(world, "adaptive-ai-brief");
        }
        _ => finish(world, "adaptive"),
    }
    true
}

fn mission_state(world: &mut World, step: u8) -> bool {
    use ech_sim::FrontageMissionKind;
    let name = std::env::var("ECH_FRONTAGE_REVIEW").expect("mission review opening");
    let expected = match name.as_str() {
        "reduce" => FrontageMissionKind::Reduce,
        "reconnect" => FrontageMissionKind::Contain,
        "sectors" => FrontageMissionKind::HoldSecondary,
        _ => panic!("unsupported active mission review {name}"),
    };
    let mission = game(world)
        .frontage_missions()
        .find(|mission| mission.request.kind == expected)
        .expect("real admitted frontage mission");
    assert_eq!(mission.status, FrontageMissionStatus::Active);
    let component = mission.request.component;
    let owner = mission.request.owner;
    let label = game(world)
        .oob()
        .formation(owner)
        .unwrap()
        .technical_label()
        .to_owned();
    unchanged(world);
    match step {
        2 => return press(world, "Inspect assigned mission"),
        3 => {
            assert!(world.query::<&Text>().iter(world).any(|text| {
                text.contains(&label) && text.contains("edges") && text.contains("Active")
            }));
            return press(world, "Highlight mission");
        }
        4 => {
            use crate::operational_ui::{InspectorState, dossier::Target};
            let selected = world
                .resource::<FormationSelection>()
                .selected()
                .expect("source command");
            assert_eq!(
                world
                    .resource::<InspectorState>()
                    .responsibility_highlight(world.resource(), selected),
                Some(Target::Component(component))
            );
            capture_frame(world, &format!("{name}-active-mission"));
        }
        _ => finish(world, &name),
    }
    true
}

fn mission(world: &mut World, step: u8) -> bool {
    match step {
        2 => return press(world, "Review mission"),
        3 => {
            unchanged(world);
            if widget(world, "Confirm mission").is_none() {
                press(world, "Next command");
                return false;
            }
            capture_frame(world, "01-mission-preview");
        }
        4 => return press(world, "Next command"),
        5 => {
            unchanged(world);
            assert!(widget(world, "Confirm mission").is_none());
            capture_frame(world, "02-ineligible-command");
        }
        6 => return press(world, "Previous command"),
        7 => {
            unchanged(world);
            assert!(widget(world, "Confirm mission").is_some());
            return press(world, "Close review");
        }
        8 => {
            unchanged(world);
            return press(world, "Review mission");
        }
        9 => return press(world, "Confirm mission"),
        10 => {
            assert!(matches!(
                world.resource::<crate::simulation::CommandOutcome>().result,
                Some(CommandResult::FrontageMission(
                    FrontageMissionResult::Assigned(_)
                ))
            ));
            assert!(
                game(world)
                    .frontage_missions()
                    .any(|mission| mission.status == FrontageMissionStatus::Active)
            );
            return press(world, "Inspect assigned mission");
        }
        11 => capture_frame(world, "03-assigned-mission"),
        12 => return press(world, "Release mission"),
        13 => capture_frame(world, "04-mission-release"),
        14 => return press(world, "Confirm release"),
        15 => {
            assert!(matches!(
                world.resource::<crate::simulation::CommandOutcome>().result,
                Some(CommandResult::FrontageMission(
                    FrontageMissionResult::Released(_)
                ))
            ));
            assert!(
                game(world)
                    .frontage_missions()
                    .any(|mission| mission.status == FrontageMissionStatus::Released)
            );
            capture_frame(world, "05-released-mission");
        }
        _ => finish(world, "mission"),
    }
    true
}

fn recovery(world: &mut World, step: u8) -> bool {
    match step {
        2 => return press(world, "Review recovery"),
        3 => {
            unchanged(world);
            if widget(world, "Locate hex").is_none() {
                press(world, "Next blocker");
                return false;
            }
            capture_frame(world, "01-recovery-blocker");
        }
        4 => return press(world, "Locate hex"),
        5 => {
            unchanged(world);
            capture_frame(world, "02-recovery-located");
        }
        _ => return recovery_command(world, step - 6),
    }
    true
}

pub(super) fn install(app: &mut App) {
    app.add_systems(PreUpdate, advance_recovery_playback);
}

#[derive(Resource)]
struct RecoveryPlayback {
    unit: ech_sim::UnitId,
    origin: MicroHexCoord,
    plan: ech_sim::OffensivePlanId,
    objectives: Vec<MicroHexCoord>,
    limit: u64,
    settle: u8,
    moved_or_engaged: bool,
    captured: bool,
}

fn advance_recovery_playback(world: &mut World) {
    if !world.contains_resource::<RecoveryPlayback>() {
        return;
    }
    world.resource_scope(|world, mut playback: Mut<RecoveryPlayback>| {
        if playback.settle > 0 {
            playback.settle -= 1;
            return;
        }
        while !playback.moved_or_engaged && game(world).clock().elapsed().value() < playback.limit {
            let outcome = world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
            world
                .resource_mut::<crate::simulation::PresentationInvalidations>()
                .mark_units(outcome.changed_units());
            let state = game(world);
            playback.moved_or_engaged = state
                .unit(playback.unit)
                .is_some_and(|unit| unit.position() != playback.origin)
                || state.engagement_for_unit(playback.unit).is_some();
        }
    });
}

#[derive(Resource)]
struct AttemptedRecovery {
    stamp: ech_sim::OffensiveRecoveryStamp,
    objectives: Vec<MicroHexCoord>,
}

fn recovery_command(world: &mut World, step: u8) -> bool {
    if world.resource::<Run>().pending {
        if let Some(playback) = world.get_resource::<RecoveryPlayback>() {
            if playback.settle > 0 {
                return false;
            }
            if !playback.captured {
                let plan = game(world)
                    .offensive_plan(playback.plan)
                    .expect("original operation still available");
                assert_eq!(plan.objective_cells, playback.objectives);
                assert!(
                    playback.moved_or_engaged,
                    "admitted recovery produced no movement or contact by tick {}",
                    playback.limit
                );
                eprintln!(
                    "Recovery unit {} moved or engaged by tick {}",
                    playback.unit,
                    game(world).clock().elapsed().value()
                );
                capture_frame(world, "04-recovery-progress");
                world.resource_mut::<RecoveryPlayback>().captured = true;
                return true;
            }
        }
        finish(world, "recovery");
        return true;
    }
    let option = usize::from(step / 3);
    if step % 3 == 1 {
        let AttemptedRecovery { stamp, objectives } = world
            .remove_resource::<AttemptedRecovery>()
            .expect("reviewed recovery command");
        match world
            .resource::<crate::simulation::CommandOutcome>()
            .result
            .as_ref()
        {
            Some(CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Applied(plan))) => {
                assert_eq!(*plan, stamp.plan);
                assert_ne!(world.resource::<Run>().digest, digest(world));
                assert!(game(world).offensive_recovery_recent(stamp.plan));
                assert_eq!(
                    game(world)
                        .offensive_plan(stamp.plan)
                        .unwrap()
                        .objective_cells,
                    objectives
                );
                eprintln!(
                    "Recovery applied for unit {} at {:?}",
                    stamp.action.unit(),
                    stamp.action.coordinate()
                );
                capture_frame(world, "03-recovery-applied");
                if std::env::var("ECH_OPERATIONAL_V3_REQUIRE_SUCCESS").as_deref() == Ok("1") {
                    let state = game(world);
                    let unit = stamp.action.unit();
                    let playback = RecoveryPlayback {
                        unit,
                        origin: state.unit(unit).expect("reviewed unit").position(),
                        plan: stamp.plan,
                        objectives,
                        limit: state.clock().elapsed().value() + 24,
                        settle: 2,
                        moved_or_engaged: false,
                        captured: false,
                    };
                    world.insert_resource(playback);
                }
                world.resource_mut::<Run>().pending = true;
            }
            Some(CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Rejected(reason))) => {
                eprintln!(
                    "Recovery proposal {} rejected by admission: {reason}",
                    option + 1
                );
                unchanged(world);
            }
            other => panic!("expected recovery receipt, got {other:?}"),
        }
        return true;
    }
    let state = game(world);
    let root = world
        .resource::<FormationSelection>()
        .selected()
        .and_then(|owner| state.front_line_order_for_formation(owner))
        .and_then(|line| state.offensive_plan_for_source(line.id()))
        .expect("reviewed plan")
        .id;
    let preview = state
        .offensive_recovery_preview(root)
        .expect("recovery preview");
    if step % 3 == 2 {
        return option + 1 == preview.alternatives.len() || press(world, "Next recovery option");
    }
    let require_success = std::env::var("ECH_OPERATIONAL_V3_REQUIRE_SUCCESS").as_deref() == Ok("1");
    let Some(&stamp) = preview.alternatives.get(option) else {
        assert!(!require_success, "no legal recovery action was applied");
        capture_frame(world, "03-recovery-no-legal-action");
        world.resource_mut::<Run>().pending = true;
        return true;
    };
    let objectives = state
        .offensive_plan(stamp.plan)
        .expect("reviewed plan")
        .objective_cells
        .clone();
    if press(world, stamp.action.label()) {
        world.insert_resource(AttemptedRecovery { stamp, objectives });
        return true;
    }
    false
}
