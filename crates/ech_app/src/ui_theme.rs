use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use std::time::Duration;

use bevy::{
    prelude::*,
    ui::{CalculatedClip, UiScale},
    window::PrimaryWindow,
};

/// Persistent blocking panels sit above map counters (including physical HQs
/// at global layer 14) and combat markers, below existing OOB/modal layers.
pub(crate) const PERSISTENT_PANEL_Z: i32 = 18;
pub(crate) const MAP_COMBAT_MARKER_Z: i32 = 16;

pub(crate) mod widgets;
pub(crate) struct OperationalUiThemePlugin;

pub(crate) const GRAPHITE: Color = Color::srgb_u8(21, 28, 35);
pub(crate) const NAVY: Color = Color::srgb_u8(27, 39, 49);
pub(crate) const BRASS: Color = Color::srgb_u8(218, 192, 139);
pub(crate) const IVORY: Color = Color::srgb_u8(244, 240, 227);
pub(crate) const BLUE: Color = Color::srgb_u8(48, 96, 136);
pub(crate) const RED: Color = Color::srgb_u8(145, 65, 62);

#[cfg(test)]
#[path = "ui_theme_input_tests.rs"]
mod input_tests;

impl Plugin for OperationalUiThemePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OperationalUiTheme>()
            .init_resource::<UiInputCapture>()
            .add_systems(
                PostUpdate,
                widgets::style_new.before(bevy::ui::UiSystems::Prepare),
            )
            .add_systems(
                PreUpdate,
                (update_ui_scale, route_ui_input)
                    .chain()
                    .after(bevy::ui::UiSystems::Focus),
            )
            .add_systems(
                PostUpdate,
                show_keyboard_focus.after(bevy::ui::UiSystems::Layout),
            );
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

/// One occupied HUD boundary for legacy map adapters. Hidden roles contribute
/// no rectangle; retained widget drawing uses these same layout rectangles.
pub(crate) fn hud_blocks_pointer(
    hud: &crate::hud::HudLayout,
    cursor: Option<Vec2>,
    ui: UiScaleContext,
) -> bool {
    hud.contains_pointer(cursor, ui)
}

/// Shared client-local sizing and colour vocabulary for operational UI panels.
#[derive(Clone, Resource)]
#[allow(dead_code)]
pub(crate) struct OperationalUiTheme {
    pub(crate) title_background: Color,
    pub(crate) muted: Color,
    pub(crate) secondary: Color,
    pub(crate) surface: Color,
    pub(crate) ready: Color,
    pub(crate) critical: Color,
    pub(crate) warning: Color,
    pub(crate) friendly: Color,
    pub(crate) enemy: Color,
    pub(crate) strength: Color,
    pub(crate) organisation: Color,
    pub(crate) panel_padding: f32,
    pub(crate) corner: f32,
    pub(crate) caption_size: f32,
    pub(crate) control_height: f32,
    pub(crate) border: Color,
    pub(crate) text: Color,
    pub(crate) accent: Color,
    pub(crate) focus: Color,
    pub(crate) row_alternate: Color,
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
            title_background: NAVY,
            surface: Color::srgb_u8(43, 59, 71),
            muted: Color::srgb_u8(167, 184, 193),
            secondary: Color::srgb_u8(200, 211, 215),
            ready: Color::srgb_u8(146, 202, 166),
            warning: Color::srgb_u8(248, 193, 108),
            critical: Color::srgb_u8(255, 152, 137),
            friendly: BLUE,
            enemy: RED,
            strength: Color::srgb_u8(140, 184, 149),
            organisation: Color::srgb_u8(140, 188, 221),
            border: Color::srgb_u8(66, 87, 102),
            text: IVORY,
            accent: BRASS,
            focus: Color::srgb_u8(255, 212, 124),
            row_alternate: Color::srgb_u8(32, 45, 55),
            panel_background: Color::srgb_u8(36, 49, 59),
            tooltip_background: GRAPHITE,
            button_normal: Color::srgb_u8(52, 71, 83),
            button_hovered: Color::srgb_u8(68, 94, 112),
            button_pressed: Color::srgb_u8(41, 64, 78),
            button_disabled: Color::srgb_u8(30, 42, 51),
            panel_padding: 12.,
            corner: 3.,
            control_height: 32.,
            caption_size: 12.,
            heading_size: 18.0,
            body_size: 14.0,
            row_height: 26.0,
            spacing: 8.0,
            selection_highlight: Color::srgb_u8(53, 93, 111),
            disabled_tint: Color::srgb_u8(156, 173, 181),
            bar_height: 8.0,
            portrait_size: 54.0,
            icon_size: 18.0,
            tooltip_delay: Duration::from_millis(180),
            configured_scale: 1.0,
        }
    }
}

