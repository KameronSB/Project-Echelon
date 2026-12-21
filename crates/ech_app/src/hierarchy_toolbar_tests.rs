// Included in toolbar::tests; uses retained UI buttons and the production
// command boundary with a self-contained synthetic authoritative fixture.
fn hierarchy_toolbar_app(simulation: SimulationResource) -> App {
    let mut app = front_line_toolbar_test_app(
        simulation.state().clone(),
        ech_sim::FrontLineOrderId::new(0),
    );
    app.insert_resource(simulation)
        .init_resource::<InspectorState>()
        .init_resource::<crate::hud::HudLayout>()
        .init_resource::<crate::personnel_ui::PersonnelUi>()
        .init_resource::<CombatPanelState>()
        .init_resource::<ActiveMapTool>()
        .init_resource::<CommandQueue>()
        .init_resource::<CommandOutcome>()
        .init_resource::<crate::offensive::OffensiveTool>()
        .init_resource::<Time>()
        .init_resource::<ToolbarTooltipDelay>()
        .add_systems(PreUpdate, crate::clock::apply_queued_commands)
        .add_systems(
            Update,
            (handle_toolbar_buttons, update_button_visuals)
                .chain()
                .after(update_toolbar_nodes),
        );
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(None);
    app.world_mut()
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::UnitSelection);
    app.update();
    app
}

fn select_hierarchy_hqs(app: &mut App, ids: &[u32]) {
    app.world_mut().resource_mut::<MapSelection>().clear_units();
    for &id in ids {
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(id),
            FactionId::SideA,
            true,
        );
    }
    app.update();
}

fn physical_hqs(state: &GameState) -> std::collections::BTreeSet<UnitId> {
    state
        .units()
        .filter(|u| u.role() == UnitRole::Headquarters)
        .map(Unit::id)
        .collect()
}

fn child_ids(state: &GameState, parent: FormationId) -> Vec<FormationId> {
    let mut ids = state
        .oob()
        .effective_children(parent, state.clock().elapsed())
        .iter()
        .map(|record| record.id())
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids
}

fn hierarchy_sandbox() -> SimulationResource {
    let map = ech_core::imported_map::ImportedMap::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy"),
    )
    .unwrap()
    .map;
    SimulationResource::for_player(
        ech_sim::build_northern_italy_scenario(map).unwrap(),
        FactionId::SideA,
    )
}

