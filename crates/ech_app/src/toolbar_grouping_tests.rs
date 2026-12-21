// Included in toolbar::tests. Access navigation uses real completed ButtonInput
// gestures through its production adapter; retained toolbar commands use the
// same production button handler and paused command admission as ordinary play.
#[test]
fn local_browse_and_close_retain_usable_grouping_actions_and_exact_admitted_sources() {
    use crate::{
        counter_access::{AccessAction, CounterAccess},
        macro_units::MacroUnitCache,
        operational_ui::LocalInspection,
        units::micro_stacks::{MicroCounterRegions, MicroStackCache},
    };
    let mut app = hierarchy_toolbar_app(simulation());
    app.world_mut().remove_resource::<crate::hud::HudLayout>();
    let before = app.world().resource::<SimulationResource>().state().clone();
    let mut macros = MacroUnitCache::default();
    macros.refresh(
        &before,
        None,
        crate::combat::CombatVisibilityPolicy::default(),
    );
    let key = LocalInspection::Macro(
        *macros
            .summaries
            .keys()
            .find(|key| key.faction == FactionId::SideB)
            .expect("separate enemy local group"),
    );
    app.insert_resource(macros)
        .init_resource::<CounterAccess>()
        .init_resource::<MicroStackCache>()
        .init_resource::<MicroCounterRegions>()
        .init_resource::<crate::combat::CombatVisibilityPolicy>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_systems(Update, derive_toolbar_state.before(update_toolbar_nodes));
    crate::counter_access::install_pointer_input_for_test(&mut app);
    let mut window = Window {
        focused: true,
        ..default()
    };
    window.set_cursor_position(Some(Vec2::new(640., 360.)));
    app.world_mut().spawn((window, PrimaryWindow));
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(1090),
        FactionId::SideA,
        false,
    );
    {
        let mut formations = app.world_mut().resource_mut::<FormationSelection>();
        formations.select(FormationId::new(115));
        assert!(formations.toggle_corps_candidate(
            FormationId::new(130),
            before.oob(),
            before.clock().elapsed()
        ));
    }
    let button = app
        .world_mut()
        .spawn((
            AccessAction::Open(key),
            Interaction::Pressed,
            ComputedNode {
                size: Vec2::new(80., 25.),
                ..default()
            },
            UiGlobalTransform::from_xy(640., 360.),
            Node::default(),
            InheritedVisibility::VISIBLE,
        ))
        .id();
    for action in [AccessAction::Open(key), AccessAction::Close] {
        *app.world_mut().get_mut::<AccessAction>(button).unwrap() = action;
        for release in [false, true] {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            if release {
                mouse.clear();
                mouse.release(MouseButton::Left);
            } else {
                mouse.reset_all();
                mouse.press(MouseButton::Left);
            }
            *app.world_mut().get_mut::<Interaction>(button).unwrap() = if release {
                Interaction::Hovered
            } else {
                Interaction::Pressed
            };
            app.update();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.update();
        assert_eq!(
            app.world().resource::<ToolbarState>().context(),
            ToolbarContext::GroupingSelection
        );
        assert_eq!(
            app.world()
                .resource::<MapSelection>()
                .units()
                .iter()
                .collect::<Vec<_>>(),
            [UnitId::new(1090)]
        );
        assert_eq!(
            app.world()
                .resource::<FormationSelection>()
                .iter()
                .collect::<Vec<_>>(),
            [FormationId::new(115), FormationId::new(130)]
        );
        assert_eq!(
            app.world().resource::<InspectorState>().local_inspection(),
            Some(key)
        );
        assert_eq!(
            app.world().resource::<CounterAccess>().open,
            (action == AccessAction::Open(key)).then_some(key)
        );
        for action in ACTIONS {
            let entity = icon_button(&mut app, action);
            let state = app.world().get::<ToolbarButtonState>(entity).unwrap();
            let shown = *app.world().get::<Visibility>(entity).unwrap() == Visibility::Visible;
            assert_eq!(
                shown,
                action.hierarchy_action(),
                "browse exposes only explicit hierarchy actions"
            );
            if shown {
                assert!(state.enabled, "{:?}", state.disabled_reason);
            }
        }
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
    let instruction = app
        .world_mut()
        .query_filtered::<&Text, With<ToolbarInstruction>>()
        .single(app.world())
        .unwrap();
    assert!(instruction.contains("1 units (1 HQ), 2 formations"));
    assert!(instruction.contains("commands use selected sources"));
    app.init_resource::<crate::hud::HudLayout>();
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before,
        "only command admission mutates authority"
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    crate::personnel_ui::confirm_review(app.world_mut());
    app.update();
    let Some(CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
        corps_id,
        direct_subordinates,
        ..
    })) = app.world().resource::<CommandOutcome>().result.as_ref()
    else {
        panic!("{:?}", app.world().resource::<CommandOutcome>());
    };
    let expected = [110, 115, 130].map(FormationId::new);
    assert_eq!(direct_subordinates, &expected);
    assert_eq!(
        child_ids(
            app.world().resource::<SimulationResource>().state(),
            *corps_id
        ),
        expected
    );
}

