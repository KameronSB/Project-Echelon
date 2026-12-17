use super::*;
use ech_sim::{FormationId, UnitId};

// Keep control tests on the same pointer and release path as a native window.
fn click_control(app: &mut App, widget: Widget) {
    let state = app.world().resource::<OobPanelState>();
    let layout = Layout::new(state, UiScaleContext::new(Vec2::new(1920., 1080.), 1.));
    let (x, y, w, h) = control_rect(widget, layout);
    let point = Vec2::new(layout.left + x + w / 2., layout.top + y + h / 2.);
    let world = app.world_mut();
    world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
        .unwrap()
        .set_cursor_position(Some(point));
    pointer_frame(app, true, false);
    pointer_frame(app, false, false);
}

#[test]
fn four_views_share_stable_identities_and_retain_browsing_without_duplicate_hqs() {
    let mut app = browser_app();
    let original = app.world().resource::<SimulationResource>().state().clone();
    let expected = original
        .units()
        .filter(|u| u.faction() == FactionId::SideA)
        .map(|u| u.id())
        .collect::<BTreeSet<_>>();
    let roots = app.world().resource::<BrowserCache>().rows.clone();
    click_control(&mut app, Widget::Tab(View::Independent));
    assert_eq!(app.world().resource::<BrowserCache>().rows, roots);
    click_control(&mut app, Widget::Tab(View::Units));
    let ids = probe_visible_units(app.world());
    assert_eq!(ids.len(), expected.len());
    assert_eq!(ids.iter().copied().collect::<BTreeSet<_>>(), expected);
    click_control(&mut app, Widget::Next);
    let offset = probe_scroll(app.world());
    assert!(offset > 0);
    click_control(&mut app, Widget::Tab(View::Formations));
    let cache = app.world().resource::<BrowserCache>();
    assert!(
        cache
            .rows
            .iter()
            .all(|r| matches!(r.key, Key::Formation(_)))
    );
    assert_eq!(probe_scroll(app.world()), 0);
    click_control(&mut app, Widget::Tab(View::Units));
    assert_eq!(probe_scroll(app.world()), offset);
    click_control(&mut app, Widget::Kind);
    let battalions = probe_visible_units(app.world());
    assert!(
        battalions
            .iter()
            .all(|id| original.unit(*id).unwrap().role() == ech_sim::UnitRole::Battalion)
    );
    click_control(&mut app, Widget::Kind);
    let hqs = probe_visible_units(app.world());
    assert!(!hqs.is_empty());
    assert_eq!(hqs.len() + battalions.len(), expected.len());
    let cache = app.world().resource::<BrowserCache>();
    for unit in hqs {
        let entry = &cache.catalog.entries[&cache.catalog.unit_keys[&unit]];
        assert_eq!(entry.symbol, "HQ");
        assert_eq!(
            command_identity(entry),
            original
                .oob()
                .hq_formation_for_unit(unit)
                .map(|owner| owner.id())
        );
    }
    click_control(&mut app, Widget::All);
    click_control(&mut app, Widget::Tab(View::Formations));
    click_control(&mut app, Widget::Echelon);
    let cache = app.world().resource::<BrowserCache>();
    assert!(!cache.rows.is_empty());
    assert!(
        cache
            .rows
            .iter()
            .all(|r| cache.catalog.entries[&r.key].kind == Some(ech_sim::FormationKind::Division))
    );
    click_control(&mut app, Widget::Link);
    assert!(
        app.world()
            .resource::<BrowserCache>()
            .rows
            .iter()
            .all(|r| roots.contains(r))
    );
    click_control(&mut app, Widget::Status);
    assert_eq!(probe_view(app.world()), (1, 0));
    click_control(&mut app, Widget::All);
    assert!(probe_view(app.world()).1 > 0);
    assert_eq!(app.world().resource::<BrowserCache>().structure_builds, 1);
    assert!(app.world().resource::<SimulationResource>().state() == &original);
}

#[test]
fn displayed_ids_use_exact_matches_and_reveal_restores_a_filtered_physical_selection() {
    let mut app = browser_app();
    let id = UnitId::new(1001);
    let key = app.world().resource::<BrowserCache>().catalog.unit_keys[&id];
    let mut entry = app.world().resource::<BrowserCache>().catalog.entries[&key].clone();
    assert!(entry.row_name().starts_with("A-01 · "));
    entry.unit_name = Some("A 3rd Division 9".into());
    assert_eq!(entry.row_name(), "A 3rd Division 9");
    assert_eq!(
        duty_label(ech_sim::UnitDutyRole::Unassigned),
        "No current duty"
    );
    let Key::Formation(leaf) = key else {
        panic!("physical battalion formation");
    };
    click_control(&mut app, Widget::Tab(View::Units));
    for search in [format!("#u{id}"), format!("#F{leaf}")] {
        let mut panel = app.world_mut().resource_mut::<OobPanelState>();
        panel.search = search;
        panel.dirty = true;
        app.update();
        assert_eq!(probe_visible_units(app.world()), vec![id]);
    }
    pointer_to_unit(&mut app, id);
    pointer_frame(&mut app, true, false);
    pointer_frame(&mut app, false, false);
    assert_eq!(selected_ids(&app), vec![id]);
    click_control(&mut app, Widget::Tab(View::Independent));
    assert!(app.world().resource::<OobPanelState>().selection_hidden);
    click_control(&mut app, Widget::Notice);
    assert_eq!(probe_view(app.world()).0, View::Hierarchy as usize);
    let panel = app.world().resource::<OobPanelState>();
    assert!(!panel.selection_hidden);
    assert_eq!(panel.search, format!("#F{leaf}"));
    assert_eq!(
        command_identity(&app.world().resource::<BrowserCache>().catalog.entries[&key]),
        Some(leaf)
    );
    assert_eq!(selected_ids(&app), vec![id]);
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
}

