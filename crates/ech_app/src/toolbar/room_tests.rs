// Production command-room controls against a deterministic reference state.
fn room_fixture(sim: SimulationResource, id: FormationId) -> App {
    let mut app = hierarchy_toolbar_app(sim);
    app.init_resource::<room::Room>()
        .init_resource::<crate::frontline_objective::ObjectiveTool>()
        .init_resource::<UiScale>()
        .add_systems(Update, room::refresh.after(handle_toolbar_buttons))
        .add_systems(PostUpdate, crate::hud::refresh_layout);
    crate::offensive::install_toolbar_test(&mut app);
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(id);
    app.world_mut()
        .resource_mut::<InspectorState>()
        .focus_formation();
    app.world_mut()
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::FormationSelection);
    app.update();
    app.update();
    app
}

fn room_click(app: &mut App, action: ToolbarAction) {
    let entity = icon_button(app, action);
    assert_eq!(
        app.world().get::<Visibility>(entity),
        Some(&Visibility::Visible),
        "{action:?}"
    );
    let state = app.world().get::<ToolbarButtonState>(entity).unwrap();
    assert!(state.enabled, "{action:?}: {:?}", state.disabled_reason);
    interact_icon(app, action, Interaction::Pressed);
    interact_icon(app, action, Interaction::None);
    app.update();
}

fn fitted_strip_count(app: &mut App) -> usize {
    let (minimum, single, wrapped) = room_size(app.world());
    assert!(single < wrapped);
    let mut width = 16.;
    let mut count = 0;
    for (action, node, visible) in app
        .world_mut()
        .query::<(&ToolbarAction, &Node, &Visibility)>()
        .iter(app.world())
    {
        if *visible != Visibility::Visible || node.display == Display::None {
            continue;
        }
        let Val::Px(slot) = node.flex_basis else {
            panic!("{action:?}");
        };
        width += slot;
        if let Val::Px(gap) = node.margin.left {
            width += gap;
        }
        count += 1;
    }
    width += (count - 1) as f32 * 3.;
    assert!(width <= minimum, "{width} > {minimum}");
    count
}

