use std::time::Duration;

use bevy::{prelude::*, ui::UiScale, window::PrimaryWindow};

pub(crate) struct OperationalUiThemePlugin;

impl Plugin for OperationalUiThemePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OperationalUiTheme>()
            .add_systems(PreUpdate, update_ui_scale);
    }
}

/// One conversion boundary between Bevy viewport pixels and authored UI
/// coordinates. `UiScale` scales every `Val::Px`, while window cursors and
/// camera projection use unscaled viewport pixels; manual hit testing and
/// projection-driven UI must therefore pass through this type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct UiScaleContext {
    viewport_size: Vec2,
    scale: f32,
}

impl UiScaleContext {
    pub(crate) fn new(viewport_size: Vec2, scale: f32) -> Self {
        let viewport_size =
            if viewport_size.is_finite() && viewport_size.x > 0.0 && viewport_size.y > 0.0 {
                viewport_size
            } else {
                Vec2::ONE
            };
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        Self {
            viewport_size,
            scale,
        }
    }

    pub(crate) fn from_window(window: &Window, scale: f32) -> Self {
        Self::new(Vec2::new(window.width(), window.height()), scale)
    }

    pub(crate) fn logical_size(self) -> Vec2 {
        self.viewport_size / self.scale
    }

    pub(crate) fn screen_to_ui(self, point: Vec2) -> Option<Vec2> {
        point.is_finite().then_some(point / self.scale)
    }

    pub(crate) fn ui_to_screen(self, point: Vec2) -> Option<Vec2> {
        point.is_finite().then_some(point * self.scale)
    }

    pub(crate) fn cursor_to_ui(self, cursor: Option<Vec2>) -> Option<Vec2> {
        cursor.and_then(|point| self.screen_to_ui(point))
    }

    pub(crate) fn contains_top_left(
        self,
        cursor: Option<Vec2>,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
    ) -> bool {
        self.cursor_to_ui(cursor).is_some_and(|cursor| {
            cursor.x >= left
                && cursor.x <= left + width
                && cursor.y >= top
                && cursor.y <= top + height
        })
    }

    pub(crate) fn contains_bottom_left(
        self,
        cursor: Option<Vec2>,
        left: f32,
        bottom: f32,
        width: f32,
        height: f32,
    ) -> bool {
        let size = self.logical_size();
        self.cursor_to_ui(cursor).is_some_and(|cursor| {
            cursor.x >= left
                && cursor.x <= left + width
                && cursor.y >= size.y - bottom - height
                && cursor.y <= size.y - bottom
        })
    }

    pub(crate) fn contains_top_right(
        self,
        cursor: Option<Vec2>,
        right: f32,
        top: f32,
        width: f32,
        height: f32,
    ) -> bool {
        let size = self.logical_size();
        self.cursor_to_ui(cursor).is_some_and(|cursor| {
            cursor.x >= size.x - right - width
                && cursor.x <= size.x - right
                && cursor.y >= top
                && cursor.y <= top + height
        })
    }
}

/// Shared client-local sizing and colour vocabulary for operational UI panels.
#[derive(Clone, Resource)]
#[allow(dead_code)]
pub(crate) struct OperationalUiTheme {
    pub(crate) panel_background: Color,
    pub(crate) tooltip_background: Color,
    pub(crate) button_normal: Color,
    pub(crate) button_hovered: Color,
    pub(crate) button_pressed: Color,
    pub(crate) button_disabled: Color,
    pub(crate) heading_size: f32,
    pub(crate) body_size: f32,
    pub(crate) row_height: f32,
    pub(crate) spacing: f32,
    pub(crate) selection_highlight: Color,
    pub(crate) disabled_tint: Color,
    pub(crate) bar_height: f32,
    pub(crate) portrait_size: f32,
    pub(crate) icon_size: f32,
    pub(crate) tooltip_delay: Duration,
    pub(crate) configured_scale: f32,
}

