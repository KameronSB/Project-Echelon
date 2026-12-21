#[test]
fn rapid_same_frame_window_drag_preserves_its_origin_and_rejects_a_lost_press() {
    use bevy::{
        input::{ButtonState, mouse::MouseButtonInput},
        window::{CursorMoved, WindowEvent},
    };
    for lost in [false, true] {
        let state = state();
        let line = four_edge_boundary_chain(&state);
        let start = boundary_edge_midpoint(&state, line[0]);
        let end = boundary_edge_midpoint(&state, line[3]);
        let (camera, transform, global) = test_camera((start + end) * 0.5);
        let from = edge_cursor(&camera, &global, start);
        let to = edge_cursor(&camera, &global, end);
        let (mut app, window) = input_test_app(state.clone(), camera, transform, global);
        app.add_message::<WindowEvent>();
        let cursor = |position| {
            WindowEvent::CursorMoved(CursorMoved {
                window,
                position,
                delta: None,
            })
        };
        let button = |state| {
            WindowEvent::MouseButtonInput(MouseButtonInput {
                window,
                button: MouseButton::Left,
                state,
            })
        };
        if !lost {
            app.world_mut().write_message(cursor(from));
        }
        app.world_mut().write_message(button(ButtonState::Pressed));
        app.world_mut().write_message(cursor(to));
        app.world_mut().write_message(button(ButtonState::Released));
        // A hover after the release must not shorten the sampled stroke.
        app.world_mut().write_message(cursor(from));
        set_test_cursor(&mut app, window, from);
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        mouse.release(MouseButton::Left);
        app.update();
        let tool = app.world().resource::<FrontLineToolState>();
        if lost {
            assert!(!tool.proposal_ready(), "{}", tool.draft_hint());
            assert!(tool.draft_hint().contains("Incomplete"));
        } else {
            assert_eq!(tool.preview, line);
            assert!(tool.proposal_ready());
        }
        assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    }
}

#[test]
fn rapid_control_click_proposes_the_connected_chain_and_control_drag_keeps_the_span() {
    for drag in [false, true] {
        let state = state();
        let line = four_edge_boundary_chain(&state);
        let start = boundary_edge_midpoint(&state, line[0]);
        let end = boundary_edge_midpoint(&state, line[3]);
        let (camera, transform, global) = test_camera((start + end) * 0.5);
        let from = edge_cursor(&camera, &global, start);
        let to = edge_cursor(&camera, &global, end);
        let (mut app, window) = input_test_app(state.clone(), camera, transform, global);
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::ControlRight);
        app.insert_resource(keys);
        set_test_cursor(&mut app, window, from);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        set_test_cursor(&mut app, window, if drag { to } else { from + Vec2::X });
        let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        buttons.clear();
        buttons.release(MouseButton::Left);
        app.update();
        let mut tool = app.world_mut().resource_mut::<FrontLineToolState>();
        assert!(tool.proposal_ready(), "{}", tool.draft_hint());
        assert!(tool.preview.contains(&line[0]));
        if drag {
            assert_eq!(tool.preview, line);
        } else {
            assert!(tool.preview.len() >= line.len());
            assert!(
                ech_sim::validate_front_line_edges(&state, FactionId::SideA, &tool.preview).is_ok()
            );
        }
        assert!(tool.draft_action(DraftAction::Undo));
        assert!(tool.preview.is_empty());
        assert!(tool.draft_action(DraftAction::Redo));
        assert!(tool.proposal_ready());
        assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    }
}

#[test]
fn rapid_out_and_back_is_not_a_control_click() {
    let state = state();
    let mut cache = FrontLineStrokeBoundaryCache::default();
    cache.incident_edges(&state, FactionId::SideA);
    let line = four_edge_boundary_chain(&state);
    let mut tool = FrontLineToolState::default();
    tool.activate_for_test(FormationId::new(110), FactionId::SideA);
    tool.begin_boundary_stroke();
    tool.note_pointer_excursion(320., 16.);
    let ok = tool.sample_pointer(&state, &cache, Vec2::ZERO, 16., true, true, |_| {
        Some(line[0])
    });
    tool.finish_pointer_stroke(&state, ok);
    assert_eq!(tool.preview, [line[0]]);
    assert!(!tool.proposal_ready());
}

