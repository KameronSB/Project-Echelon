use super::*;
use crate::{
    operational_ui::{FormationSelection, InspectorState},
    selection::MapSelection,
    simulation::{CommandQueue, SimulationResource},
    toolbar::{ToolbarContext, ToolbarState},
    ui_theme::UiInputCapture,
};
use bevy::ecs::system::RunSystemOnce;

#[test]
fn encounter_receipt_displays_actual_partial_rejected_and_accepted_admission() {
    use ech_core::{MicroHexCoord, imported_map::ImportedMap};
    use ech_sim::{FactionId, GameCommand, UnitId};
    let map = ImportedMap::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy"),
    )
    .unwrap();
    let mut encounter = ech_sim::build_playable_encounter(map.map, Default::default()).unwrap();
    // The natural first combat engages the defending Battalion at the objective.
    while encounter
        .state
        .engagement_for_unit(UnitId::new(1001))
        .is_none()
    {
        assert!(encounter.state.clock().elapsed().value() < 90);
        encounter.state.advance_one_tick();
    }
    let mut world = fixture(1280., 720., 1.);
    world.insert_resource(SimulationResource::for_player(
        encounter.state,
        FactionId::SideA,
    ));
    world.init_resource::<crate::clock::ClockControl>();
    world.init_resource::<crate::simulation::CommandOutcome>();
    world.init_resource::<crate::selection::ContextualOrderFeedback>();
    world.init_resource::<OperationalUiTheme>();
    world.init_resource::<HudTextCache>();
    world.init_resource::<HudWarnings>();
    world.init_resource::<HudFeedbackCache>();
    world.run_system_once(setup).unwrap();
    let issue = |world: &mut World, command| {
        world.resource_mut::<CommandQueue>().push(command);
        world
            .run_system_once(crate::clock::apply_queued_commands)
            .unwrap();
        refresh_layout(world);
        update_text(world);
        let mut rows = [String::new(), String::new()];
        for (row, text) in world.query::<(&FeedbackRow, &Text)>().iter(world) {
            rows[row.0].clone_from(&text.0);
        }
        rows
    };
    let unit = UnitId::new(1002);
    let defender = UnitId::new(1001);
    let target = MicroHexCoord::new(-2, -3);
    let tick = world.resource::<SimulationResource>().clock().elapsed();
    let battle = world
        .resource::<SimulationResource>()
        .state()
        .engagement_for_unit(defender);
    let [partial, timing] = issue(
        &mut world,
        GameCommand::IssueGroupAreaMove {
            unit_ids: vec![unit, defender],
            target,
            append: false,
        },
    );
    assert!(partial.contains("Partially accepted 1/2"), "{partial}");
    assert!(partial.contains("already engaged"), "{partial}");
    assert!(timing.contains("(paused)") && timing.contains("simulation ticks"));
    // The large-font narrow HUD must retain the actual refusal even when a warning owns row two.
    world.insert_resource(UiScale(2.));
    refresh_layout(&mut world);
    world.resource_mut::<HudWarnings>().message = "Frontline warning".into();
    update_text(&mut world);
    let narrow_rows = world
        .query::<(&FeedbackRow, &Text)>()
        .iter(&world)
        .map(|(row, label)| (row.0, label.0.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert!(
        narrow_rows[&0].contains("Partially accepted 1/2")
            && narrow_rows[&0].contains("already engaged"),
        "{narrow_rows:?}"
    );
    assert_eq!(narrow_rows[&1], "Frontline warning");
    world.insert_resource(UiScale(1.));
    world.resource_mut::<HudWarnings>().message.clear();
    assert_eq!(
        world
            .resource::<SimulationResource>()
            .state()
            .engagement_for_unit(defender),
        battle
    );

    let [accepted, timing] = issue(&mut world, GameCommand::ClearMovementPlan { unit_id: unit });
    assert!(accepted.starts_with("Accepted") && accepted.contains("Halt"));
    assert!(timing.contains("(paused)") && !timing.contains("advance"));
    let before = world.resource::<SimulationResource>().state().clone();
    let [rejected, _] = issue(
        &mut world,
        GameCommand::ReplaceMovementPlan {
            unit_id: unit,
            destination: MicroHexCoord::new(10_000, 0),
        },
    );
    assert!(
        rejected.starts_with("Rejected") && rejected.contains("outside the map"),
        "{rejected}"
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    let [actor, _] = issue(
        &mut world,
        GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(2001),
        },
    );
    assert!(
        actor.starts_with("Rejected") && actor.contains("command authority"),
        "{actor}"
    );
    assert_eq!(
        world.resource::<SimulationResource>().clock().elapsed(),
        tick
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &before);

    crate::session::install_control_switch_test_session(&mut world);
    crate::session::switch_controlled_faction(&mut world, FactionId::SideB);
    let cleared = world.resource::<crate::selection::ContextualOrderFeedback>();
    assert!(cleared.message().is_empty() && cleared.receipt_detail().is_empty());
    assert!(
        world
            .query_filtered::<&Text, With<FeedbackText>>()
            .iter(&world)
            .all(|label| label.0.is_empty())
    );
}

#[test]
fn hud_feedback_keeps_new_commands_ahead_of_long_retained_status_and_warning() {
    const WARNING: &str = "UNRESOLVED frontline: no current boundary lies near the start anchor. Open Inspect or Orders.";
    const RELOCATION: &str = "Accepted. Ordinary travel begins when the clock runs. Destinations remain protected until cancelled or superseded by a later manual order.";
    const QUEUED: &str = "Halt queued for the selected units.";
    const REJECTED: &str =
        "Command rejected: you cannot issue orders for that faction. Select your own formations.";
    for (width, height, scale) in [(1280., 720., 2.), (1920., 1080., 1.)] {
        let mut world = fixture(width, height, scale);
        world.init_resource::<OperationalUiTheme>();
        world.init_resource::<HudTextCache>();
        world.init_resource::<HudWarnings>();
        world.init_resource::<HudFeedbackCache>();
        world.init_resource::<crate::relocation::RelocationUi>();
        world.init_resource::<crate::selection::ContextualOrderFeedback>();
        world.run_system_once(setup).unwrap();
        select_physical(&mut world);
        let before = world.resource::<SimulationResource>().state().clone();
        let work = before.work_diagnostics();
        let units = world.resource::<MapSelection>().units().clone();
        let formation = world.resource::<FormationSelection>().selected();
        world.resource_mut::<HudWarnings>().message = WARNING.into();
        world
            .resource_mut::<crate::relocation::RelocationUi>()
            .feedback = RELOCATION.into();
        refresh_layout(&mut world);
        let feedback_width = world
            .resource::<HudLayout>()
            .rect(HudPanel::Feedback)
            .unwrap()
            .width();
        let budget = feedback_budget(feedback_width);
        let rows = |world: &mut World| {
            let mut lines = [String::new(), String::new()];
            for (row, text, node, layout) in world
                .query_filtered::<(&FeedbackRow, &Text, &Node, &TextLayout), With<FeedbackText>>()
                .iter(world)
            {
                lines[row.0] = text.0.clone();
                assert_eq!(node.height, px(FEEDBACK_ROW_HEIGHT));
                assert_eq!(node.overflow, Overflow::clip());
                assert_eq!(layout.linebreak, bevy::text::LineBreak::NoWrap);
            }
            lines
        };
        update_text(&mut world);
        let initial = rows(&mut world);
        assert!(initial[0].starts_with("Accepted."));
        assert!(initial[1].starts_with("UNRESOLVED frontline:"));
        assert!(initial.iter().all(|line| line.chars().count() <= budget));

        world
            .resource_mut::<crate::selection::ContextualOrderFeedback>()
            .set(QUEUED);
        update_text(&mut world);
        assert_eq!(rows(&mut world)[0], QUEUED);
        for _ in 0..8 {
            update_text(&mut world);
            let lines = rows(&mut world);
            assert_eq!(lines[0], QUEUED);
            assert_eq!(lines[1], initial[1]);
        }
        world
            .resource_mut::<crate::selection::ContextualOrderFeedback>()
            .set(REJECTED);
        update_text(&mut world);
        let rejected = rows(&mut world);
        assert!(rejected[0].starts_with("Command rejected:"));
        assert!(!rejected[0].contains("Accepted."));
        assert_eq!(rejected[1], initial[1]);
        assert!(rejected.iter().all(|line| line.chars().count() <= budget));
        assert_eq!(
            world
                .resource::<crate::selection::ContextualOrderFeedback>()
                .message(),
            REJECTED
        );

        world
            .resource_mut::<crate::selection::ContextualOrderFeedback>()
            .set("");
        update_text(&mut world);
        for _ in 0..8 {
            update_text(&mut world);
            let lines = rows(&mut world);
            assert!(
                lines[0].is_empty(),
                "clearing does not revive an old relocation notification"
            );
            assert_eq!(lines[1], initial[1]);
        }
        assert_eq!(
            world.resource::<crate::relocation::RelocationUi>().feedback,
            RELOCATION
        );
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
        assert_eq!(
            world
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );
        assert_eq!(world.resource::<MapSelection>().units(), &units);
        assert_eq!(world.resource::<FormationSelection>().selected(), formation);
        assert!(world.resource::<CommandQueue>().is_empty());

        world.resource_mut::<HudLayout>().feedback = "Layout notification".into();
        update_text(&mut world);
        assert!(world.resource::<HudFeedbackCache>().latest.is_some());
        world.run_system_once(setup).unwrap();
        let cache = world.resource::<HudFeedbackCache>();
        assert!(cache.latest.is_none());
        assert!(
            cache.sources.iter().all(String::is_empty),
            "session setup clears client-local notifications"
        );
    }
}

#[test]
fn compact_feedback_keeps_the_complete_army_creation_receipt() {
    let message = "Accepted | A Army 1 formed with 2 Corps (2 new)";
    assert_eq!(feedback_line(message, feedback_budget(624.)), message);
    assert!(feedback_budget(3440.) <= FEEDBACK_LINE_CHARS);
    assert_eq!(feedback_budget(0.), 0);
}

#[test]
fn hud_feedback_source_cache_is_bounded_and_only_changed_notifications_take_priority() {
    let mut cache = HudFeedbackCache::default();
    let long = "status ".repeat(1000);
    cache.lines(["", "", "", &long, ""], "", 640.);
    assert_eq!(cache.sources[3].chars().count(), FEEDBACK_SOURCE_CHARS);
    let lines = cache.lines(["", "Objective accepted", "", &long, ""], "", 640.);
    assert_eq!(lines[0], "Objective accepted");
    let lines = cache.lines(
        ["", "Objective accepted", "Defence rejected", &long, ""],
        "",
        640.,
    );
    assert_eq!(lines[0], "Defence rejected");
    for _ in 0..8 {
        assert_eq!(
            cache.lines(
                ["", "Objective accepted", "Defence rejected", &long, ""],
                "",
                640.
            )[0],
            "Defence rejected"
        );
    }
}

fn fixture(width: f32, height: f32, scale: f32) -> World {
    let mut world = World::new();
    world.insert_resource(HudLayout {
        dock_width: 380.,
        dock_open: true,
        browser_pane: true,
        ..HudLayout::default()
    });
    world.insert_resource(UiScale(scale));
    world.insert_resource(MapSelection::default());
    world.insert_resource(FormationSelection::default());
    world.insert_resource(InspectorState::default());
    world.insert_resource(ToolbarState::default());
    world.insert_resource(ButtonInput::<KeyCode>::default());
    world.insert_resource(UiInputCapture::default());
    world.insert_resource(CommandQueue::default());
    world.insert_resource(SimulationResource::provisional());
    let mut window = Window::default();
    window.resolution.set(width, height);
    world.spawn((window, PrimaryWindow));
    world
}

#[test]
fn hud_supply_toggle_is_explicit_read_only_and_disabled_in_old_scenarios() {
    let mut world = fixture(1920., 1080., 1.);
    world.init_resource::<crate::supply_view::SupplyView>();
    action(&mut world, HudAction::Supply);
    assert!(!world.resource::<crate::supply_view::SupplyView>().enabled);
    let mut state = world.resource::<SimulationResource>().state().clone();
    state
        .enable_supply(ech_sim::northern_italy_supply_config())
        .unwrap();
    world.insert_resource(SimulationResource::for_player(
        state,
        ech_sim::FactionId::SideA,
    ));
    let before = world.resource::<SimulationResource>().state().clone();
    let work = before.supply_work_diagnostics();
    let selected = world.resource::<MapSelection>().units().clone();
    action(&mut world, HudAction::Supply);
    assert!(world.resource::<crate::supply_view::SupplyView>().enabled);
    action(&mut world, HudAction::Supply);
    assert!(!world.resource::<crate::supply_view::SupplyView>().enabled);
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert_eq!(
        world
            .resource::<SimulationResource>()
            .state()
            .supply_work_diagnostics(),
        work
    );
    assert_eq!(world.resource::<MapSelection>().units(), &selected);
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn hud_supply_control_fits_existing_top_strip_and_keeps_scale() {
    for (width, height) in [(1280., 720.), (1920., 1080.)] {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut world = fixture(width, height, scale);
            world.init_resource::<OperationalUiTheme>();
            world.init_resource::<HudTextCache>();
            world.init_resource::<HudWarnings>();
            world.init_resource::<HudFeedbackCache>();
            world.run_system_once(setup).unwrap();
            refresh_layout(&mut world);
            world.run_system_once(apply_layout).unwrap();
            let strip = world.resource::<HudLayout>().rect(HudPanel::Strip).unwrap();
            let mut rects = Vec::new();
            for (_, node) in world.query::<(&TopControl, &Node)>().iter(&world) {
                let (Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height)) =
                    (node.left, node.top, node.width, node.height)
                else {
                    panic!("absolute strip geometry")
                };
                let rect =
                    Rect::from_corners(Vec2::new(left, top), Vec2::new(left + width, top + height));
                assert!(strip.contains(rect.min));
                assert!(strip.contains(rect.max));
                assert!(
                    rects
                        .iter()
                        .all(|other: &Rect| rect.intersect(*other).is_empty())
                );
                rects.push(rect);
            }
            assert_eq!(rects.len(), 13);
            let open = crate::designer::button(&mut world, crate::designer::Action::Open)
                .expect("The designer is reachable from the top strip.");
            assert_eq!(world.get::<TopControl>(open), Some(&TopControl::Designer));
            update_text(&mut world);
            assert!(
                world
                    .query_filtered::<&Text, With<SupplyButtonText>>()
                    .iter(&world)
                    .all(|text| text.as_str() == "Supply: n/a")
            );
            assert_eq!(world.resource::<UiScale>().0, scale);
        }
    }
}