#[test]
fn hierarchy_sandbox_toolbar_transactions_admit_paused_and_running_without_duplicate_units() {
    for running in [false, true] {
        let mut app = hierarchy_toolbar_app(hierarchy_sandbox());
        let mut clock = crate::clock::ClockControl::default();
        if running {
            crate::clock::apply_clock_button(
                &mut clock,
                crate::clock::ClockButtonAction::PauseToggle,
            );
        }
        app.insert_resource(clock);
        let initial = app.world().resource::<SimulationResource>().state().clone();
        let sources = [112, 115, 130].map(FormationId::new);
        let original_rosters =
            sources.map(|id| initial.effective_operational_manoeuvre_battalion_ids(id));
        select_hierarchy_hqs(&mut app, &[1190, 1290, 1490]);
        interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
        assert!(app.world().resource::<CommandQueue>().is_empty());
        crate::personnel_ui::confirm_review(app.world_mut());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &initial
        );
        app.update();
        let CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            corps_id,
            direct_subordinates,
            ..
        }) = app
            .world()
            .resource::<CommandOutcome>()
            .result
            .clone()
            .unwrap()
        else {
            panic!("legal sandbox Corps must admit");
        };
        assert_eq!(direct_subordinates, sources);
        // The existing Corps remains explicitly selected; the fourth source HQ
        // is added to the physical selection exactly as a Ctrl-left gesture does.
        select_hierarchy_hqs(&mut app, &[1590]);
        interact_icon(&mut app, ToolbarAction::FormArmy, Interaction::Pressed);
        assert!(app.world().resource::<CommandQueue>().is_empty());
        crate::personnel_ui::confirm_review(app.world_mut());
        app.update();
        let CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
            army,
            corps,
            created_corps,
        }) = app
            .world()
            .resource::<CommandOutcome>()
            .result
            .clone()
            .unwrap()
        else {
            panic!("legal sandbox Army must admit");
        };
        let after = app.world().resource::<SimulationResource>().state();
        assert_eq!(created_corps.len(), 1);
        let mut expected_children = vec![corps_id, created_corps[0]];
        expected_children.sort_unstable();
        assert_eq!(corps, expected_children);
        assert_eq!(child_ids(after, army), expected_children);
        assert_eq!(child_ids(after, corps_id), sources);
        assert_eq!(child_ids(after, created_corps[0]), [FormationId::new(140)]);
        for (id, roster) in sources.into_iter().zip(original_rosters) {
            assert_eq!(
                after.effective_operational_manoeuvre_battalion_ids(id),
                roster
            );
            assert_eq!(after.oob().formation(id), initial.oob().formation(id));
        }
        let expected_roster = [112, 115, 130, 140]
            .into_iter()
            .flat_map(|id| {
                initial.effective_operational_manoeuvre_battalion_ids(FormationId::new(id))
            })
            .collect::<std::collections::BTreeSet<_>>();
        let army_roster = after.effective_operational_manoeuvre_battalion_ids(army);
        assert_eq!(army_roster.len(), expected_roster.len());
        assert_eq!(
            army_roster
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            expected_roster
        );
        assert_eq!(after.units().len(), initial.units().len() + 3);
        assert_eq!(physical_hqs(after).len(), physical_hqs(&initial).len() + 3);
        assert_eq!(after.clock(), initial.clock());
        for unit in initial.units() {
            assert_eq!(after.unit(unit.id()), Some(unit));
            assert_eq!(after.order(unit.id()), initial.order(unit.id()));
            assert_eq!(
                after.destination_intent(unit.id()),
                initial.destination_intent(unit.id())
            );
        }
        assert_eq!(
            app.world()
                .resource::<crate::clock::ClockControl>()
                .is_paused(),
            !running
        );
        let stable = after.clone();
        // A retained Pressed interaction and repeated updates may not repeat
        // structural transactions or create incidental Move orders.
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &stable
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }
}