#[test]
fn physical_shift_range_and_double_click_share_map_selection_without_selecting_commands() {
    let mut app = browser_app();
    app.init_resource::<Time>();
    click_control(&mut app, Widget::Tab(View::Units));
    let ids = probe_visible_units(app.world());
    let start = ids[0];
    let end = ids[3];
    pointer_to_unit(&mut app, start);
    pointer_frame(&mut app, true, false);
    pointer_frame(&mut app, false, false);
    pointer_to_unit(&mut app, end);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    mouse.press(MouseButton::Left);
    app.update();
    pointer_frame(&mut app, false, false);
    assert_eq!(
        selected_ids(&app).into_iter().collect::<BTreeSet<_>>(),
        ids[..4].iter().copied().collect()
    );
    assert!(app.world().resource::<FormationSelection>().is_empty());
    assert_eq!(
        app.world().resource::<MapSelection>().selected_unit(),
        Some(end)
    );
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
    pointer_to_unit(&mut app, UnitId::new(1001));
    for _ in 0..2 {
        pointer_frame(&mut app, true, false);
        pointer_frame(&mut app, false, false);
    }
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_some()
    );
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

#[test]
fn all_view_controls_fit_each_supported_dock_without_overlap() {
    let panel = OobPanelState::default();
    for width in [320., 340., 380., 440.] {
        let mut layout = Layout::new(&panel, UiScaleContext::new(Vec2::new(1920., 1080.), 1.));
        layout.width = width;
        let mut controls = View::ALL.map(Widget::Tab).to_vec();
        controls.extend(FILTERS);
        controls.extend([
            Widget::Scope,
            Widget::Search,
            Widget::Narrow,
            Widget::Widen,
            Widget::Link,
            Widget::Follow,
            Widget::Notice,
        ]);
        for (i, control) in controls.iter().enumerate() {
            let (x, y, w, h) = control_rect(*control, layout);
            assert!(x >= 0. && x + w <= width && y >= 35. && y + h < LIST_TOP);
            for other in &controls[..i] {
                let (a, b, c, d) = control_rect(*other, layout);
                assert!(x + w <= a || a + c <= x || y + h <= b || b + d <= y);
            }
        }
    }
}

#[test]
fn quiet_updates_only_refresh_visible_facts_until_a_dynamic_filter_is_requested() {
    let mut app = browser_app();
    click_control(&mut app, Widget::Tab(View::Units));
    {
        let mut panel = app.world_mut().resource_mut::<OobPanelState>();
        panel.focus = Focus::Tree;
        panel.focused_row = None;
        panel.scroll = 13;
    }
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .advance_one_tick();
    app.update();
    let cache = app.world().resource::<BrowserCache>();
    let panel = app.world().resource::<OobPanelState>();
    assert_eq!(panel.focused_row, None, "idle input must not navigate");
    assert_eq!(panel.scroll, 13);
    assert!(!cache.all_summaries);
    assert!(cache.summaries.len() <= MAX_ROWS);
    assert!(cache.summaries.len() < cache.catalog.unit_keys.len());
    click_control(&mut app, Widget::Status);
    assert!(app.world().resource::<BrowserCache>().all_summaries);
}

#[test]
fn formation_order_prioritises_higher_commands_and_units_follow_once_per_selection() {
    let mut app = browser_app();
    click_control(&mut app, Widget::Tab(View::Formations));
    let cache = app.world().resource::<BrowserCache>();
    assert!(
        cache
            .rows
            .iter()
            .map(|row| cache.catalog.entries[&row.key].kind)
            .is_sorted()
    );
    let last = cache
        .catalog
        .unit_keys
        .keys()
        .copied()
        .filter(|id| {
            app.world()
                .resource::<SimulationResource>()
                .unit(*id)
                .is_some_and(|unit| unit.faction() == FactionId::SideA)
        })
        .max()
        .unwrap();
    app.world_mut()
        .resource_mut::<MapSelection>()
        .select_unit(last, FactionId::SideA, false);
    app.update();
    click_control(&mut app, Widget::Tab(View::Units));
    let visible = Layout::new(
        app.world().resource::<OobPanelState>(),
        UiScaleContext::new(Vec2::new(1920., 1080.), 1.),
    )
    .rows;
    assert!(
        probe_visible_units(app.world())
            .iter()
            .skip(probe_scroll(app.world()))
            .take(visible)
            .any(|id| *id == last)
    );
    click_control(&mut app, Widget::Next);
    let scroll = probe_scroll(app.world());
    click_control(&mut app, Widget::Tab(View::Hierarchy));
    click_control(&mut app, Widget::Tab(View::Units));
    assert_eq!(probe_scroll(app.world()), scroll);
}

use crate::personnel_ui::personnel_fixture;

