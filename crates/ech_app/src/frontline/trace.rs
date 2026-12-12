//! A thin non-interactive trace and constant-size handles keep the same
//! preview visible above counters. Panels, popups and their input stay on top.
use super::*;

#[derive(Component)]
pub(super) struct Trace;

#[derive(Default)]
pub(super) struct Pool {
    entities: Vec<Entity>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn project(
    mut commands: Commands,
    cache: Res<FrontLineRenderCache>,
    tool: Res<FrontLineToolState>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut pool: Local<Pool>,
    mut nodes: Query<(&mut Node, &mut UiTransform, &mut BackgroundColor), With<Trace>>,
) {
    let line = &cache.draft_segments;
    if line.is_empty() && pool.entities.is_empty() {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Ok((camera, transform)) = cameras.single() else {
        return;
    };
    let ui = front_line_ui_context(window, Some(&scale));
    let screen = |p| ui.screen_to_ui(camera.world_to_viewport(transform, p).ok()?);
    let handles = snap::handles(line);
    let count = if handles.is_some() { line.len() + 2 } else { 0 };
    // Retain the two labelled handles, then one node per current segment.
    if count < pool.entities.len() {
        for e in pool.entities.drain(count..) {
            commands.entity(e).despawn();
        }
    }
    for i in 0..count {
        let (p, q, color, radius) = if i < 2 {
            let Some([a, b]) = handles else { return };
            let (action, point, color) = if i == 0 {
                (DraftAction::Start, a, Color::srgb(0.22, 0.9, 1.))
            } else {
                (DraftAction::End, b, Color::srgb(1., 0.82, 0.24))
            };
            let r = if tool.draft_action_selected(action) {
                12.
            } else {
                10.
            };
            (point, point, color, r)
        } else {
            let Some(segment) = line.get(i - 2) else {
                continue;
            };
            let (p, q) = segment.world_segment(PREVIEW_CLEARANCE);
            let color = if tool.preview_invalid() {
                Color::srgb(1., 0.23, 0.38)
            } else {
                Color::srgb(0.29, 1., 0.59)
            };
            (p, q, color, 1.2)
        };
        let mut node = Node {
            position_type: PositionType::Absolute,
            ..default()
        };
        let mut rotation = UiTransform::default();
        if let (Some(a), Some(b)) = (screen(p), screen(q)) {
            let centre = (a + b) * 0.5;
            let d = b - a;
            let half = d.length() * 0.5 + radius;
            node.left = px(centre.x - half);
            node.top = px(centre.y - radius);
            node.width = px(2. * half);
            node.height = px(2. * radius);
            if i < 2 {
                node.justify_content = JustifyContent::Center;
                node.align_items = AlignItems::Center;
                node.border_radius = BorderRadius::MAX;
            } else {
                rotation = UiTransform::from_rotation(Rot2::radians(d.y.atan2(d.x)));
            }
        } else {
            node.display = Display::None;
        }
        if let Some(&e) = pool.entities.get(i) {
            if let Ok((mut n, mut r, mut c)) = nodes.get_mut(e) {
                n.set_if_neq(node);
                r.set_if_neq(rotation);
                c.set_if_neq(BackgroundColor(color));
            }
            continue;
        }
        let mut entity = commands.spawn((
            Trace,
            node,
            rotation,
            BackgroundColor(color),
            GlobalZIndex(if i < 2 { 16 } else { 15 }),
            bevy::ui::FocusPolicy::Pass,
        ));
        if i < 2 {
            entity.with_child((
                Text::new(if i == 0 { "S" } else { "E" }),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(Color::srgb(0.05, 0.1, 0.13)),
                bevy::ui::FocusPolicy::Pass,
            ));
        }
        pool.entities.push(entity.id());
    }
}
