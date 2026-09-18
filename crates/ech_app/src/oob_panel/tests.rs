use super::*;
use ech_sim::{FormationId, UnitId};

#[test]
fn real_tree_has_independent_roots_and_one_physical_hq() {
    let sim = SimulationResource::provisional();
    let c = Catalog::build(sim.state());
    assert_eq!(c.roots.len(), 10);
    assert_eq!(c.unit_keys.len(), 78);
    let d = &c.entries[&Key::Formation(FormationId::new(110))];
    assert_eq!(d.members.len(), 10);
    assert_eq!(d.host, Some(UnitId::new(1090)));
    assert_eq!(c.ancestors(c.unit_keys[&UnitId::new(1001)]).len(), 2);
    let s = model::summaries(sim.state(), &c);
    assert_eq!(s[&d.key].battalions, 9);
    assert_eq!(s[&d.key].readiness.combat_unit_count, 9);
    assert_eq!(s[&d.key].readiness.personnel_strength_bps, 10000);
}

#[test]
fn search_retains_context_and_full_totals_without_mutating_authority() {
    let sim = SimulationResource::provisional();
    let before = sim.state().clone();
    let c = Catalog::build(sim.state());
    let sums = model::summaries(sim.state(), &c);
    let key = c.unit_keys[&UnitId::new(1001)];
    let name = c.entries[&key].name.clone();
    let rows = model::visible_rows(
        &c,
        &sums,
        &BTreeSet::new(),
        Some(FactionId::SideA),
        &name,
        Filter::All,
    );
    assert!(rows.iter().any(|r| r.key == key && !r.context));
    assert!(
        rows.iter()
            .any(|r| r.key == Key::Formation(FormationId::new(110)) && r.context)
    );
    assert_eq!(sums[&Key::Formation(FormationId::new(110))].battalions, 9);
    assert!(
        model::visible_rows(
            &c,
            &sums,
            &BTreeSet::new(),
            None,
            "no such unit",
            Filter::All
        )
        .is_empty()
    );
    assert!(
        model::visible_rows(&c, &sums, &BTreeSet::new(), None, "", Filter::Attention).is_empty(),
        "holding is not a warning"
    );
    let designation_matches = model::visible_rows(
        &c,
        &sums,
        &BTreeSet::new(),
        Some(FactionId::SideA),
        "a-01",
        Filter::All,
    );
    assert!(
        designation_matches
            .iter()
            .any(|r| r.key == key && !r.context),
        "search accepts the map/battle designation"
    );
    assert_eq!(sim.state(), &before);
}

#[test]
fn corps_attachments_are_unique_and_command_hosts_are_not_duplicate_hqs() {
    let mut state = SimulationResource::provisional().state().clone();
    let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
    let c = Catalog::build(&state);
    let s = model::summaries(&state, &c);
    assert_eq!(s[&Key::Formation(corps)].battalions, 34);
    assert_eq!(s[&Key::Formation(corps)].readiness.combat_unit_count, 34);
    assert_eq!(c.unit_keys.len(), state.units().len());
    assert_eq!(
        state
            .oob()
            .formation(FormationId::new(110))
            .unwrap()
            .administrative_parent(),
        None
    );
    assert_eq!(
        c.entries[&Key::Formation(FormationId::new(110))].parent,
        Some(Key::Formation(corps))
    );
}

#[test]
fn tree_navigation_and_scroll_keep_focus_separate_from_selection() {
    let sim = SimulationResource::provisional();
    let catalog = Catalog::build(sim.state());
    let summaries = model::summaries(sim.state(), &catalog);
    let mut state = OobPanelState::default();
    let mut cache = BrowserCache {
        catalog,
        summaries,
        ..default()
    };
    cache.rows = model::visible_rows(
        &cache.catalog,
        &cache.summaries,
        &state.expanded,
        state.scope,
        "",
        Filter::All,
    );
    let key = cache.rows[0].key;
    state.focused_row = Some(key);
    let mut keys = ButtonInput::default();
    keys.press(KeyCode::ArrowRight);
    navigate_tree(&mut state, &cache, &keys, 3);
    assert!(state.expanded.contains(&key));
    assert!(state.pending.is_empty());
    keys.reset_all();
    keys.press(KeyCode::ArrowDown);
    navigate_tree(&mut state, &cache, &keys, 3);
    assert_eq!(state.focused_row, Some(cache.rows[1].key));
    assert!(state.pending.is_empty());
    keys.reset_all();
    keys.press(KeyCode::Enter);
    navigate_tree(&mut state, &cache, &keys, 3);
    assert!(matches!(
        state.pending.as_slice(),
        [Action::Select(_, false)]
    ));
}

