//! A delayed, non-interactive map hint. Persistent inspection belongs to the sidebar.
use std::time::Duration;

use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::{SimTick, UnitId};

use super::{HeadquartersHover, MapSelection, SimulationResource, micro_stacks};
use crate::{macro_units::MacroKey, ui_theme::UiScaleContext};

const DELAY: Duration = Duration::from_millis(350);
const WIDTH: f32 = 260.;
const HEIGHT: f32 = 66.;
const GAP: f32 = 10.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Micro(micro_stacks::StackFilter),
    Macro(MacroKey),
    Formation(crate::macro_units::LocalFormationKey),
    Unit(UnitId),
}

/// A dismissed target stays quiet until the pointer leaves it. Clock time is
/// presentation-only; this state never enters simulation or command admission.
#[derive(Default, Resource)]
pub(super) struct HoverMemory {
    target: Option<Target>,
    suppressed: Option<Target>,
    entered: Duration,
    mode: Option<crate::overview::RepresentationLevel>,
    camera: Option<(Mat4, f32)>,
    text_key: Option<(Target, u64, SimTick)>,
    text: String,
}

impl HoverMemory {
    fn ready(
        &mut self,
        target: Option<Target>,
        now: Duration,
        dismiss: bool,
        mode: crate::overview::RepresentationLevel,
    ) -> bool {
        let mode_changed = self.mode.is_some_and(|previous| previous != mode);
        self.mode = Some(mode);
        if self.suppressed.is_some() && self.suppressed != target {
            self.suppressed = None;
        }
        if self.target != target {
            self.target = target;
            self.entered = now;
        }
        if dismiss || mode_changed {
            self.suppressed = target;
            self.entered = now;
        }
        target.is_some() && self.suppressed != target && now.saturating_sub(self.entered) >= DELAY
    }
}

fn hint_rect(target: Rect, viewport: Vec2) -> Option<Rect> {
    let size = Vec2::new(WIDTH.min(viewport.x - 8.), HEIGHT.min(viewport.y - 8.));
    if size.min_element() <= 0. {
        return None;
    }
    let maximum = (viewport - size - Vec2::splat(4.)).max(Vec2::splat(4.));
    [
        Vec2::new(target.max.x + GAP, target.min.y),
        Vec2::new(target.min.x - size.x - GAP, target.min.y),
        Vec2::new(target.min.x, target.max.y + GAP),
        Vec2::new(target.min.x, target.min.y - size.y - GAP),
    ]
    .into_iter()
    .map(|point| {
        Rect::from_corners(
            point.clamp(Vec2::splat(4.), maximum),
            point.clamp(Vec2::splat(4.), maximum) + size,
        )
    })
    .find(|rect| {
        rect.max.x <= target.min.x
            || rect.min.x >= target.max.x
            || rect.max.y <= target.min.y
            || rect.min.y >= target.max.y
    })
}

fn brief_lines(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .take(3)
        .map(|line| super::bounded_unit_label(line, 31))
        .collect::<Vec<_>>()
        .join("\n")
}