#[test]
fn rapid_release_over_a_popup_does_not_submit_the_visible_prefix() {
    let state = state();
    let mut cache = FrontLineStrokeBoundaryCache::default();
    cache.incident_edges(&state, FactionId::SideA);
    let line = four_edge_boundary_chain(&state);
    let mut tool = FrontLineToolState::default();
    tool.activate_for_test(FormationId::new(110), FactionId::SideA);
    tool.begin_boundary_stroke();
    for edge in &line {
        assert!(tool.sample_edge(&state, *edge, &cache.incident));
    }
    tool.blocked_release(&state);
    assert_eq!(tool.preview, line);
    assert!(!tool.proposal_ready());
    assert!(tool.draft_hint().contains("Incomplete"));
}

#[test]
fn rapid_missed_press_or_release_cannot_promote_a_stray_edge() {
    let state = state();
    let mut cache = FrontLineStrokeBoundaryCache::default();
    cache.incident_edges(&state, FactionId::SideA);
    let line = four_edge_boundary_chain(&state);
    for missed_start in [false, true] {
        let mut tool = FrontLineToolState::default();
        tool.activate_for_test(FormationId::new(110), FactionId::SideA);
        tool.begin_boundary_stroke();
        let pick = |p: Vec2| {
            ((p.x == 0.) != missed_start && (p.x == 0. || p.x == 320.)).then_some(line[0])
        };
        tool.sample_pointer(&state, &cache, Vec2::ZERO, 16., false, false, pick);
        let ok = tool.sample_pointer(&state, &cache, Vec2::X * 320., 16., false, true, pick);
        tool.finish_pointer_stroke(&state, ok);
        assert!(tool.draft_hint().contains("Incomplete"));
        assert!(!tool.proposal_ready());
        let mut commands = CommandQueue::default();
        assert!(tool.confirm_checked(&state, &mut commands).is_err());
        assert!(commands.is_empty());
        tool.begin_boundary_stroke();
        assert!(tool.sample_edge(&state, line[3], &cache.incident));
        tool.finish_boundary_stroke(&state, true);
        assert_eq!(tool.preview, line);
        assert!(tool.proposal_ready());
    }
}

#[test]
fn frontline_v2_off_edge_release_keeps_last_valid_drag() {
    let state = state();
    let line = four_edge_boundary_chain(&state);
    let a = boundary_edge_midpoint(&state, line[0]);
    let b = boundary_edge_midpoint(&state, line[3]);
    let (camera, transform, global) = test_camera(a);
    let points = [a, b].map(|p| edge_cursor(&camera, &global, p));
    let (mut app, window) = input_test_app(state.clone(), camera, transform, global);
    for (i, point) in points.into_iter().enumerate() {
        set_test_cursor(&mut app, window, point);
        app.world_mut().resource_mut::<CurrentFrameHover>().0 = Some(line[i * 3].friendly());
        let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        buttons.clear();
        buttons.press(MouseButton::Left);
        app.update();
    }
    let retained = app.world().resource::<FrontLineToolState>().preview.clone();
    assert_eq!(retained, line);
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .set_physical_cursor_position(None);
    app.world_mut().resource_mut::<CurrentFrameHover>().0 = None;
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    app.update();
    let tool = app.world().resource::<FrontLineToolState>();
    assert_eq!(tool.preview, retained);
    assert!(tool.proposal_ready());
    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
}

