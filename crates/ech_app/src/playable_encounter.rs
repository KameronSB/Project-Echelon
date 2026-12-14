//! Encounter-only objective presentation; all decisions and timers live in ech_sim.
use bevy::prelude::*;

use crate::{
    camera::CameraFocusRequest,
    hud::{HudLayout, HudPanel},
    selection::CounterOverlapState,
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_theme::UiScaleContext,
};

pub(crate) struct PlayableEncounterPlugin;

#[derive(Component)]
struct ObjectiveAnchor(Vec3);

#[derive(Component)]
struct ObjectivePin;

const PIN_RADIUS: f32 = 5.;

impl Plugin for PlayableEncounterPlugin {
    fn build(&self, app: &mut App) {
        app.add_session_systems(Startup, setup_objective_marker);
        app.add_session_systems(
            PostUpdate,
            project_objective_label
                .after(bevy::camera::CameraUpdateSystems)
                .after(crate::selection::PointerUiGeometryResolved)
                .before(bevy::ui::UiSystems::Layout),
        );
        if let Some(directory) = std::env::var_os("ECH_PLAYABLE_ENCOUNTER_CAPTURE") {
            crate::playable_encounter_probe::install(app, directory.into());
        }
    }
}

/// One static six-sided ring created with the session, independent of ownership or view.
fn setup_objective_marker(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    font: Res<crate::oob_panel::BrowserFont>,
    named: Option<Res<crate::session::V3PlayablePresentation>>,
) {
    let Some(encounter) = simulation.state().playable_encounter() else {
        return;
    };
    let objective = encounter.rules.objective;
    let Some(tile) = simulation.tile(objective) else {
        return;
    };
    let center = crate::map_layout::micro_hex_center_xz(objective);
    let height = crate::terrain::elevation_to_world_height(tile.elevation()) + 0.11;
    let mesh = meshes.add(Cuboid::new(0.91, 0.035, 0.075));
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.8, 0.05),
        unlit: true,
        ..default()
    });
    let anchor = Vec3::new(center.x, height, center.y);
    // Counter artwork can cover the terrain ring. A small, pointer-transparent
    // bullseye retains the exact target while its text moves clear of the counter.
    commands.spawn((
        ObjectiveAnchor(anchor),
        ObjectivePin,
        Node {
            position_type: PositionType::Absolute,
            width: px(2. * PIN_RADIUS),
            height: px(2. * PIN_RADIUS),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(Color::srgb(1., 0.8, 0.05)),
        BackgroundColor(Color::srgb(0.09, 0.10, 0.11)),
        GlobalZIndex(16),
        bevy::ui::FocusPolicy::Pass,
    ));
    commands.spawn((
        ObjectiveAnchor(anchor),
        Text::new(
            named
                .as_deref()
                .and_then(|cache| cache.0.as_ref())
                .map_or_else(
                    || "OBJECTIVE".to_owned(),
                    |binding| format!("{} · ({}, {})", binding.name, objective.q(), objective.r()),
                ),
        ),
        TextFont {
            font: font.0.clone().into(),
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.85, 0.1)),
        TextLayout::no_wrap(),
        BackgroundColor(Color::srgba(0.035, 0.045, 0.055, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(5), px(2)),
            ..default()
        },
        // Prefer a clear position; keep the mission readable above counters in a dense stack.
        GlobalZIndex(16),
        bevy::ui::FocusPolicy::Pass,
    ));
    for side in 0..6 {
        let angle = (side as f32 + 0.5) * std::f32::consts::TAU / 6.0;
        let offset = Vec2::new(angle.cos(), angle.sin()) * (0.91 * 3.0_f32.sqrt() / 2.0);
        commands.spawn((
            Name::new("Encounter objective - gold ring"),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(center.x + offset.x, height, center.y + offset.y)
                .with_rotation(Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2)),
        ));
    }
}