#[test]
fn hierarchy_toolbar_creates_corps_from_hqs_and_explicit_sources_at_admission_only() {
    let mut app = hierarchy_toolbar_app(simulation());
    select_hierarchy_hqs(&mut app, &[1090, 1190]);
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(110));
    app.update();
    let before = app.world().resource::<SimulationResource>().state().clone();
    let mut cache = crate::macro_units::MacroUnitCache::default();
    assert!(cache.refresh(
        &before,
        None,
        crate::combat::CombatVisibilityPolicy::default()
    ));
    let generation = cache.generation;
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
    assert!(app.world().resource::<CommandQueue>().is_empty());
    crate::personnel_ui::confirm_review(app.world_mut());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(!app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(
        app.world()
            .resource::<crate::selection::ContextualOrderFeedback>()
            .message(),
        "Create Corps queued for authoritative admission."
    );
    app.update();
    let CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
        corps_id,
        headquarters_unit,
        direct_subordinates,
        ..
    }) = app
        .world()
        .resource::<CommandOutcome>()
        .result
        .clone()
        .unwrap()
    else {
        panic!("{:?}", app.world().resource::<CommandOutcome>());
    };
    let after = app.world().resource::<SimulationResource>().state();
    assert_eq!(
        direct_subordinates,
        vec![FormationId::new(110), FormationId::new(112)]
    );
    assert_eq!(child_ids(after, corps_id), direct_subordinates);
    assert!(
        app.world()
            .resource::<crate::selection::ContextualOrderFeedback>()
            .message()
            .contains(&format!(
                "Accepted | {} created with 2 direct commands",
                after.oob().formation(corps_id).unwrap().technical_label()
            ))
    );
    assert_eq!(
        after.oob().formation(corps_id).unwrap().hq_unit(),
        Some(headquarters_unit)
    );
    let created = physical_hqs(after)
        .difference(&physical_hqs(&before))
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(created, [headquarters_unit]);
    assert_eq!(after.units().len(), before.units().len() + 1);
    assert_eq!(after.clock(), before.clock());
    for id in &direct_subordinates {
        assert_eq!(
            after.oob().formation(*id).unwrap().administrative_parent(),
            before.oob().formation(*id).unwrap().administrative_parent()
        );
    }
    for unit in before.units() {
        assert_eq!(after.unit(unit.id()), Some(unit));
    }
    assert!(
        app.world()
            .resource::<PresentationInvalidations>()
            .changed_units()
            .contains(&headquarters_unit)
    );
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(corps_id)
    );
    assert!(cache.refresh(
        after,
        None,
        crate::combat::CombatVisibilityPolicy::default()
    ));
    assert_eq!(cache.generation, generation + 1);
    assert!(
        cache
            .summaries
            .values()
            .any(|summary| summary.units.contains(&headquarters_unit))
    );
    assert!(!cache.refresh(
        after,
        None,
        crate::combat::CombatVisibilityPolicy::default()
    ));
    app.update();
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .units()
            .len(),
        before.units().len() + 1
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn hierarchy_toolbar_forms_army_preserving_existing_corps_and_creating_missing_hqs_once() {
    let mut app = hierarchy_toolbar_app(simulation());
    select_hierarchy_hqs(&mut app, &[1090, 1190]);
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
    assert!(app.world().resource::<CommandQueue>().is_empty());
    crate::personnel_ui::confirm_review(app.world_mut());
    app.update();
    let existing_corps = app
        .world()
        .resource::<FormationSelection>()
        .selected()
        .unwrap();
    select_hierarchy_hqs(&mut app, &[1490]);
    let before = app.world().resource::<SimulationResource>().state().clone();
    let existing_record = before.oob().formation(existing_corps).unwrap().clone();
    let existing_children = child_ids(&before, existing_corps);
    interact_icon(&mut app, ToolbarAction::FormArmy, Interaction::Pressed);
    assert!(app.world().resource::<CommandQueue>().is_empty());
    crate::personnel_ui::confirm_review(app.world_mut());
    assert_eq!(
        app.world()
            .resource::<crate::selection::ContextualOrderFeedback>()
            .message(),
        "Form Army queued for authoritative admission."
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    app.update();
    let CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
        army,
        corps,
        created_corps,
    }) = app
        .world()
        .resource::<CommandOutcome>()
        .result
        .clone()
        .unwrap()
    else {
        panic!("{:?}", app.world().resource::<CommandOutcome>());
    };
    let after = app.world().resource::<SimulationResource>().state();
    assert_eq!(created_corps.len(), 1);
    let mut expected_corps = vec![existing_corps, created_corps[0]];
    expected_corps.sort_unstable();
    let mut corps = corps;
    corps.sort_unstable();
    assert_eq!(corps, expected_corps);
    assert_eq!(child_ids(after, army), expected_corps);
    assert!(
        app.world()
            .resource::<crate::selection::ContextualOrderFeedback>()
            .message()
            .contains(&format!(
                "Accepted | {} formed with 2 Corps (1 new)",
                after.oob().formation(army).unwrap().technical_label()
            ))
    );
    assert_eq!(child_ids(after, existing_corps), existing_children);
    assert_eq!(
        after.oob().formation(existing_corps),
        Some(&existing_record)
    );
    assert_eq!(child_ids(after, created_corps[0]), [FormationId::new(130)]);
    assert_eq!(
        after
            .oob()
            .formation(FormationId::new(130))
            .unwrap()
            .administrative_parent(),
        before
            .oob()
            .formation(FormationId::new(130))
            .unwrap()
            .administrative_parent()
    );
    let expected_new_hqs = [army, created_corps[0]]
        .into_iter()
        .map(|id| after.oob().formation(id).unwrap().hq_unit().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    let actual_new_hqs = physical_hqs(after)
        .difference(&physical_hqs(&before))
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(actual_new_hqs, expected_new_hqs);
    assert_eq!(after.units().len(), before.units().len() + 2);
    for id in &expected_new_hqs {
        assert!(
            app.world()
                .resource::<PresentationInvalidations>()
                .changed_units()
                .contains(id)
        );
    }
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(army)
    );
    let after = after.clone();
    app.update();
    assert_eq!(app.world().resource::<SimulationResource>().state(), &after);
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn hierarchy_toolbar_rejects_battalion_mix_and_actor_mismatch_without_silent_exclusions() {
    for (sim, ids, reason) in [
        (simulation(), vec![1090, 1190, 1001], "Battalion"),
        (
            SimulationResource::for_player(simulation().state().clone(), FactionId::SideB),
            vec![1090, 1190],
            "cannot issue",
        ),
        (hierarchy_sandbox(), vec![1190, 2090], "different factions"),
        (hierarchy_sandbox(), vec![2190, 2290], "cannot issue"),
    ] {
        let mut app = hierarchy_toolbar_app(sim);
        select_hierarchy_hqs(&mut app, &ids);
        let before = app.world().resource::<SimulationResource>().state().clone();
        for action in [ToolbarAction::CreateCorps, ToolbarAction::FormArmy] {
            let button = icon_button(&mut app, action);
            let state = app.world().get::<ToolbarButtonState>(button).unwrap();
            assert!(!state.enabled);
            assert!(state.disabled_reason.as_ref().unwrap().contains(reason));
            interact_icon(&mut app, action, Interaction::Pressed);
            assert!(
                app.world()
                    .resource::<crate::selection::ContextualOrderFeedback>()
                    .message()
                    .contains(reason)
            );
            app.update();
            assert!(app.world().resource::<CommandQueue>().is_empty());
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
        }
    }
}

