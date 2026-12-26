use super::*;
use bevy::{ecs::system::RunSystemOnce, ui::UiScale, window::PrimaryWindow};

mod organisation;

fn fixture() -> World {
    fixture_with(ech_sim::build_personnel_command_demo)
}

fn fixture_with(build: fn(ech_core::MicroHexMap) -> Result<ech_sim::GameState, String>) -> World {
    let imported = ech_core::imported_map::ImportedMap::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy"),
    )
    .unwrap();
    let state = build(imported.map).unwrap();
    let mut world = World::new();
    world.insert_resource(SimulationResource::for_player(state, FactionId::SideA));
    world.init_resource::<HudLayout>();
    world.init_resource::<OperationalUiTheme>();
    world.init_resource::<PersonnelUi>();
    world.init_resource::<MapSelection>();
    world.init_resource::<FormationSelection>();
    world.init_resource::<InspectorState>();
    world.init_resource::<CommandQueue>();
    world.init_resource::<CommandOutcome>();
    world.init_resource::<crate::toolbar::ToolbarState>();
    world.init_resource::<UiInputCapture>();
    world.init_resource::<ButtonInput<KeyCode>>();
    world.insert_resource(UiScale(1.));
    let mut window = Window::default();
    window.resolution.set(1280., 720.);
    world.spawn((window, PrimaryWindow));
    world.run_system_once(setup).unwrap();
    crate::hud::refresh_layout(&mut world);
    world
}