#[test]
fn operational_room_initial_strip_fits_narrow_viewport_and_explains_missing_sources() {
    let mut app = room_fixture(simulation(), FormationId::new(110));
    fitted_strip_count(&mut app);
    for action in [
        ToolbarAction::OffensiveLine,
        ToolbarAction::Defence,
        ToolbarAction::AddObjective,
        ToolbarAction::Capture,
        ToolbarAction::Fallback,
    ] {
        let id = icon_button(&mut app, action);
        let button = app.world().get::<ToolbarButtonState>(id).unwrap();
        assert!(!button.enabled);
        assert!(
            button
                .disabled_reason
                .as_deref()
                .is_some_and(|s| s.contains("frontline")),
            "{button:?}"
        );
    }
    assert!(app.world().resource::<CommandQueue>().is_empty());
    room_click(&mut app, ToolbarAction::FrontLine);
    assert_eq!(
        app.world().resource::<FrontLineToolState>().draft_owner(),
        Some(FormationId::new(110))
    );
    room_click(&mut app, ToolbarAction::CancelFrontLine);
    assert_eq!(
        app.world().resource::<ToolbarState>().context(),
        ToolbarContext::FormationSelection
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn frontline_draft_strip_fits_and_switches_modes_without_issuing_orders() {
    use ToolbarAction as A;
    let sim = simulation();
    let before = sim.state().clone();
    let mut app = room_fixture(sim, FormationId::new(110));
    room_click(&mut app, A::FrontLine);
    assert_eq!(fitted_strip_count(&mut app), 10);
    let modes = [
        FrontMode::Freehand,
        FrontMode::Automatic,
        FrontMode::Endpoints,
    ];
    for mode in modes {
        if mode != FrontMode::Freehand {
            room_click(&mut app, A::Draft(DraftAction::Mode(mode)));
        }
        let draft = app.world().resource::<FrontLineToolState>();
        assert_eq!(draft.authoring_mode(), mode);
        let hint = draft.draft_hint();
        let text = app
            .world_mut()
            .query_filtered::<&Text, With<ToolbarInstruction>>()
            .single(app.world())
            .unwrap();
        assert!(!hint.is_empty() && text.contains(&hint));
        for candidate in modes {
            let button = icon_button(&mut app, A::Draft(DraftAction::Mode(candidate)));
            let state = app.world().get::<ToolbarButtonState>(button).unwrap();
            assert_eq!(state.selected, candidate == mode);
        }
        for action in [
            A::ConfirmFrontLine,
            A::Draft(DraftAction::Undo),
            A::Draft(DraftAction::Redo),
        ] {
            let button = icon_button(&mut app, action);
            let state = app.world().get::<ToolbarButtonState>(button).unwrap();
            assert!(!state.enabled && state.disabled_reason.is_some());
        }
    }
    room_click(&mut app, A::CancelFrontLine);
    let button = icon_button(&mut app, A::Draft(DraftAction::Mode(FrontMode::Freehand)));
    assert_eq!(
        app.world().get::<Visibility>(button),
        Some(&Visibility::Hidden)
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn operational_room_frontline_participants_select_deployment_without_membership_or_orders() {
    use ToolbarAction as A;
    let mut state = simulation().state().clone();
    let [id, _] = install_provisional_front_lines(&mut state).unwrap();
    let order = state.front_line_order(id).unwrap();
    let owner = order.commanding_formation();
    let expected = order.deployment().unit_ids().to_vec();
    assert!(!expected.is_empty());
    let mut app = room_fixture(SimulationResource::new(state.clone()), owner);
    room_click(&mut app, A::FrontLine);
    fitted_strip_count(&mut app);
    let mut observed = SimulationResource::for_player(state.clone(), FactionId::SideB);
    let selected = app.world().resource::<FrontLineToolState>();
    assert!(
        room::operation_units(
            &observed,
            ToolbarContext::FrontLineSelection,
            selected,
            None
        )
        .is_err()
    );
    observed.set_player_faction(FactionId::SideA);
    assert_eq!(
        room::operation_units(
            &observed,
            ToolbarContext::FrontLineSelection,
            selected,
            None
        )
        .unwrap(),
        expected
    );
    room_click(&mut app, A::SelectParticipants);
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        expected
    );
    assert!(app.world().resource::<FormationSelection>().is_empty());
    assert_eq!(
        app.world().resource::<ToolbarState>().context(),
        ToolbarContext::UnitSelection
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
}

#[test]
fn frontline_edit_strip_changes_only_the_draft_until_confirm() {
    use ToolbarAction as A;
    let mut original = simulation().state().clone();
    let [id, _] = install_provisional_front_lines(&mut original).unwrap();
    let order = original.front_line_order(id).unwrap();
    let mut replacement = order.reference_edges().to_vec();
    replacement.pop();
    let mut app = room_fixture(
        SimulationResource::new(original.clone()),
        order.commanding_formation(),
    );
    room_click(&mut app, A::FrontLine);
    room_click(&mut app, A::EditFrontLine);
    let confirm = icon_button(&mut app, A::ConfirmFrontLine);
    assert!(
        !app.world()
            .get::<ToolbarButtonState>(confirm)
            .unwrap()
            .enabled
    );
    for action in [DraftAction::Start, DraftAction::End, DraftAction::Replace] {
        room_click(&mut app, A::Draft(action));
        let button = icon_button(&mut app, A::Draft(action));
        assert!(
            app.world()
                .get::<ToolbarButtonState>(button)
                .unwrap()
                .selected
        );
    }
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .stage_frontline_stroke(&original, replacement.clone());
    app.update();
    room_click(&mut app, A::Draft(DraftAction::Undo));
    assert!(
        !app.world()
            .get::<ToolbarButtonState>(confirm)
            .unwrap()
            .enabled
    );
    room_click(&mut app, A::Draft(DraftAction::Redo));
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &original
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    room_click(&mut app, A::ConfirmFrontLine);
    let updated = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .front_line_order(id)
        .unwrap();
    assert_eq!(updated.reference_edges(), replacement);
    assert!(updated.revision() > order.revision());
    assert_eq!(
        app.world().resource::<ActiveMapTool>(),
        &ActiveMapTool::None
    );
}

#[test]
fn frontline_toolbar_rechecks_a_stale_draft_and_retains_the_tool() {
    use ToolbarAction as A;
    let mut changed = simulation().state().clone();
    let mut reference = changed.clone();
    let [id, _] = install_provisional_front_lines(&mut reference).unwrap();
    let order = reference.front_line_order(id).unwrap();
    let mut app = room_fixture(
        SimulationResource::new(changed.clone()),
        order.commanding_formation(),
    );
    room_click(&mut app, A::FrontLine);
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .stage_frontline_stroke(&changed, order.reference_edges().to_vec());
    app.update();
    let previous = app.world().resource::<FrontLineToolState>().draft_hint();
    let first = order.reference_edges().first().unwrap();
    changed
        .set_control(
            first.opposing(),
            ech_sim::TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    app.insert_resource(SimulationResource::new(changed.clone()));
    room_click(&mut app, A::ConfirmFrontLine);
    let draft = app.world().resource::<FrontLineToolState>();
    assert!(draft.blocks_map_orders());
    assert_ne!(draft.draft_hint(), previous);
    assert_eq!(
        app.world().resource::<ActiveMapTool>(),
        &ActiveMapTool::FrontLineDraw
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &changed
    );
    room_click(&mut app, A::CancelFrontLine);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &changed
    );
}

#[test]
fn operational_room_reserve_navigation_is_local_and_designation_uses_live_actor() {
    use ToolbarAction as A;
    let mut state = simulation().state().clone();
    let CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created { corps_id, .. }) =
        state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
        })
    else {
        panic!("Corps");
    };
    let mut app = room_fixture(SimulationResource::new(state.clone()), corps_id);
    room_click(&mut app, A::Reserves);
    room_click(&mut app, A::NextFormation);
    room_click(&mut app, A::PrevFormation);
    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    room_click(&mut app, A::ToggleReserveFormation);
    let id = FormationId::new(112);
    assert!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .reserve_formation(id)
            .is_some()
    );
    room_click(&mut app, A::CommitReserveFormation);
    let held = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .reserve_formation(id)
        .unwrap();
    assert_eq!(held.participants, held.committed);
    let commit = icon_button(&mut app, A::CommitReserveFormation);
    assert!(
        !app.world()
            .get::<ToolbarButtonState>(commit)
            .unwrap()
            .enabled
    );
    room_click(&mut app, A::ToggleReserveFormation);
    assert!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .reserve_formation(id)
            .is_none()
    );
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .set_player_faction(FactionId::SideB);
    app.update();
    let id = icon_button(&mut app, A::ToggleReserveFormation);
    assert!(!app.world().get::<ToolbarButtonState>(id).unwrap().enabled);
}