impl OperationalUiTheme {
    pub(crate) fn button_color(
        &self,
        interaction: Interaction,
        enabled: bool,
        selected: bool,
    ) -> Color {
        if !enabled {
            self.button_disabled
        } else {
            match interaction {
                Interaction::Pressed => self.button_pressed,
                Interaction::Hovered => self.button_hovered,
                Interaction::None if selected => self.selection_highlight,
                Interaction::None => self.button_normal,
            }
        }
    }

    /// Primary intent uses a brass face and dark ink. Disabled and hovered
    /// controls still follow the shared input state vocabulary.
    pub(crate) fn primary(&self, i: Interaction, enabled: bool) -> Color {
        if !enabled {
            return self.button_disabled;
        }
        match i {
            Interaction::Hovered => self.focus,
            Interaction::Pressed => Color::srgb_u8(180, 152, 106),
            Interaction::None => self.accent,
        }
    }

    pub(crate) fn panel_border(&self) -> BorderColor {
        BorderColor::all(self.border)
    }
}

/// Only visible, occupied panel surfaces opt in. Empty full-screen roots never do.
#[derive(Component)]
pub(crate) struct UiPointerSurface;

/// Windows that retain gameplay-shortcut focus after a pointer interaction.
/// This is opt-in so ordinary map badges do not acquire keyboard ownership.
#[derive(Component)]
pub(crate) struct UiKeyboardSurface;

/// Button admission is shared with keyboard traversal; commands still validate authority.
#[derive(Component)]
pub(crate) struct UiButtonEnabled(pub(crate) bool);

/// Client-local focus and press-origin capture. Release frames remain consumed even
/// when a button closed its parent or a title drag left the panel's rectangle.
#[derive(Default, Resource)]
pub(crate) struct UiInputCapture {
    captured: bool,
    blocked: bool,
    panel_press: bool,
    wheel_over_counter: bool,
    counter_click_blocked: bool,
    focused: Option<Entity>,
    keyboard_pressed: Option<Entity>,
    keyboard_consumed: bool,
    external_keyboard: bool,
    surface_focus: Option<Entity>,
}

impl UiInputCapture {
    pub(crate) fn reset_session(&mut self) {
        *self = Self::default();
    }

    pub(crate) const fn blocks_map_pointer(&self) -> bool {
        self.blocked
    }
    /// Wheel zoom may pass through map faces, but never a panel or held gesture.
    pub(crate) const fn blocks_wheel(&self) -> bool {
        self.blocked && !self.wheel_over_counter
    }

    /// Projected counters may use their own pointer surfaces. Only a press
    /// originating on ordinary UI blocks their gesture for its full lifetime.
    pub(crate) const fn blocks_counter_click(&self) -> bool {
        self.counter_click_blocked
    }

    fn counter_pointer_frame(&mut self, panel_pressed: bool, held: bool) {
        self.panel_press |= panel_pressed;
        self.counter_click_blocked = self.panel_press;
        if !held {
            self.panel_press = false;
        }
    }

    pub(crate) const fn focused_button(&self) -> Option<Entity> {
        self.focused
    }
    pub(crate) const fn keyboard_focused(&self) -> bool {
        self.focused.is_some()
            || self.surface_focus.is_some()
            || self.keyboard_consumed
            || self.external_keyboard
    }

    /// Let a panel accept its own shortcuts after an ordinary pointer click.
    /// Text editing, keyboard navigation and consumed keys still take priority.
    pub(crate) fn shortcut_available(&self, owns: impl FnOnce(Entity) -> bool) -> bool {
        self.focused.is_none()
            && !self.keyboard_consumed
            && !self.external_keyboard
            && self.surface_focus.is_none_or(owns)
    }

    /// Claim a projected widget press discovered after the early UI focus pass.
    pub(crate) fn capture_pointer(&mut self) {
        self.blocked = true;
        self.captured = true;
    }

    /// Decorative counter hover blocks selection without retaining a press
    /// that could consume the next independent right-button movement gesture.
    pub(crate) fn capture_counter_pointer(&mut self, mouse: Option<&ButtonInput<MouseButton>>) {
        // A rectangle started on terrain owns its drag across counter faces.
        // A press that started on a counter is retained by pointer_frame.
        if mouse.is_some_and(continuing_left_gesture) {
            return;
        }
        self.blocked = true;
        if mouse.is_some_and(|mouse| mouse.pressed(MouseButton::Left)) {
            self.captured = true;
        }
    }