fn group_hint(text: &str) -> String {
    let identity = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("Local stack");
    let activity = text
        .lines()
        .find(|line| line.starts_with("Activity:"))
        .unwrap_or("Mixed local activities");
    let readiness = text
        .lines()
        .find(|line| line.starts_with("Group STR"))
        .unwrap_or("Members in inspector");
    brief_lines(&format!("{identity}\n{activity}\n{readiness}"))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    overview: Option<Res<crate::overview::Overview>>,
    policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    micro: Option<Res<micro_stacks::MicroCounterHover>>,
    caches: (
        Option<Res<micro_stacks::MicroStackCache>>,
        Option<Res<crate::macro_units::MacroUnitCache>>,
    ),
    macros: Option<Res<crate::macro_overview_ui::MacroCounterHover>>,
    formations: Option<Res<crate::formation_overview_ui::FormationCounterHover>>,

    mut memory: ResMut<HoverMemory>,
    mut readouts: Query<(&mut Text, &mut Node, &mut Visibility), With<HeadquartersHover>>,
) {
    let (micro_cache, macro_cache) = caches;
    let Ok((mut text, mut node, mut visibility)) = readouts.single_mut() else {
        return;
    };
    let Ok(window) = windows.single() else {
        *visibility = Visibility::Hidden;
        memory.target = None;
        return;
    };
    let ui = UiScaleContext::from_window(window, scale.as_deref().map_or(1., |scale| scale.0));
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let mode = overview
        .as_deref()
        .map_or(crate::overview::RepresentationLevel::Tactical, |view| {
            view.level
        });
    let state = simulation.state();
    let mut target = None;
    let mut bounds = None;
    let mut generation = 0;
    if mode == crate::overview::RepresentationLevel::Macro {
        if let Some(hover) = macros.as_deref().and_then(|hover| hover.target.as_ref()) {
            target = Some(Target::Macro(hover.key));
            bounds = Some(Rect::from_corners(hover.min, hover.max));
            generation = macro_cache.as_deref().map_or(0, |cache| cache.generation);
        }
    } else if let Some(hover) = micro.as_deref().filter(|hover| hover.target.is_some()) {
        target = hover.target.map(Target::Micro);
        bounds = hover.rect;
        generation = hover.generation;
    } else if let Some(hover) = formations
        .as_deref()
        .and_then(|hover| hover.target.as_ref())
    {
        target = Some(Target::Formation(hover.key));
        bounds = Some(Rect::from_corners(hover.min, hover.max));
        generation = macro_cache.as_deref().map_or(0, |cache| cache.generation);
    } else if let Some(coordinate) = selection.hovered() {
        let selected_hqs = std::collections::BTreeSet::new();
        if let Some(unit) = super::visible_stack_unit(state, &selection, &selected_hqs, coordinate)
            .and_then(|id| state.unit(id))
            .filter(|unit| {
                unit.is_on_map() && policy.as_deref().is_none_or(|p| p.permits(unit.faction()))
            })
        {
            target = Some(Target::Unit(unit.id()));
            bounds = cursor.map(|point| Rect::from_center_size(point, Vec2::splat(24.)));
            generation = micro_cache
                .as_deref()
                .map_or(0, |cache| cache.content_generation);
        }
    }
    if cursor.is_none() {
        target = None;
    }
    let camera = cameras.single().ok().map(|(transform, projection)| {
        (
            transform.to_matrix(),
            match projection {
                Projection::Orthographic(p) => p.scale,
                _ => 0.,
            },
        )
    });
    let camera_changed = memory.camera.is_some() && memory.camera != camera;
    memory.camera = camera;
    let dismiss = mouse.pressed(MouseButton::Left)
        || mouse.pressed(MouseButton::Middle)
        || mouse.pressed(MouseButton::Right)
        || camera_changed;
    let ready = memory.ready(target, time.elapsed(), dismiss, mode);
    let placement = ready
        .then(|| bounds.and_then(|rect| hint_rect(rect, ui.logical_size())))
        .flatten();
    let Some(rect) = placement else {
        visibility.set_if_neq(Visibility::Hidden);
        node.display = Display::None;
        return;
    };
    if let Some(target) = target {
        let key = (target, generation, state.clock().elapsed());
        if memory.text_key != Some(key) {
            memory.text = match target {
                Target::Macro(_) => macros
                    .as_deref()
                    .map_or_else(String::new, |hover| brief_lines(&hover.summary)),
                Target::Formation(_) => formations
                    .as_deref()
                    .map_or_else(String::new, |hover| brief_lines(&hover.summary)),
                Target::Micro(_) => micro.as_deref().map_or_else(String::new, |hover| {
                    if hover.group_summary {
                        group_hint(&hover.description)
                    } else {
                        hover
                            .unit
                            .and_then(|id| state.unit(id))
                            .map_or_else(String::new, |unit| super::unit_hover_text(unit, state))
                    }
                }),
                Target::Unit(id) => state
                    .unit(id)
                    .map_or_else(String::new, |unit| super::unit_hover_text(unit, state)),
            };
            memory.text_key = Some(key);
        }
    }
    if text.as_str() != memory.text {
        text.0.clone_from(&memory.text);
    }
    node.display = Display::Flex;
    node.left = px(rect.min.x);
    node.top = px(rect.min.y);
    node.width = px(rect.width());
    node.height = px(rect.height());
    visibility.set_if_neq(Visibility::Visible);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_delay_click_latch_leave_and_reentry_are_independent_of_selection() {
        let id = Some(Target::Unit(UnitId::new(1)));
        let mut hover = HoverMemory::default();
        assert!(!hover.ready(
            id,
            Duration::ZERO,
            false,
            crate::overview::RepresentationLevel::Tactical
        ));
        assert!(hover.ready(
            id,
            DELAY,
            false,
            crate::overview::RepresentationLevel::Tactical
        ));
        assert!(!hover.ready(
            id,
            DELAY,
            true,
            crate::overview::RepresentationLevel::Tactical
        ));
        assert!(!hover.ready(
            id,
            Duration::from_secs(9),
            false,
            crate::overview::RepresentationLevel::Tactical
        ));
        assert!(!hover.ready(
            None,
            Duration::from_secs(10),
            false,
            crate::overview::RepresentationLevel::Tactical
        ));
        assert!(!hover.ready(
            id,
            Duration::from_secs(11),
            false,
            crate::overview::RepresentationLevel::Tactical
        ));
        assert!(hover.ready(
            id,
            Duration::from_secs(12),
            false,
            crate::overview::RepresentationLevel::Tactical
        ));
    }

    #[test]
    fn hover_mode_change_drag_and_stale_targets_dismiss_the_hint() {
        let id = Some(Target::Unit(UnitId::new(2)));
        let mut hover = HoverMemory::default();
        hover.ready(
            id,
            Duration::ZERO,
            false,
            crate::overview::RepresentationLevel::Tactical,
        );
        assert!(hover.ready(
            id,
            DELAY,
            false,
            crate::overview::RepresentationLevel::Tactical
        ));
        assert!(!hover.ready(
            id,
            Duration::from_secs(1),
            false,
            crate::overview::RepresentationLevel::Macro
        ));
        assert!(!hover.ready(
            id,
            Duration::from_secs(2),
            false,
            crate::overview::RepresentationLevel::Macro
        ));
        hover.ready(
            None,
            Duration::from_secs(3),
            false,
            crate::overview::RepresentationLevel::Macro,
        );
        hover.ready(
            id,
            Duration::from_secs(4),
            false,
            crate::overview::RepresentationLevel::Macro,
        );
        assert!(!hover.ready(
            id,
            Duration::from_secs(5),
            true,
            crate::overview::RepresentationLevel::Macro
        ));
        assert!(!hover.ready(
            None,
            Duration::from_secs(6),
            false,
            crate::overview::RepresentationLevel::Macro
        ));
        assert!(hover.target.is_none());
    }

    #[test]
    fn brief_hover_is_three_lines_and_never_covers_its_target_at_supported_scales() {
        assert_eq!(
            brief_lines("Identity\nRole\nReadiness\nRoster\nInstructions")
                .lines()
                .count(),
            3
        );
        for scale in [0.9375, 1., 1.25, 1.5] {
            let viewport = Vec2::new(1280., 800.) / scale;
            for point in [
                Vec2::splat(4.),
                viewport * 0.5,
                viewport - Vec2::new(108., 40.),
            ] {
                let target = Rect::from_corners(point, point + Vec2::new(104., 36.));
                let rect = hint_rect(target, viewport).unwrap();
                assert!(rect.min.cmpge(Vec2::ZERO).all());
                assert!(rect.max.cmple(viewport).all());
                assert!(rect.width() <= WIDTH + 0.001);
                assert!(
                    rect.max.x <= target.min.x
                        || rect.min.x >= target.max.x
                        || rect.max.y <= target.min.y
                        || rect.min.y >= target.max.y
                );
            }
        }
    }
}