#[test]
#[ignore = "requires the canonical Northern Italy V3 package"]
fn operational_room_free_play_army_plan_and_reserve_match_authoritative_commands() {
    use ToolbarAction as A;
    use ech_sim::HexDirection;
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers = ech_sim::RiverCrossings::from_imported(
        &data.rivers,
        &data.map,
        ech_sim::RiverCrossingRules::v1(),
    )
    .unwrap();
    let mut game = ech_sim::build_northern_italy_free_play(data.map, rivers).unwrap();
    let issuing_faction = FactionId::SideA;
    let country = game.unique_country_for_faction(issuing_faction).unwrap();
    let selected = game
        .independent_commands(country)
        .iter()
        .map(|r| r.formation)
        .collect::<Vec<_>>();
    let CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created { army, corps, .. }) =
        game.apply_country_command(
            country,
            &GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations: selected,
            },
        )
        .unwrap()
    else {
        panic!("Army");
    };
    let mut reference = SimulationResource::for_player(game, issuing_faction);
    let mut app = room_fixture(
        SimulationResource::for_player(reference.state().clone(), issuing_faction),
        army,
    );
    let child = *corps.iter().min().unwrap();
    room_click(&mut app, A::Reserves);
    room_click(&mut app, A::ToggleReserveFormation);
    reference
        .apply_player_command(&GameCommand::SetReserveFormation {
            issuing_faction,
            owner: army,
            formation: child,
            designated: true,
        })
        .unwrap();
    assert!(reference.state() == app.world().resource::<SimulationResource>().state());
    room_click(&mut app, A::FrontLine);
    let edges = (-3..=0)
        .flat_map(|r| {
            let cell = MicroHexCoord::new(0, r);
            [
                ech_sim::FrontLineEdge::new(
                    cell,
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                ech_sim::FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect::<Vec<_>>();
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .stage_frontline_stroke(reference.state(), edges.clone());
    app.update();
    room_click(&mut app, A::ConfirmFrontLine);
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = reference
        .apply_player_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction,
            commanding_formation: army,
            edges,
        })
        .unwrap()
    else {
        panic!("Army source");
    };
    assert_eq!(
        reference
            .state()
            .army_delegation(source)
            .unwrap()
            .children
            .len(),
        2
    );
    assert!(reference.state() == app.world().resource::<SimulationResource>().state());
    room_click(&mut app, A::EditFrontLine);
    assert!(app.world().resource::<FrontLineToolState>().is_editing());
    room_click(&mut app, A::CancelFrontLine);
    assert!(reference.state() == app.world().resource::<SimulationResource>().state());
    let mut sector = FrontLineToolState::default();
    sector.select_order(
        reference
            .state()
            .army_delegation(source)
            .unwrap()
            .children
            .get(&child)
            .copied(),
    );
    let (shown, enabled, reason) = action_state(
        A::EditFrontLine,
        ToolbarContext::FrontLineSelection,
        &reference,
        &MapSelection::default(),
        &FormationSelection::default(),
        &sector,
    );
    assert!(shown && !enabled && reason.is_some_and(|r| r.contains("Army")));
    room_click(&mut app, A::OffensiveLine);
    let objective_cells = (-3..=0)
        .map(|r| MicroHexCoord::new(2, r))
        .collect::<Vec<_>>();
    app.world_mut()
        .resource_mut::<crate::offensive::OffensiveTool>()
        .stage_offensive_stroke(reference.state(), &objective_cells);
    app.update();
    room_click(&mut app, A::ConfirmOffensive);
    let CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(plan_id)) =
        reference
            .apply_player_command(&GameCommand::CreateOffensivePlan {
                issuing_faction,
                source,
                objective_cells,
            })
            .unwrap()
    else {
        panic!("Army objective");
    };
    assert!(reference.state() == app.world().resource::<SimulationResource>().state());
    let planned = reference.state().operational_progress(plan_id).unwrap();
    assert_eq!(planned.reason, ech_sim::ProgressReason::Planned);
    let caption = app
        .world_mut()
        .query_filtered::<&Text, With<ToolbarInstruction>>()
        .single(app.world())
        .unwrap();
    assert!(caption.contains(planned.reason.guidance()), "{caption:?}");
    assert!(!caption.contains("Bn in execution"));
    for (action, command) in [
        (
            A::CautiousPosture,
            GameCommand::SetOffensivePosture {
                issuing_faction,
                plan_id,
                posture: ech_sim::OffensivePosture::Cautious,
            },
        ),
        (
            A::TenPercentReserve,
            GameCommand::SetOffensiveReservePolicy {
                issuing_faction,
                plan_id,
                policy: ech_sim::OffensiveReservePolicy::Percent10,
            },
        ),
        (
            A::ExecuteOffensive,
            GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action: ech_sim::OffensiveExecutionAction::Execute,
            },
        ),
        (
            A::CommitReserveFormation,
            GameCommand::CommitReserveFormation {
                issuing_faction,
                owner: army,
                formation: child,
            },
        ),
        (
            A::PauseOffensive,
            GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action: ech_sim::OffensiveExecutionAction::Pause,
            },
        ),
    ] {
        if action == A::CommitReserveFormation {
            room_click(&mut app, A::Reserves);
        }
        if action == A::PauseOffensive {
            room_click(&mut app, A::PlanSettings);
            for _ in 0..4 {
                reference.advance_one_tick();
                app.world_mut()
                    .resource_mut::<SimulationResource>()
                    .advance_one_tick();
                app.update();
            }
        }
        room_click(&mut app, action);
        let result = reference.apply_player_command(&command).unwrap();
        assert!(
            matches!(
                result,
                CommandResult::OffensivePlan(_)
                    | CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(_))
            ),
            "{result:?}"
        );
        assert!(
            reference.state() == app.world().resource::<SimulationResource>().state(),
            "outcome of {action:?} must match identical direct commands"
        );
        if matches!(action, A::ExecuteOffensive | A::PauseOffensive) {
            let report = reference.state().operational_progress(plan_id).unwrap();
            assert!(report.participants > 0);
            let count = format!("{} Bn admitted", report.participants);
            assert!(
                app.world_mut()
                    .query::<&Text>()
                    .iter(app.world())
                    .any(|text| text.contains(&count) && text.contains(report.reason.guidance()))
            );
        }
    }
    let d = reference.state().army_delegation(source).unwrap();
    assert_eq!(d.child_objectives.len(), 2);
    let mut expected = std::collections::BTreeSet::new();
    for &plan in d.child_objectives.values() {
        let execution = &reference.state().offensive_plan(plan).unwrap().execution;
        assert_eq!(execution.phase, ech_sim::OffensiveExecutionPhase::Paused);
        assert!(!execution.participants.is_empty());
        expected.extend(
            execution
                .participants
                .iter()
                .filter(|p| p.status != ech_sim::OffensiveParticipantStatus::Removed)
                .map(|p| p.unit_id),
        );
    }
    assert_eq!(
        room::operation_units(
            &reference,
            ToolbarContext::OffensivePlan,
            app.world().resource::<FrontLineToolState>(),
            app.world()
                .get_resource::<crate::offensive::OffensiveTool>(),
        )
        .unwrap(),
        expected.into_iter().collect::<Vec<_>>()
    );
    let before = reference.state().clone();
    room_click(&mut app, A::InspectCorps);
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(child)
    );
    room_click(&mut app, A::ParentPlan);
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(army)
    );
    assert!(app.world().resource::<SimulationResource>().state() == &before);

    // A local Corps objective supersedes the assigned plan with a new ID.
    // The inspector must follow that ID without replacing the parent plan.
    room_click(&mut app, A::ResumeOffensive);
    reference
        .apply_player_command(&GameCommand::SetOffensiveExecution {
            issuing_faction,
            plan_id,
            action: ech_sim::OffensiveExecutionAction::Resume,
        })
        .unwrap();
    room_click(&mut app, A::InspectCorps);
    room_click(&mut app, A::EditOffensive);
    let original = reference
        .state()
        .army_delegation(source)
        .unwrap()
        .child_objectives[&child];
    let cells = reference
        .state()
        .offensive_plan(original)
        .unwrap()
        .objective_cells
        .iter()
        .map(|cell| MicroHexCoord::new(1, cell.r()))
        .collect::<Vec<_>>();
    app.world_mut()
        .resource_mut::<crate::offensive::OffensiveTool>()
        .stage_offensive_stroke(reference.state(), &cells);
    app.update();
    room_click(&mut app, A::ConfirmOffensive);
    let outcome = reference
        .apply_player_command(&GameCommand::SetCorpsObjective {
            issuing_faction,
            corps: child,
            objective_cells: cells,
        })
        .unwrap();
    let CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(id)) = outcome
    else {
        panic!("Corps objective: {outcome:?}");
    };
    assert_ne!(id, original);
    let tool = app.world().resource::<crate::offensive::OffensiveTool>();
    assert!(!tool.drawing);
    assert_eq!(tool.selected, Some(id));
    assert_eq!(
        reference.state().army_delegation(source).unwrap().offensive,
        Some(plan_id)
    );
    assert!(reference.state() == app.world().resource::<SimulationResource>().state());
}

