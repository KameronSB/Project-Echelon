// Included in toolbar::tests to exercise the actual button systems and fixtures.
fn icon_toolbar_app() -> (App, ech_sim::OffensivePlanId) {
    let mut state = simulation().state().clone();
    install_provisional_front_lines(&mut state).unwrap();
    state.advance_ticks(100);
    let source = state
        .front_line_order_for_formation(FormationId::new(110))
        .unwrap()
        .id();
    let id = match state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)],
    }) {
        CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(id)) => id,
        other => panic!("{other:?}"),
    };
    let mut app = front_line_toolbar_test_app(state, source);
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(None);
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(110));
    app.world_mut()
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::FormationSelection);
    app.init_resource::<InspectorState>()
        .init_resource::<CombatPanelState>()
        .init_resource::<ActiveMapTool>()
        .init_resource::<CommandQueue>()
        .init_resource::<CommandOutcome>()
        .init_resource::<crate::offensive::OffensiveTool>()
        .init_resource::<Time>()
        .init_resource::<ToolbarTooltipDelay>();
    app.world_mut()
        .resource_mut::<crate::ui_theme::OperationalUiTheme>()
        .tooltip_delay = std::time::Duration::ZERO;
    app.add_systems(
        Update,
        (handle_toolbar_buttons, update_button_visuals)
            .chain()
            .after(update_toolbar_nodes),
    );
    app.update();
    (app, id)
}

#[test]
fn role_buttons_highlight_select_and_inspect_without_queueing_commands() {
    let (mut app, id) = icon_toolbar_app();
    interact_icon(&mut app, ToolbarAction::OffensiveLine, Interaction::Pressed);
    {
        let mut sim = app.world_mut().resource_mut::<SimulationResource>();
        sim.apply_command(&GameCommand::SetOffensiveReservePolicy {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            policy: ech_sim::OffensiveReservePolicy::Percent20,
        });
        sim.apply_command(&GameCommand::SetOffensiveExecution {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            action: ech_sim::OffensiveExecutionAction::Execute,
        });
        sim.advance_one_tick();
    }
    let state = app.world().resource::<SimulationResource>().state().clone();
    let work = state.work_diagnostics();
    let cohort = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .selected
        .iter()
        .copied()
        .collect::<Vec<_>>();
    assert!(!cohort.is_empty());
    for action in [
        ToolbarAction::HighlightAll,
        ToolbarAction::HighlightHold,
        ToolbarAction::HighlightAttack,
        ToolbarAction::HighlightSupport,
        ToolbarAction::HighlightReserve,
        ToolbarAction::HighlightExploiting,
    ] {
        interact_icon(&mut app, action, Interaction::Hovered);
        interact_icon(&mut app, action, Interaction::Pressed);
        assert_eq!(
            app.world()
                .resource::<crate::offensive::OffensiveTool>()
                .roles
                .filter,
            action.role_filter()
        );
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        interact_icon(&mut app, action, Interaction::Hovered);
        interact_icon(&mut app, action, Interaction::Pressed);
        assert_eq!(
            app.world()
                .resource::<crate::offensive::OffensiveTool>()
                .roles
                .filter,
            None
        );
    }
    interact_icon(
        &mut app,
        ToolbarAction::SelectReserveCohort,
        Interaction::Pressed,
    );
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        cohort
    );
    interact_icon(
        &mut app,
        ToolbarAction::SelectWaitingReserves,
        Interaction::Pressed,
    );
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        cohort
    );
    interact_icon(
        &mut app,
        ToolbarAction::OffensiveDetails,
        Interaction::Pressed,
    );
    assert_eq!(
        app.world()
            .resource::<crate::offensive::OffensiveTool>()
            .detail_page,
        1
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        work
    );
}