#[test]
fn viewport_layout_preserves_inspector_and_scaled_hit_rows() {
    for (size, scale) in [
        (Vec2::new(1920., 1080.), 1.),
        (Vec2::new(1366., 768.), 0.75),
        (Vec2::new(1366., 768.), 0.9375),
    ] {
        let ui = UiScaleContext::new(size, scale);
        let state = OobPanelState::default();
        let l = Layout::new(&state, ui);
        assert!(TOP + l.height < ui.logical_size().y - 342.0);
        for row in 0..l.rows {
            assert_eq!(
                l.row(Vec2::new(
                    LEFT + 80.,
                    TOP + LIST_TOP + (row as f32 + 0.5) * ROW_HEIGHT
                )),
                Some(row)
            );
        }
        assert!(!cursor_over_oob_panel(
            Some(Vec2::new(size.x - 2., size.y - 2.)),
            &state,
            ui
        ));
    }
}

#[test]
fn abbreviations_retain_distinguishing_tail() {
    let full = "A 1st Infantry Division Regiment 12";
    let short = model::display_name(full);
    assert!(short.ends_with("12"));
    assert!(elide(&short, 18).ends_with("12"));
}

fn browser_app() -> App {
    let mut app = App::new();
    app.insert_resource(SimulationResource::provisional())
        .init_resource::<OobPanelState>()
        .init_resource::<BrowserCache>()
        .init_resource::<MapSelection>()
        .init_resource::<FormationSelection>()
        .init_resource::<InspectorState>()
        .init_resource::<crate::toolbar::ToolbarState>()
        .init_resource::<crate::toolbar::ActiveMapTool>()
        .init_resource::<crate::camera::CameraFocusRequest>()
        .init_resource::<crate::frontline::FrontLineToolState>()
        .init_resource::<crate::combat::CombatPanelState>()
        .init_resource::<crate::ui_theme::UiInputCapture>()
        .init_resource::<crate::simulation::CommandQueue>()
        .init_resource::<OperationalUiTheme>()
        .init_resource::<UiScale>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<AccumulatedMouseScroll>()
        .add_message::<KeyboardInput>()
        .add_systems(
            PreUpdate,
            (browser_input, crate::ui_theme::route_ui_input).chain(),
        )
        .add_systems(Update, update_browser);
    let mut window = Window::default();
    window.resolution.set(1920., 1080.);
    app.world_mut().spawn((window, PrimaryWindow));
    app.update();
    app
}
fn press(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
}

#[test]
fn actual_search_input_consumes_shortcuts_and_tab_enters_tree_once() {
    let mut app = browser_app();
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.world_mut().resource_mut::<OobPanelState>().focus = Focus::Search;
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::KeyO,
        logical_key: bevy::input::keyboard::Key::Character("o1 h".into()),
        state: ButtonState::Pressed,
        text: Some("o1 h".into()),
        repeat: false,
        window,
    });
    press(&mut app, KeyCode::KeyO);
    assert_eq!(app.world().resource::<OobPanelState>().search, "o1 h");
    assert!(app.world().resource::<OobPanelState>().visible);
    assert!(
        !app.world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::KeyO)
    );
    assert!(
        app.world()
            .resource::<crate::ui_theme::UiInputCapture>()
            .keyboard_focused()
    );
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.world().resource::<OobPanelState>().focus, Focus::Tree);
    press(&mut app, KeyCode::Escape);
    assert_eq!(app.world().resource::<OobPanelState>().focus, Focus::None);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

#[test]
fn statistics_refresh_preserves_hierarchy_expansion_scroll_and_selection() {
    let mut app = browser_app();
    let keys = app
        .world()
        .resource::<BrowserCache>()
        .catalog
        .entries
        .keys()
        .copied()
        .collect();
    {
        let mut state = app.world_mut().resource_mut::<OobPanelState>();
        state.expanded = keys;
        state.dirty = true;
    }
    app.update();
    app.world_mut().resource_mut::<OobPanelState>().scroll = 14;
    let structures = app.world().resource::<BrowserCache>().structure_builds;
    let summaries = app.world().resource::<BrowserCache>().summary_builds;
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .advance_one_tick();
    app.update();
    assert_eq!(
        app.world().resource::<BrowserCache>().structure_builds,
        structures
    );
    assert!(app.world().resource::<BrowserCache>().summary_builds > summaries);
    assert_eq!(app.world().resource::<OobPanelState>().scroll, 14);
    let summary_count = app.world().resource::<BrowserCache>().summary_builds;
    app.update();
    assert_eq!(
        app.world().resource::<BrowserCache>().summary_builds,
        summary_count
    );
}