/// Same retained browser and deterministic mutations on both sides of the redesign.
/// No renderer, combat or wall-clock driven simulation. Capacities are allocation
/// indicators only, excluding tree nodes, string buffers and renderer allocations.
#[test]
#[ignore = "opt-in retained OOB scale measurement"]
fn oob_retained_scale_measurement() {
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Instant;

    fn report(count: usize, action: &str, samples: &mut [u128]) {
        samples.sort_unstable();
        let n = samples.len();
        println!(
            "OOB units={count} action={action} n={n} median_ns={} p95_ns={}",
            (samples[(n - 1) / 2] + samples[n / 2]) / 2,
            samples[(95 * n).div_ceil(100) - 1]
        );
    }

    let mut retained_pool = None;
    for count in [1_000, 5_000, 10_000, 20_000] {
        let state = personnel_fixture::fixture(count).unwrap();
        let mut app = browser_app();
        app.insert_resource(SimulationResource::for_player(state, FactionId::SideA))
            .insert_resource(BrowserCache::default())
            .insert_resource(OobPanelState::default())
            .init_resource::<Assets<Font>>()
            .init_resource::<BrowserFont>();
        app.world_mut().run_system_once(setup).unwrap();
        let start = Instant::now();
        app.update();
        let build_ns = start.elapsed().as_nanos();
        let cache = app.world().resource::<BrowserCache>();
        assert_eq!(cache.catalog.unit_keys.len(), count);
        let expanded = cache.catalog.entries.keys().copied().collect();
        app.world_mut().resource_mut::<OobPanelState>().expanded = expanded;
        app.world_mut().resource_mut::<OobPanelState>().dirty = true;
        app.update();
        let mut widgets = app.world_mut().query::<(&Widget, &Visibility, &Node)>();
        let pool = widgets.iter(app.world()).count();
        let counts = (pool, app.world().entities().len());
        assert_eq!(*retained_pool.get_or_insert(counts), counts);
        let visible = widgets
            .iter(app.world())
            .filter(|(_, v, n)| **v != Visibility::Hidden && n.display != Display::None)
            .count();
        let cache = app.world().resource::<BrowserCache>();
        println!(
            "OOB units={count} build_ns={build_ns} entries={} rows={} row_capacity_bytes={} entities={} widgets={pool} visible_widgets={visible}",
            cache.catalog.entries.len(),
            cache.rows.len(),
            cache.rows.capacity() * size_of::<VisibleRow>(),
            app.world().entities().len(),
        );
        let before = app.world().resource::<SimulationResource>().state().clone();
        for action in ["idle", "scroll", "select", "expand", "filter", "quiet_tick"] {
            let cache = app.world().resource::<BrowserCache>();
            let (trees, summaries) = (cache.structure_builds, cache.summary_builds);
            let mut samples = Vec::new();
            let mut ticks = Vec::new();
            if action == "quiet_tick" {
                assert!(app.world().resource::<SimulationResource>().state() == &before);
            }
            for i in 0..if action == "idle" { 100 } else { 20 } {
                if action == "quiet_tick" {
                    let start = Instant::now();
                    app.world_mut()
                        .resource_mut::<SimulationResource>()
                        .advance_one_tick();
                    ticks.push(start.elapsed().as_nanos());
                }
                let start = Instant::now();
                if !matches!(action, "idle" | "quiet_tick") {
                    let mut panel = app.world_mut().resource_mut::<OobPanelState>();
                    let first = Key::Formation(FormationId::new(1));
                    let other = Key::Formation(FormationId::new(41));
                    let even = i % 2 == 0;
                    match action {
                        "scroll" => panel.scroll = if even { 10 } else { 0 },
                        "select" => panel
                            .pending
                            .push(Action::Select(if even { first } else { other }, false)),
                        "expand" => toggle_expansion(&mut panel, first),
                        "filter" => {
                            panel.search = if even { "Battalion 1" } else { "" }.into();
                            panel.dirty = true;
                        }
                        _ => unreachable!(),
                    }
                }
                app.update();
                samples.push(start.elapsed().as_nanos());
            }
            report(count, action, &mut samples);
            if !ticks.is_empty() {
                report(count, "simulation_only", &mut ticks);
            }
            let cache = app.world().resource::<BrowserCache>();
            println!(
                "OOB units={count} action={action} tree_rebuilds={} summary_rebuilds={} row_capacity_bytes={}",
                cache.structure_builds - trees,
                cache.summary_builds - summaries,
                cache.rows.capacity() * size_of::<VisibleRow>(),
            );
            assert_eq!(widgets.iter(app.world()).count(), pool);
        }
    }
}