fn action(world: &mut World, action: HudAction) {
    let entity = world.spawn((action, Interaction::Pressed)).id();
    handle_actions(world);
    world.despawn(entity);
    refresh_layout(world);
}

fn select_physical(world: &mut World) {
    let unit = world
        .resource::<SimulationResource>()
        .state()
        .units()
        .next()
        .expect("the provisional fixture has physical units");
    let (id, faction) = (unit.id(), unit.faction());
    world
        .resource_mut::<MapSelection>()
        .select_unit(id, faction, false);
    world
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::UnitSelection);
}

#[test]
fn command_tray_clips_to_the_battlefield_at_every_supported_scale() {
    for (width, height) in [
        (1280., 720.),
        (1920., 1080.),
        (2560., 1440.),
        (3440., 1440.),
    ] {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut world = fixture(width, height, scale);
            world.init_resource::<crate::command_cards::CorpsCommandCardCache>();
            world.init_resource::<crate::command_tray::CommandTray>();
            select_physical(&mut world);
            crate::command_tray::open(&mut world, None);
            refresh_layout(&mut world);
            let hud = world.resource::<HudLayout>();
            let rect = hud
                .rect(HudPanel::CommandTray)
                .unwrap_or_else(|| panic!("Missing tray at {width}x{height} {scale}"));
            let ui = UiScaleContext::new(Vec2::new(width, height), scale);
            assert!(hud.contains_pointer(Some(rect.center() * scale), ui));
            assert!(
                rect.min.x >= 0.
                    && rect.min.y >= 0.
                    && rect.max.x <= width / scale
                    && rect.max.y <= height / scale
            );
            for (panel, other) in &hud.rects {
                if *panel != HudPanel::CommandTray {
                    assert!(
                        rect.intersect(*other).is_empty(),
                        "Overlaps {panel:?} at {width}x{height} {scale}"
                    );
                }
            }
        }
    }
}