#[test]
fn local_browse_without_sources_hides_grouping_and_invalid_sources_show_actionable_feedback() {
    let mut app = hierarchy_toolbar_app(simulation());
    app.world_mut().remove_resource::<crate::hud::HudLayout>();
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.add_systems(Update, derive_toolbar_state.before(update_toolbar_nodes));
    app.world_mut()
        .resource_mut::<InspectorState>()
        .focus_macro(crate::macro_units::MacroKey {
            macro_id: crate::macro_units::MacroId::Synthetic { q: 0, r: 0 },
            faction: FactionId::SideA,
        });
    app.update();
    assert_eq!(
        app.world().resource::<ToolbarState>().context(),
        ToolbarContext::Hidden
    );
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(1001),
        FactionId::SideA,
        false,
    );
    app.update();
    assert_eq!(
        app.world().resource::<ToolbarState>().context(),
        ToolbarContext::GroupingSelection
    );
    let button = icon_button(&mut app, ToolbarAction::CreateCorps);
    assert!(
        !app.world()
            .get::<ToolbarButtonState>(button)
            .unwrap()
            .enabled
    );
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Hovered);
    let instruction = app
        .world_mut()
        .query_filtered::<&Text, With<ToolbarInstruction>>()
        .single(app.world())
        .unwrap();
    assert!(instruction.contains("Battalion"));
    assert!(instruction.contains("Clear physical Battalion selection"));
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        [UnitId::new(1001)]
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn hierarchy_text_buttons_and_visible_selection_rows_fit_shared_geometry() {
    let mut app = hierarchy_toolbar_app(simulation());
    app.world_mut().remove_resource::<crate::hud::HudLayout>();
    select_hierarchy_hqs(&mut app, &[1090, 1190]);
    for action in [ToolbarAction::CreateCorps, ToolbarAction::FormArmy] {
        let entity = icon_button(&mut app, action);
        assert_eq!(
            app.world().get::<Node>(entity).unwrap().flex_basis,
            px(action.button_width())
        );
        assert!(
            app.world()
                .get::<Children>(entity)
                .unwrap()
                .iter()
                .any(|child| app
                    .world()
                    .get::<Text>(child)
                    .is_some_and(|text| text.as_str() == action.label()))
        );
    }
    for context in [
        ToolbarContext::UnitSelection,
        ToolbarContext::FormationSelection,
        ToolbarContext::GroupingSelection,
    ] {
        let simulation = app.world().resource::<SimulationResource>();
        let units = app.world().resource::<MapSelection>();
        let formations = app.world().resource::<FormationSelection>();
        let front_line = app.world().resource::<FrontLineToolState>();
        let shown = ACTIONS
            .into_iter()
            .filter(|action| {
                action_state(*action, context, simulation, units, formations, front_line).0
            })
            .collect::<Vec<_>>();
        let width: f32 = shown
            .iter()
            .map(|action| action.button_width())
            .sum::<f32>()
            + shown.len().saturating_sub(1) as f32 * 7.
            + 18.;
        assert!(width <= toolbar_width(context), "{context:?}: {width}");
        assert_eq!(toolbar_height(context), SELECTION_TOOLBAR_HEIGHT);
    }
}

