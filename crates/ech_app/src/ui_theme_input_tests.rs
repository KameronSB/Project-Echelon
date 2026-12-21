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
fn focus_ring_preserves_selected_borders_and_layout_on_traversal_and_escape() {
    let mut app = input_app();
    app.init_resource::<OperationalUiTheme>()
        .add_systems(PostUpdate, show_keyboard_focus);
    let first = button(&mut app, 20.);
    let second = button(&mut app, 40.);
    let selected = BorderColor::all(BRASS);
    let border = UiRect::bottom(px(3.));
    app.world_mut().entity_mut(first).insert((
        Node {
            border,
            ..default()
        },
        selected,
    ));
    for (key, active) in [
        (KeyCode::Tab, Some(first)),
        (KeyCode::Tab, Some(second)),
        (KeyCode::Escape, None),
    ] {
        keyboard_frame(&mut app, &[key]);
        assert_eq!(app.world().get::<Node>(first).unwrap().border, border);
        assert_eq!(app.world().get::<BorderColor>(first), Some(&selected));
        for id in [first, second] {
            let visible = app
                .world()
                .get::<bevy::ui::Outline>(id)
                .is_some_and(|ring| ring.color != Color::NONE);
            assert_eq!(visible, Some(id) == active);
        }
    }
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
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_counter_click()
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
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_counter_click()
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
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_counter_click(),
        "closed panel release cannot select a projected counter"
    );
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
    app.update();
    assert!(
        !app.world()
            .resource::<UiInputCapture>()
            .blocks_counter_click()
    );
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
        CalculatedClip::default().with_rect(
            Rect::from_corners(Vec2::new(50., 50.), Vec2::new(350., 130.)),
            &UiGlobalTransform::default(),
        ),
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
    app.world_mut()
        .entity_mut(clipped)
        .insert(CalculatedClip::default().with_rect(
            Rect::from_corners(Vec2::new(0., 100.), Vec2::new(200., 200.)),
            &UiGlobalTransform::default(),
        ));
    let shown = button(&mut app, 150.);
    keyboard_frame(&mut app, &[KeyCode::Tab]);
    assert_eq!(
        app.world().resource::<UiInputCapture>().focused,
        Some(shown)
    );
    app.world_mut()
        .entity_mut(shown)
        .insert(CalculatedClip::default().with_rect(
            Rect::from_corners(Vec2::new(0., 300.), Vec2::new(200., 400.)),
            &UiGlobalTransform::default(),
        ));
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

#[test]
fn compatibility_button_retains_native_focus_requirements_and_explicit_overrides() {
    let mut app = App::new();
    let native = app.world_mut().spawn(Button).id();
    assert!(app.world().get::<Node>(native).is_some());
    assert_eq!(
        app.world().get::<bevy::ui::FocusPolicy>(native),
        Some(&bevy::ui::FocusPolicy::Block)
    );
    assert_eq!(
        app.world().get::<Interaction>(native),
        Some(&Interaction::None)
    );
    assert!(
        app.world()
            .get::<bevy::ui::DeprecatedInteraction>(native)
            .is_some(),
        "the engine focus backend must see its original component identity"
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<Button>>()
            .iter(app.world())
            .count(),
        1
    );

    let pass = app
        .world_mut()
        .spawn((Button, bevy::ui::FocusPolicy::Pass, Interaction::Hovered))
        .id();
    assert_eq!(
        app.world().get::<bevy::ui::FocusPolicy>(pass),
        Some(&bevy::ui::FocusPolicy::Pass)
    );
    assert_eq!(
        app.world().get::<Interaction>(pass),
        Some(&Interaction::Hovered)
    );
}

#[derive(Default, Resource)]
struct NativeButtonActivations(usize);

fn count_native_button_activations(
    interactions: Query<&Interaction, (With<Button>, Changed<Interaction>)>,
    mut activations: ResMut<NativeButtonActivations>,
) {
    activations.0 += interactions
        .iter()
        .filter(|interaction| **interaction == Interaction::Pressed)
        .count();
}