#[test]
fn dual_dock_framing_tracks_resized_sides_and_both_footer_surfaces() {
    for (width, height, scale) in [(1920., 1080., 1.), (2560., 1440., 1.25)] {
        let mut world = fixture(width, height, scale);
        world.init_resource::<crate::command_cards::CorpsCommandCardCache>();
        select_physical(&mut world);
        let view = Rect::from_corners(Vec2::ZERO, Vec2::new(width, height) / scale);
        let ui = UiScaleContext::new(Vec2::new(width, height), scale);
        for dock in [320., 380., 440.] {
            world.resource_mut::<HudLayout>().set_dock_width(dock);
            refresh_layout(&mut world);
            let hud = world.resource::<HudLayout>();
            let area = crate::playable_encounter::usable_map(view, |p| hud.rect(p)).unwrap();
            let left = hud.rect(HudPanel::Oob).unwrap();
            let right = hud.rect(HudPanel::Inspector).unwrap();
            let bar = hud.rect(HudPanel::Toolbar).unwrap();
            let shelf = hud.rect(HudPanel::CommandCards).unwrap();
            assert_eq!(left.width(), dock);
            assert_eq!(right.width(), dock);
            assert_eq!(area.min.x, left.max.x);
            assert_eq!(area.max.x, right.min.x);
            assert!(bar.max.y <= shelf.min.y && area.max.y <= bar.min.y);
            for rect in [left, right, bar, shelf] {
                assert!(area.intersect(rect).is_empty());
                assert!(hud.contains_pointer(Some(rect.center() * scale), ui));
            }
            assert!(!hud.contains_pointer(Some(area.center() * scale), ui));
            assert!((shelf.center().x - area.center().x).abs() < 1.);
        }
        world.resource_mut::<HudLayout>().close_browser();
        refresh_layout(&mut world);
        let hud = world.resource::<HudLayout>();
        assert!(!hud.visible(HudPanel::Oob));
        assert!(hud.visible(HudPanel::Inspector));
        assert!(hud.rect(HudPanel::CommandCards).unwrap().center().x < view.center().x);
        action(&mut world, HudAction::CloseDetails);
        assert!(!world.resource::<HudLayout>().visible(HudPanel::Inspector));
        assert!(world.resource::<CommandQueue>().is_empty());
    }
}