impl Default for OperationalUiTheme {
    fn default() -> Self {
        Self {
            panel_background: Color::srgba(0.035, 0.045, 0.06, 0.95),
            tooltip_background: Color::srgba(0.015, 0.02, 0.03, 0.98),
            button_normal: Color::srgba(0.16, 0.19, 0.24, 0.98),
            button_hovered: Color::srgba(0.25, 0.32, 0.41, 0.98),
            button_pressed: Color::srgba(0.36, 0.48, 0.61, 0.98),
            button_disabled: Color::srgba(0.08, 0.09, 0.11, 0.82),
            heading_size: 18.0,
            body_size: 14.0,
            row_height: 26.0,
            spacing: 8.0,
            selection_highlight: Color::srgba(0.18, 0.54, 0.86, 0.72),
            disabled_tint: Color::srgb(0.48, 0.5, 0.54),
            bar_height: 8.0,
            portrait_size: 54.0,
            icon_size: 18.0,
            tooltip_delay: Duration::from_millis(180),
            configured_scale: 1.0,
        }
    }
}

fn update_ui_scale(
    windows: Query<&Window, With<PrimaryWindow>>,
    theme: Res<OperationalUiTheme>,
    mut ui_scale: ResMut<UiScale>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let next = responsive_scale(window.width(), window.height(), theme.configured_scale);
    if (ui_scale.0 - next).abs() > f32::EPSILON {
        ui_scale.0 = next;
    }
}

fn responsive_scale(width: f32, height: f32, configured: f32) -> f32 {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    let fit = (width / 1920.0).min(height / 1080.0).clamp(0.75, 2.0);
    fit * configured.clamp(0.5, 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_resolutions_produce_bounded_readable_scales() {
        assert_eq!(responsive_scale(1280.0, 720.0, 1.0), 0.75);
        assert_eq!(responsive_scale(1920.0, 1080.0, 1.0), 1.0);
        assert_eq!(responsive_scale(3840.0, 2160.0, 1.0), 2.0);
        assert_eq!(responsive_scale(f32::NAN, 1080.0, 1.0), 1.0);
    }

    #[test]
    fn theme_contains_all_shared_operational_dimensions() {
        let theme = OperationalUiTheme::default();
        assert!(theme.heading_size > theme.body_size);
        assert!(theme.row_height > theme.body_size);
        assert!(theme.bar_height > 0.0);
        assert!(theme.portrait_size > theme.icon_size);
        assert!(!theme.tooltip_delay.is_zero());
    }

    #[test]
    fn ui_scale_context_round_trips_supported_viewports() {
        for (size, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let context = UiScaleContext::new(size, scale);
            let logical = Vec2::new(404.0, 92.0);
            let screen = context.ui_to_screen(logical).unwrap();
            assert_eq!(context.screen_to_ui(screen), Some(logical));
            assert_eq!(context.logical_size(), size / scale);
        }
    }

    #[test]
    fn ui_scale_context_resolves_all_supported_anchor_types() {
        for (size, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let context = UiScaleContext::new(size, scale);
            let logical_size = context.logical_size();
            let top_left = context
                .ui_to_screen(Vec2::new(12.0 + 190.0, 12.0 + 180.0))
                .unwrap();
            let bottom_left = context
                .ui_to_screen(Vec2::new(404.0 + 410.0, logical_size.y - 12.0 - 46.0))
                .unwrap();
            let top_right = context
                .ui_to_screen(Vec2::new(logical_size.x - 12.0 - 190.0, 12.0 + 60.0))
                .unwrap();
            assert!(context.contains_top_left(Some(top_left), 12.0, 12.0, 380.0, 360.0));
            assert!(context.contains_bottom_left(Some(bottom_left), 404.0, 12.0, 820.0, 92.0,));
            assert!(context.contains_top_right(Some(top_right), 12.0, 12.0, 380.0, 120.0));
        }
    }
}