/// The dock and strip span fixed edges. A mission peek or menu can also occupy
/// the right side. Choose the largest remaining rectangle around those panels.
pub(crate) fn usable_map(view: Rect, panel: impl Fn(HudPanel) -> Option<Rect>) -> Option<Rect> {
    let mut area = view;
    if let Some(strip) = panel(HudPanel::Strip) {
        area.min.y = area.min.y.max(strip.max.y);
    }
    for side in [HudPanel::Oob, HudPanel::DockHeader]
        .into_iter()
        .filter_map(&panel)
    {
        if side.min.x <= view.center().x {
            area.min.x = area.min.x.max(side.max.x);
        } else {
            area.max.x = area.max.x.min(side.min.x);
        }
    }
    for footer in [
        HudPanel::Feedback,
        HudPanel::CommandCards,
        HudPanel::CommandTray,
        HudPanel::Toolbar,
    ]
    .into_iter()
    .filter_map(&panel)
    {
        area.max.y = area.max.y.min(footer.min.y);
    }
    for cover in [HudPanel::Encounter, HudPanel::Menu]
        .into_iter()
        .filter_map(panel)
    {
        let cut = area.intersect(cover);
        if !cut.is_empty() {
            let [x, y] = area.min.to_array();
            let [r, b] = area.max.to_array();
            area = [
                Rect::new(x, y, cut.min.x, b),
                Rect::new(cut.max.x, y, r, b),
                Rect::new(x, y, r, cut.min.y),
                Rect::new(x, cut.max.y, r, b),
            ]
            .into_iter()
            .max_by(|a, b| {
                a.size()
                    .element_product()
                    .total_cmp(&b.size().element_product())
            })?;
        }
    }
    (!area.is_empty()).then_some(area)
}

fn viewport_ui(camera: &Camera, scale: f32) -> Option<(UiScaleContext, Rect)> {
    let screen = camera.logical_viewport_rect()?;
    let ui = UiScaleContext::new(screen.size(), scale);
    Some((
        ui,
        Rect::from_corners(ui.screen_to_ui(screen.min)?, ui.screen_to_ui(screen.max)?),
    ))
}

/// Only the explicitly pressed Locate action writes this one-shot request.
pub(crate) fn locate_objective(world: &mut World) {
    let Ok(label) = world
        .query_filtered::<&ObjectiveAnchor, With<ObjectivePin>>()
        .single(world)
    else {
        return;
    };
    let anchor = label.0;
    locate_on_map(world, anchor);
}

/// Frame a single explicit location in the map area left clear by the HUD.
pub(crate) fn locate_on_map(world: &mut World, anchor: Vec3) {
    world.resource_mut::<CameraFocusRequest>().0 = Some(anchor);
}

/// Resolve Locate after pane switching, using the projection used by picking.
pub(crate) fn frame_anchor(
    camera: &Camera,
    transform: &GlobalTransform,
    hud: &HudLayout,
    scale: f32,
    anchor: Vec3,
) -> Option<Vec3> {
    let (ui, view) = viewport_ui(camera, scale)?;
    let area = usable_map(view, |role| hud.rect(role))?;
    let ray_at = |point| {
        camera
            .viewport_to_world(transform, ui.ui_to_screen(point)?)
            .ok()
    };
    focus_target(anchor, ray_at(view.center())?, ray_at(area.center())?)
}

fn focus_target(anchor: Vec3, centre: Ray3d, desired: Ray3d) -> Option<Vec3> {
    let hit = |ray: Ray3d| ray.plane_intersection_point(anchor, InfinitePlane3d::new(Dir3::Y));
    Some(anchor + (hit(centre)? - hit(desired)?))
}

fn objective_label_rect(
    point: Vec2,
    size: Vec2,
    area: Rect,
    overlaps_counter: impl Fn(Rect) -> bool,
) -> Option<Rect> {
    if !area.contains(point) || !size.cmpgt(Vec2::ZERO).all() || !size.cmple(area.size()).all() {
        return None;
    }
    // Slide along the dock or viewport edge without moving the pin or crossing it.
    let aligned = (point - size / 2.).clamp(area.min, area.max - size);
    let above = point.y - 32. - size.y;
    let below = point.y + 32.;
    let right = point.x + 24.;
    let left = point.x - 24. - size.x;
    let mut visible = [
        Vec2::new(aligned.x, above),
        Vec2::new(aligned.x, below),
        Vec2::new(right, aligned.y),
        Vec2::new(left, aligned.y),
        Vec2::new(right, above),
        Vec2::new(left, above),
        Vec2::new(right, below),
        Vec2::new(left, below),
    ]
    .into_iter()
    .map(|min| Rect::from_corners(min, min + size))
    .filter(|r| area.contains(r.min) && area.contains(r.max));
    let fallback = visible.clone().next();
    visible
        .find(|r| !overlaps_counter(r.inflate(3.)))
        .or(fallback)
}