#[test]
fn hud_geometry_fits_supported_viewports_without_an_empty_inspector() {
    for (width, height) in [(1280., 720.), (1920., 1080.), (2560., 1440.)] {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut world = fixture(width, height, scale);
            refresh_layout(&mut world);
            assert!(world.resource::<HudLayout>().visible(HudPanel::Oob));
            assert!(!world.resource::<HudLayout>().visible(HudPanel::Inspector));
            for selected in [false, true] {
                if selected {
                    select_physical(&mut world);
                }
                for details in [
                    HudDetails::Selection,
                    HudDetails::Battle,
                    HudDetails::Relocation,
                    HudDetails::Objective,
                    HudDetails::Mission,
                    HudDetails::Defensive,
                    HudDetails::Terrain,
                    HudDetails::Developer,
                    HudDetails::Personnel,
                    HudDetails::Assignment,
                    HudDetails::Command,
                ] {
                    world.resource_mut::<HudLayout>().open_details(details);
                    refresh_layout(&mut world);
                    let hud = world.resource::<HudLayout>();
                    let viewport = Vec2::new(width, height) / scale;
                    for (role, rect) in &hud.rects {
                        assert!(rect.min.is_finite() && rect.max.is_finite(), "{role:?}");
                        assert!(
                            rect.width() > 0. && rect.height() > 0.,
                            "{role:?}: {rect:?}"
                        );
                        assert!(rect.min.x >= 0. && rect.min.y >= 0., "{role:?}: {rect:?}");
                        assert!(
                            rect.max.x <= viewport.x && rect.max.y <= viewport.y,
                            "{width}x{height} scale {scale} {role:?}: {rect:?} outside {viewport:?}"
                        );
                    }
                    let cursor = Vec2::new(width - 20., height * 0.6);
                    let ui = UiScaleContext::new(Vec2::new(width, height), scale);
                    let right_dock = !hud.narrow()
                        && details != HudDetails::Assignment
                        && (selected || details != HudDetails::Selection);
                    assert_eq!(
                        hud.contains_pointer(Some(cursor), ui),
                        right_dock,
                        "{details:?} {viewport:?}"
                    );
                    if selected && details == HudDetails::Selection && hud.narrow() {
                        assert!(hud.visible(HudPanel::Inspector));
                        assert!(!hud.visible(HudPanel::Oob));
                    }
                }
            }
        }
    }
}