#[test]
fn frontline_v2_bad_press_cannot_clear_the_edit_reference() {
    let mut state = state();
    let line = four_edge_boundary_chain(&state);
    let id = create_front_line(&mut state, line.clone());
    let mut tool = FrontLineToolState::default();
    tool.select_order(Some(id));
    assert!(tool.begin_edit(&state));
    tool.begin_boundary_stroke();
    tool.finish_boundary_stroke(&state, false);
    assert_eq!(tool.preview, line);
}

#[test]
fn frontline_v2_counter_face_cannot_steal_draw_or_edit() {
    use crate::toolbar::ActiveMapTool::*;
    for tool in [FrontLineDraw, FrontLineEdit] {
        assert!(crate::selection::terrain_drafting(Some(&tool)));
    }
    assert!(!crate::selection::terrain_drafting(Some(
        &crate::toolbar::ActiveMapTool::None
    )));
}

#[test]
fn frontline_v2_cached_snap_survives_resize_zoom_tilt_and_changed_control() {
    let mut state = state();
    let side = FactionId::SideA;
    let mut cache = FrontLineStrokeBoundaryCache::default();
    cache.incident_edges(&state, side);
    let edge = four_edge_boundary_chain(&state)[1];
    let midpoint = probe_midpoint(&state, edge);
    let indexed = cache.incident.clone();
    for (w, h, dpi, span, offset) in [
        (1280, 720, 1., 30., Vec3::new(0., 92., 0.1)),
        (2560, 1440, 2., 40., Vec3::new(-30., 80., 37.)),
        (1920, 1200, 1.25, 75., Vec3::new(40., 65., -20.)),
    ] {
        let size = UVec2::new(w, h);
        let mut projection = OrthographicProjection {
            near: 0.,
            far: 200.,
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: span,
            },
            ..OrthographicProjection::default_3d()
        };
        projection.update(w as f32 / dpi, h as f32 / dpi);
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: size,
                    scale_factor: dpi,
                }),
                ..default()
            },
            ..default()
        };
        let transform = GlobalTransform::from(
            Transform::from_translation(midpoint + offset + Vec3::X)
                .looking_at(midpoint + Vec3::X, Vec3::Z),
        );
        let point = camera.world_to_viewport(&transform, midpoint).unwrap();
        assert_eq!(
            cache.bins.nearest(&camera, &transform, point, 18.),
            Some(edge)
        );
        assert_eq!(
            cache
                .bins
                .nearest(&camera, &transform, Vec2::splat(-1000.), 18.),
            None
        );
        assert_eq!(cache.incident_edges(&state, side), &indexed);
    }
    state
        .set_control(edge.opposing(), TerritorialControl::Controlled(side))
        .unwrap();
    assert!(
        !cache
            .incident_edges(&state, side)
            .values()
            .flatten()
            .any(|&e| e == edge)
    );
}

#[test]
fn frontline_v2_drag_each_visible_handle_and_reverse_local_edits() {
    let state = state();
    let chain = four_edge_boundary_chain(&state);
    let segments = front_line_world_chain(&state, &chain).unwrap();
    let ends = snap::handles(&segments).unwrap();
    for (index, target, expected) in [(0, 1, &chain[1..]), (1, 2, &chain[..3])] {
        let (mut camera, transform, global) = test_camera(ends[index].xz());
        let mut p = OrthographicProjection {
            near: 0.,
            far: 200.,
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 24.,
            },
            ..OrthographicProjection::default_3d()
        };
        p.update(TEST_VIEWPORT.x as f32, TEST_VIEWPORT.y as f32);
        camera.computed.clip_from_view = p.get_clip_from_view();
        let from = camera.world_to_viewport(&global, ends[index]).unwrap();
        let to = camera
            .world_to_viewport(&global, probe_midpoint(&state, chain[target]))
            .unwrap();
        let (mut app, window) = input_test_app(state.clone(), camera, transform, global);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .stage_frontline_stroke(&state, chain.clone());
        set_test_cursor(&mut app, window, from);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(app.world().resource::<FrontLineToolState>().preview, chain);
        set_test_cursor(&mut app, window, to);
        let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        buttons.clear();
        buttons.release(MouseButton::Left);
        app.update();
        let mut tool = app.world_mut().resource_mut::<FrontLineToolState>();
        assert_eq!(tool.preview, expected);
        assert!(tool.draft_action(DraftAction::Undo));
        assert_eq!(tool.preview, chain);
        assert!(tool.draft_action(DraftAction::Redo));
        assert_eq!(tool.preview, expected);
        tool.cancel();
        assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    }
}