#[test]
fn depleted_battalion_stays_in_readiness_and_units_but_not_effective_command_counts() {
    let mut state = SimulationResource::provisional().state().clone();
    state
        .enable_personnel(ech_sim::PersonnelConfig::v1(
            [ech_sim::PersonnelPools::new(2000, 1000, 200, 100); 2],
            ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    let catalog = Catalog::build(&state, crate::combat::CombatVisibilityPolicy::default());
    let division = Key::Formation(FormationId::new(110));
    let unit = UnitId::new(1001);
    let leaf = catalog.unit_keys[&unit];
    let roster = state.manoeuvre_roster_revision();
    let original = state.effective_operational_manoeuvre_battalion_ids(FormationId::new(110));
    assert_eq!(original.len(), 9);
    assert_eq!(
        model::summarize(&state, &catalog, [division])[&division].battalions,
        9
    );
    state
        .set_initial_unit_personnel(unit, ech_sim::PersonnelCounts::new(0, 0, 0))
        .unwrap();
    assert!(state.manoeuvre_roster_revision() > roster);
    let facts = model::summarize(&state, &catalog, [division, leaf]);
    assert_eq!(facts[&division].battalions, 8);
    assert_eq!(facts[&leaf].battalions, 0);
    assert_eq!(
        facts[&division].readiness,
        crate::readiness::derive_readiness(&state, original)
    );
    assert!(facts[&division].personnel && facts[&leaf].personnel);
    let rows = model::browse(
        &catalog,
        &facts,
        &OobPanelState {
            view: View::Units,
            ..default()
        },
    );
    assert_eq!(rows.iter().filter(|row| row.key == leaf).count(), 1);
}

#[test]
fn real_tree_has_independent_roots_and_one_physical_hq() {
    let sim = SimulationResource::provisional();
    let c = Catalog::build(
        sim.state(),
        crate::combat::CombatVisibilityPolicy::default(),
    );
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
    let c = Catalog::build(
        sim.state(),
        crate::combat::CombatVisibilityPolicy::default(),
    );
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
        None,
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
            Filter::All,
            None,
        )
        .is_empty()
    );
    assert!(
        model::visible_rows(
            &c,
            &sums,
            &BTreeSet::new(),
            None,
            "",
            Filter::Attention,
            None
        )
        .is_empty(),
        "holding is not a warning"
    );
    let designation_matches = model::visible_rows(
        &c,
        &sums,
        &BTreeSet::new(),
        Some(FactionId::SideA),
        "a-01",
        Filter::All,
        None,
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
    let c = Catalog::build(&state, crate::combat::CombatVisibilityPolicy::default());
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
    let catalog = Catalog::build(
        sim.state(),
        crate::combat::CombatVisibilityPolicy::default(),
    );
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
        None,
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
fn hidden_browser_skips_roster_summaries_and_reopens_with_retained_navigation() {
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
    {
        let mut state = app.world_mut().resource_mut::<OobPanelState>();
        state.scroll = 14;
        state.visible = false;
    }
    let count = app.world().resource::<BrowserCache>().summary_builds;
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.update();
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .advance_one_tick();
    app.update();
    assert_eq!(app.world().resource::<BrowserCache>().summary_builds, count);
    assert_eq!(app.world().resource::<OobPanelState>().scroll, 14);
    app.world_mut().resource_mut::<OobPanelState>().visible = true;
    app.update();
    assert_eq!(
        app.world().resource::<BrowserCache>().summary_builds,
        count + 1
    );
    assert_eq!(app.world().resource::<OobPanelState>().scroll, 14);
    assert!(!app.world().resource::<BrowserCache>().hidden_dirty);
}

#[test]
fn narrow_hud_rows_keep_full_condition_and_status_in_disjoint_boxes() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = browser_app();
    let result = app
        .world_mut()
        .resource_mut::<SimulationResource>()
        .apply_command(&ech_sim::GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [112, 115, 130, 140].map(FormationId::new).to_vec(),
        });
    let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
        army, ..
    }) = result
    else {
        panic!("{result:?}");
    };
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(army);
    app.update();
    app.init_resource::<crate::hud::HudLayout>();
    app.init_resource::<Assets<Font>>();
    app.world_mut().run_system_once(setup).unwrap();
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set(1280.0, 720.0);
    crate::hud::refresh_layout(app.world_mut());
    let before = app.world().resource::<SimulationResource>().state().clone();
    let work = before.work_diagnostics();
    let mut builds = None;
    let px_value = |value| match value {
        Val::Px(value) => value,
        value => panic!("expected pixel geometry, got {value:?}"),
    };
    for scale in [1.0, 1.25, 2.0] {
        for width in [320.0, 340.0, 380.0, 440.0] {
            app.world_mut().resource_mut::<UiScale>().0 = scale;
            {
                let mut hud = app.world_mut().resource_mut::<crate::hud::HudLayout>();
                hud.set_dock_width(width);
                hud.open_browser();
            }
            crate::hud::refresh_layout(app.world_mut());
            assert!(
                app.world()
                    .resource::<crate::hud::HudLayout>()
                    .visible(crate::hud::HudPanel::Oob)
            );
            // Resizing preserves manual browsing. Keep this target row in view
            // while checking the independent condition/status layout at each size.
            let position = app
                .world()
                .resource::<BrowserCache>()
                .rows
                .iter()
                .position(|row| row.key == Key::Formation(army))
                .unwrap();
            app.world_mut().resource_mut::<OobPanelState>().scroll = position;
            app.update();
            let slot = {
                let cache = app.world().resource::<BrowserCache>();
                let state = app.world().resource::<OobPanelState>();
                let position = cache
                    .rows
                    .iter()
                    .position(|row| row.key == Key::Formation(army))
                    .unwrap();
                position.checked_sub(state.scroll).unwrap()
            };
            let mut query =
                app.world_mut()
                    .query::<(&Widget, &Node, &Text, &TextFont, &TextLayout, &Visibility)>();
            let parts = query
                .iter(app.world())
                .filter(|(widget, ..)| {
                    **widget == Widget::Condition(slot) || **widget == Widget::Badge(slot)
                })
                .collect::<Vec<_>>();
            let condition = parts
                .iter()
                .find(|(widget, ..)| **widget == Widget::Condition(slot))
                .unwrap();
            let badge = parts
                .iter()
                .find(|(widget, ..)| **widget == Widget::Badge(slot))
                .unwrap();
            assert!(
                px_value(condition.1.left) + px_value(condition.1.width) + 8.0
                    <= px_value(badge.1.left),
                "condition and status must be separate at width {width}, scale {scale}"
            );
            assert!(px_value(condition.1.width) >= 159.0);
            assert_eq!(condition.2.0, "STR 100%   ORG 100%");
            assert_eq!(badge.2.0, "Holding");
            for (_, node, _, font, text_layout, visibility) in parts {
                assert_eq!(font.font_size, FontSize::Px(13.0));
                assert_eq!(text_layout.linebreak, bevy::text::LineBreak::NoWrap);
                assert_eq!(node.overflow, Overflow::clip());
                assert_eq!(px_value(node.top), CONDITION_TOP);
                assert!(px_value(node.top) + px_value(node.height) < ROW_HEIGHT - 2.0);
                assert_eq!(*visibility, Visibility::Inherited);
            }
            let bars = app
                .world_mut()
                .query::<(&Meter, &Node)>()
                .iter(app.world())
                .filter(|(track, _)| track.slot == slot)
                .map(|(_, node)| node.width)
                .collect::<Vec<_>>();
            assert_eq!(bars, [percent(100.), percent(100.)]);
            let names = app
                .world_mut()
                .query::<(&Widget, &Text)>()
                .iter(app.world())
                .find(|(w, _)| **w == Widget::Officer(slot))
                .unwrap()
                .1;
            assert!(names.contains("No front"));
            let cache = app.world().resource::<BrowserCache>();
            let current_builds = (cache.structure_builds, cache.summary_builds);
            if let Some(builds) = builds {
                assert_eq!(current_builds, builds);
            } else {
                builds = Some(current_builds);
            }
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
            assert_eq!(
                app.world()
                    .resource::<SimulationResource>()
                    .state()
                    .work_diagnostics(),
                work
            );
            assert!(
                app.world()
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
        }
    }
}

#[test]
fn short_hud_browser_keeps_a_scrolled_row_and_clips_manual_actions_to_published_bounds() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = browser_app();
    app.init_resource::<crate::hud::HudLayout>();
    app.init_resource::<Assets<Font>>();
    app.world_mut().run_system_once(setup).unwrap();
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set(1280.0, 720.0);
    app.world_mut().resource_mut::<UiScale>().0 = 2.0;
    app.world_mut()
        .resource_mut::<crate::hud::HudLayout>()
        .open_browser();
    crate::hud::refresh_layout(app.world_mut());
    let root = app
        .world_mut()
        .query::<(Entity, &Widget)>()
        .iter(app.world())
        .find_map(|(id, widget)| (*widget == Widget::Root).then_some(id))
        .unwrap();
    app.world_mut().get_mut::<ScrollPosition>(root).unwrap().y = 110.0;
    app.update();
    let ui = UiScaleContext::new(Vec2::new(1280.0, 720.0), 2.0);
    let layout = Layout::for_hud(
        app.world().resource::<OobPanelState>(),
        ui,
        Some(app.world().resource::<crate::hud::HudLayout>()),
    );
    assert!(layout.viewport_height < MIN_HUD_CONTENT_HEIGHT);
    assert_eq!(layout.height, MIN_HUD_CONTENT_HEIGHT);
    assert_eq!(layout.rows, 1);
    let row_point = Vec2::new(
        layout.left + 100.0,
        layout.top + LIST_TOP + ROW_HEIGHT / 2.0,
    );
    assert!(layout.contains(row_point));
    assert_eq!(layout.row(row_point), Some(0));
    let clipped = Vec2::new(
        layout.left + 100.0,
        layout.viewport_top + layout.viewport_height + 1.0,
    );
    assert!(!layout.contains(clipped));
    let row = app.world().resource::<BrowserCache>().rows[0].key;
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .set_physical_cursor_position(Some((row_point * 2.0).as_dvec2()));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    app.update();
    let Key::Formation(formation) = row else {
        panic!("fixture first row is a formation");
    };
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(formation)
    );
    let page = app.world().resource::<OobPanelState>().scroll;
    app.world_mut()
        .resource_mut::<AccumulatedMouseScroll>()
        .delta = Vec2::new(0.0, -1.0);
    app.update();
    assert_eq!(app.world().resource::<OobPanelState>().scroll, page);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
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
    assert_eq!(app.world().resource::<OobPanelState>().search, "not found");
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(2001),
        FactionId::SideB,
        false,
    );
    app.update();
    assert!(app.world().resource::<OobPanelState>().selection_hidden);
    assert_eq!(
        app.world().resource::<OobPanelState>().scope,
        Some(FactionId::SideB)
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
    assert_eq!(app.world().resource::<OobPanelState>().search, "not found");
}