#[test]
fn passive_hud_actions_preserve_authority_physical_and_formation_selection() {
    let mut world = fixture(1280., 720., 1.25);
    select_physical(&mut world);
    let formation = world
        .resource::<SimulationResource>()
        .state()
        .oob()
        .formations()
        .next()
        .expect("provisional OOB")
        .id();
    world.resource_mut::<FormationSelection>().select(formation);
    refresh_layout(&mut world);
    let baseline = world.resource::<SimulationResource>().state().clone();
    let units = world
        .resource::<MapSelection>()
        .units()
        .iter()
        .collect::<Vec<_>>();
    let formations = world
        .resource::<FormationSelection>()
        .iter()
        .collect::<Vec<_>>();
    let focus = world.resource::<InspectorState>().focus();
    for change in [
        HudAction::Details(HudDetails::Battle),
        HudAction::Details(HudDetails::Relocation),
        HudAction::Details(HudDetails::Objective),
        HudAction::Details(HudDetails::Defensive),
        HudAction::Details(HudDetails::Terrain),
        HudAction::Details(HudDetails::Developer),
        HudAction::Developer(DeveloperTab::Terrain),
        HudAction::Developer(DeveloperTab::Ownership),
        HudAction::Browser,
        HudAction::Dock,
        HudAction::Dock,
        HudAction::Menu,
        HudAction::Restore,
    ] {
        action(&mut world, change);
        assert_eq!(world.resource::<SimulationResource>().state(), &baseline);
        assert!(world.resource::<CommandQueue>().is_empty());
        assert_eq!(
            world
                .resource::<MapSelection>()
                .units()
                .iter()
                .collect::<Vec<_>>(),
            units
        );
        assert_eq!(
            world
                .resource::<FormationSelection>()
                .iter()
                .collect::<Vec<_>>(),
            formations
        );
        assert_eq!(world.resource::<InspectorState>().focus(), focus);
    }
}