#[test]
fn map_selection_reveals_once_and_hidden_selection_requires_explicit_reveal() {
    let mut app = browser_app();
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(1001),
        FactionId::SideA,
        false,
    );
    app.update();
    let key = app.world().resource::<BrowserCache>().catalog.unit_keys[&UnitId::new(1001)];
    assert!(
        app.world()
            .resource::<BrowserCache>()
            .rows
            .iter()
            .any(|r| r.key == key)
    );
    {
        let mut s = app.world_mut().resource_mut::<OobPanelState>();
        s.search = "not found".into();
        s.dirty = true;
    }
    app.update();
    assert!(app.world().resource::<OobPanelState>().selection_hidden);
    assert_eq!(
        app.world().resource::<MapSelection>().selected_unit(),
        Some(UnitId::new(1001))
    );
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .pending
        .push(Action::Reveal);
    app.update();
    assert!(!app.world().resource::<OobPanelState>().selection_hidden);
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(2001),
        FactionId::SideB,
        false,
    );
    app.update();
    assert!(app.world().resource::<OobPanelState>().selection_hidden);
    assert_eq!(
        app.world().resource::<OobPanelState>().scope,
        Some(FactionId::SideA)
    );
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .pending
        .push(Action::Reveal);
    app.update();
    assert_eq!(
        app.world().resource::<OobPanelState>().scope,
        Some(FactionId::SideB)
    );
}

#[test]
fn formation_browsing_preserves_unit_set_and_camera_until_explicit_locate() {
    let mut app = browser_app();
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(1001),
        FactionId::SideA,
        false,
    );
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .pending
        .push(Action::Select(Key::Formation(FormationId::new(110)), false));
    app.update();
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(FormationId::new(110))
    );
    assert_eq!(app.world().resource::<MapSelection>().units().len(), 1);
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .pending
        .push(Action::Locate);
    app.update();
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_some()
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

#[test]
fn removed_selection_is_cleared_and_missing_hq_locate_does_nothing() {
    let mut app = browser_app();
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(999999),
        FactionId::SideA,
        false,
    );
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(999999));
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .pending
        .push(Action::Locate);
    app.update();
    assert!(app.world().resource::<MapSelection>().units().is_empty());
    assert!(app.world().resource::<FormationSelection>().is_empty());
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
}

#[test]
fn pointer_scroll_is_captured_at_list_boundary_but_empty_map_remains_free() {
    let mut app = browser_app();
    app.world_mut().spawn((
        crate::ui_theme::UiPointerSurface,
        Node::default(),
        ComputedNode {
            size: Vec2::new(380., 700.),
            ..default()
        },
        UiGlobalTransform::from_xy(202., 362.),
        InheritedVisibility::VISIBLE,
        Visibility::Visible,
    ));
    {
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        let mut w = q.single_mut(app.world_mut()).unwrap();
        w.set_physical_cursor_position(Some(bevy::math::DVec2::new(30., 190.)));
    }
    app.world_mut()
        .resource_mut::<AccumulatedMouseScroll>()
        .delta = Vec2::new(0., 1.);
    app.update();
    assert_eq!(app.world().resource::<OobPanelState>().scroll, 0);
    assert!(
        app.world()
            .resource::<crate::ui_theme::UiInputCapture>()
            .blocks_map_pointer()
    );
    {
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        let mut w = q.single_mut(app.world_mut()).unwrap();
        w.set_physical_cursor_position(Some(bevy::math::DVec2::new(800., 800.)));
    }
    app.update();
    assert!(
        !app.world()
            .resource::<crate::ui_theme::UiInputCapture>()
            .blocks_map_pointer()
    );
}