#[test]
fn plain_explicit_formation_replaces_physical_set_without_moving_camera() {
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
    assert!(app.world().resource::<MapSelection>().units().is_empty());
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
fn hierarchy_oob_ctrl_clicks_admit_real_corps_and_army_with_exact_subordinates() {
    fn click(app: &mut App, source: FormationId, ctrl: bool) {
        let name = app
            .world()
            .resource::<SimulationResource>()
            .state()
            .oob()
            .formation(source)
            .unwrap()
            .technical_label()
            .to_owned();
        app.world_mut()
            .resource_mut::<OobPanelState>()
            .configure_hierarchy_probe_view(&name);
        app.update();
        let row = app
            .world()
            .resource::<BrowserCache>()
            .rows
            .iter()
            .position(|row| row.key == Key::Formation(source))
            .unwrap();
        app.world_mut().resource_mut::<OobPanelState>().scroll = row;
        let layout = Layout::new(
            app.world().resource::<OobPanelState>(),
            UiScaleContext::new(Vec2::new(1920., 1080.), 1.),
        );
        let point = Vec2::new(layout.left + 220., layout.top + LIST_TOP + ROW_HEIGHT / 2.);
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(point));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        if ctrl {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }
    fn submit(app: &mut App, action: crate::hierarchy_input::HierarchyAction) {
        let command = crate::hierarchy_input::resolve(
            action,
            app.world().resource::<SimulationResource>(),
            app.world().resource::<MapSelection>(),
            app.world().resource::<FormationSelection>(),
        )
        .unwrap();
        app.world_mut()
            .resource_mut::<crate::simulation::CommandQueue>()
            .push(command);
        app.update();
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
    }
    let mut app = browser_app();
    app.init_resource::<crate::simulation::CommandOutcome>()
        .add_systems(
            PreUpdate,
            crate::clock::apply_queued_commands.before(browser_input),
        );
    let before = app.world().resource::<SimulationResource>().state().clone();
    click(&mut app, FormationId::new(112), false);
    click(&mut app, FormationId::new(115), true);
    click(&mut app, FormationId::new(130), true);
    click(&mut app, FormationId::new(115), true);
    assert_eq!(
        app.world()
            .resource::<FormationSelection>()
            .iter()
            .collect::<Vec<_>>(),
        [112, 130].map(FormationId::new)
    );
    click(&mut app, FormationId::new(115), true);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
    submit(
        &mut app,
        crate::hierarchy_input::HierarchyAction::CreateCorps,
    );
    let Some(ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
        corps_id,
        direct_subordinates,
        ..
    })) = app
        .world()
        .resource::<crate::simulation::CommandOutcome>()
        .result
        .clone()
    else {
        panic!("OOB Corps must admit");
    };
    assert_eq!(direct_subordinates, [112, 115, 130].map(FormationId::new));
    click(&mut app, corps_id, false);
    click(&mut app, FormationId::new(140), true);
    submit(&mut app, crate::hierarchy_input::HierarchyAction::FormArmy);
    let Some(ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
        army,
        corps,
        created_corps,
    })) = app
        .world()
        .resource::<crate::simulation::CommandOutcome>()
        .result
        .clone()
    else {
        panic!("OOB Army must admit");
    };
    assert_eq!(created_corps.len(), 1);
    assert!(corps.contains(&corps_id));
    let after = app.world().resource::<SimulationResource>().state();
    assert_eq!(
        after
            .oob()
            .effective_children(army, after.clock().elapsed())
            .len(),
        2
    );
    let mut actual_sources = after
        .oob()
        .effective_children(corps_id, after.clock().elapsed())
        .iter()
        .map(|record| record.id())
        .collect::<Vec<_>>();
    actual_sources.sort_unstable();
    assert_eq!(actual_sources, direct_subordinates);
    assert_eq!(
        after
            .oob()
            .effective_children(created_corps[0], after.clock().elapsed())
            .iter()
            .map(|record| record.id())
            .collect::<Vec<_>>(),
        [FormationId::new(140)]
    );
    assert_eq!(
        after
            .effective_operational_manoeuvre_battalion_ids(army)
            .len(),
        25
    );
    assert_eq!(after.units().len(), before.units().len() + 3);
    for unit in before.units() {
        assert_eq!(after.unit(unit.id()), Some(unit));
        assert_eq!(after.order(unit.id()), before.order(unit.id()));
        assert_eq!(
            after.destination_intent(unit.id()),
            before.destination_intent(unit.id())
        );
    }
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
    let catalog = Catalog::build(&state, crate::combat::CombatVisibilityPolicy::default());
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
    let balance_parts = app
        .world_mut()
        .query::<&Widget>()
        .iter(app.world())
        .filter(|widget| matches!(widget, Widget::Balance(..)))
        .count();
    assert_eq!(
        balance_parts,
        MAX_ROWS * crate::strength::Segment::ALL.len()
    );
    assert!(
        before.len() - balance_parts <= 27 + MAX_ROWS * 10,
        "the remaining controls must stay within the original row pool"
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

#[test]
fn follow_selection_pages_both_sides_without_changing_camera_or_authority() {
    let mut app = browser_app();
    let all_keys = app
        .world()
        .resource::<BrowserCache>()
        .catalog
        .entries
        .keys()
        .copied()
        .collect();
    {
        let mut browser = app.world_mut().resource_mut::<OobPanelState>();
        assert!(browser.follow_selection);
        browser.expanded = all_keys;
        browser.dirty = true;
    }
    let before = app.world().resource::<SimulationResource>().state().clone();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let id = app
            .world()
            .resource::<BrowserCache>()
            .catalog
            .entries
            .values()
            .filter(|entry| entry.faction == faction && entry.symbol == "II")
            .filter_map(|entry| entry.unit)
            .max()
            .unwrap();
        app.world_mut()
            .resource_mut::<MapSelection>()
            .select_unit(id, faction, false);
        app.update();
        let cache = app.world().resource::<BrowserCache>();
        let browser = app.world().resource::<OobPanelState>();
        let key = cache.catalog.unit_keys[&id];
        let index = cache.rows.iter().position(|row| row.key == key).unwrap();
        let count = Layout::new(browser, UiScaleContext::new(Vec2::new(1920., 1080.), 1.)).rows;
        assert_eq!(browser.scope, Some(faction));
        assert_eq!(browser.last_selection, Some(key));
        assert!(browser.scroll > 0, "deep selection changes pages");
        assert!((browser.scroll..browser.scroll + count).contains(&index));
        assert!(
            cache
                .catalog
                .ancestors(key)
                .iter()
                .all(|ancestor| browser.expanded.contains(ancestor))
        );
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
    }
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
fn follow_off_keeps_browsing_and_explicit_reveal_preserves_filters() {
    let mut app = browser_app();
    {
        let mut browser = app.world_mut().resource_mut::<OobPanelState>();
        browser.follow_selection = false;
        browser.filter = Filter::Reserve;
        browser.search = "unrelated search".into();
        browser.dirty = true;
    }
    let expanded = app.world().resource::<OobPanelState>().expanded.clone();
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(2001),
        FactionId::SideB,
        false,
    );
    app.update();
    let browser = app.world().resource::<OobPanelState>();
    assert_eq!(browser.scope, Some(FactionId::SideA));
    assert_eq!(browser.expanded, expanded);
    assert!(browser.selection_hidden);
    app.world_mut()
        .resource_mut::<OobPanelState>()
        .request_reveal_selected();
    app.update();
    let browser = app.world().resource::<OobPanelState>();
    assert!(!browser.selection_hidden);
    assert_eq!(browser.scope, Some(FactionId::SideB));
    assert_eq!(browser.search, "unrelated search");
    assert_eq!(browser.filter, Filter::Reserve);
    assert!(!browser.follow_selection);
    let cache = app.world().resource::<BrowserCache>();
    let key = cache.catalog.unit_keys[&UnitId::new(2001)];
    assert!(cache.rows.iter().any(|row| row.key == key && row.context));
    let retained = browser.expanded.clone();
    app.update();
    assert_eq!(app.world().resource::<OobPanelState>().expanded, retained);
}