#[test]
fn frontline_v2_late_rejection_reopens_the_actual_submitted_draft() {
    let mut original = state();
    let line = four_edge_boundary_chain(&original);
    let id = create_front_line(&mut original, line.clone());
    let mut tool = FrontLineToolState::default();
    tool.select_order(Some(id));
    assert!(tool.begin_edit(&original));
    tool.stage_frontline_stroke(&original, line[..3].to_vec());
    let mut queue = CommandQueue::default();
    tool.confirm_checked(&original, &mut queue).unwrap();
    // Authority changed after preflight but before the command boundary.
    original
        .set_control(
            line[0].opposing(),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    let mut app = App::new();
    app.insert_resource(SimulationResource::new(original.clone()))
        .insert_resource(tool)
        .insert_resource(queue)
        .insert_resource(crate::toolbar::ActiveMapTool::None)
        .init_resource::<crate::simulation::CommandOutcome>()
        .add_systems(Update, crate::clock::apply_queued_commands);
    app.update();
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &original
    );
    assert_eq!(
        *app.world().resource::<crate::toolbar::ActiveMapTool>(),
        crate::toolbar::ActiveMapTool::FrontLineEdit
    );
    let mut tool = app.world_mut().resource_mut::<FrontLineToolState>();
    assert_eq!(tool.preview, &line[..3]);
    assert!(tool.is_editing() && !tool.proposal_ready());
    assert!(tool.draft_hint().contains("Boundary changed"));
    assert!(tool.draft_action(DraftAction::Undo));
    assert_eq!(tool.preview, line);
}

#[test]
fn frontline_v2_loop_disconnected_component_and_backtracking_leave_valid_chain() {
    let mut state = state();
    let side = FactionId::SideA;
    let centre = MicroHexCoord::new(0, 0);
    let away = MicroHexCoord::new(4, -2);
    let cells = state
        .map()
        .iter()
        .map(|t| t.coordinate())
        .collect::<Vec<_>>();
    for c in cells {
        let owner = if [centre, away].contains(&c) {
            side
        } else {
            FactionId::SideB
        };
        state
            .set_control(c, TerritorialControl::Controlled(owner))
            .unwrap();
    }
    let incident = boundary_incidence(&state, side);
    let boundary = state.territorial_boundary(side);
    let seed = *boundary
        .edges()
        .iter()
        .find(|e| e.friendly() == centre)
        .unwrap();
    let far = *boundary
        .edges()
        .iter()
        .find(|e| e.friendly() == away)
        .unwrap();
    let mut tool = FrontLineToolState::default();
    tool.activate_for_test(FormationId::new(110), side);
    tool.draft_action(DraftAction::Mode(FrontLineAuthoringMode::Automatic));
    tool.begin_boundary_stroke();
    assert!(tool.sample_edge(&state, seed, &incident));
    tool.finish_boundary_stroke(&state, true);
    assert_eq!(tool.preview.len(), 5);
    let ring = tool.preview.clone();
    let closing = *boundary
        .edges()
        .iter()
        .find(|e| e.friendly() == centre && !ring.contains(e))
        .unwrap();
    tool.draft_action(DraftAction::Mode(FrontLineAuthoringMode::Freehand));
    for edge in [far, ring[0], closing] {
        tool.begin_boundary_stroke();
        assert!(!tool.sample_edge(&state, edge, &incident));
        tool.finish_boundary_stroke(&state, false);
        assert!(tool.proposal_ready(), "{}", tool.draft_hint());
        assert_eq!(tool.preview, ring);
    }
}