#[test]
fn hierarchy_toolbar_admits_compatible_defence_and_retains_preflight_cache() {
    let map = ech_core::imported_map::ImportedMap::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy"),
    )
    .expect("checked-in Italy map")
    .map;
    let mut state = ech_sim::build_northern_italy_scenario(map).expect("normal Italy startup");
    state
        .enable_personnel(ech_sim::PersonnelConfig::v1(
            [ech_sim::PersonnelPools::new(0, 50_000, 5_000, 2_000); 2],
            ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    state.enable_named_commanders(17).unwrap();
    let source = state
        .front_line_order_for_formation(FormationId::new(110))
        .unwrap()
        .id();
    assert!(state.defensive_operation(source).is_some());
    let mut app = hierarchy_toolbar_app(SimulationResource::new(state));
    select_hierarchy_hqs(&mut app, &[1090, 1190]);
    for action in [ToolbarAction::CreateCorps, ToolbarAction::FormArmy] {
        let entity = icon_button(&mut app, action);
        let button = app.world().get::<ToolbarButtonState>(entity).unwrap();
        assert!(button.enabled, "{:?}", button.disabled_reason);
    }
    let rebuilds = app.world().resource::<ToolbarUiCache>().rebuild_count;
    assert!(matches!(
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::SetDefensiveIntent {
                issuing_faction: FactionId::SideA,
                source,
                intent: None,
            }),
        CommandResult::Defensive(ech_sim::DefensiveCommandResult::Disabled(id)) if id == source
    ));
    let after_command = app.world().resource::<SimulationResource>().state().clone();
    app.update();
    assert_eq!(
        app.world().resource::<ToolbarUiCache>().rebuild_count,
        rebuilds + 1
    );
    for action in [ToolbarAction::CreateCorps, ToolbarAction::FormArmy] {
        let entity = icon_button(&mut app, action);
        let button = app.world().get::<ToolbarButtonState>(entity).unwrap();
        assert!(button.enabled, "{:?}", button.disabled_reason);
    }
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<ToolbarUiCache>().rebuild_count,
        rebuilds + 1,
        "unchanged paused frames retain preflight and widgets"
    );
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        [UnitId::new(1090), UnitId::new(1190)]
    );
    assert!(app.world().resource::<FormationSelection>().is_empty());
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &after_command,
        "presentation only reads the result of explicit disable"
    );
}

#[test]
fn hierarchy_toolbar_refreshes_after_defence_disable_with_unchanged_selected_sources() {
    let map = ech_core::imported_map::ImportedMap::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy"),
    )
    .expect("checked-in Italy map")
    .map;
    let state = ech_sim::build_northern_italy_scenario(map).expect("normal Italy startup");
    let source = state
        .front_line_order_for_formation(FormationId::new(110))
        .unwrap()
        .id();
    assert!(state.defensive_operation(source).is_some());
    let mut app = hierarchy_toolbar_app(SimulationResource::new(state));
    select_hierarchy_hqs(&mut app, &[1090, 1190]);
    for action in [ToolbarAction::CreateCorps, ToolbarAction::FormArmy] {
        let entity = icon_button(&mut app, action);
        let button = app.world().get::<ToolbarButtonState>(entity).unwrap();
        assert!(!button.enabled);
        let reason = button.disabled_reason.as_deref().unwrap();
        assert!(reason.contains("defensive front line"));
        assert!(reason.contains("Enable / Disable"));
    }
    let rebuilds = app.world().resource::<ToolbarUiCache>().rebuild_count;
    assert!(matches!(
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::SetDefensiveIntent {
                issuing_faction: FactionId::SideA,
                source,
                intent: None,
            }),
        CommandResult::Defensive(ech_sim::DefensiveCommandResult::Disabled(id)) if id == source
    ));
    let after_command = app.world().resource::<SimulationResource>().state().clone();
    app.update();
    assert_eq!(
        app.world().resource::<ToolbarUiCache>().rebuild_count,
        rebuilds + 1
    );
    for action in [ToolbarAction::CreateCorps, ToolbarAction::FormArmy] {
        let entity = icon_button(&mut app, action);
        let button = app.world().get::<ToolbarButtonState>(entity).unwrap();
        assert!(button.enabled, "{:?}", button.disabled_reason);
    }
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<ToolbarUiCache>().rebuild_count,
        rebuilds + 1,
        "unchanged paused frames retain preflight and widgets"
    );
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        [UnitId::new(1090), UnitId::new(1190)]
    );
    assert!(app.world().resource::<FormationSelection>().is_empty());
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &after_command,
        "presentation only reads the result of explicit disable"
    );
}