fn project_objective_label(
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    scale: Res<UiScale>,
    hud: Res<HudLayout>,
    counters: Res<CounterOverlapState>,
    mut overlays: Query<(
        &ObjectiveAnchor,
        Has<ObjectivePin>,
        &ComputedNode,
        &mut Node,
        &mut Visibility,
    )>,
) {
    let Ok((camera, transform)) = cameras.single() else {
        return;
    };
    let viewport = viewport_ui(camera, scale.0)
        .and_then(|(ui, view)| Some((ui, usable_map(view, |role| hud.rect(role))?)));
    for (anchor, pin, layout, mut node, mut visibility) in &mut overlays {
        let rect = viewport.and_then(|(ui, area)| {
            let point = ui.screen_to_ui(camera.world_to_viewport(transform, anchor.0).ok()?)?;
            if pin {
                let bounds = Rect::from_center_half_size(point, Vec2::splat(PIN_RADIUS));
                return (area.contains(bounds.min) && area.contains(bounds.max)).then_some(bounds);
            }
            let size = layout.size() * layout.inverse_scale_factor();
            objective_label_rect(point, size, area, |r| {
                counters
                    .published()
                    .any(|(_, c)| !r.intersect(c).is_empty())
            })
        });
        if let Some(rect) = rect {
            if (node.left, node.top) != (px(rect.min.x), px(rect.min.y)) {
                node.left = px(rect.min.x);
                node.top = px(rect.min.y);
            }
            visibility.set_if_neq(Visibility::Visible);
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Rendered evidence uses the published terrain anchor and panel rectangles,
/// after the ordinary camera controller has consumed the Locate request.
pub(crate) fn assert_located_for_probe(world: &mut World) {
    let (&ObjectiveAnchor(anchor), visibility) = world
        .query_filtered::<(&ObjectiveAnchor, &Visibility), Without<ObjectivePin>>()
        .single(world)
        .expect("one objective label");
    assert_eq!(*visibility, Visibility::Visible);
    let point = assert_anchor_centred_for_probe(world, anchor);
    let (pin, visibility) = world
        .query_filtered::<(&Node, &Visibility), With<ObjectivePin>>()
        .single(world)
        .expect("one objective pin");
    assert_eq!(*visibility, Visibility::Visible);
    assert_eq!(
        (pin.left, pin.top),
        (px(point.x - PIN_RADIUS), px(point.y - PIN_RADIUS))
    );
}

/// Verify the rendered position against the actual unoccupied map rectangle.
pub(crate) fn assert_anchor_centred_for_probe(world: &mut World, anchor: Vec3) -> Vec2 {
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .expect("map camera");
    let (ui, view) = viewport_ui(camera, world.resource::<UiScale>().0).expect("settled viewport");
    let hud = world.resource::<HudLayout>();
    let area = usable_map(view, |role| hud.rect(role)).expect("visible map");
    let point = ui
        .screen_to_ui(camera.world_to_viewport(transform, anchor).unwrap())
        .unwrap();
    assert!(
        point.distance(area.center()) < 2.,
        "anchor {point:?}, map {area:?}"
    );
    point
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo, ScalingMode};

    #[test]
    fn locate_objective_projects_into_free_map_at_two_sizes_with_open_or_closed_dock() {
        let anchor = Vec3::new(4., 2.4, -7.);
        let eye = Vec3::new(32., 45., -17.);
        let pose = |target: Vec3| {
            GlobalTransform::from(
                Transform::from_translation(target + eye).looking_at(target, Vec3::Y),
            )
        };
        for (physical, dpi, scale) in [
            (UVec2::new(1280, 720), 1., 1.),
            (UVec2::new(1920, 1080), 1.5, 1.25),
        ] {
            let mut projection = OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: 44.,
                },
                ..OrthographicProjection::default_3d()
            };
            projection.update(physical.x as f32, physical.y as f32);
            let camera = Camera {
                computed: ComputedCameraValues {
                    clip_from_view: projection.get_clip_from_view(),
                    target_info: Some(RenderTargetInfo {
                        physical_size: physical,
                        scale_factor: dpi,
                    }),
                    ..default()
                },
                ..default()
            };
            let (ui, view) = viewport_ui(&camera, scale).unwrap();
            for dock in [true, false] {
                let area = usable_map(view, |role| match role {
                    HudPanel::Strip => Some(Rect::new(0., 0., view.max.x, 68.)),
                    HudPanel::DockHeader if dock => Some(Rect::new(8., 74., 388., 142.)),
                    HudPanel::Feedback => {
                        Some(Rect::new(8., view.max.y - 36., view.max.x - 8., view.max.y))
                    }
                    _ => None,
                })
                .unwrap();
                let desired = Vec2::new(
                    (view.max.x + if dock { 388. } else { 0. }) / 2.,
                    (view.max.y - 36. + 68.) / 2.,
                );
                assert_eq!(area.center(), desired);
                let ray = |p| {
                    camera
                        .viewport_to_world(&pose(Vec3::ZERO), ui.ui_to_screen(p).unwrap())
                        .unwrap()
                };
                let focus = focus_target(anchor, ray(view.center()), ray(desired)).unwrap();
                let actual = ui
                    .screen_to_ui(camera.world_to_viewport(&pose(focus), anchor).unwrap())
                    .unwrap();
                assert!(actual.distance(desired) < 0.05, "{actual:?} vs {desired:?}");
            }
        }
    }

    #[test]
    fn objective_label_clears_macro_badges_beside_the_open_dock() {
        let area = Rect::new(388., 128., 850., 468.);
        let point = Vec2::new(425., 233.);
        let size = Vec2::new(76., 20.);
        let badges = [
            Rect::new(415., 176., 527., 212.),
            Rect::new(415., 214., 527., 250.),
        ];
        let label = objective_label_rect(point, size, area, |r| {
            badges.iter().any(|badge| !r.intersect(*badge).is_empty())
        })
        .unwrap();
        assert!(area.contains(label.min) && area.contains(label.max));
        assert!(
            badges
                .iter()
                .all(|badge| label.inflate(3.).intersect(*badge).is_empty())
        );
    }

    #[test]
    fn objective_label_uses_a_clear_diagonal_in_a_crowded_view() {
        let area = Rect::new(0., 0., 400., 400.);
        let point = area.center();
        let size = Vec2::new(76., 20.);
        let badges = [
            Rect::new(190., 169., 210., 185.), // One pixel below the preferred label.
            Rect::new(190., 232., 210., 252.),
            Rect::new(224., 192., 244., 208.),
            Rect::new(150., 192., 170., 208.),
        ];
        let label = objective_label_rect(point, size, area, |r| {
            badges.iter().any(|badge| !r.intersect(*badge).is_empty())
        })
        .unwrap();
        assert!(label.min.x > point.x && label.max.y < point.y);
        assert!(
            badges
                .iter()
                .all(|badge| label.inflate(3.).intersect(*badge).is_empty())
        );
    }

    #[test]
    fn mission_peek_and_counter_do_not_cover_located_objective() {
        let view = Rect::new(0., 0., 1280., 720.);
        let cover = Rect::new(800., 70., 1280., 640.);
        let area = usable_map(view, |role| match role {
            HudPanel::DockHeader => Some(Rect::new(8., 74., 388., 142.)),
            HudPanel::Encounter => Some(cover),
            _ => None,
        })
        .unwrap();
        assert!(area.intersect(cover).is_empty());
        let point = area.center();
        let size = Vec2::new(92., 22.);
        let nominal = objective_label_rect(point, size, area, |_| false).unwrap();
        let clear =
            objective_label_rect(point, size, area, |r| !r.intersect(nominal).is_empty()).unwrap();
        assert!(clear.intersect(nominal).is_empty());
        assert!(objective_label_rect(cover.center(), size, area, |_| false).is_none());
        assert!(usable_map(view, |role| (role == HudPanel::Encounter).then_some(view)).is_none());
    }
}