/// Exercise the released focus backend without a renderer. Camera association
/// is derived by the real propagation systems; only layout bounds are supplied.
fn native_focus_app() -> (App, Entity) {
    use bevy::{
        app::HierarchyPropagatePlugin,
        camera::RenderTarget,
        input::touch::Touches,
        ui::{ComputedUiTargetCamera, UiStack, UiTargetCamera},
        window::WindowRef,
    };

    let mut app = App::new();
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<Touches>()
        .init_resource::<bevy::ui::UiScale>()
        .init_resource::<UiStack>()
        .init_resource::<UiInputCapture>()
        .init_resource::<NativeButtonActivations>()
        .add_plugins(HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(
            PostUpdate,
        ))
        .add_systems(
            PreUpdate,
            (bevy::ui::ui_focus_system, route_ui_input).chain(),
        )
        .add_systems(Update, bevy::ui::update::propagate_ui_target_cameras)
        .add_systems(Update, count_native_button_activations);
    let mut window = Window::default();
    window.resolution.set(1920.0, 1080.0);
    window.set_physical_cursor_position(Some(bevy::math::DVec2::new(100.0, 40.0)));
    let window_id = app.world_mut().spawn((window, PrimaryWindow)).id();
    let camera = app
        .world_mut()
        .spawn((
            Camera::default(),
            RenderTarget::Window(WindowRef::Entity(window_id)),
        ))
        .id();
    let target = button(&mut app, 40.0);
    app.world_mut()
        .entity_mut(target)
        .insert((UiTargetCamera(camera), UiPointerSurface));
    app.update();
    assert_eq!(
        app.world()
            .get::<ComputedUiTargetCamera>(target)
            .and_then(ComputedUiTargetCamera::get),
        Some(camera)
    );
    app.insert_resource(UiStack {
        partition: std::iter::once(0..1).collect(),
        uinodes: vec![target],
    });
    app.update();
    assert_eq!(
        app.world().get::<Interaction>(target),
        Some(&Interaction::Hovered)
    );
    (app, target)
}

fn native_focus_frame(
    app: &mut App,
    mouse_presses: &[MouseButton],
    mouse_releases: &[MouseButton],
    key_presses: &[KeyCode],
    key_releases: &[KeyCode],
) {
    {
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        for key in mouse_presses {
            mouse.press(*key);
        }
        for key in mouse_releases {
            mouse.release(*key);
        }
    }
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.clear();
        for key in key_presses {
            keys.press(*key);
        }
        for key in key_releases {
            keys.release(*key);
        }
    }
    app.update();
}

#[test]
fn native_focus_keeps_left_pointer_down_once_without_right_or_middle_activation() {
    let (mut app, target) = native_focus_app();
    for other in [MouseButton::Right, MouseButton::Middle] {
        native_focus_frame(&mut app, &[other], &[], &[], &[]);
        assert_eq!(
            app.world().get::<Interaction>(target),
            Some(&Interaction::Hovered)
        );
        assert_eq!(app.world().resource::<NativeButtonActivations>().0, 0);
        native_focus_frame(&mut app, &[], &[other], &[], &[]);
    }

    native_focus_frame(&mut app, &[MouseButton::Left], &[], &[], &[]);
    assert_eq!(
        app.world().get::<Interaction>(target),
        Some(&Interaction::Pressed)
    );
    assert_eq!(app.world().resource::<NativeButtonActivations>().0, 1);
    for _ in 0..3 {
        native_focus_frame(&mut app, &[], &[], &[], &[]);
        assert_eq!(app.world().resource::<NativeButtonActivations>().0, 1);
    }
    native_focus_frame(&mut app, &[], &[MouseButton::Left], &[], &[]);
    assert_eq!(
        app.world().get::<Interaction>(target),
        Some(&Interaction::Hovered)
    );
    assert_eq!(app.world().resource::<NativeButtonActivations>().0, 1);
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer(),
        "the release frame still belongs to the UI"
    );
}