#[test]
fn reserve_filter_and_counts_share_facts_and_preserve_higher_ownership() {
    let mut sim = SimulationResource::provisional();
    let result = sim.apply_command(&ech_sim::GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
    });
    let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
        army, ..
    }) = result
    else {
        panic!("{result:?}");
    };
    let reserve_formation = FormationId::new(115);
    let owner = sim
        .state()
        .oob()
        .effective_parent(reserve_formation, sim.clock().elapsed())
        .unwrap()
        .id();
    assert_eq!(
        sim.apply_command(&ech_sim::GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner,
            formation: reserve_formation,
            designated: true,
        }),
        ech_sim::CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(
            reserve_formation
        ))
    );
    let unit = *sim
        .state()
        .reserve_formation(reserve_formation)
        .unwrap()
        .participants
        .first()
        .unwrap();
    sim.apply_command(&ech_sim::GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: ech_core::MicroHexCoord::new(-8, 4),
    });
    let before = sim.state().clone();
    let catalog = Catalog::build(
        sim.state(),
        crate::combat::CombatVisibilityPolicy::default(),
    );
    let summaries = model::summaries(sim.state(), &catalog);
    let direct = &summaries[&Key::Formation(owner)];
    assert_eq!(direct.reserve_count(), 4);
    assert_eq!(direct.reserve_direct, 4);
    assert_eq!(summaries[&Key::Formation(army)].reserve_descendant, 4);
    assert_eq!(
        summaries[&Key::Formation(reserve_formation)].reserve_other_owner,
        4
    );
    let unit_summary = &summaries[&catalog.unit_keys[&unit]];
    assert_eq!(unit_summary.duty, sim.state().unit_duty(unit));
    let duty = unit_summary.duty.as_ref().unwrap();
    assert_eq!(duty.role, ech_sim::UnitDutyRole::Reserve);
    assert!(duty.manual_protected);
    assert_eq!(duty.reserve_owner, Some(owner));
    assert_eq!(unit_summary.reserve_count(), 1);
    let rows = model::visible_rows(
        &catalog,
        &summaries,
        &BTreeSet::new(),
        Some(FactionId::SideA),
        "",
        Filter::Reserve,
        None,
    );
    assert_eq!(
        rows.iter()
            .filter(|row| catalog.entries[&row.key].unit.is_some())
            .count(),
        4
    );
    assert!(
        rows.iter()
            .all(|row| catalog.entries[&row.key].symbol != "HQ")
    );
    for entry in catalog
        .entries
        .values()
        .filter(|entry| entry.symbol == "HQ")
    {
        assert_eq!(summaries[&entry.key].reserve_count(), 0);
        assert_eq!(summaries[&entry.key].battalions, 0);
    }
    assert_eq!(sim.state(), &before);
}