#[test]
fn resume_plan_button_releases_only_the_selected_command() {
    let owner = FormationId::new(110);
    let mut app = room_fixture(simulation(), owner);
    let state = app.world().resource::<SimulationResource>().state();
    let unit_ids = state.player_order_units(owner);
    let other = state.player_order_units(FormationId::new(112));
    let target = state
        .map()
        .iter()
        .find(|tile| {
            tile.is_traversable()
                && state.occupants_at(tile.coordinate()).is_empty()
                && state.control_at(tile.coordinate())
                    == Some(ech_sim::TerritorialControl::Controlled(
                        ech_sim::FactionId::SideA,
                    ))
        })
        .unwrap()
        .coordinate();
    app.world_mut()
        .resource_mut::<CommandQueue>()
        .push(GameCommand::PlayerOrder {
            unit_ids: unit_ids.clone(),
            target,
            append: false,
        });
    app.world_mut()
        .resource_mut::<CommandQueue>()
        .push(GameCommand::PlayerOrder {
            unit_ids: other.clone(),
            target,
            append: false,
        });
    app.update();
    let state = app.world().resource::<SimulationResource>().state();
    let retained: Vec<_> = other
        .into_iter()
        .filter(|&id| state.has_player_order(id))
        .collect();
    assert!(!retained.is_empty());
    assert!(unit_ids.iter().any(|&id| state.has_player_order(id)));
    fitted_strip_count(&mut app);
    room_click(&mut app, ToolbarAction::ResumePlan);
    let state = app.world().resource::<SimulationResource>().state();
    assert!(unit_ids.iter().all(|&id| !state.has_player_order(id)));
    assert!(retained.iter().all(|&id| state.has_player_order(id)));
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(owner)
    );
}