#[test]
fn native_focus_dispatches_enter_and_space_once_and_consumes_escape() {
    let (mut app, target) = native_focus_app();
    native_focus_frame(&mut app, &[], &[], &[KeyCode::Tab], &[]);
    assert_eq!(
        app.world().resource::<UiInputCapture>().focused,
        Some(target)
    );
    native_focus_frame(&mut app, &[], &[], &[], &[KeyCode::Tab]);

    for (key, expected) in [(KeyCode::Enter, 1), (KeyCode::Space, 2)] {
        native_focus_frame(&mut app, &[], &[], &[key], &[]);
        assert_eq!(
            app.world().get::<Interaction>(target),
            Some(&Interaction::Pressed)
        );
        assert_eq!(
            app.world().resource::<NativeButtonActivations>().0,
            expected
        );
        assert!(app.world().resource::<UiInputCapture>().keyboard_focused());
        // An OS repeat/held frame has no new ButtonInput press. The shared
        // adapter restores the visual state without issuing another action.
        native_focus_frame(&mut app, &[], &[], &[key], &[]);
        assert_ne!(
            app.world().get::<Interaction>(target),
            Some(&Interaction::Pressed)
        );
        assert_eq!(
            app.world().resource::<NativeButtonActivations>().0,
            expected
        );
        native_focus_frame(&mut app, &[], &[], &[], &[key]);
    }

    native_focus_frame(&mut app, &[], &[], &[KeyCode::Escape], &[]);
    let capture = app.world().resource::<UiInputCapture>();
    assert_eq!(capture.focused, None);
    assert!(
        capture.keyboard_focused(),
        "Escape consumes its release-focus frame"
    );
    assert_eq!(app.world().resource::<NativeButtonActivations>().0, 2);
    native_focus_frame(&mut app, &[], &[], &[], &[KeyCode::Escape]);
    assert!(!app.world().resource::<UiInputCapture>().keyboard_focused());
    assert_eq!(app.world().resource::<NativeButtonActivations>().0, 2);
}