#[test]
fn posture_icons_queue_typed_commands_and_hover_never_changes_authority() {
    let (mut app, id) = icon_toolbar_app();
    interact_icon(&mut app, ToolbarAction::OffensiveLine, Interaction::Pressed);
    for action in [
        ToolbarAction::CautiousPosture,
        ToolbarAction::BalancedPosture,
        ToolbarAction::AggressivePosture,
    ] {
        let before = app.world().resource::<SimulationResource>().state().clone();
        interact_icon(&mut app, action, Interaction::Hovered);
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(
            app.world_mut()
                .resource_mut::<CommandQueue>()
                .drain()
                .is_empty()
        );
        interact_icon(&mut app, action, Interaction::Pressed);
        let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert_eq!(
            commands,
            [GameCommand::SetOffensivePosture {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                posture: action.posture().unwrap()
            }]
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&commands[0]);
        app.update();
        let button = icon_button(&mut app, action);
        assert!(
            app.world()
                .get::<ToolbarButtonState>(button)
                .unwrap()
                .selected
        );
    }
    assert_ne!(
        ToolbarAction::CautiousPosture.icon(),
        ToolbarAction::BalancedPosture.icon()
    );
    assert_ne!(
        ToolbarAction::BalancedPosture.icon(),
        ToolbarAction::AggressivePosture.icon()
    );
}

#[test]
fn reserve_and_exploitation_icons_queue_exact_policies_without_frontend_mutation() {
    let (mut app, id) = icon_toolbar_app();
    interact_icon(&mut app, ToolbarAction::OffensiveLine, Interaction::Pressed);
    for action in [
        ToolbarAction::NoReserve,
        ToolbarAction::AutoReserve,
        ToolbarAction::TenPercentReserve,
        ToolbarAction::TwentyPercentReserve,
        ToolbarAction::ThirtyPercentReserve,
        ToolbarAction::NoExploitation,
        ToolbarAction::LimitedExploitation,
    ] {
        let before = app.world().resource::<SimulationResource>().state().clone();
        let work = before.work_diagnostics();
        interact_icon(&mut app, action, Interaction::Hovered);
        for _ in 0..5 {
            app.update();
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
            app.world_mut()
                .resource_mut::<CommandQueue>()
                .drain()
                .is_empty()
        );
        let tooltip = app
            .world_mut()
            .query_filtered::<&Text, With<ToolbarTooltip>>()
            .single(app.world())
            .unwrap();
        assert!(tooltip.contains(action.label()));
        interact_icon(&mut app, action, Interaction::Pressed);
        let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
        let expected = if let Some(policy) = action.reserve_policy() {
            GameCommand::SetOffensiveReservePolicy {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                policy,
            }
        } else {
            GameCommand::SetOffensiveExploitationPolicy {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                policy: action.exploitation_policy().unwrap(),
            }
        };
        assert_eq!(commands, [expected]);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&commands[0]);
        app.update();
        let button = icon_button(&mut app, action);
        assert!(
            app.world()
                .get::<ToolbarButtonState>(button)
                .unwrap()
                .selected
        );
        assert!(
            app.world_mut()
                .query::<(&ChildOf, &ToolbarMark, &Visibility)>()
                .iter(app.world())
                .any(|(parent, mark, visibility)| parent.parent() == button
                    && matches!(mark, ToolbarMark::Selected)
                    && *visibility == Visibility::Inherited)
        );
    }
    assert_ne!(
        ToolbarAction::AutoReserve.icon(),
        ToolbarAction::NoReserve.icon()
    );
    assert_ne!(
        ToolbarAction::NoExploitation.icon(),
        ToolbarAction::LimitedExploitation.icon()
    );
}

