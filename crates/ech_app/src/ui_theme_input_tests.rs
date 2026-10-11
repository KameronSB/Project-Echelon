use super::*;

fn input_app() -> App {
    let mut app = App::new();
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<UiInputCapture>()
        .add_systems(Update, route_ui_input);
    let mut window = Window::default();
    window.resolution.set(1920.0, 1080.0);
    window.set_physical_cursor_position(Some(bevy::math::DVec2::new(400.0, 300.0)));
    app.world_mut().spawn((window, PrimaryWindow));
    app
}

fn button(app: &mut App, y: f32) -> Entity {
    app.world_mut()
        .spawn((
            Button,
            Node::default(),
            ComputedNode {
                size: Vec2::new(120.0, 30.0),
                ..default()
            },
            UiGlobalTransform::from_xy(100.0, y),
            InheritedVisibility::VISIBLE,
            Visibility::Visible,
            UiButtonEnabled(true),
        ))
        .id()
}

fn keyboard_frame(app: &mut App, pressed: &[KeyCode]) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    for key in pressed {
        keys.press(*key);
    }
    app.update();
}

#[test]
fn keyboard_traversal_skips_disabled_and_hidden_buttons_in_rendered_order() {
    let mut app = input_app();
    let disabled = button(&mut app, 10.0);
    app.world_mut()
        .entity_mut(disabled)
        .insert(UiButtonEnabled(false));
    let hidden = button(&mut app, 0.0);
    app.world_mut()
        .entity_mut(hidden)
        .insert(Visibility::Hidden);
    let hidden_parent = button(&mut app, 5.0);
    app.world_mut()
        .entity_mut(hidden_parent)
        .insert(InheritedVisibility::HIDDEN);
    let absent = button(&mut app, 7.0);
    app.world_mut().entity_mut(absent).insert(Node {
        display: Display::None,
        ..default()
    });
    let first = button(&mut app, 20.0);
    let second = button(&mut app, 40.0);

    keyboard_frame(&mut app, &[KeyCode::Tab]);
    assert_eq!(
        app.world().resource::<UiInputCapture>().focused,
        Some(first)
    );
    keyboard_frame(&mut app, &[KeyCode::Tab]);
    assert_eq!(
        app.world().resource::<UiInputCapture>().focused,
        Some(second)
    );
    keyboard_frame(&mut app, &[KeyCode::ShiftLeft, KeyCode::Tab]);
    assert_eq!(
        app.world().resource::<UiInputCapture>().focused,
        Some(first)
    );
    keyboard_frame(&mut app, &[KeyCode::Enter]);
    assert_eq!(
        app.world().get::<Interaction>(first),
        Some(&Interaction::Pressed)
    );
    for entity in [disabled, hidden, hidden_parent, absent, second] {
        assert_eq!(
            app.world().get::<Interaction>(entity),
            Some(&Interaction::None)
        );
    }
    keyboard_frame(&mut app, &[]);
    assert_eq!(
        app.world().get::<Interaction>(first),
        Some(&Interaction::None)
    );
    app.world_mut()
        .entity_mut(first)
        .insert(UiButtonEnabled(false));
    keyboard_frame(&mut app, &[]);
    assert!(!app.world().resource::<UiInputCapture>().keyboard_focused());
}

#[test]
fn enter_and_space_share_button_interaction_and_escape_consumes_only_its_frame() {
    let mut app = input_app();
    let action = button(&mut app, 20.0);
    keyboard_frame(&mut app, &[KeyCode::Tab]);
    keyboard_frame(&mut app, &[KeyCode::Space]);
    assert_eq!(
        app.world().get::<Interaction>(action),
        Some(&Interaction::Pressed)
    );
    keyboard_frame(&mut app, &[KeyCode::Escape]);
    let capture = app.world().resource::<UiInputCapture>();
    assert_eq!(capture.focused, None);
    assert!(
        capture.keyboard_focused(),
        "Escape must not activate a map shortcut in the same frame"
    );
    assert_eq!(
        app.world().get::<Interaction>(action),
        Some(&Interaction::None)
    );
    keyboard_frame(&mut app, &[]);
    assert!(!app.world().resource::<UiInputCapture>().keyboard_focused());
}

fn cursor(app: &mut App, point: Vec2) {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
    query
        .single_mut(world)
        .unwrap()
        .set_physical_cursor_position(Some(point.as_dvec2()));
}

