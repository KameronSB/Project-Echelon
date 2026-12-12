//! Shared pointer exercise for both line tools. No renderer or simulated orders.
use super::*;
use crate::ui_theme::{UiInputCapture, UiPointerSurface, route_ui_input};
use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo, ScalingMode};

/// Exercise three occupied cells with a turn. Interpolation cannot mask a missed
/// middle sample. The final cell is reached only on button release.
pub(crate) fn drag_over_counters(app: &mut App) -> [MicroHexCoord; 3] {
    let cells = [(-4, 1), (-4, 0), (-3, 0)].map(|(q, r)| MicroHexCoord::new(q, r));
    let mut projection = OrthographicProjection {
        near: 0.,
        far: 200.,
        scaling_mode: ScalingMode::FixedVertical {
            viewport_height: 80.,
        },
        ..OrthographicProjection::default_3d()
    };
    projection.update(1920., 1080.);
    let camera = Camera {
        computed: ComputedCameraValues {
            clip_from_view: projection.get_clip_from_view(),
            target_info: Some(RenderTargetInfo {
                physical_size: UVec2::new(1920, 1080),
                scale_factor: 1.,
            }),
            ..default()
        },
        ..default()
    };
    let transform =
        GlobalTransform::from(Transform::from_xyz(0., 80., 0.).looking_at(Vec3::ZERO, Vec3::NEG_Z));
    let state = app.world().resource::<SimulationResource>().state().clone();
    let points = cells.map(|cell| {
        assert!(!state.occupants_at(cell).is_empty());
        camera
            .world_to_viewport(
                &transform,
                crate::offensive::world_cell(&state, cell).unwrap(),
            )
            .unwrap()
    });
    app.init_resource::<UiInputCapture>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<CommandQueue>()
        .add_systems(PreUpdate, (route_ui_input, update_hovered_hex).chain());
    app.world_mut()
        .spawn((camera, Camera3d::default(), transform));
    // The same projected counter covers multiple adjacent cells, as can happen
    // when zoomed out. Its occupied anchor must never override the terrain ray.
    app.insert_resource(crate::units::micro_stacks::MicroCounterHover {
        target: Some(crate::units::micro_stacks::StackFilter::local(
            cells[1],
            FactionId::SideA,
        )),
        ..default()
    });
    let face = || {
        (
            UiPointerSurface,
            Node::default(),
            ComputedNode {
                size: Vec2::new(110., 88.),
                ..default()
            },
            UiGlobalTransform::from_xy(points[1].x, points[1].y),
            Visibility::Visible,
            InheritedVisibility::VISIBLE,
        )
    };
    app.world_mut()
        .spawn((face(), crate::units::CounterIdentityLabel(0)));
    let panel = app.world_mut().spawn(face()).id();
    for blocked in [true, false] {
        for (index, point) in points.into_iter().enumerate() {
            let world = app.world_mut();
            world
                .query_filtered::<&mut Window, With<PrimaryWindow>>()
                .single_mut(world)
                .unwrap()
                .set_cursor_position(Some(point));
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            if index == 0 {
                mouse.press(MouseButton::Left);
            } else if index == 2 {
                mouse.release(MouseButton::Left);
            }
            // A real panel can close on press. Its capture must survive through
            // release, even with a counter directly under the cursor.
            if blocked && index == 1 {
                world.despawn(panel);
            }
            app.update();
            assert_eq!(
                app.world()
                    .resource::<UiInputCapture>()
                    .blocks_map_pointer(),
                blocked
            );
            assert_eq!(
                app.world().resource::<MapSelection>().hovered(),
                (!blocked).then_some(cells[index])
            );
            assert!(app.world().resource::<CommandQueue>().is_empty());
        }
    }
    assert!(app.world().resource::<SimulationResource>().state() == &state);
    cells
}