#[test]
fn offensive_policy_row_fits_toolbar_and_scaled_pointer_boundary() {
    let (mut app, _) = icon_toolbar_app();
    interact_icon(&mut app, ToolbarAction::OffensiveLine, Interaction::Pressed);
    // The fixture applies button actions after its node refresh.
    app.update();
    let root = app
        .world_mut()
        .query_filtered::<&Node, With<ToolbarRoot>>()
        .single(app.world())
        .unwrap();
    assert_eq!(root.width, px(OFFENSIVE_TOOLBAR_WIDTH));
    assert_eq!(root.height, px(OFFENSIVE_TOOLBAR_HEIGHT));
    for action in ACTIONS
        .into_iter()
        .filter(|action| action.policy_slot().is_some() || action.role_slot().is_some())
    {
        let button = icon_button(&mut app, action);
        let node = app.world().get::<Node>(button).unwrap();
        assert_eq!(node.position_type, PositionType::Absolute);
        let (Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height)) =
            (node.left, node.top, node.width, node.height)
        else {
            panic!("policy bounds are authored pixels");
        };
        assert!(left >= 8. && left + width <= OFFENSIVE_TOOLBAR_WIDTH - 8.);
        assert!(top >= 24. && top + height <= OFFENSIVE_TOOLBAR_HEIGHT - 50.);
        for scale in [0.75, 1., 2.] {
            let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.) * scale, scale);
            let centre = ui
                .ui_to_screen(Vec2::new(
                    TOOLBAR_LEFT + left + width * 0.5,
                    1080. - TOOLBAR_BOTTOM - OFFENSIVE_TOOLBAR_HEIGHT + top + height * 0.5,
                ))
                .unwrap();
            assert!(cursor_over_toolbar(
                Some(centre),
                ui,
                ToolbarContext::OffensivePlan
            ));
            let above = ui
                .ui_to_screen(Vec2::new(
                    TOOLBAR_LEFT + 20.,
                    1080. - TOOLBAR_BOTTOM - OFFENSIVE_TOOLBAR_HEIGHT - 1.,
                ))
                .unwrap();
            assert!(!cursor_over_toolbar(
                Some(above),
                ui,
                ToolbarContext::OffensivePlan
            ));
        }
    }
    let tooltip_node = app
        .world_mut()
        .query_filtered::<&Node, With<ToolbarTooltip>>()
        .single(app.world())
        .unwrap();
    assert_eq!(tooltip_node.bottom, px(OFFENSIVE_TOOLBAR_HEIGHT + 6.));
    interact_icon(&mut app, ToolbarAction::EditOffensive, Interaction::Pressed);
    app.update();
    for action in ACTIONS
        .into_iter()
        .filter(|action| action.policy_slot().is_some() || action.role_slot().is_some())
    {
        let button = icon_button(&mut app, action);
        assert_eq!(
            app.world().get::<Visibility>(button),
            Some(&Visibility::Hidden)
        );
        assert!(
            !app.world()
                .get::<ToolbarButtonState>(button)
                .unwrap()
                .enabled
        );
    }
}

fn icon_button(app: &mut App, action: ToolbarAction) -> Entity {
    app.world_mut()
        .query::<(Entity, &ToolbarAction)>()
        .iter(app.world())
        .find(|(_, candidate)| **candidate == action)
        .unwrap()
        .0
}

fn interact_icon(app: &mut App, action: ToolbarAction, interaction: Interaction) {
    for mut current in app
        .world_mut()
        .query_filtered::<&mut Interaction, With<ToolbarAction>>()
        .iter_mut(app.world_mut())
    {
        *current = Interaction::None;
    }
    let entity = icon_button(app, action);
    *app.world_mut().get_mut::<Interaction>(entity).unwrap() = interaction;
    app.update();
}