#[test]
fn hierarchy_toolbar_admission_revalidates_pending_sources_and_preserves_new_offensive() {
    let mut state = simulation().state().clone();
    state
        .enable_personnel(ech_sim::PersonnelConfig::v1(
            [ech_sim::PersonnelPools::new(0, 50_000, 5_000, 2_000); 2],
            ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    state.enable_named_commanders(17).unwrap();
    let mut app = hierarchy_toolbar_app(SimulationResource::new(state));
    select_hierarchy_hqs(&mut app, &[1090, 1190]);
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
    assert!(app.world().resource::<CommandQueue>().is_empty());
    crate::personnel_ui::confirm_review(app.world_mut());
    assert!(!app.world().resource::<CommandQueue>().is_empty());
    let mut changed = app.world().resource::<SimulationResource>().state().clone();
    let source = install_provisional_front_lines(&mut changed).unwrap()[0];
    assert!(matches!(
        changed.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)],
        }),
        CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(_))
    ));
    app.insert_resource(SimulationResource::new(changed.clone()));
    app.update();
    assert!(matches!(
        app.world().resource::<CommandOutcome>().result,
        Some(CommandResult::CorpsCreation(
            ech_sim::CorpsCreationResult::Created { .. }
        ))
    ));
    let after = app.world().resource::<SimulationResource>().state();
    assert_eq!(
        after.offensive_plan_for_source(source),
        changed.offensive_plan_for_source(source)
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    for unit in changed.units() {
        assert_eq!(after.unit(unit.id()).unwrap().position(), unit.position());
    }
}

#[test]
fn hierarchy_toolbar_admission_revalidates_pending_sources_and_reports_operational_rejection() {
    let mut app = hierarchy_toolbar_app(simulation());
    select_hierarchy_hqs(&mut app, &[1090, 1190]);
    interact_icon(&mut app, ToolbarAction::CreateCorps, Interaction::Pressed);
    assert!(app.world().resource::<CommandQueue>().is_empty());
    crate::personnel_ui::confirm_review(app.world_mut());
    assert!(!app.world().resource::<CommandQueue>().is_empty());
    let mut changed = app.world().resource::<SimulationResource>().state().clone();
    let source = install_provisional_front_lines(&mut changed).unwrap()[0];
    assert!(matches!(
        changed.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)],
        }),
        CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(_))
    ));
    app.insert_resource(SimulationResource::new(changed.clone()));
    app.update();
    assert!(matches!(
        app.world().resource::<CommandOutcome>().result,
        Some(CommandResult::CorpsCreation(
            ech_sim::CorpsCreationResult::Rejected(
                ech_sim::CorpsCreationRejection::OperationalConflict(_)
            )
        ))
    ));
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &changed
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert!(
        app.world()
            .resource::<crate::selection::ContextualOrderFeedback>()
            .message()
            .contains("Resolve that responsibility")
    );
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<Vec<_>>(),
        [UnitId::new(1090), UnitId::new(1190)]
    );
}
