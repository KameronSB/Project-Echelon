use super::*;
use bevy::{
    ui::{FocusPolicy, UiScale},
    window::PrimaryWindow,
};
#[derive(Component)]
pub(crate) struct PersonnelTarget;
#[derive(Component)]
pub(super) struct Tooltip;
#[derive(Default)]
pub(super) struct Delay {
    target: Option<(Entity, UnitId)>,
    elapsed: std::time::Duration,
}
pub(super) fn setup(mut commands: Commands, theme: Res<OperationalUiTheme>) {
    commands.spawn((
        Tooltip,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
        TextColor(theme.text),
        Node {
            position_type: PositionType::Absolute,
            width: px(320.),
            max_height: px(260.),
            padding: UiRect::all(px(8.)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(theme.tooltip_background),
        Visibility::Hidden,
        FocusPolicy::Pass,
        GlobalZIndex(1100),
    ));
}
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    time: Res<Time>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    // Action buttons use the shared renderer, including keyboard focus and
    // disabled reasons. This rich readout belongs only to the staffing text.
    focus: Option<Res<UiInputCapture>>,
    targets: Query<(Entity, &Interaction, &InheritedVisibility), With<PersonnelTarget>>,
    mut tooltip: Query<(&mut Text, &mut Node, &mut Visibility), With<Tooltip>>,
    mut delay: Local<Delay>,
    session: Option<Res<crate::session::Session>>,
    saves: Option<Res<crate::save_load::SaveLoad>>,
    policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
) {
    let Ok((mut text, mut node, mut visibility)) = tooltip.single_mut() else {
        return;
    };
    if !crate::session::base_session_playing(session)
        || saves.is_some_and(|saves| saves.blocks_gameplay())
        || simulation.strategic_country().is_none()
        || focus
            .as_deref()
            .and_then(UiInputCapture::focused_button)
            .is_some()
    {
        if !text.0.is_empty() {
            text.0.clear();
        }
        visibility.set_if_neq(Visibility::Hidden);
        *delay = Delay::default();
        return;
    }
    let target = targets.iter().find_map(|(entity, interaction, visible)| {
        if !visible.get()
            || *interaction != Interaction::Hovered
            || !hud.visible(HudPanel::Inspector)
        {
            return None;
        }
        let id = selection.selected_unit()?;
        (simulation.can_inspect_unit_personnel(id)
            && simulation.unit(id).is_some_and(|unit| {
                policy
                    .as_deref()
                    .is_none_or(|policy| policy.permits(unit.faction()))
            }))
        .then_some((entity, id))
    });
    let target_changed = delay.target != target;
    if target_changed {
        delay.target = target;
        delay.elapsed = std::time::Duration::ZERO;
    } else if target.is_some() {
        delay.elapsed = delay.elapsed.saturating_add(time.delta());
    }
    let Some((_, id)) = target.filter(|_| delay.elapsed >= theme.tooltip_delay) else {
        if !text.0.is_empty() {
            text.0.clear();
        }
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    if target_changed || simulation.is_changed() || text.0.is_empty() {
        let state = simulation.state();
        let Some(s) = state.unit_personnel_status(id) else {
            text.0.clear();
            *visibility = Visibility::Hidden;
            return;
        };
        let message = format!(
            "Regular {}/{} | NCO {}/{} | Officer {}/{}\nApplied attack/defence factor {:.0}%.\n{}\nDelivery: {}",
            s.actual.regular,
            s.authorised.regular,
            s.actual.ncos,
            s.authorised.ncos,
            s.actual.officers,
            s.authorised.officers,
            f64::from(s.combat_factor_basis_points) / 100.,
            staffing_explanation(state),
            replacement_status_text(state, id, s.reason),
        );
        if text.0 != message {
            text.0 = message;
        }
    }
    let Ok(window) = windows.single() else {
        *visibility = Visibility::Hidden;
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(window, scale.0);
    let Some(cursor) = ui.cursor_to_ui(window.cursor_position()) else {
        *visibility = Visibility::Hidden;
        return;
    };
    let size = ui.logical_size();
    let width = (size.x - 8.).clamp(1., 320.);
    let height = (size.y - 8.).clamp(1., 260.);
    let left = px((cursor.x + 16.).clamp(4., (size.x - width - 4.).max(4.)));
    let top = px((cursor.y + 16.).clamp(4., (size.y - height - 4.).max(4.)));
    if (node.left, node.top, node.width, node.max_height) != (left, top, px(width), px(height)) {
        node.left = left;
        node.top = top;
        node.width = px(width);
        node.max_height = px(height);
    }
    visibility.set_if_neq(Visibility::Visible);
}