#[test]
fn formation_icons_have_fixed_geometry_states_and_read_only_tooltips() {
    let (mut app, _) = icon_toolbar_app();
    let before = app.world().resource::<SimulationResource>().state().clone();
    let rebuilds = app.world().resource::<ToolbarUiCache>().rebuild_count;
    for action in [
        ToolbarAction::SelectCombatUnits,
        ToolbarAction::CreateCorps,
        ToolbarAction::FrontLine,
        ToolbarAction::OffensiveLine,
    ] {
        let entity = icon_button(&mut app, action);
        assert_eq!(
            app.world().get::<Node>(entity).unwrap().width,
            px(action.button_width())
        );
        assert_eq!(
            *app.world().get::<Visibility>(entity).unwrap(),
            Visibility::Visible
        );
        assert!(!action.icon().unwrap().strokes().is_empty());
        assert_eq!(
            app.world()
                .get::<ToolbarButtonState>(entity)
                .unwrap()
                .selected,
            matches!(
                action,
                ToolbarAction::FrontLine | ToolbarAction::OffensiveLine
            )
        );
        interact_icon(&mut app, action, Interaction::Hovered);
        let (text, visibility) = app
            .world_mut()
            .query_filtered::<(&Text, &Visibility), With<ToolbarTooltip>>()
            .single(app.world())
            .unwrap();
        assert_eq!(*visibility, Visibility::Visible);
        assert!(text.starts_with(action.label()));
        assert!(text.contains(action.tooltip()));
        if action == ToolbarAction::CreateCorps {
            assert!(text.contains("unavailable") && text.contains("Delete Objective"));
        }
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world().resource::<ToolbarUiCache>().rebuild_count,
            rebuilds
        );
        assert!(
            app.world_mut()
                .resource_mut::<CommandQueue>()
                .drain()
                .is_empty()
        );
    }
    // Disabled commands remain inspectable and cannot dispatch, even on Pressed.
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
    assert!(
        app.world_mut()
            .resource_mut::<CommandQueue>()
            .drain()
            .is_empty()
    );
    let button = icon_button(&mut app, ToolbarAction::CreateCorps);
    assert!(
        app.world_mut()
            .query::<(&ChildOf, &ToolbarMark, &Visibility)>()
            .iter(app.world())
            .any(|(parent, mark, visible)| parent.parent() == button
                && matches!(mark, ToolbarMark::Disabled)
                && *visible == Visibility::Inherited)
    );
}

#[test]
fn icon_geometry_and_scaled_compact_hit_regions_are_consistent() {
    for action in ACTIONS {
        if let Some(icon) = action.icon() {
            for (x1, y1, x2, y2) in icon.strokes() {
                assert!([x1, y1, x2, y2].iter().all(|v| (0.0..=28.0).contains(v)));
                assert_ne!((x1, y1), (x2, y2));
            }
        }
    }
    assert_ne!(
        ToolbarAction::CancelExecution.icon(),
        ToolbarAction::DeleteOffensive.icon()
    );
    for scale in [0.75, 1., 2.] {
        let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.) * scale, scale);
        for context in [
            ToolbarContext::FormationSelection,
            ToolbarContext::OffensivePlan,
        ] {
            let inside = ui
                .ui_to_screen(Vec2::new(TOOLBAR_LEFT + toolbar_width(context) - 1., 1050.))
                .unwrap();
            let outside = ui
                .ui_to_screen(Vec2::new(TOOLBAR_LEFT + toolbar_width(context) + 1., 1050.))
                .unwrap();
            assert!(cursor_over_toolbar(Some(inside), ui, context));
            assert!(!cursor_over_toolbar(Some(outside), ui, context));
        }
    }
}