#[test]
fn empty_fullscreen_root_leaves_map_open_and_panel_drag_captures_through_release() {
    let mut app = input_app();
    app.world_mut().spawn((
        Node::default(),
        ComputedNode {
            size: Vec2::new(1920.0, 1080.0),
            ..default()
        },
        UiGlobalTransform::from_xy(960.0, 540.0),
        Visibility::Visible,
        InheritedVisibility::VISIBLE,
    ));
    app.update();
    assert!(
        !app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );

    let panel = app
        .world_mut()
        .spawn((
            Node::default(),
            ComputedNode {
                size: Vec2::new(300.0, 200.0),
                ..default()
            },
            UiGlobalTransform::from_xy(200.0, 150.0),
            Visibility::Visible,
            InheritedVisibility::VISIBLE,
            UiPointerSurface,
        ))
        .id();
    cursor(&mut app, Vec2::new(200.0, 150.0));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
    cursor(&mut app, Vec2::new(1000.0, 700.0));
    app.world_mut().entity_mut(panel).insert(Visibility::Hidden);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
    app.update();
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    app.update();
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
    app.update();
    assert!(
        !app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
}

#[test]
fn battle_surface_retains_shortcut_focus_until_map_click_escape_or_close() {
    let mut app = input_app();
    let panel = app
        .world_mut()
        .spawn((
            Node::default(),
            ComputedNode {
                size: Vec2::new(300.0, 200.0),
                ..default()
            },
            UiGlobalTransform::from_xy(200.0, 150.0),
            Visibility::Visible,
            InheritedVisibility::VISIBLE,
            UiPointerSurface,
            UiKeyboardSurface,
        ))
        .id();
    cursor(&mut app, Vec2::new(200.0, 150.0));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    assert!(app.world().resource::<UiInputCapture>().keyboard_focused());
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .reset_all();
    cursor(&mut app, Vec2::new(1000.0, 700.0));
    keyboard_frame(&mut app, &[KeyCode::Space]);
    assert!(
        app.world().resource::<UiInputCapture>().keyboard_focused(),
        "panel-origin Space must not change time"
    );
    keyboard_frame(&mut app, &[KeyCode::Escape]);
    assert!(
        app.world().resource::<UiInputCapture>().keyboard_focused(),
        "escape release frame is consumed"
    );
    keyboard_frame(&mut app, &[]);
    assert!(!app.world().resource::<UiInputCapture>().keyboard_focused());
    cursor(&mut app, Vec2::new(200.0, 150.0));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .reset_all();
    app.world_mut().entity_mut(panel).insert(Visibility::Hidden);
    app.update();
    assert!(
        !app.world().resource::<UiInputCapture>().keyboard_focused(),
        "closed window releases shortcut focus"
    );
    app.world_mut()
        .entity_mut(panel)
        .insert(Visibility::Visible);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .reset_all();
    cursor(&mut app, Vec2::new(1000.0, 700.0));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    assert!(
        !app.world().resource::<UiInputCapture>().keyboard_focused(),
        "explicit map click restores gameplay shortcuts"
    );
}

#[test]
fn clipped_surface_uses_only_the_drawn_area_for_pointer_capture() {
    let mut app = input_app();
    app.world_mut().spawn((
        Node::default(),
        ComputedNode {
            size: Vec2::new(300., 200.),
            ..default()
        },
        UiGlobalTransform::from_xy(200., 150.),
        InheritedVisibility::VISIBLE,
        Visibility::Visible,
        UiPointerSurface,
        CalculatedClip {
            clip: Rect::from_corners(Vec2::new(50., 50.), Vec2::new(350., 130.)),
        },
    ));
    cursor(&mut app, Vec2::new(200., 200.));
    app.update();
    assert!(
        !app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer(),
        "a clipped-away child must leave the map accessible"
    );
    cursor(&mut app, Vec2::new(200., 100.));
    app.update();
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
}

#[test]
fn clipped_buttons_leave_keyboard_traversal_and_release_stale_focus() {
    let mut app = input_app();
    let clipped = button(&mut app, 20.);
    app.world_mut().entity_mut(clipped).insert(CalculatedClip {
        clip: Rect::from_corners(Vec2::new(0., 100.), Vec2::new(200., 200.)),
    });
    let shown = button(&mut app, 150.);
    keyboard_frame(&mut app, &[KeyCode::Tab]);
    assert_eq!(
        app.world().resource::<UiInputCapture>().focused,
        Some(shown)
    );
    app.world_mut().entity_mut(shown).insert(CalculatedClip {
        clip: Rect::from_corners(Vec2::new(0., 300.), Vec2::new(200., 400.)),
    });
    keyboard_frame(&mut app, &[KeyCode::Space]);
    assert!(!app.world().resource::<UiInputCapture>().keyboard_focused());
    assert_eq!(
        app.world().get::<Interaction>(shown),
        Some(&Interaction::None)
    );
    assert_eq!(
        app.world().get::<Interaction>(clipped),
        Some(&Interaction::None)
    );
}