#[test]
fn hidden_panel_rectangles_do_not_capture_the_previous_location() {
    let mut world = fixture(1280., 720., 1.);
    select_physical(&mut world);
    refresh_layout(&mut world);
    let inspector = world
        .resource::<HudLayout>()
        .rect(HudPanel::Inspector)
        .expect("selected inspector");
    let ui = UiScaleContext::new(Vec2::new(1280., 720.), 1.);
    assert!(
        world
            .resource::<HudLayout>()
            .contains_pointer(Some(inspector.center()), ui)
    );
    action(&mut world, HudAction::Dock);
    assert!(!world.resource::<HudLayout>().visible(HudPanel::Inspector));
    assert!(
        !world
            .resource::<HudLayout>()
            .contains_pointer(Some(inspector.center()), ui)
    );
    assert!(
        world
            .resource::<HudLayout>()
            .contains_pointer(Some(Vec2::new(12., 12.)), ui)
    );
}

#[test]
fn relocation_draft_retains_its_controls_and_cannot_be_hidden_by_layout_actions() {
    let mut world = fixture(1280., 720., 1.);
    let mut relocation = crate::relocation::RelocationUi::default();
    relocation.drafting = true;
    world.insert_resource(relocation);
    refresh_layout(&mut world);
    let baseline = world.resource::<SimulationResource>().state().clone();
    for change in [
        HudAction::Dock,
        HudAction::Browser,
        HudAction::Menu,
        HudAction::Details(HudDetails::Developer),
        HudAction::Restore,
    ] {
        action(&mut world, change);
        let hud = world.resource::<HudLayout>();
        assert!(hud.draft && hud.dock_open && !hud.menu_open);
        assert_eq!(hud.details(), HudDetails::Relocation);
        assert!(hud.visible(HudPanel::Relocation));
        assert!(!hud.feedback.is_empty());
        assert!(world.resource::<crate::relocation::RelocationUi>().drafting);
        assert!(world.resource::<CommandQueue>().is_empty());
        assert_eq!(world.resource::<SimulationResource>().state(), &baseline);
    }
}

#[test]
fn objective_inspection_is_passive_but_a_draft_requires_canonical_cancel() {
    let mut world = fixture(1280., 720., 1.);
    world.insert_resource(crate::frontline_objective::ObjectiveTool::default());
    world
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::FrontLineObjective);
    refresh_layout(&mut world);
    action(&mut world, HudAction::Details(HudDetails::Terrain));
    assert_eq!(world.resource::<HudLayout>().details(), HudDetails::Terrain);
    world
        .resource_mut::<crate::frontline_objective::ObjectiveTool>()
        .drawing = true;
    refresh_layout(&mut world);
    action(&mut world, HudAction::Details(HudDetails::Terrain));
    assert_eq!(
        world.resource::<HudLayout>().details(),
        HudDetails::Objective
    );
    assert!(world.resource::<HudLayout>().visible(HudPanel::Objective));
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn mission_remains_accessible_alongside_an_unchanged_formation_task_draft() {
    let mut world = fixture(1280., 720., 1.);
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/northern_italy");
    let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    let encounter =
        ech_sim::build_playable_encounter(imported.map, ech_sim::EncounterRules::default())
            .unwrap();
    world.insert_resource(SimulationResource::for_player(
        encounter.state,
        ech_sim::FactionId::SideA,
    ));
    world.init_resource::<crate::frontline_objective::ObjectiveTool>();
    world
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::FrontLineObjective);
    refresh_layout(&mut world);
    action(&mut world, HudAction::Details(HudDetails::Objective));
    assert!(world.resource::<HudLayout>().visible(HudPanel::Objective));
    action(&mut world, HudAction::Mission);
    assert!(world.resource::<HudLayout>().visible(HudPanel::Encounter));
    assert!(!world.resource::<HudLayout>().visible(HudPanel::Objective));
    let original = world.resource::<SimulationResource>().state().clone();
    world
        .resource_mut::<crate::frontline_objective::ObjectiveTool>()
        .drawing = true;
    refresh_layout(&mut world);
    action(&mut world, HudAction::Mission);
    let layout = world.resource::<HudLayout>();
    let draft = layout.rect(HudPanel::Objective).unwrap();
    let briefing = layout.rect(HudPanel::Encounter).unwrap();
    assert!(draft.intersect(briefing).is_empty());
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    handle_actions(&mut world);
    refresh_layout(&mut world);
    assert!(
        !world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape)
    );
    assert!(!world.resource::<HudLayout>().visible(HudPanel::Encounter));
    assert!(world.resource::<HudLayout>().visible(HudPanel::Objective));
    assert!(
        world
            .resource::<crate::frontline_objective::ObjectiveTool>()
            .drawing
    );
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &original);
}