#[test]
fn explicit_move_and_attack_can_return_to_contextual_orders_without_escape() {
    let mut app = room_fixture(simulation(), FormationId::new(110));
    room_click(&mut app, ToolbarAction::SelectCombatUnits);
    let selected = app.world().resource::<MapSelection>().units().clone();
    for (button, mode) in [
        (ToolbarAction::Redeploy, ActiveMapTool::Redeploy),
        (ToolbarAction::Move, ActiveMapTool::Move),
        (ToolbarAction::Attack, ActiveMapTool::Attack),
    ] {
        room_click(&mut app, button);
        assert_eq!(*app.world().resource::<ActiveMapTool>(), mode);
        room_click(&mut app, button);
        assert_eq!(
            *app.world().resource::<ActiveMapTool>(),
            ActiveMapTool::None
        );
        assert_eq!(app.world().resource::<MapSelection>().units(), &selected);
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }
}

#[test]
fn redeploy_receipt_progress_overview_halt_and_resume_use_admitted_members() {
    let owner = FormationId::new(110);
    let mut app = room_fixture(simulation(), owner);
    let state = app.world().resource::<SimulationResource>().state();
    let ids = state.player_order_units(owner);
    let target = state
        .map()
        .iter()
        .find(|tile| {
            tile.is_traversable()
                && state.occupants_at(tile.coordinate()).is_empty()
                && state.control_at(tile.coordinate())
                    == Some(ech_sim::TerritorialControl::Controlled(FactionId::SideA))
        })
        .unwrap()
        .coordinate();
    let mut cache = crate::macro_units::MacroUnitCache::default();
    cache.refresh(
        state,
        None,
        crate::combat::CombatVisibilityPolicy::default(),
    );
    let original = cache.summaries.clone();
    room_click(&mut app, ToolbarAction::Redeploy);
    app.world_mut()
        .resource_mut::<CommandQueue>()
        .push(GameCommand::Redeploy {
            unit_ids: ids,
            target,
            append: false,
        });
    app.update();
    let receipt = app.world().resource::<CommandOutcome>();
    assert!(receipt.player_order_redeploy);
    assert_eq!(receipt.player_order_target, Some(target));
    let admitted = receipt
        .player_order
        .as_ref()
        .unwrap()
        .assigned
        .iter()
        .map(|a| a.unit_id)
        .collect::<Vec<_>>();
    assert!(!admitted.is_empty());
    let state = app.world().resource::<SimulationResource>().state();
    let before = state.clone();
    assert!(cache.refresh(
        state,
        None,
        crate::combat::CombatVisibilityPolicy::default()
    ));
    assert_eq!(cache.summaries, original);
    assert_eq!(
        cache
            .summaries
            .values()
            .map(|summary| cache.transport_count(&summary.units))
            .sum::<usize>(),
        admitted.len()
    );
    assert!(!cache.refresh(
        state,
        None,
        crate::combat::CombatVisibilityPolicy::default()
    ));
    let readout = manual::transport_status(state, &admitted, ActiveMapTool::Redeploy).unwrap();
    assert!(readout.contains("Preparing") && readout.contains("ETA"));
    for &id in &admitted {
        let unit = state.unit(id).unwrap();
        assert_eq!(
            crate::units::micro_stacks::activity(unit, state).mark(),
            "»"
        );
        assert!(crate::counter_access::member_label(state, unit).contains("Preparing"));
    }
    assert_eq!(state, &before);
    fitted_strip_count(&mut app);
    room_click(&mut app, ToolbarAction::Halt);
    let state = app.world().resource::<SimulationResource>().state();
    assert!(
        admitted
            .iter()
            .all(|&id| state.redeployment(id).is_none() && state.has_player_order(id))
    );
    assert!(cache.refresh(
        state,
        None,
        crate::combat::CombatVisibilityPolicy::default()
    ));
    assert_eq!(cache.transport_count(&admitted), 0);
    room_click(&mut app, ToolbarAction::ResumePlan);
    let state = app.world().resource::<SimulationResource>().state();
    assert!(admitted.iter().all(|&id| !state.has_player_order(id)));
}