#[test]
fn transformed_clip_input_stays_in_physical_pixels_with_display_scaling() {
    let mut app = input_app();
    app.insert_resource(UiScale(1.25));
    let world = app.world_mut();
    let mut windows = world.query::<&mut Window>();
    windows
        .single_mut(world)
        .unwrap()
        .resolution
        .set_scale_factor_override(Some(2.0));
    let transform = UiGlobalTransform::from(bevy::math::Affine2::from_scale_angle_translation(
        Vec2::new(2.0, 3.0),
        0.6,
        Vec2::new(200.0, 150.0),
    ));
    app.world_mut().spawn((
        Node::default(),
        ComputedNode {
            size: Vec2::splat(80.0),
            ..default()
        },
        transform,
        InheritedVisibility::VISIBLE,
        Visibility::Visible,
        UiPointerSurface,
        CalculatedClip::default().with_rect(
            Rect::from_center_size(Vec2::ZERO, Vec2::splat(20.0)),
            &transform,
        ),
    ));
    cursor(&mut app, transform.transform_point2(Vec2::splat(5.0)));
    app.update();
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
    cursor(&mut app, transform.transform_point2(Vec2::new(20.0, 0.0)));
    app.update();
    assert!(
        !app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
}

#[test]
fn keyboard_clipping_uses_joint_area_and_releases_fully_clipped_focus() {
    let mut app = input_app();
    let disjoint = button(&mut app, 20.0);
    let identity = UiGlobalTransform::default();
    app.world_mut().entity_mut(disjoint).insert(
        CalculatedClip::default()
            .with_rect(
                Rect::from_corners(Vec2::ZERO, Vec2::new(80.0, 100.0)),
                &identity,
            )
            .with_rect(
                Rect::from_corners(Vec2::new(120.0, 0.0), Vec2::new(200.0, 100.0)),
                &identity,
            ),
    );
    let thin = button(&mut app, 50.0);
    let parent = UiGlobalTransform::from(bevy::math::Affine2::from_scale_angle_translation(
        Vec2::ONE,
        0.4,
        Vec2::new(100.0, 50.0),
    ));
    app.world_mut()
        .entity_mut(thin)
        .insert(CalculatedClip::default().with_rect(
            Rect::from_center_size(Vec2::ZERO, Vec2::new(2.0, 200.0)),
            &parent,
        ));
    keyboard_frame(&mut app, &[KeyCode::Tab]);
    assert_eq!(app.world().resource::<UiInputCapture>().focused, Some(thin));
    app.world_mut()
        .entity_mut(thin)
        .insert(CalculatedClip::FullyClipped);
    keyboard_frame(&mut app, &[KeyCode::Space]);
    assert_eq!(app.world().resource::<UiInputCapture>().focused, None);
    assert_eq!(
        app.world().get::<Interaction>(thin),
        Some(&Interaction::None)
    );
    assert_eq!(
        app.world().get::<Interaction>(disjoint),
        Some(&Interaction::None)
    );
}

#[test]
fn fully_clipped_keyboard_surface_releases_shortcut_focus() {
    let mut app = input_app();
    let panel = app
        .world_mut()
        .spawn((
            Node::default(),
            ComputedNode {
                size: Vec2::splat(100.0),
                ..default()
            },
            UiGlobalTransform::from_xy(100.0, 100.0),
            InheritedVisibility::VISIBLE,
            Visibility::Visible,
            UiPointerSurface,
            UiKeyboardSurface,
        ))
        .id();
    cursor(&mut app, Vec2::splat(100.0));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    assert!(app.world().resource::<UiInputCapture>().keyboard_focused());
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .reset_all();
    app.world_mut()
        .entity_mut(panel)
        .insert(CalculatedClip::FullyClipped);
    app.update();
    assert!(!app.world().resource::<UiInputCapture>().keyboard_focused());
}

#[test]
fn capture_probe_requires_every_transformed_corner_with_physical_tolerance() {
    let mut app = input_app();
    app.insert_resource(UiScale(1.25));
    let world = app.world_mut();
    let mut windows = world.query::<&mut Window>();
    windows
        .single_mut(world)
        .unwrap()
        .resolution
        .set_scale_factor_override(Some(2.0));
    let target = button(&mut app, 100.0);
    app.world_mut().entity_mut(target).insert((
        ComputedNode {
            size: Vec2::splat(20.0),
            ..default()
        },
        UiGlobalTransform::from(bevy::math::Affine2::from_scale_angle_translation(
            Vec2::ONE,
            std::f32::consts::FRAC_PI_4,
            Vec2::new(10.0, 100.0),
        )),
    ));
    assert!(!crate::hud_probe::rendered_entity(app.world_mut(), target));
    let transform = UiGlobalTransform::from(bevy::math::Affine2::from_scale_angle_translation(
        Vec2::splat(2.0),
        0.6,
        Vec2::splat(100.0),
    ));
    app.world_mut().entity_mut(target).insert((
        transform,
        CalculatedClip::default().with_rect(
            Rect::from_corners(Vec2::splat(-10.0), Vec2::new(9.76, 10.0)),
            &transform,
        ),
    ));
    assert!(crate::hud_probe::rendered_entity(app.world_mut(), target));
    app.world_mut()
        .entity_mut(target)
        .insert(CalculatedClip::default().with_rect(
            Rect::from_corners(Vec2::splat(-10.0), Vec2::new(9.7, 10.0)),
            &transform,
        ));
    assert!(!crate::hud_probe::rendered_entity(app.world_mut(), target));
    app.world_mut()
        .entity_mut(target)
        .insert(CalculatedClip::FullyClipped);
    assert!(!crate::hud_probe::rendered_entity(app.world_mut(), target));
}
