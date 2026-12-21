use super::*;
use bevy::ecs::system::RunSystemOnce;
use ech_sim::{FactionId, FrozenSimulation};

fn app() -> App {
    let mut app = App::new();
    app.insert_resource(SimulationResource::provisional())
        .init_resource::<BattleGroupUi>()
        .init_resource::<FormationSelection>()
        .init_resource::<InspectorState>()
        .init_resource::<MapSelection>()
        .init_resource::<CommandQueue>()
        .init_resource::<CommandOutcome>()
        .init_resource::<crate::ui_theme::OperationalUiTheme>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_message::<KeyboardInput>()
        .add_systems(
            PreUpdate,
            (edit_fields, crate::clock::apply_queued_commands).chain(),
        )
        .add_systems(
            Update,
            (
                open_from_toolbar,
                interact,
                observe_outcome,
                update_inspector_button,
                rebuild_dialog,
            )
                .chain(),
        );
    app.world_mut().spawn((
        crate::toolbar::ToolbarAction::CreateBattleGroup,
        Interaction::None,
    ));
    app
}

#[test]
fn battle_group_controls_existing_host_members_are_never_owned_loans_and_visibility_revokes_dialog()
{
    let mut app = app();
    select(&mut app, &[1010, 1001]);
    open(&mut app);
    let ui = app.world().resource::<BattleGroupUi>();
    let preview = ui.preview.as_ref().unwrap();
    assert_eq!(preview.roster.len(), 4);
    assert_eq!(
        preview
            .roster
            .iter()
            .filter(|member| member.loan)
            .map(|member| member.unit_id)
            .collect::<Vec<_>>(),
        vec![UnitId::new(1001)]
    );
    press(&mut app, Action::Confirm);
    let state = app.world().resource::<SimulationResource>().state();
    assert_eq!(
        state
            .battle_group_for_host(FormationId::new(112))
            .unwrap()
            .loans
            .iter()
            .map(|loan| loan.unit_id)
            .collect::<Vec<_>>(),
        vec![UnitId::new(1001)]
    );
    let before = state.clone();
    app.insert_resource(crate::combat::CombatVisibilityPolicy::for_factions(
        false, true,
    ));
    app.update();
    assert!(!app.world().resource::<BattleGroupUi>().open);
    select(&mut app, &[1010]);
    for mut interaction in app
        .world_mut()
        .query_filtered::<&mut Interaction, With<crate::toolbar::ToolbarAction>>()
        .iter_mut(app.world_mut())
    {
        *interaction = Interaction::Pressed;
    }
    app.update();
    assert!(
        !app.world().resource::<BattleGroupUi>().open,
        "retained hidden selection must not reveal roster"
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn direct_loan_reviews_exact_batch_and_returns_without_changing_organic_parentage() {
    let mut app = app();
    let host = FormationId::new(112);
    let selected = [UnitId::new(1001), UnitId::new(1002)];
    select(&mut app, &[1001, 1002]);
    let before = app.world().resource::<SimulationResource>().state().clone();
    open_direct_loan(app.world_mut(), host, &selected).unwrap();
    let ui = app.world().resource::<BattleGroupUi>();
    assert_eq!(ui.host, Some(host));
    let preview = ui.preview.as_ref().unwrap();
    assert_eq!(
        preview
            .roster
            .iter()
            .filter(|member| member.loan)
            .map(|member| member.unit_id)
            .collect::<Vec<_>>(),
        selected
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    app.update();
    press(&mut app, Action::Confirm);
    let state = app.world().resource::<SimulationResource>().state();
    assert_eq!(state.battle_group_for_host(host).unwrap().loans.len(), 2);
    for &unit in &selected {
        let formation = state.oob().battalion_formation_for_unit(unit).unwrap().id();
        assert_eq!(
            state.oob().administrative_parent(formation),
            before.oob().administrative_parent(formation)
        );
        assert_eq!(
            state
                .oob()
                .effective_parent(formation, state.clock().elapsed())
                .unwrap()
                .id(),
            host
        );
    }
    press(&mut app, Action::Close);
    select(&mut app, &[1001, 1002]);
    let attached = app.world().resource::<SimulationResource>().state().clone();
    open_direct_loan(app.world_mut(), host, &selected).unwrap();
    let ui = app.world().resource::<BattleGroupUi>();
    assert_eq!(ui.removals, selected);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &attached
    );
    app.update();
    press(&mut app, Action::Confirm);
    let state = app.world().resource::<SimulationResource>().state();
    for &unit in &selected {
        let formation = state.oob().battalion_formation_for_unit(unit).unwrap().id();
        let parent = before
            .oob()
            .effective_parent(formation, before.clock().elapsed())
            .unwrap()
            .id();
        assert_eq!(
            state
                .oob()
                .effective_parent(formation, state.clock().elapsed())
                .unwrap()
                .id(),
            parent
        );
    }
}

#[test]
fn direct_loan_refuses_mixed_host_members_instead_of_silently_dropping_sources() {
    let mut app = app();
    select(&mut app, &[1001, 1010]);
    let before = app.world().resource::<SimulationResource>().state().clone();
    let error = open_direct_loan(
        app.world_mut(),
        FormationId::new(112),
        &[UnitId::new(1001), UnitId::new(1010)],
    )
    .unwrap_err();
    assert!(error.contains("current host members"));
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(!app.world().resource::<BattleGroupUi>().open);
}

fn select(app: &mut App, ids: &[u32]) {
    let ids = ids.iter().copied().map(UnitId::new).collect::<Vec<_>>();
    app.world_mut()
        .run_system_once(
            move |mut context: crate::selection::SelectionContext,
                  simulation: Res<SimulationResource>,
                  mut selection: ResMut<MapSelection>,
                  mut inspector: ResMut<InspectorState>| {
                for id in &ids {
                    assert!(
                        context.select_physical_unit(
                            *id,
                            &simulation,
                            crate::combat::CombatVisibilityPolicy::default(),
                            &mut selection,
                            &mut inspector,
                            crate::selection::SelectionModifiers {
                                control: true,
                                shift: false
                            }
                            .counter_unit_action(false)
                        )
                    );
                }
            },
        )
        .unwrap();
}

fn open(app: &mut App) {
    for mut interaction in app
        .world_mut()
        .query_filtered::<&mut Interaction, With<crate::toolbar::ToolbarAction>>()
        .iter_mut(app.world_mut())
    {
        *interaction = Interaction::Pressed;
    }
    app.update();
    for mut interaction in app
        .world_mut()
        .query_filtered::<&mut Interaction, With<crate::toolbar::ToolbarAction>>()
        .iter_mut(app.world_mut())
    {
        *interaction = Interaction::None;
    }
    while app.world().resource::<BattleGroupUi>().host != Some(FormationId::new(112)) {
        press(app, Action::NextHost);
    }
}

fn press(app: &mut App, action: Action) {
    let entity = app
        .world_mut()
        .query::<(Entity, &Action, &crate::ui_theme::UiButtonEnabled)>()
        .iter(app.world())
        .find_map(|(entity, candidate, enabled)| {
            (*candidate == action && enabled.0).then_some(entity)
        })
        .unwrap_or_else(|| panic!("enabled production control {action:?}"));
    app.world_mut()
        .entity_mut(entity)
        .insert(Interaction::Pressed);
    app.update();
    if let Ok(mut entity) = app.world_mut().get_entity_mut(entity) {
        entity.insert(Interaction::None);
    }
    app.update();
}

fn text(app: &mut App, field: Action, value: &str) {
    press(app, field);
    for _ in 0..64 {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Backspace,
            logical_key: bevy::input::keyboard::Key::Backspace,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::KeyA,
        logical_key: bevy::input::keyboard::Key::Character(value.into()),
        state: ButtonState::Pressed,
        text: Some(value.into()),
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
}

#[test]
fn battle_group_controls_two_sources_detach_restart_expire_without_physical_changes() {
    let mut app = app();
    let before = app.world().resource::<SimulationResource>().state().clone();
    select(&mut app, &[1001, 1004]);
    open(&mut app);
    text(&mut app, Action::EditName, "Birch group");
    text(&mut app, Action::EditDuration, "3");
    press(&mut app, Action::Preview);
    let preview = app
        .world()
        .resource::<BattleGroupUi>()
        .preview
        .as_ref()
        .unwrap();
    assert_eq!(preview.roster.len(), 5);
    assert_eq!(
        preview.roster.iter().filter(|member| member.loan).count(),
        2
    );
    assert_eq!(
        preview
            .roster
            .iter()
            .filter(|member| member.loan)
            .map(|member| member.source)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        2
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    press(&mut app, Action::Confirm);
    let state = app.world().resource::<SimulationResource>().state();
    let group = state.battle_group_for_host(FormationId::new(112)).unwrap();
    assert_eq!(group.name, "Birch group");
    assert_eq!(group.expires_at, Some(ech_sim::SimTick::new(3)));
    assert_eq!(
        state.units().collect::<Vec<_>>(),
        before.units().collect::<Vec<_>>()
    );
    assert_eq!(state.supply_state(), before.supply_state());
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(FormationId::new(112))
    );
    press(&mut app, Action::Toggle(UnitId::new(1001)));
    press(&mut app, Action::Preview);
    press(&mut app, Action::Confirm);
    let state = app.world().resource::<SimulationResource>().state();
    assert_eq!(
        state
            .battle_group_for_host(FormationId::new(112))
            .unwrap()
            .loans
            .len(),
        1
    );
    assert!(
        !state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(112))
            .contains(&UnitId::new(1001))
    );
    let frozen = FrozenSimulation::capture(state).unwrap();
    let mut restored = frozen.restore(state.map().clone()).unwrap();
    assert_eq!(&restored, state);
    for _ in 0..3 {
        restored.advance_one_tick();
    }
    assert!(
        restored
            .battle_group_for_host(FormationId::new(112))
            .is_none()
    );
    assert!(restored.oob().formation(FormationId::new(112)).is_some());
    assert!(restored.unit(UnitId::new(1190)).is_some());
}

#[test]
fn battle_group_controls_idle_are_cached_and_stale_confirmation_preserves_authority() {
    let mut app = app();
    select(&mut app, &[1001, 1004]);
    open(&mut app);
    let count = app.world().resource::<BattleGroupUi>().preview_runs;
    let rebuilds = app.world().resource::<BattleGroupUi>().dialog_rebuilds;
    let before = app.world().resource::<SimulationResource>().state().clone();
    for _ in 0..120 {
        app.update();
    }
    assert_eq!(app.world().resource::<BattleGroupUi>().preview_runs, count);
    assert_eq!(
        app.world().resource::<BattleGroupUi>().dialog_rebuilds,
        rebuilds
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .advance_one_tick();
    let before = app.world().resource::<SimulationResource>().state().clone();
    press(&mut app, Action::Confirm);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(
        app.world()
            .resource::<BattleGroupUi>()
            .feedback
            .contains("Rejected")
    );
    assert!(app.world().resource::<BattleGroupUi>().preview.is_none());
}

#[test]
fn battle_group_controls_reject_hq_mixed_faction_and_read_only_enemy_host() {
    let mut app = app();
    select(&mut app, &[1090]);
    assert!(
        selection_unavailable(
            app.world().resource::<SimulationResource>(),
            app.world().resource::<MapSelection>()
        )
        .unwrap()
        .contains("Battalions only")
    );
    let state = app.world().resource::<SimulationResource>().state().clone();
    app.insert_resource(SimulationResource::for_player(state, FactionId::SideA));
    assert!(!eligible_host(
        app.world().resource::<SimulationResource>(),
        FormationId::new(210)
    ));
}

#[test]
fn battle_group_controls_require_whole_plan_handoff_then_rename_and_dissolve() {
    let mut app = app();
    let simulation = app.world().resource::<SimulationResource>();
    let state = simulation.state();
    let preview = state
        .map()
        .iter()
        .find_map(|tile| {
            state
                .preview_formation_relocation(ech_sim::RelocationRequest {
                    issuing_faction: FactionId::SideA,
                    formation: FormationId::new(112),
                    hq_destination: tile.coordinate(),
                    facing: ech_sim::HexDirection::East,
                })
                .ok()
        })
        .expect("legal host relocation");
    assert!(matches!(
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&ech_sim::GameCommand::RepositionFormation {
                preview: Box::new(preview)
            }),
        ech_sim::CommandResult::FormationRelocation(
            ech_sim::RelocationCommandResult::Accepted { .. }
        )
    ));
    select(&mut app, &[1001, 1004]);
    open(&mut app);
    assert!(
        !app.world()
            .resource::<BattleGroupUi>()
            .preview
            .as_ref()
            .unwrap()
            .required_handoffs
            .is_empty()
    );
    assert!(
        app.world_mut()
            .query::<(&Action, &crate::ui_theme::UiButtonEnabled)>()
            .iter(app.world())
            .any(|(action, enabled)| *action == Action::Confirm && !enabled.0)
    );
    let before = app.world().resource::<SimulationResource>().state().clone();
    press(&mut app, Action::ApproveHandoffs);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before,
        "approval itself is client local"
    );
    press(&mut app, Action::Confirm);
    text(&mut app, Action::EditName, "Birch renamed");
    press(&mut app, Action::Preview);
    press(&mut app, Action::Confirm);
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .battle_group_for_host(FormationId::new(112))
            .unwrap()
            .name,
        "Birch renamed"
    );
    press(&mut app, Action::Dissolve);
    press(&mut app, Action::Confirm);
    let state = app.world().resource::<SimulationResource>().state();
    assert!(state.battle_group_for_host(FormationId::new(112)).is_none());
    assert_eq!(
        state.units().collect::<Vec<_>>(),
        before.units().collect::<Vec<_>>()
    );
    assert_eq!(
        state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(112))
            .len(),
        3
    );
}