#[test]
fn prohibited_side_has_no_catalog_facts_reveal_or_locate_and_keeps_authority() {
    let mut app = browser_app();
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(2001),
        FactionId::SideB,
        false,
    );
    app.update();
    let prohibited_key =
        app.world().resource::<BrowserCache>().catalog.unit_keys[&UnitId::new(2001)];
    assert!(!app.world().resource::<OobPanelState>().selection_hidden);
    // Changing the permission boundary invalidates even a paused catalog before
    // queued actions can read a formerly visible row or its location.
    app.insert_resource(crate::combat::CombatVisibilityPolicy::for_factions(
        true, false,
    ));
    {
        let mut browser = app.world_mut().resource_mut::<OobPanelState>();
        browser.request_reveal_selected();
        browser.pending.push(Action::Locate);
        browser.pending.push(Action::Select(prohibited_key, false));
    }
    app.update();
    {
        let cache = app.world().resource::<BrowserCache>();
        assert!(
            cache
                .catalog
                .entries
                .values()
                .all(|entry| entry.faction == FactionId::SideA)
        );
        assert!(!cache.catalog.unit_keys.contains_key(&UnitId::new(2001)));
        assert!(!cache.summaries.contains_key(&prohibited_key));
        assert!(cache.rows.is_empty());
    }
    assert_eq!(
        app.world().resource::<MapSelection>().selected_unit(),
        Some(UnitId::new(2001))
    );
    assert!(app.world().resource::<OobPanelState>().revealed.is_none());
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(210));
    app.world_mut()
        .resource_mut::<InspectorState>()
        .focus_formation();
    {
        let mut browser = app.world_mut().resource_mut::<OobPanelState>();
        browser.request_reveal_selected();
        browser.pending.push(Action::Locate);
    }
    app.update();
    assert!(
        app.world()
            .resource::<OobPanelState>()
            .last_selection
            .is_none()
    );
    assert!(
        app.world()
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
    app.insert_resource(crate::combat::CombatVisibilityPolicy::for_factions(
        false, true,
    ));
    app.update();
    let cache = app.world().resource::<BrowserCache>();
    assert!(
        cache
            .catalog
            .entries
            .values()
            .all(|entry| entry.faction == FactionId::SideB)
    );
    assert!(cache.catalog.unit_keys.contains_key(&UnitId::new(2001)));
    assert!(
        cache
            .rows
            .iter()
            .any(|row| row.key == Key::Formation(FormationId::new(210)))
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

fn pointer_to_unit(app: &mut App, id: UnitId) {
    let key = app.world().resource::<BrowserCache>().catalog.unit_keys[&id];
    pointer_to_key(app, key);
}

fn pointer_to_key(app: &mut App, key: Key) {
    let entries = app
        .world()
        .resource::<BrowserCache>()
        .catalog
        .entries
        .keys()
        .copied()
        .collect();
    {
        let mut state = app.world_mut().resource_mut::<OobPanelState>();
        state.expanded = entries;
        state.follow_selection = false;
        state.dirty = true;
    }
    app.update();
    let index = app
        .world()
        .resource::<BrowserCache>()
        .rows
        .iter()
        .position(|row| row.key == key)
        .unwrap();
    let rows = Layout::new(
        app.world().resource::<OobPanelState>(),
        UiScaleContext::new(Vec2::new(1920., 1080.), 1.),
    )
    .rows;
    let scroll = index.min(
        app.world()
            .resource::<BrowserCache>()
            .rows
            .len()
            .saturating_sub(rows),
    );
    app.world_mut().resource_mut::<OobPanelState>().scroll = scroll;
    let mut query = app
        .world_mut()
        .query_filtered::<&mut Window, With<PrimaryWindow>>();
    let mut window = query.single_mut(app.world_mut()).unwrap();
    window.set_cursor_position(Some(Vec2::new(
        LEFT + 230.,
        TOP + LIST_TOP + (index - scroll) as f32 * ROW_HEIGHT + ROW_HEIGHT / 2.,
    )));
}
fn pointer_frame(app: &mut App, pressed: bool, ctrl: bool) {
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        if ctrl {
            keys.press(KeyCode::ControlLeft);
        }
    }
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    if pressed {
        mouse.press(MouseButton::Left);
    } else {
        mouse.release(MouseButton::Left);
    }
    app.update();
}
fn selected_ids(app: &App) -> Vec<UnitId> {
    app.world()
        .resource::<MapSelection>()
        .units()
        .iter()
        .collect()
}

#[test]
fn oob_shift_range_uses_visible_command_rows_without_absorbing_physical_rows() {
    let mut app = browser_app();
    let before = app.world().resource::<SimulationResource>().state().clone();
    let roots: Vec<_> = app
        .world()
        .resource::<BrowserCache>()
        .rows
        .iter()
        .filter_map(|row| match row.key {
            Key::Formation(id) => Some(id),
            _ => None,
        })
        .take(3)
        .collect();
    assert_eq!(roots.len(), 3);
    pointer_to_key(&mut app, Key::Formation(roots[0]));
    pointer_frame(&mut app, true, false);
    pointer_frame(&mut app, false, false);
    pointer_to_key(&mut app, Key::Formation(roots[2]));
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    mouse.press(MouseButton::Left);
    app.update();
    pointer_frame(&mut app, false, false);
    let selected = app.world().resource::<FormationSelection>();
    assert_eq!(
        selected.iter().collect::<BTreeSet<_>>(),
        roots.iter().copied().collect()
    );
    assert_eq!(selected.selected(), Some(roots[2]));
    assert!(selected_ids(&app).is_empty());
    // Shift+Space extends the range. Shift+Enter is reserved for assignment.
    app.world_mut().resource_mut::<OobPanelState>().focused_row = Some(Key::Formation(roots[1]));
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.press(KeyCode::ShiftLeft);
    keys.press(KeyCode::Space);
    app.update();
    let selected = app.world().resource::<FormationSelection>();
    assert_eq!(
        selected.iter().collect::<BTreeSet<_>>(),
        roots[..2].iter().copied().collect()
    );
    assert_eq!(selected.selected(), Some(roots[1]));
    assert!(selected_ids(&app).is_empty());
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn narrow_oob_stays_open_for_subsequent_selections_until_inspect_is_requested() {
    use crate::hud::{HudDetails, HudLayout, HudPanel, refresh_layout};
    let mut app = browser_app();
    app.init_resource::<HudLayout>();
    let world = app.world_mut();
    world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
        .unwrap()
        .resolution
        .set(1280., 720.);
    world.resource_mut::<HudLayout>().open_browser();
    refresh_layout(world);
    assert!(world.resource::<HudLayout>().narrow());
    for id in [110, 112] {
        let mut browser = app.world_mut().resource_mut::<OobPanelState>();
        browser.focus = Focus::Tree;
        browser.pending.push(Action::Select(
            Key::Formation(FormationId::new(id)),
            id == 112,
        ));
        app.update();
        refresh_layout(app.world_mut());
        assert!(app.world().resource::<HudLayout>().visible(HudPanel::Oob));
    }
    assert_eq!(app.world().resource::<FormationSelection>().iter().len(), 2);
    app.world_mut()
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Selection);
    refresh_layout(app.world_mut());
    assert!(!app.world().resource::<HudLayout>().visible(HudPanel::Oob));
}

#[test]
fn completed_oob_hq_ctrl_workflow_toggles_exact_physical_ids_once() {
    let mut app = browser_app();
    let before = app.world().resource::<SimulationResource>().state().clone();
    let hqs: Vec<_> = before
        .units()
        .filter(|unit| {
            unit.faction() == FactionId::SideA && unit.role() == ech_sim::UnitRole::Headquarters
        })
        .map(|unit| unit.id())
        .take(3)
        .collect();
    assert_eq!(hqs.len(), 3);
    let mut expected = Vec::new();
    for (index, ctrl) in [(0, false), (1, true), (2, true), (1, true), (1, true)] {
        pointer_to_unit(&mut app, hqs[index]);
        let previous = selected_ids(&app);
        pointer_frame(&mut app, true, ctrl);
        assert_eq!(selected_ids(&app), previous, "press is selection-neutral");
        // Releasing Ctrl before the pointer does not change this gesture.
        pointer_frame(&mut app, false, false);
        if ctrl && expected.contains(&hqs[index]) {
            expected.retain(|id| *id != hqs[index]);
        } else if ctrl {
            expected.push(hqs[index]);
        } else {
            expected = vec![hqs[index]];
        }
        expected.sort();
        assert_eq!(selected_ids(&app), expected);
        assert!(
            app.world().resource::<FormationSelection>().is_empty(),
            "physical HQ never becomes a formation implicitly"
        );
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.update();
        assert_eq!(
            selected_ids(&app),
            expected,
            "idle frames do not repeat toggles"
        );
    }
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
fn oob_pending_pointer_cancels_on_drag_focus_loss_and_row_reuse() {
    let mut app = browser_app();
    let id = UnitId::new(1001);
    for cancellation in 0..3 {
        pointer_to_unit(&mut app, id);
        pointer_frame(&mut app, true, true);
        {
            let mut query = app
                .world_mut()
                .query_filtered::<&mut Window, With<PrimaryWindow>>();
            let mut window = query.single_mut(app.world_mut()).unwrap();
            if cancellation == 0 {
                window.set_cursor_position(Some(Vec2::new(
                    LEFT + 260.,
                    TOP + LIST_TOP + ROW_HEIGHT / 2.,
                )));
            }
            if cancellation == 1 {
                window.focused = false;
            }
        }
        if cancellation == 2 {
            app.world_mut().resource_mut::<OobPanelState>().scroll += 1;
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.update();
        pointer_frame(&mut app, false, false);
        assert!(selected_ids(&app).is_empty());
        let mut query = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        query.single_mut(app.world_mut()).unwrap().focused = true;
    }
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

#[test]
fn combined_terrain_oob_and_inspector_ctrl_workflow_keeps_exact_physical_sources() {
    #[derive(Clone, Copy)]
    enum Surface {
        Terrain,
        Oob,
        Inspector,
    }
    let mut app = browser_app();
    crate::selection::install_terrain_selection_test_input(&mut app);
    crate::operational_ui::install_local_inspector_test_input(&mut app);
    let before = app.world().resource::<SimulationResource>().state().clone();
    let mut expected = Vec::new();
    // Each removal crosses from the surface that originally added that ID.
    for (surface, raw, ctrl) in [
        (Surface::Terrain, 1090, false),
        (Surface::Oob, 1190, true),
        (Surface::Inspector, 1490, true),
        (Surface::Oob, 1090, true),
        (Surface::Inspector, 1190, true),
        (Surface::Terrain, 1490, true),
        (Surface::Terrain, 1090, true),
        (Surface::Inspector, 1190, true),
        (Surface::Oob, 1490, true),
    ] {
        let id = UnitId::new(raw);
        let prior = selected_ids(&app);
        let button = match surface {
            Surface::Terrain => {
                crate::selection::point_terrain_selection_test_at(app.world_mut(), id);
                let mut query = app
                    .world_mut()
                    .query_filtered::<&mut Window, With<PrimaryWindow>>();
                query
                    .single_mut(app.world_mut())
                    .unwrap()
                    .set_cursor_position(Some(Vec2::new(900., 400.)));
                None
            }
            Surface::Oob => {
                pointer_to_unit(&mut app, id);
                None
            }
            Surface::Inspector => {
                let button =
                    crate::operational_ui::local_inspector_member_test_button(&mut app, id);
                assert_eq!(
                    selected_ids(&app),
                    prior,
                    "opening a cached member page preserves all sources"
                );
                let mut query = app
                    .world_mut()
                    .query_filtered::<&mut Window, With<PrimaryWindow>>();
                query
                    .single_mut(app.world_mut())
                    .unwrap()
                    .set_cursor_position(Some(Vec2::new(100., 820.)));
                *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
                Some(button)
            }
        };
        pointer_frame(&mut app, true, ctrl);
        assert_eq!(
            selected_ids(&app),
            prior,
            "all surfaces wait for completed release"
        );
        if let Some(button) = button {
            *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Hovered;
        }
        pointer_frame(&mut app, false, false);
        if ctrl && expected.contains(&id) {
            expected.retain(|selected| *selected != id);
        } else if ctrl {
            expected.push(id);
        } else {
            expected = vec![id];
        }
        expected.sort();
        assert_eq!(
            selected_ids(&app),
            expected,
            "exact cross-surface physical roster after target {id:?}"
        );
        assert!(
            app.world().resource::<FormationSelection>().is_empty(),
            "HQ IDs remain physical through every adapter"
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
        if let Some(button) = button {
            *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::None;
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.update();
        assert_eq!(
            selected_ids(&app),
            expected,
            "completed toggles cannot repeat on idle frames"
        );
    }
    assert_eq!(expected, [1090, 1190, 1490].map(UnitId::new));
}