#[test]
fn focused_escape_precedes_the_hud_menu_and_unfocused_escape_is_consumed_once() {
    let mut world = fixture(1280., 720., 1.);
    refresh_layout(&mut world);
    action(&mut world, HudAction::Menu);
    world
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(true);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    handle_actions(&mut world);
    assert!(world.resource::<HudLayout>().menu_open);
    assert!(
        world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape)
    );
    world
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(false);
    handle_actions(&mut world);
    assert!(!world.resource::<HudLayout>().menu_open);
    assert!(
        !world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape)
    );
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn managed_drawing_and_hit_bounds_share_geometry_and_hidden_roots_are_inert() {
    let mut world = fixture(1920., 1080., 1.25);
    select_physical(&mut world);
    refresh_layout(&mut world);
    let roles = [
        HudPanel::Strip,
        HudPanel::Clock,
        HudPanel::DockHeader,
        HudPanel::Oob,
        HudPanel::Inspector,
        HudPanel::Toolbar,
        HudPanel::Battle,
        HudPanel::Relocation,
        HudPanel::TerrainDiagnostics,
    ];
    let entities = roles.map(|role| {
        world
            .spawn((role, Node::default(), Visibility::Hidden))
            .id()
    });
    world
        .run_system_once(apply_layout)
        .expect("managed layout applies");
    for (role, entity) in roles.into_iter().zip(entities) {
        let node = world.get::<Node>(entity).expect("managed root");
        if let Some(rect) = world.resource::<HudLayout>().rect(role) {
            assert_eq!(node.left, px(rect.min.x));
            assert_eq!(node.top, px(rect.min.y));
            assert_eq!(node.width, px(rect.width()));
            assert_eq!(node.height, px(rect.height()));
            assert_eq!(node.display, Display::Flex);
            assert_eq!(world.get::<Visibility>(entity), Some(&Visibility::Visible));
        } else {
            assert_eq!(node.display, Display::None);
            assert_eq!(world.get::<Visibility>(entity), Some(&Visibility::Hidden));
        }
    }
    action(&mut world, HudAction::Dock);
    world
        .run_system_once(apply_layout)
        .expect("collapsed layout applies");
    for (role, entity) in roles.into_iter().zip(entities) {
        if !world.resource::<HudLayout>().visible(role) {
            assert_eq!(
                world.get::<Node>(entity).expect("root").display,
                Display::None
            );
            assert_eq!(world.get::<Visibility>(entity), Some(&Visibility::Hidden));
        }
    }
}

#[test]
fn offensive_and_frontline_drafts_keep_the_canonical_inspector_controls() {
    for offensive in [false, true] {
        let mut world = fixture(1280., 720., 1.);
        if offensive {
            let mut tool = crate::offensive::OffensiveTool::default();
            tool.drawing = true;
            world.insert_resource(tool);
            world
                .resource_mut::<ToolbarState>()
                .activate(ToolbarContext::OffensivePlan);
        } else {
            let mut tool = crate::frontline::FrontLineToolState::default();
            tool.activate_for_test(ech_sim::FormationId::new(110), ech_sim::FactionId::SideA);
            world.insert_resource(tool);
            world
                .resource_mut::<ToolbarState>()
                .activate(ToolbarContext::FrontLineDrawing);
        }
        refresh_layout(&mut world);
        let baseline = world.resource::<SimulationResource>().state().clone();
        action(&mut world, HudAction::Details(HudDetails::Developer));
        assert!(world.resource::<HudLayout>().draft);
        assert_eq!(
            world.resource::<HudLayout>().details(),
            if offensive {
                HudDetails::Operations
            } else {
                HudDetails::Selection
            }
        );
        assert!(world.resource::<HudLayout>().visible(if offensive {
            HudPanel::Operations
        } else {
            HudPanel::Inspector
        }));
        assert!(world.resource::<HudLayout>().visible(HudPanel::Toolbar));
        assert!(world.resource::<CommandQueue>().is_empty());
        assert_eq!(world.resource::<SimulationResource>().state(), &baseline);
    }
}