#[test]
fn redeploy_toggle_respects_keyboard_capture_and_keeps_the_whole_formation() {
    let owner = FormationId::new(110);
    let mut app = room_fixture(simulation(), owner);
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<crate::ui_theme::UiInputCapture>();
    let before = app.world().resource::<SimulationResource>().state().clone();
    room_click(&mut app, ToolbarAction::Redeploy);
    assert_eq!(
        *app.world().resource::<ActiveMapTool>(),
        ActiveMapTool::Redeploy
    );
    let button = icon_button(&mut app, ToolbarAction::Redeploy);
    let state = app.world().get::<ToolbarButtonState>(button).unwrap();
    assert!(state.selected);
    assert!(
        ToolbarAction::Redeploy
            .tooltip_message(state)
            .contains("Shortcut: B")
    );
    let world = app.world_mut();
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyB);
    world
        .resource_mut::<crate::ui_theme::UiInputCapture>()
        .set_browser_keyboard(true);
    manual::redeploy_shortcut(world);
    assert_eq!(*world.resource::<ActiveMapTool>(), ActiveMapTool::Redeploy);
    world
        .resource_mut::<crate::ui_theme::UiInputCapture>()
        .set_browser_keyboard(false);
    manual::redeploy_shortcut(world);
    assert_eq!(*world.resource::<ActiveMapTool>(), ActiveMapTool::None);
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(owner)
    );
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
}