#[test]
fn runtime_army_reassignment_reveals_real_deep_ancestry_without_reparenting() {
    let mut app = browser_app();
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(1001),
        FactionId::SideA,
        false,
    );
    app.update();
    let result = app
        .world_mut()
        .resource_mut::<SimulationResource>()
        .apply_command(&ech_sim::GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
        });
    let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
        army, ..
    }) = result
    else {
        panic!("{result:?}");
    };
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.update();
    let cache = app.world().resource::<BrowserCache>();
    let key = cache.catalog.unit_keys[&UnitId::new(1001)];
    let ancestors = cache.catalog.ancestors(key);
    assert_eq!(ancestors.len(), 4);
    assert!(ancestors.contains(&Key::Formation(army)));
    assert!(ancestors.iter().all(|key| {
        app.world()
            .resource::<OobPanelState>()
            .expanded
            .contains(key)
    }));
    assert_eq!(cache.summaries[&Key::Formation(army)].battalions, 34);
    assert_eq!(
        before
            .oob()
            .formation(FormationId::new(110))
            .unwrap()
            .administrative_parent(),
        None
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn existing_formation_without_hq_has_disabled_locate_not_fabricated_target() {
    let mut app = browser_app();
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .pending
        .push(Action::Select(Key::Formation(FormationId::new(111)), false));
    app.update();
    assert!(
        app.world().resource::<BrowserCache>().catalog.entries
            [&Key::Formation(FormationId::new(111))]
            .host
            .is_none()
    );
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .pending
        .push(Action::Locate);
    app.update();
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
}

#[test]
fn command_host_resolves_existing_hq_without_adding_a_physical_row() {
    let mut state = SimulationResource::provisional().state().clone();
    let mut definition = state.oob().definition().clone();
    let force = FormationId::new(90000);
    definition.formations.push(
        ech_sim::FormationRecord::new(
            force,
            ech_sim::FormationKind::Force,
            FactionId::SideA,
            "Test command host",
            None,
            99,
            None,
            None,
            true,
        )
        .with_capabilities(ech_sim::FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
        .with_command_host(FormationId::new(110)),
    );
    state.install_order_of_battle(definition).unwrap();
    let catalog = Catalog::build(&state);
    assert_eq!(
        catalog.entries[&Key::Formation(force)].host,
        Some(UnitId::new(1090))
    );
    assert_eq!(catalog.unit_keys.len(), 78);
    assert_eq!(catalog.entries[&Key::Formation(force)].symbol, "F");
    assert_eq!(
        catalog
            .entries
            .values()
            .filter(|e| e.unit == Some(UnitId::new(1090)))
            .count(),
        1
    );
    assert!(
        model::summaries(&state, &catalog)[&Key::Formation(force)]
            .condition()
            .contains("N/A")
    );
}

#[test]
fn visible_row_entities_are_reused_across_expansion_and_filter_changes() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = browser_app();
    app.init_resource::<Assets<Font>>()
        .init_resource::<BrowserFont>();
    app.world_mut().run_system_once(setup).unwrap();
    let mut query = app.world_mut().query_filtered::<Entity, With<Widget>>();
    let before = query.iter(app.world()).collect::<BTreeSet<_>>();
    let keys = app
        .world()
        .resource::<BrowserCache>()
        .catalog
        .entries
        .keys()
        .copied()
        .collect();
    {
        let mut state = app.world_mut().resource_mut::<OobPanelState>();
        state.expanded = keys;
        state.dirty = true;
    }
    app.update();
    {
        let mut state = app.world_mut().resource_mut::<OobPanelState>();
        state.search = "Battalion 1".into();
        state.dirty = true;
    }
    app.update();
    let after = query.iter(app.world()).collect::<BTreeSet<_>>();
    assert_eq!(before, after);
    assert!(
        before.len() < 120,
        "only a bounded row pool, not a live tree per descendant"
    );
}

#[test]
fn filtered_tree_enters_visible_child_and_supports_explicit_collapse() {
    let mut app = browser_app();
    {
        let mut s = app.world_mut().resource_mut::<OobPanelState>();
        s.search = "Battalion 1".into();
        s.dirty = true;
        s.focus = Focus::Tree;
        s.focused_row = Some(Key::Formation(FormationId::new(110)));
    }
    app.update();
    press(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<OobPanelState>().focused_row,
        Some(Key::Formation(FormationId::new(111))),
        "skip the filtered-out HQ"
    );
    press(&mut app, KeyCode::ArrowLeft);
    let leaf = app.world().resource::<BrowserCache>().catalog.unit_keys[&UnitId::new(1001)];
    assert!(
        !app.world()
            .resource::<BrowserCache>()
            .rows
            .iter()
            .any(|r| r.key == leaf)
    );
    press(&mut app, KeyCode::ArrowRight);
    assert!(
        app.world()
            .resource::<BrowserCache>()
            .rows
            .iter()
            .any(|r| r.key == leaf)
    );
}