    /// Battle labels sit above projected counters, but below modal panels.
    pub(crate) fn capture_battle_press(&mut self) {
        self.counter_pointer_frame(true, true);
        self.pointer_frame(true, true, true);
    }

    pub(crate) fn set_browser_keyboard(&mut self, active: bool) {
        self.external_keyboard = active;
        if active {
            self.focused = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn activate_for_test(&mut self) {
        self.captured = true;
        self.blocked = true;
    }

    fn pointer_frame(&mut self, over: bool, pressed: bool, held: bool) {
        if over && pressed {
            self.captured = true;
        }
        self.blocked = over || self.captured;
        if !held {
            self.captured = false;
        }
    }
}

fn continuing_left_gesture(mouse: &ButtonInput<MouseButton>) -> bool {
    !mouse.just_pressed(MouseButton::Left)
        && (mouse.pressed(MouseButton::Left) || mouse.just_released(MouseButton::Left))
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn route_ui_input(
    designer: Option<Res<crate::designer::Designer>>,
    designer_controls: Query<&crate::designer::Action>,
    industry: Option<Res<crate::industry::Industry>>,
    industrial_controls: Query<(&crate::industry::Action, Has<crate::industry::ModalControl>)>,
    guide_controls: Query<(), With<crate::session::guided::Control>>,
    wheel: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    map_tool: Option<Res<crate::toolbar::ActiveMapTool>>,
    surfaces: Query<
        (
            Entity,
            &ComputedNode,
            &UiGlobalTransform,
            &Node,
            &InheritedVisibility,
            &Visibility,
            Option<&UiKeyboardSurface>,
            Option<&CalculatedClip>,
            Has<crate::units::CounterIdentityLabel>,
            Has<crate::counter_access::AccessMarker>,
        ),
        With<UiPointerSurface>,
    >,
    mut buttons: Query<
        (
            Entity,
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &Visibility,
            Option<&UiButtonEnabled>,
            Option<&CalculatedClip>,
            &mut Interaction,
        ),
        With<Button>,
    >,
    mut capture: ResMut<UiInputCapture>,
) {
    capture.keyboard_consumed = (capture.focused.is_some() || capture.surface_focus.is_some())
        && keys.just_pressed(KeyCode::Escape);
    let cursor = windows
        .single()
        .ok()
        .and_then(|window| window.physical_cursor_position());
    let drafting = crate::selection::terrain_drafting(map_tool.as_deref());
    let direct_order = crate::selection::direct_order_pointer(&mouse, Some(&keys));
    let continuing_drag = continuing_left_gesture(&mouse);
    // Middle-drag uses the same map surface as wheel zoom. Never convert
    // a middle press over a face into a captured panel gesture.
    let panning = mouse.pressed(MouseButton::Middle)
        && !mouse.pressed(MouseButton::Left)
        && !mouse.pressed(MouseButton::Right);
    let over = cursor.is_some_and(|point| {
        surfaces.iter().any(
            |(_, computed, transform, node, inherited, visible, _, clip, counter, marker)| {
                node.display != Display::None
                    && *visible != Visibility::Hidden
                    && inherited.get()
                    && ui_node_contains_point(computed, transform, clip, point)
                    && !((drafting || continuing_drag || panning) && (counter || marker)
                        || direct_order && counter)
            },
        )
    });
    if capture.surface_focus.is_some_and(|entity| {
        surfaces.get(entity).ok().is_none_or(
            |(_, computed, transform, node, inherited, visible, _, clip, ..)| {
                node.display == Display::None
                    || *visible == Visibility::Hidden
                    || !inherited.get()
                    || !ui_node_has_visible_area(computed, transform, clip)
            },
        )
    }) {
        capture.surface_focus = None;
    }
    // An assignment or OOB search can still be visible behind the active
    // editor. A click there must not move keyboard focus through the panel.
    let editing = designer.as_deref().is_some_and(|ui| ui.typing());
    if editing
        || designer.as_deref().is_some_and(|ui| ui.over_panel())
        || industry.as_deref().is_some_and(|ui| ui.open())
    {
        capture.external_keyboard = editing;
        capture.surface_focus = None;
    } else if mouse.get_just_pressed().next().is_some() {
        capture.surface_focus = cursor.and_then(|point| {
            surfaces.iter().find_map(
                |(entity, computed, transform, node, inherited, visible, keyboard, clip, ..)| {
                    (keyboard.is_some()
                        && node.display != Display::None
                        && *visible != Visibility::Hidden
                        && inherited.get()
                        && ui_node_contains_point(computed, transform, clip, point))
                    .then_some(entity)
                },
            )
        });
    }
    // A modal can rebuild or close its retained node in Update, between the
    // early input pass and map counter projection. Preserve its press origin
    // independently of current visibility and ordinary decorative counter hits.
    let wheel_candidate = over
        && !capture.captured
        && mouse.get_pressed().next().is_none()
        && wheel.is_some_and(|wheel| wheel.delta.y != 0.);
    let over_panel = over
        && (wheel_candidate || mouse.any_just_pressed([MouseButton::Left, MouseButton::Right]))
        && cursor.is_some_and(|point| {
            surfaces.iter().any(
                |(_, computed, transform, node, inherited, visible, _, clip, counter, marker)| {
                    !counter
                        && !marker
                        && node.display != Display::None
                        && *visible != Visibility::Hidden
                        && inherited.get()
                        && ui_node_contains_point(computed, transform, clip, point)
                },
            )
        });
    capture.wheel_over_counter = wheel_candidate && !over_panel;
    capture.counter_pointer_frame(
        over_panel && mouse.any_just_pressed([MouseButton::Left, MouseButton::Right]),
        mouse.any_pressed([MouseButton::Left, MouseButton::Right]),
    );
    capture.pointer_frame(
        over,
        mouse.get_just_pressed().next().is_some(),
        mouse.get_pressed().next().is_some(),
    );
    if let Some(entity) = capture.keyboard_pressed.take()
        && let Ok((.., mut interaction)) = buttons.get_mut(entity)
    {
        interaction.set_if_neq(Interaction::None);
    }
    if mouse.get_just_pressed().next().is_some() || keys.just_pressed(KeyCode::Escape) {
        capture.focused = None;
    }
    if keys.just_pressed(KeyCode::Escape) {
        capture.surface_focus = None;
    }
    // Pointer-only frames have no keyboard target to validate or traverse.
    // A focused button still loses focus immediately on clipping or disable.
    if capture.external_keyboard || (capture.focused.is_none() && !keys.just_pressed(KeyCode::Tab))
    {
        return;
    }
    let mut eligible = buttons
        .iter()
        .filter(|(id, ..)| {
            guide_controls.contains(*id)
                || (crate::designer::allows_focus(
                    designer.as_deref(),
                    designer_controls.get(*id).ok(),
                ) && (industry.as_deref().is_none_or(|ui| !ui.open())
                    || industrial_controls.get(*id).is_ok_and(|(action, modal)| {
                        modal || *action == crate::industry::Action::Open
                    })))
        })
        .filter(
            |(_, node, computed, transform, inherited, visible, enabled, clip, _)| {
                node.display != Display::None
                    && *visible != Visibility::Hidden
                    && inherited.get()
                    && enabled.is_none_or(|value| value.0)
                    && ui_node_has_visible_area(computed, transform, *clip)
            },
        )
        .map(|(entity, _, _, transform, ..)| (entity, transform.translation))
        .collect::<Vec<_>>();
    eligible.sort_by(|(a, pa), (b, pb)| {
        pa.y.total_cmp(&pb.y)
            .then_with(|| pa.x.total_cmp(&pb.x))
            .then_with(|| a.cmp(b))
    });
    if capture
        .focused
        .is_some_and(|id| !eligible.iter().any(|(entity, _)| *entity == id))
    {
        capture.focused = None;
    }
    if keys.just_pressed(KeyCode::Tab) && !eligible.is_empty() {
        let reverse = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let current = eligible
            .iter()
            .position(|(entity, _)| Some(*entity) == capture.focused);
        let next = match (current, reverse) {
            (Some(index), true) => (index + eligible.len() - 1) % eligible.len(),
            (Some(index), false) => (index + 1) % eligible.len(),
            (None, true) => eligible.len() - 1,
            (None, false) => 0,
        };
        capture.focused = eligible.get(next).map(|(entity, _)| *entity);
    }
    if (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
        && let Some(entity) = capture.focused
        && let Ok((.., mut interaction)) = buttons.get_mut(entity)
    {
        *interaction = Interaction::Pressed;
        capture.keyboard_pressed = Some(entity);
    }
}

/// Keep focus separate from selected borders and the geometry used to hit
/// a button. Retain the outline when hidden so Tab never reflows a panel.
fn show_keyboard_focus(
    mut commands: Commands,
    capture: Res<UiInputCapture>,
    theme: Res<OperationalUiTheme>,
    mut previous: Local<Option<Entity>>,
    mut buttons: Query<Option<&mut bevy::ui::Outline>, With<Button>>,
) {
    if *previous == capture.focused && !theme.is_changed() {
        return;
    }
    if let Some(old) = *previous
        && let Ok(Some(mut ring)) = buttons.get_mut(old)
    {
        ring.color = Color::NONE;
    }
    *previous = capture.focused;
    if let Some(id) = capture.focused
        && let Ok(existing) = buttons.get_mut(id)
    {
        if let Some(mut ring) = existing {
            ring.color = theme.focus;
        } else {
            commands
                .entity(id)
                .insert(bevy::ui::Outline::new(px(2.), Val::ZERO, theme.focus));
        }
    }
}

pub(crate) fn update_ui_scale(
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
    // Collapse/switch HUD panes to fit the viewport; text keeps the player's
    // explicit display scale instead of shrinking with the window.
    configured.clamp(0.5, 2.0)
}

/// Shared hit boundary for occupied retained widgets, including their inherited
/// clip. Bevy's computed node and clip use physical pixels at this boundary.
pub(crate) fn ui_node_contains_point(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    clip: Option<&CalculatedClip>,
    point: Vec2,
) -> bool {
    crate::ui_clipping::contains_point(computed, transform, clip, point)
}

fn ui_node_has_visible_area(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    clip: Option<&CalculatedClip>,
) -> bool {
    crate::ui_clipping::visible_bounds(computed, transform, clip).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battle_marker_precedes_projected_counter_and_yields_to_real_panels() {
        let mut capture = UiInputCapture::default();
        let mut mouse = ButtonInput::default();
        mouse.press(MouseButton::Left);
        capture.capture_counter_pointer(Some(&mouse));
        // This is the failed condition on the previous client. A face had
        // already consumed the map and therefore suppressed its battle label.
        assert!(capture.blocks_map_pointer());
        assert!(!capture.blocks_counter_click());
        capture.capture_battle_press();
        assert!(capture.blocks_counter_click());
        capture.counter_pointer_frame(false, false);
        assert!(capture.blocks_counter_click(), "consume the marker release");
        capture.counter_pointer_frame(false, false);
        assert!(!capture.blocks_counter_click());
        {
            capture.counter_pointer_frame(true, true);
            assert!(capture.blocks_counter_click(), "panel press must win");
            capture.counter_pointer_frame(false, false);
        }
    }

    #[test]
    fn panel_drag_owns_motion_and_release_outside_even_after_closing() {
        let mut capture = UiInputCapture::default();
        capture.pointer_frame(true, true, true);
        assert!(capture.blocks_map_pointer());
        capture.pointer_frame(false, false, true);
        assert!(capture.blocks_map_pointer());
        capture.pointer_frame(false, false, false);
        assert!(capture.blocks_map_pointer(), "release is consumed");
        capture.pointer_frame(false, false, false);
        assert!(!capture.blocks_map_pointer());
    }

    #[test]
    fn empty_map_and_map_origin_drags_are_not_captured_by_empty_ui_roots() {
        let mut capture = UiInputCapture::default();
        capture.pointer_frame(false, true, true);
        assert!(!capture.blocks_map_pointer());
        capture.pointer_frame(true, false, true);
        assert!(capture.blocks_map_pointer());
        capture.pointer_frame(false, false, true);
        assert!(!capture.blocks_map_pointer());
    }

    #[test]
    fn shared_surfaces_are_opaque_and_all_button_states_are_distinct() {
        let theme = OperationalUiTheme::default();
        for color in [
            theme.panel_background,
            theme.tooltip_background,
            theme.title_background,
            theme.button_normal,
            theme.button_hovered,
            theme.button_pressed,
            theme.button_disabled,
            theme.selection_highlight,
        ] {
            assert_eq!(color.alpha(), 1.0);
        }
        let states = [
            theme.button_color(Interaction::None, true, false),
            theme.button_color(Interaction::Hovered, true, false),
            theme.button_color(Interaction::Pressed, true, false),
            theme.button_color(Interaction::None, false, false),
            theme.button_color(Interaction::None, true, true),
            theme.focus,
        ];
        for (index, color) in states.iter().enumerate() {
            assert!(!states[..index].contains(color));
        }
    }

    #[test]
    fn supported_resolutions_produce_bounded_readable_scales() {
        assert_eq!(responsive_scale(1280.0, 720.0, 1.0), 1.0);
        assert_eq!(responsive_scale(1920.0, 1080.0, 1.0), 1.0);
        assert_eq!(responsive_scale(3840.0, 2160.0, 1.0), 1.0);
        assert_eq!(responsive_scale(1280.0, 720.0, 1.25), 1.25);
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
