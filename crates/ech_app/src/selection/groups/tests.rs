use super::*;

fn fixture() -> App {
    let mut app = App::new();
    app.init_resource::<MapSelection>()
        .init_resource::<FormationSelection>()
        .init_resource::<InspectorState>()
        .init_resource::<ContextualOrderFeedback>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<UiInputCapture>()
        .init_resource::<crate::simulation::CommandQueue>()
        .insert_resource(SimulationResource::provisional());
    app.world_mut().spawn((
        PrimaryWindow,
        Window {
            focused: true,
            ..default()
        },
    ));
    install(&mut app);
    app
}

fn chord(app: &mut App, modifier: KeyCode, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(modifier);
    keys.press(key);
    app.update();
}

fn command(app: &mut App, id: u32) {
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(id));
    app.world_mut()
        .resource_mut::<InspectorState>()
        .focus_formation();
}

fn unit(app: &mut App, id: u32) {
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(id),
        FactionId::SideA,
        false,
    );
    app.world_mut()
        .resource_mut::<InspectorState>()
        .focus_unit();
}

#[test]
fn selection_groups_restore_exact_mixed_hq_and_command_focus_for_all_ten_slots() {
    let mut app = fixture();
    let before = app.world().resource::<SimulationResource>().state().clone();
    for key in DIGITS {
        unit(&mut app, 1090);
        command(&mut app, 115);
        chord(&mut app, KeyCode::ControlLeft, key);
        command(&mut app, 110);
        unit(&mut app, 1002);
        chord(&mut app, KeyCode::AltRight, key);
        assert_eq!(
            app.world()
                .resource::<MapSelection>()
                .single_selected_unit(),
            Some(UnitId::new(1090))
        );
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            Some(FormationId::new(115))
        );
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Formation
        );
    }
    assert!(app.world().resource::<SimulationResource>().state() == &before);
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

#[test]
fn selection_groups_require_focus_permitted_identity_and_no_active_text_or_pointer() {
    let mut app = fixture();
    unit(&mut app, 1001);
    chord(&mut app, KeyCode::ControlRight, KeyCode::Digit1);
    unit(&mut app, 1002);
    let current = |app: &App| {
        app.world()
            .resource::<MapSelection>()
            .single_selected_unit()
    };
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
    chord(&mut app, KeyCode::AltLeft, KeyCode::Digit1);
    assert_eq!(current(&app), Some(UnitId::new(1002)));
    app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
    app.world_mut()
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(true);
    chord(&mut app, KeyCode::ControlLeft, KeyCode::Digit1);
    chord(&mut app, KeyCode::AltLeft, KeyCode::Digit1);
    assert_eq!(current(&app), Some(UnitId::new(1002)));
    app.world_mut()
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(false);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    chord(&mut app, KeyCode::AltLeft, KeyCode::Digit1);
    assert_eq!(current(&app), Some(UnitId::new(1002)));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .reset_all();
    app.insert_resource(CombatVisibilityPolicy::for_factions(false, true));
    chord(&mut app, KeyCode::AltLeft, KeyCode::Digit1);
    assert_eq!(current(&app), Some(UnitId::new(1002)));
    app.insert_resource(CombatVisibilityPolicy::default());
    chord(&mut app, KeyCode::AltLeft, KeyCode::Digit1);
    assert_eq!(current(&app), Some(UnitId::new(1001)));
    assert!(app.world().resource::<FormationSelection>().is_empty());
}

#[test]
fn selection_groups_clear_empty_slots_and_reset_on_sandbox_country_change() {
    let mut app = fixture();
    crate::session::install_control_switch_test_session(app.world_mut());
    command(&mut app, 110);
    chord(&mut app, KeyCode::ControlLeft, KeyCode::Digit0);
    assert!(app.world().resource::<SelectionGroups>().slots[0].is_some());
    app.world_mut().resource_mut::<FormationSelection>().clear();
    chord(&mut app, KeyCode::ControlLeft, KeyCode::Digit0);
    assert!(app.world().resource::<SelectionGroups>().slots[0].is_none());
    command(&mut app, 110);
    chord(&mut app, KeyCode::ControlLeft, KeyCode::Digit5);
    assert!(app.world().resource::<SelectionGroups>().slots[5].is_some());
    crate::session::switch_controlled_faction(app.world_mut(), FactionId::SideB);
    assert!(
        app.world()
            .resource::<SelectionGroups>()
            .slots
            .iter()
            .all(Option::is_none)
    );
    chord(&mut app, KeyCode::AltLeft, KeyCode::Digit5);
    assert!(app.world().resource::<FormationSelection>().is_empty());
}

#[test]
fn selection_groups_reject_stale_commands_and_foreign_sources_without_partial_recall() {
    let mut app = fixture();
    command(&mut app, 110);
    unit(&mut app, 1001);
    chord(&mut app, KeyCode::ControlLeft, KeyCode::Digit4);
    let mut groups = app.world_mut().resource_mut::<SelectionGroups>();
    groups.slots[4]
        .as_mut()
        .unwrap()
        .commands
        .push(FormationId::new(999999));
    command(&mut app, 130);
    unit(&mut app, 1002);
    chord(&mut app, KeyCode::AltLeft, KeyCode::Digit4);
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .single_selected_unit(),
        Some(UnitId::new(1002))
    );
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(FormationId::new(130))
    );
    command(&mut app, 210);
    chord(&mut app, KeyCode::ControlLeft, KeyCode::Digit2);
    assert!(app.world().resource::<SelectionGroups>().slots[2].is_none());
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}