#[test]
fn formation_icon_clicks_preserve_existing_selection_and_command_dispatch() {
    for action in [
        ToolbarAction::SelectCombatUnits,
        ToolbarAction::CreateCorps,
        ToolbarAction::FrontLine,
        ToolbarAction::OffensiveLine,
    ] {
        let (mut app, id) = icon_toolbar_app();
        if action == ToolbarAction::CreateCorps {
            app.init_resource::<crate::personnel_ui::PersonnelUi>()
                .init_resource::<crate::hud::HudLayout>();
            let state = app.world().resource::<SimulationResource>().state().clone();
            // The fixture's 110 owns an offensive objective and must remain
            // unavailable for regrouping. Exercise dispatch with free sources.
            app.world_mut()
                .resource_mut::<FormationSelection>()
                .select(FormationId::new(112));
            app.world_mut()
                .resource_mut::<FormationSelection>()
                .toggle_corps_candidate(
                    FormationId::new(115),
                    state.oob(),
                    state.clock().elapsed(),
                );
        }
        let before = app.world().resource::<SimulationResource>().state().clone();
        interact_icon(&mut app, action, Interaction::Pressed);
        if action == ToolbarAction::CreateCorps {
            assert!(app.world().resource::<CommandQueue>().is_empty());
            crate::personnel_ui::confirm_review(app.world_mut());
        }
        match action {
            ToolbarAction::SelectCombatUnits => {
                assert!(!app.world().resource::<MapSelection>().units().is_empty())
            }
            ToolbarAction::CreateCorps => assert_eq!(
                app.world_mut().resource_mut::<CommandQueue>().drain(),
                [GameCommand::CreateCorps {
                    issuing_faction: FactionId::SideA,
                    subordinate_formations: vec![FormationId::new(112), FormationId::new(115)]
                }]
            ),
            ToolbarAction::FrontLine => assert!(
                app.world()
                    .resource::<FrontLineToolState>()
                    .selected_order()
                    .is_some()
            ),
            ToolbarAction::OffensiveLine => assert_eq!(
                app.world()
                    .resource::<crate::offensive::OffensiveTool>()
                    .selected,
                Some(id)
            ),
            _ => unreachable!(),
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
}

#[test]
fn lifecycle_icons_dispatch_execute_pause_resume_cancel_and_distinct_delete() {
    use ech_sim::{OffensiveExecutionAction as Action, OffensiveExecutionPhase as Phase};
    let (mut app, id) = icon_toolbar_app();
    interact_icon(&mut app, ToolbarAction::OffensiveLine, Interaction::Pressed);
    for (button, action, phase) in [
        (
            ToolbarAction::ExecuteOffensive,
            Action::Execute,
            Phase::Active,
        ),
        (ToolbarAction::PauseOffensive, Action::Pause, Phase::Paused),
        (
            ToolbarAction::ResumeOffensive,
            Action::Resume,
            Phase::Active,
        ),
        (
            ToolbarAction::CancelExecution,
            Action::Cancel,
            Phase::Planned,
        ),
    ] {
        interact_icon(&mut app, button, Interaction::Hovered);
        let entity = icon_button(&mut app, button);
        assert!(
            app.world()
                .get::<ToolbarButtonState>(entity)
                .unwrap()
                .enabled
        );
        interact_icon(&mut app, button, Interaction::Pressed);
        let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert_eq!(
            commands,
            [GameCommand::SetOffensiveExecution {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                action
            }]
        );
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&commands[0]);
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .offensive_plan(id)
                .unwrap()
                .execution
                .phase,
            phase
        );
        app.update();
        let edit = icon_button(&mut app, ToolbarAction::EditOffensive);
        assert_eq!(
            *app.world().get::<Visibility>(edit).unwrap() == Visibility::Visible,
            phase == Phase::Planned
        );
    }
    interact_icon(&mut app, ToolbarAction::EditOffensive, Interaction::Pressed);
    assert_eq!(
        *app.world().resource::<ActiveMapTool>(),
        ActiveMapTool::OffensiveEdit
    );
    assert!(
        app.world()
            .resource::<crate::offensive::OffensiveTool>()
            .drawing
    );
    interact_icon(
        &mut app,
        ToolbarAction::CancelOffensive,
        Interaction::Pressed,
    );
    interact_icon(
        &mut app,
        ToolbarAction::DeleteOffensive,
        Interaction::Pressed,
    );
    assert_eq!(
        app.world_mut().resource_mut::<CommandQueue>().drain(),
        [GameCommand::DeleteOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id
        }]
    );
}

#[test]
fn unavailable_source_icon_explains_the_actual_reason() {
    let (mut app, _) = icon_toolbar_app();
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(100));
    interact_icon(&mut app, ToolbarAction::OffensiveLine, Interaction::Hovered);
    let entity = icon_button(&mut app, ToolbarAction::OffensiveLine);
    assert!(
        !app.world()
            .get::<ToolbarButtonState>(entity)
            .unwrap()
            .enabled
    );
    let text = app
        .world_mut()
        .query_filtered::<&Text, With<ToolbarTooltip>>()
        .single(app.world())
        .unwrap();
    assert!(text.contains("Offensive Line unavailable") && text.contains("source frontline first"));
    interact_icon(&mut app, ToolbarAction::OffensiveLine, Interaction::Pressed);
    assert!(
        !app.world()
            .resource::<crate::offensive::OffensiveTool>()
            .drawing
    );
}