#[test]
fn country_panel_tracks_its_controlled_country_across_conversion_selection_and_reopening() {
    let mut world = fixture_with(ech_sim::build_national_resources_demo);
    crate::session::install_control_switch_test_session(&mut world);
    show(&mut world, HudDetails::Personnel);
    let summary = country_labels;
    let initial = summary(&mut world);
    assert!(initial.contains("Raw manpower 40"));
    assert!(initial.contains("National supply reserve 24"));
    assert!(initial.contains("Factory capacity only. Production inactive."));
    assert!(initial.contains("Civilian 3 · Military 2"));
    click(&mut world, |a| {
        matches!(a, Action::Convert(PersonnelCategory::Officer))
    });
    let command = world.resource_mut::<CommandQueue>().drain().pop().unwrap();
    world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&command)
        .unwrap();
    world
        .resource_mut::<MapSelection>()
        .select_unit(UnitId::new(2001), FactionId::SideB, false);
    let after = world.resource::<SimulationResource>().state().clone();
    for _ in 0..3 {
        show(&mut world, HudDetails::Assignment);
        show(&mut world, HudDetails::Personnel);
        let readout = summary(&mut world);
        assert!(readout.contains("Raw manpower 39"));
        assert!(readout.contains("Officer reserve 1"));
    }
    crate::session::switch_controlled_faction(&mut world, FactionId::SideB);
    show(&mut world, HudDetails::Personnel);
    let second = summary(&mut world);
    assert!(second.contains("Raw manpower 75"));
    assert!(second.contains("National supply reserve 60"));
    assert!(second.contains("Civilian 5 · Military 1"));
    assert_eq!(world.resource::<SimulationResource>().state(), &after);
}
fn country_labels(world: &mut World) -> String {
    world
        .query::<&Text>()
        .iter(world)
        .map(|t| t.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}
fn show(world: &mut World, details: HudDetails) {
    world.resource_mut::<HudLayout>().open_details(details);
    crate::hud::refresh_layout(world);
    update(world);
}
fn click(world: &mut World, predicate: impl Fn(&Action) -> bool) {
    let entity = world
        .query::<(Entity, &Action, &UiButtonEnabled)>()
        .iter(world)
        .find_map(|(entity, action, enabled)| (enabled.0 && predicate(action)).then_some(entity))
        .unwrap();
    world.entity_mut(entity).insert(Interaction::Pressed);
    interact(world);
    world.entity_mut(entity).insert(Interaction::None);
    world.clear_trackers();
}

#[test]
fn personnel_ui_is_read_only_cached_and_has_finite_explicit_reserves() {
    let mut world = fixture();
    let before = world.resource::<SimulationResource>().state().clone();
    show(&mut world, HudDetails::Personnel);
    let builds = world.resource::<PersonnelUi>().render_builds;
    for _ in 0..20 {
        update(&mut world);
    }
    assert_eq!(world.resource::<PersonnelUi>().render_builds, builds);
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    let body = country_labels(&mut world);
    let bars = world
        .query::<(&country::StaffingBar, &Node)>()
        .iter(&world)
        .map(|(_, node)| node.width)
        .collect::<Vec<_>>();
    assert_eq!(bars.len(), 3);
    assert!(
        bars.iter()
            .all(|v| matches!(v,Val::Percent(f) if (0.0..=100.).contains(f)))
    );
    for expected in [
        "Raw manpower 600",
        "Regular reserve 60",
        "NCO reserve 6",
        "Officer reserve 2",
        "Deployed / Required",
    ] {
        assert!(body.contains(expected), "{body}");
    }
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn personnel_inspection_explains_shortages_and_actual_connection_block() {
    let world = fixture();
    let mut state = world.resource::<SimulationResource>().state().clone();
    state.advance_ticks(4);
    let isolated = UnitId::new(1040);
    let before = state.clone();
    let text = personnel_text(&state, isolated);
    assert!(text.contains("Regular 400/800"), "{text}");
    assert!(
        text.contains("Shortages: regular 400 | NCO 40 | officer 10"),
        "{text}"
    );
    assert!(text.contains("Isolated:"), "{text}");
    assert!(
        text.contains(state.unit_supply_status(isolated).unwrap().reason.label()),
        "{text}"
    );
    assert_eq!(state, before);
}

#[test]
fn personnel_conversion_and_enemy_replacement_controls_use_actor_checked_queue() {
    let mut world = fixture();
    show(&mut world, HudDetails::Personnel);
    click(&mut world, |a| matches!(a, Action::Quantity(10)));
    click(&mut world, |a| {
        matches!(a, Action::Convert(PersonnelCategory::Officer))
    });
    let commands = world.resource_mut::<CommandQueue>().drain();
    assert_eq!(
        commands,
        vec![GameCommand::ConvertPersonnel {
            issuing_faction: FactionId::SideA,
            category: PersonnelCategory::Officer,
            quantity: 10
        }]
    );
    let before = world
        .resource::<SimulationResource>()
        .state()
        .personnel_pools(FactionId::SideA)
        .unwrap();
    assert!(
        world
            .resource_mut::<SimulationResource>()
            .apply_player_command(&commands[0])
            .is_ok()
    );
    let after = world
        .resource::<SimulationResource>()
        .state()
        .personnel_pools(FactionId::SideA)
        .unwrap();
    assert_eq!(after.raw + 10, before.raw);
    assert_eq!(after.officers, before.officers + 10);
    world
        .resource_mut::<MapSelection>()
        .select_unit(UnitId::new(2001), FactionId::SideB, false);
    show(&mut world, HudDetails::Personnel);
    let replacement = world
        .query::<(&Label, &Text)>()
        .iter(&world)
        .find_map(|(label, text)| {
            matches!(label.0, LabelKind::Replacement).then_some(text.as_str())
        })
        .unwrap();
    assert!(!replacement.contains("Actual / Authorised"));
    assert!(
        world
            .query::<(&Action, &UiButtonEnabled)>()
            .iter(&world)
            .filter(|(a, _)| matches!(a, Action::Replacements))
            .all(|(_, enabled)| !enabled.0)
    );
}

#[test]
fn assignment_panel_is_bounded_searchable_and_does_not_reroll_commanders() {
    let mut world = fixture();
    let before = world.resource::<SimulationResource>().state().clone();
    show(&mut world, HudDetails::Assignment);
    assert_eq!(world.query::<&Row>().iter(&world).count(), PAGE_SIZE);
    assert_eq!(world.query::<&ParentRow>().iter(&world).count(), PAGE_SIZE);
    assert!(
        world
            .resource::<PersonnelUi>()
            .candidates
            .iter()
            .any(|r| r.0 == FormationId::new(140))
    );
    world.resource_mut::<PersonnelUi>().search = "not an authored HQ".into();
    world.resource_mut::<PersonnelUi>().displayed = None;
    update(&mut world);
    assert!(world.resource::<PersonnelUi>().candidates.is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn production_owns_escape_over_assignment_search() {
    let mut world = fixture();
    show(&mut world, HudDetails::Assignment);
    world.resource_mut::<PersonnelUi>().searching = true;
    world.init_resource::<crate::industry::Industry>();
    let owner = world
        .resource::<SimulationResource>()
        .strategic_country()
        .unwrap();
    crate::industry::open_stockpiles(&mut world, owner);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    escape_panel(&mut world);
    assert!(world.resource::<PersonnelUi>().searching);
    assert!(
        world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape)
    );
}

#[test]
fn personnel_escape_closes_inner_search_then_returns_to_organisation() {
    let mut world = fixture();
    show(&mut world, HudDetails::Assignment);
    world.resource_mut::<PersonnelUi>().searching = true;
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    escape_panel(&mut world);
    assert!(!world.resource::<PersonnelUi>().searching);
    assert_eq!(
        world.resource::<HudLayout>().details(),
        HudDetails::Assignment
    );
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    escape_panel(&mut world);
    crate::hud::refresh_layout(&mut world);
    assert!(world.resource::<HudLayout>().visible(HudPanel::Oob));
    assert!(
        !world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape)
    );
}

#[test]
fn command_detail_shows_counted_named_billets_and_real_hierarchy_links() {
    let mut world = fixture();
    world
        .resource_mut::<MapSelection>()
        .select_unit(UnitId::new(1001), FactionId::SideA, false);
    crate::hud::refresh_layout(&mut world);
    show(&mut world, HudDetails::Command);
    let formation = selected_formation(&world).unwrap();
    let expected = world
        .resource::<SimulationResource>()
        .state()
        .commanders_for_formation(formation)
        .iter()
        .map(|officer| officer.name.clone())
        .collect::<Vec<_>>();
    assert_eq!(expected.len(), 2);
    let text = world
        .query::<(&Label, &Text)>()
        .iter(&world)
        .find_map(|(label, text)| matches!(label.0, LabelKind::Command).then_some(text.0.clone()))
        .unwrap();
    for name in expected {
        assert!(text.contains(&name), "{text}");
    }
    assert!(text.contains("age"));
    assert!(text.contains("Posted at") && text.contains("Active"));
    assert_eq!(
        world
            .query::<&Name>()
            .iter(&world)
            .filter(|name| name.as_str() == OFFICER_PORTRAIT_ASSET)
            .count(),
        1
    );
    let before = world.resource::<SimulationResource>().state().clone();
    let superior = world.resource::<PersonnelUi>().superior.unwrap();
    click(&mut world, |action| matches!(action, Action::Superior));
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(superior)
    );
    assert_eq!(
        world.resource::<InspectorState>().focus(),
        crate::operational_ui::InspectorFocus::Formation
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn sandbox_actor_switch_clears_previous_assignment_search_and_all_personnel_ui_state() {
    let mut world = fixture();
    crate::session::install_control_switch_test_session(&mut world);
    world
        .resource_mut::<MapSelection>()
        .select_unit(UnitId::new(1001), FactionId::SideA, false);
    world
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(140));
    crate::hud::refresh_layout(&mut world);
    show(&mut world, HudDetails::Personnel);
    show(&mut world, HudDetails::Command);
    show(&mut world, HudDetails::Assignment);
    assert!(
        world
            .query::<(&Label, &Text)>()
            .iter(&world)
            .any(|(label, text)| matches!(label.0, LabelKind::Command) && !text.0.is_empty())
    );
    world.init_resource::<crate::command_tray::CommandTray>();
    crate::command_tray::open(&mut world, None);
    assert_eq!(crate::command_tray::probe_open(&world), Some(None));
    world.spawn((PersonnelTarget, Text::new("Previous Side A unit staffing")));
    let tooltip = world
        .spawn((
            tooltips::Tooltip,
            Text::new("Previous Side A personnel tooltip"),
            Visibility::Visible,
        ))
        .id();
    {
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.quantity = 1000;
        ui.search = "A 3rd Infantry".into();
        ui.searching = true;
        ui.chosen = Some(FormationId::new(140));
        ui.parent_page = 3;
        ui.page = 2;
        ui.children_page = 1;
        ui.feedback = "previous A request".into();
        ui.parents.push(FormationId::new(102));
        ui.children.push(FormationId::new(111));
        ui.superior = Some(FormationId::new(102));
        ui.inspected = Some(FormationId::new(140));
    }
    world
        .resource_mut::<CommandQueue>()
        .push(GameCommand::ConvertPersonnel {
            issuing_faction: FactionId::SideA,
            category: PersonnelCategory::Officer,
            quantity: 10,
        });
    let before = world.resource::<SimulationResource>().state().clone();
    crate::session::switch_controlled_faction(&mut world, FactionId::SideB);
    assert_eq!(crate::command_tray::probe_open(&world), None);
    assert_eq!(world.resource::<PersonnelUi>(), &PersonnelUi::default());
    assert!(
        world
            .query_filtered::<&Text, Or<(With<Label>, With<PersonnelTarget>)>>()
            .iter(&world)
            .all(|text| text.0.is_empty()),
        "Hidden retained panels must discard the previous side's details immediately"
    );
    assert!(world.get::<Text>(tooltip).unwrap().0.is_empty());
    assert_eq!(world.get::<Visibility>(tooltip), Some(&Visibility::Hidden));
    assert_eq!(
        world
            .resource::<crate::scenario_catalogue::ScenarioBrowser>()
            .controlled_faction,
        FactionId::SideB
    );
    assert_eq!(
        world.resource::<SimulationResource>().player_faction(),
        Some(FactionId::SideB)
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<MapSelection>().units().is_empty());
    assert!(world.resource::<FormationSelection>().is_empty());
    assert!(world.resource::<CommandQueue>().is_empty());
    assert!(
        world
            .resource_mut::<SimulationResource>()
            .apply_player_command(&GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(1001)
            })
            .is_err()
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    show(&mut world, HudDetails::Assignment);
    assert_eq!(
        world.resource::<PersonnelUi>().candidates,
        vec![(FormationId::new(240), true)]
    );
    show(&mut world, HudDetails::Personnel);
    assert!(
        world
            .query::<(&Label, &Text)>()
            .iter(&world)
            .any(|(label, text)| matches!(label.0, LabelKind::Actor)
                && text.0.ends_with(" · Side B"))
    );
    show(&mut world, HudDetails::Command);
    assert!(world.resource::<PersonnelUi>().inspected.is_none());
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
}

#[test]
fn assignment_search_claims_keyboard_after_the_existing_oob_input_phase() {
    let mut world = fixture();
    show(&mut world, HudDetails::Assignment);
    world.resource_mut::<PersonnelUi>().searching = true;
    world
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(false);
    world.run_system_once(capture_search_keyboard).unwrap();
    assert!(world.resource::<UiInputCapture>().keyboard_focused());
    world.resource_mut::<PersonnelUi>().searching = false;
    world
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(false);
    world.run_system_once(capture_search_keyboard).unwrap();
    assert!(!world.resource::<UiInputCapture>().keyboard_focused());
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn command_portrait_uses_the_shared_silhouette_without_image_files() {
    let mut world = World::new();
    world.init_resource::<OperationalUiTheme>();
    world.run_system_once(setup).unwrap();
    let portraits = world
        .query::<(&Name, &Children, &Node)>()
        .iter(&world)
        .filter(|(name, _, _)| name.as_str() == ech_sim::OFFICER_PORTRAIT_PLACEHOLDER)
        .collect::<Vec<_>>();
    assert_eq!(portraits.len(), 1);
    let (_, details, node) = portraits[0];
    assert!(details.len() >= 4);
    assert_eq!(
        node.width,
        px(world.resource::<OperationalUiTheme>().portrait_size)
    );
}

#[test]
fn independent_commands_filters_and_selects_a_whole_formation_without_orders() {
    let mut world = fixture();
    let before = world.resource::<SimulationResource>().state().clone();
    show(&mut world, HudDetails::Assignment);
    click(&mut world, |action| *action == Action::Echelon);
    click(&mut world, |action| *action == Action::Status);
    update(&mut world);
    let id = FormationId::new(140);
    let ui = world.resource::<PersonnelUi>();
    assert_eq!(ui.filter.echelon, Some(FormationKind::Division));
    assert_eq!(assignment::candidate(ui, 0), Some(id));
    let row = world
        .query::<(&Label, &Text)>()
        .iter(&world)
        .filter_map(|(label, text)| {
            matches!(label.0, LabelKind::Row(0, _)).then_some(text.as_str())
        })
        .collect::<Vec<_>>();
    assert_eq!(row.len(), 4);
    let row = row.join(" ");
    assert!(
        row.contains("XX")
            && row.contains("9 Battalions")
            && row.contains("Available for assignment"),
        "{row}"
    );
    click(&mut world, |action| {
        *action == Action::Manage(manager::Control::Pick(manager::Source::Independent(0)))
    });
    update(&mut world);
    click(&mut world, |action| *action == Action::UseMarked);
    assert_eq!(world.resource::<FormationSelection>().selected(), Some(id));
    assert!(world.resource::<MapSelection>().units().is_empty());
    assert_eq!(
        world.resource::<HudLayout>().details(),
        HudDetails::Selection
    );
    crate::hud::refresh_layout(&mut world);
    show(&mut world, HudDetails::Assignment);
    assert!(world.resource::<HudLayout>().visible(HudPanel::Assignment));
    click(&mut world, |action| *action == Action::Status);
    update(&mut world);
    assert!(world.resource::<PersonnelUi>().candidates.is_empty());
    click(&mut world, |action| *action == Action::Status);
    update(&mut world);
    world
        .resource_mut::<MapSelection>()
        .select_unit(UnitId::new(1001), FactionId::SideA, false);
    click(&mut world, |action| *action == Action::Inspect(0));
    assert_eq!(world.resource::<FormationSelection>().selected(), Some(id));
    assert!(world.resource::<MapSelection>().units().is_empty());
    assert_eq!(
        world.resource::<InspectorState>().focus(),
        crate::operational_ui::InspectorFocus::Formation
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn independent_command_assignment_updates_count_and_displays_stale_admission_reason() {
    let mut world = fixture();
    show(&mut world, HudDetails::Assignment);
    let before = world.resource::<PersonnelUi>().ready + world.resource::<PersonnelUi>().blocked;
    click(&mut world, |action| *action == Action::Choose(0));
    update(&mut world);
    let stale = {
        let ui = world.resource::<PersonnelUi>();
        GameCommand::AssignFormation {
            issuing_faction: FactionId::SideA,
            formation: ui.chosen.unwrap(),
            parent: ui.parents[0],
            expected_membership_revision: ui.stamp.as_ref().unwrap().membership_revision,
        }
    };
    click(&mut world, |action| *action == Action::Parent(0));
    assert!(world.resource::<CommandQueue>().is_empty());
    update(&mut world);
    click(&mut world, |action| {
        *action == Action::Manage(manager::Control::Confirm)
    });
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    update(&mut world);
    let ui = world.resource::<PersonnelUi>();
    assert_eq!(ui.ready + ui.blocked + 1, before);
    assert!(ui.chosen.is_none() && ui.parents.is_empty());
    assert!(ui.feedback.contains("now reports"));
    let accepted = world.resource::<SimulationResource>().state().clone();
    world.resource_mut::<CommandQueue>().push(stale);
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    update(&mut world);
    assert!(
        world
            .resource::<PersonnelUi>()
            .feedback
            .contains(&ech_sim::CommandAssignmentRejection::StaleMembership.to_string())
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &accepted);
}

#[test]
fn explicit_scenario_without_an_actor_clears_private_accounts_and_rejects_stale_controls() {
    let mut world = fixture_with(ech_sim::build_national_resources_demo);
    show(&mut world, HudDetails::Personnel);
    let authority = world.resource::<SimulationResource>().state().clone();
    world.insert_resource(SimulationResource::new(authority.clone()));
    update(&mut world);
    for (label, text) in world.query::<(&Label, &Text)>().iter(&world) {
        match label.0 {
            LabelKind::Actor => assert_eq!(text.as_str(), "No controlled country"),
            LabelKind::Ledger(_) | LabelKind::Replacement | LabelKind::Auto => {
                assert!(text.0.is_empty())
            }
            _ => (),
        }
    }
    let convert = world
        .query::<(Entity, &Action, &UiButtonEnabled)>()
        .iter(&world)
        .find_map(|(e, a, enabled)| {
            matches!(a, Action::Convert(PersonnelCategory::Regular)).then_some((e, enabled.0))
        })
        .unwrap();
    assert!(!convert.1);
    world
        .entity_mut(convert.0)
        .insert((Interaction::Pressed, UiButtonEnabled(true)));
    interact(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &authority);
    world
        .resource_mut::<SimulationResource>()
        .set_player_faction(FactionId::SideB);
    update(&mut world);
    assert!(
        world
            .query::<(&Label, &Text)>()
            .iter(&world)
            .any(|(label, text)| matches!(label.0, LabelKind::Ledger(_))
                && text.contains("Raw manpower 75"))
    );
}

#[test]
fn staffing_tooltip_clears_immediately_on_selecting_a_foreign_unit_or_losing_authority() {
    let mut world = fixture_with(ech_sim::build_national_resources_demo);
    world.init_resource::<Time>();
    world.resource_mut::<OperationalUiTheme>().tooltip_delay = std::time::Duration::ZERO;
    world
        .query::<&mut Window>()
        .single_mut(&mut world)
        .unwrap()
        .set_cursor_position(Some(Vec2::new(100., 100.)));
    world.run_system_once(tooltips::setup).unwrap();
    world.spawn((
        PersonnelTarget,
        Interaction::Hovered,
        InheritedVisibility::VISIBLE,
    ));
    let tooltip = world
        .query_filtered::<Entity, With<tooltips::Tooltip>>()
        .single(&world)
        .unwrap();
    for (id, faction, visible) in [
        (1001, FactionId::SideA, true),
        (2001, FactionId::SideB, false),
        (1001, FactionId::SideA, true),
    ] {
        world
            .resource_mut::<MapSelection>()
            .select_unit(UnitId::new(id), faction, false);
        show(&mut world, HudDetails::Selection);
        assert!(world.resource::<HudLayout>().visible(HudPanel::Inspector));
        world.run_system_once(tooltips::update).unwrap();
        let text = &world.get::<Text>(tooltip).unwrap().0;
        if visible {
            assert!(text.contains("Regular 480/800"), "{text}");
            assert_eq!(world.get::<Visibility>(tooltip), Some(&Visibility::Visible));
        } else {
            assert!(text.is_empty(), "{text}");
            assert_eq!(world.get::<Visibility>(tooltip), Some(&Visibility::Hidden));
        }
    }
    let authority = world.resource::<SimulationResource>().state().clone();
    world.insert_resource(SimulationResource::new(authority));
    world.run_system_once(tooltips::update).unwrap();
    assert!(world.get::<Text>(tooltip).unwrap().0.is_empty());
    assert_eq!(world.get::<Visibility>(tooltip), Some(&Visibility::Hidden));
}