#[test]
fn scale_two_browser_and_footer_have_disjoint_visible_bounds() {
    for feedback in [false, true] {
        let mut world = fixture(1280., 720., 2.);
        select_physical(&mut world);
        if feedback {
            let mut message = crate::selection::ContextualOrderFeedback::default();
            message.set("Command rejected; choose an eligible friendly unit.");
            world.insert_resource(message);
        }
        refresh_layout(&mut world);
        action(&mut world, HudAction::Browser);
        let hud = world.resource::<HudLayout>();
        let oob = hud
            .rect(HudPanel::Oob)
            .expect("the explicitly opened browser is visible");
        if let Some(toolbar) = hud.rect(HudPanel::Toolbar) {
            assert!(
                oob.max.y <= toolbar.min.y,
                "browser {oob:?} overlaps command footer {toolbar:?}"
            );
        }
        for (role, rect) in &hud.rects {
            assert!(
                rect.width() > 0. && rect.height() > 0.,
                "{role:?}: {rect:?}"
            );
            assert!(
                rect.min.x >= 0. && rect.min.y >= 0. && rect.max.x <= 640. && rect.max.y <= 360.,
                "{role:?}: {rect:?}"
            );
        }
        action(&mut world, HudAction::Details(HudDetails::Selection));
        let hud = world.resource::<HudLayout>();
        let inspector = hud
            .rect(HudPanel::Inspector)
            .expect("Inspect restores selected details");
        let toolbar = hud
            .rect(HudPanel::Toolbar)
            .expect("Inspect restores canonical commands");
        assert!(inspector.max.y <= toolbar.min.y);
        assert!(!hud.visible(HudPanel::Oob));
    }
}

#[test]
fn ownership_shortcut_selects_its_tab_and_toggles_back_without_selection_changes() {
    let mut world = fixture(1280., 720., 1.25);
    select_physical(&mut world);
    refresh_layout(&mut world);
    let units = world
        .resource::<MapSelection>()
        .units()
        .iter()
        .collect::<Vec<_>>();
    let baseline = world.resource::<SimulationResource>().state().clone();
    world.resource_mut::<HudLayout>().open_developer();
    world.resource_mut::<HudLayout>().developer_tab = DeveloperTab::Terrain;
    world.resource_mut::<HudLayout>().toggle_ownership();
    refresh_layout(&mut world);
    assert!(
        world
            .resource::<HudLayout>()
            .visible(HudPanel::OwnershipDiagnostics)
    );
    assert!(
        !world
            .resource::<HudLayout>()
            .visible(HudPanel::TerrainDiagnostics)
    );
    world.resource_mut::<HudLayout>().toggle_ownership();
    refresh_layout(&mut world);
    assert!(world.resource::<HudLayout>().visible(HudPanel::Inspector));
    assert_eq!(
        world
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        units
    );
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &baseline);
}

#[test]
fn developer_shortcut_returns_to_retained_local_inspection() {
    let mut world = fixture(1280., 720., 1.25);
    let local = crate::macro_units::MacroKey {
        macro_id: crate::macro_units::MacroId::Synthetic { q: 0, r: 0 },
        faction: ech_sim::FactionId::SideA,
    };
    world.resource_mut::<InspectorState>().focus_macro(local);
    refresh_layout(&mut world);
    assert!(world.resource::<HudLayout>().visible(HudPanel::Inspector));
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F3);
    handle_actions(&mut world);
    refresh_layout(&mut world);
    assert!(
        world
            .resource::<HudLayout>()
            .visible(HudPanel::WorkDiagnostics)
    );
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F3);
    handle_actions(&mut world);
    refresh_layout(&mut world);
    assert!(world.resource::<HudLayout>().visible(HudPanel::Inspector));
    assert_eq!(
        world.resource::<InspectorState>().local_inspection(),
        Some(crate::operational_ui::LocalInspection::Macro(local))
    );
    assert!(world.resource::<MapSelection>().units().is_empty());
    assert!(world.resource::<FormationSelection>().is_empty());
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn developer_shortcuts_restore_the_previous_details_and_collapsed_layout() {
    let mut world = fixture(1280., 720., 1.25);
    let baseline = world.resource::<SimulationResource>().state().clone();
    for details in [
        HudDetails::Battle,
        HudDetails::Defensive,
        HudDetails::Relocation,
        HudDetails::Objective,
        HudDetails::Terrain,
    ] {
        world.resource_mut::<HudLayout>().open_details(details);
        refresh_layout(&mut world);
        for ownership in [false, true] {
            if ownership {
                world.resource_mut::<HudLayout>().toggle_ownership();
                world.resource_mut::<HudLayout>().toggle_ownership();
            } else {
                for _ in 0..2 {
                    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
                    world
                        .resource_mut::<ButtonInput<KeyCode>>()
                        .press(KeyCode::F3);
                    handle_actions(&mut world);
                }
            }
            refresh_layout(&mut world);
            let hud = world.resource::<HudLayout>();
            assert_eq!(hud.details, details);
            assert!(!hud.browser_pane && hud.dock_open);
        }
    }
    world.resource_mut::<HudLayout>().dock_open = false;
    world.resource_mut::<HudLayout>().toggle_ownership();
    world.resource_mut::<HudLayout>().toggle_ownership();
    refresh_layout(&mut world);
    assert!(!world.resource::<HudLayout>().dock_open);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &baseline);
}
