use super::*;
use std::time::Duration;

#[derive(Resource, Default)]
pub(super) struct TooltipState {
    owner: Option<CountryId>,
    target: Option<StrategicControl>,
    dismissed: Option<StrategicControl>,
    elapsed: Duration,
    shown: bool,
}

#[derive(Component)]
pub(in crate::hud) struct Tooltip;
#[derive(Component)]
pub(super) struct TooltipText;

pub(in crate::hud) fn scroll_outside_tooltip(
    tips: Query<(&Interaction, &Visibility), With<Tooltip>>,
) -> bool {
    !tips.iter().any(|(interaction, visibility)| {
        *visibility == Visibility::Visible && *interaction != Interaction::None
    })
}

pub(super) fn setup(
    mut commands: Commands,
    theme: Res<OperationalUiTheme>,
    font: Option<Res<crate::oob_panel::BrowserFont>>,
) {
    commands
        .spawn((
            Name::new("Strategic tooltip"),
            Tooltip,
            UiPointerSurface,
            FocusPolicy::Block,
            Interaction::None,
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::all(px(9.)),
                border: UiRect::all(px(1.)),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            theme.panel_border(),
            ScrollPosition::default(),
            BackgroundColor(theme.tooltip_background),
            GlobalZIndex(1100),
            Visibility::Hidden,
        ))
        .with_child((
            TooltipText,
            Text::default(),
            TextFont {
                font: font.map_or_else(default, |font| font.0.clone().into()),
                font_size: FontSize::Px(14.),
                ..default()
            },
            TextColor(theme.text),
            FocusPolicy::Pass,
            Node {
                min_width: px(0.),
                flex_shrink: 0.,
                width: percent(100.),
                ..default()
            },
        ));
}

/// Pointer and keyboard share the rendered button anchor, including after a resize.
/// The root shrink-wraps short text and scrolls once it reaches this maximum box.
pub(super) fn bounds(anchor: Rect, viewport: Vec2) -> Rect {
    let margin = 4.;
    let width = (viewport.x - 2. * margin).clamp(1., 374.);
    let left = (anchor.max.x - width).clamp(margin, (viewport.x - width - margin).max(margin));
    let y = anchor.max.y.min((viewport.y - margin - 1.).max(0.));
    Rect::from_corners(
        Vec2::new(left, y),
        Vec2::new(left + width, (viewport.y - margin).max(y + 1.)),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dismiss(
    mut hud: ResMut<HudLayout>,
    mut state: ResMut<TooltipState>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut capture: ResMut<UiInputCapture>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    session: Option<Res<crate::session::Session>>,
    saves: Option<Res<crate::save_load::SaveLoad>>,
) {
    if !crate::session::playing(session, saves) {
        return;
    }
    let press = mouse.get_just_pressed().next().is_some();
    let escape = keys.just_pressed(KeyCode::Escape);
    let activation = keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::Enter);
    let was_shown = state.shown;
    if press || escape || activation {
        state.dismissed = state.target;
        state.shown = false;
    }
    let panel = hud.visible(HudPanel::Assignment) || hud.visible(HudPanel::Personnel);
    if escape && was_shown && !panel {
        keys.clear_just_pressed(KeyCode::Escape);
    }
    if !press || !panel || hud.menu_open || capture.blocks_map_pointer() {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let ui = UiScaleContext::from_window(window, scale.0);
    if window.cursor_position().is_some() && !hud.contains_pointer(window.cursor_position(), ui) {
        capture.capture_pointer();
        hud.open_browser();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut state: ResMut<TooltipState>,
    resources: Res<NationalToolbar>,
    notifications: Res<Notifications>,
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    time: Res<Time>,
    capture: Res<UiInputCapture>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    scroll: Res<AccumulatedMouseScroll>,
    buttons: Query<(Entity, &StrategicControl, &Interaction, &UiButtonEnabled)>,
    mut root: Query<
        (
            &mut Node,
            &mut Visibility,
            &Interaction,
            &ComputedNode,
            &mut ScrollPosition,
        ),
        With<Tooltip>,
    >,
    mut label: Query<&mut Text, With<TooltipText>>,
    session: Option<Res<crate::session::Session>>,
    saves: Option<Res<crate::save_load::SaveLoad>>,
    workspaces: (
        Option<Res<crate::industry::Industry>>,
        Option<Res<crate::designer::Designer>>,
    ),
) {
    let Ok((mut node, mut visibility, over_tip, computed, mut position)) = root.single_mut() else {
        return;
    };
    let Ok(mut text) = label.single_mut() else {
        return;
    };
    let owner = notifications.stamp.map(|(country, _)| country);
    if state.owner != owner {
        *state = TooltipState { owner, ..default() };
        text.0.clear();
    }
    // Workspace controls supply their own contextual help. Retire any prior
    // strategic popover immediately so it cannot intercept a panel gesture.
    let active = crate::session::playing(session, saves)
        && hud.visible(HudPanel::Strip)
        && !hud.menu_open
        && crate::industry::inactive(workspaces.0)
        && crate::designer::inactive(workspaces.1);
    let pointer = buttons
        .iter()
        .find(|(_, _, i, e)| **i != Interaction::None && e.0);
    let unfocused = capture.focused_button().is_none();
    let hovered = pointer.filter(|_| unfocused).map(|(_, k, ..)| *k);
    let on_tip = unfocused && *over_tip != Interaction::None && state.shown;
    let focus = capture
        .focused_button()
        .and_then(|id| buttons.get(id).ok())
        .filter(|(_, _, _, e)| e.0)
        .map(|(_, k, ..)| *k);
    let target = active
        .then(|| {
            hovered
                .or(if on_tip { state.target } else { None })
                .or(focus)
        })
        .flatten()
        .filter(|k| k.text(&resources, &notifications).is_some());
    if state.target != target {
        state.target = target;
        state.elapsed = Duration::ZERO;
        state.dismissed = None;
        position.y = 0.;
    } else {
        state.elapsed = state.elapsed.saturating_add(time.delta());
    }
    if pointer.is_some_and(|(_, _, interaction, _)| *interaction == Interaction::Pressed) {
        state.dismissed = target;
    }
    let Some(key) = target.filter(|k| {
        Some(*k) != state.dismissed && (focus == Some(*k) || state.elapsed >= theme.tooltip_delay)
    }) else {
        state.shown = false;
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let (Some(anchor), Ok(window), Some((_, message))) = (
        hud.strip.rect(TopControl::Strategic(key)),
        windows.single(),
        key.text(&resources, &notifications),
    ) else {
        state.shown = false;
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let rect = bounds(
        anchor,
        UiScaleContext::from_window(window, scale.0).logical_size(),
    );
    if text.as_str() != message {
        text.0 = message.into();
    }
    if node.left != px(rect.min.x)
        || node.top != px(rect.min.y)
        || node.width != px(rect.width())
        || node.max_height != px(rect.height())
    {
        node.left = px(rect.min.x);
        node.top = px(rect.min.y);
        node.width = px(rect.width());
        node.max_height = px(rect.height());
    }
    if on_tip && scroll.delta.y != 0. {
        let max = ((computed.content_size().y - computed.size().y)
            * computed.inverse_scale_factor())
        .max(0.);
        position.y = (position.y - scroll.delta.y * 28.).clamp(0., max);
    }
    state.shown = true;
    visibility.set_if_neq(Visibility::Visible);
}
