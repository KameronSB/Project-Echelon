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
    target: Option<Entity>,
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
    targets: Query<
        (
            Entity,
            &Interaction,
            &InheritedVisibility,
            Option<&Action>,
            Option<&PersonnelTarget>,
        ),
        Without<Tooltip>,
    >,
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
    {
        *visibility = Visibility::Hidden;
        return;
    }
    let candidate=targets.iter().find_map(|(entity,interaction,visible,action,target)|{
        if !visible.get()||*interaction!=Interaction::Hovered{return None;}
        let message=match action {
            Some(Action::Convert(_)|Action::Auto|Action::Replacements) if hud.visible(HudPanel::Personnel)=>Some("Conversion transfers one raw person into one trained category. Automatic conversion consumes only eligible rate-limited delivery demand. Typed categories do not substitute for one another. Replacements cannot heal equipment, supply or organisation.".to_owned()),
            _ if target.is_some()&&hud.visible(HudPanel::Inspector)=>selection.selected_unit().filter(|id|simulation.unit(*id).is_some_and(|unit|policy.as_deref().is_none_or(|policy|policy.permits(unit.faction())))).and_then(|id|simulation.state().unit_personnel_status(id).map(|s|(id,s))).map(|(id,s)|format!("Regular {}/{} | NCO {}/{} | Officer {}/{}\nApplied attack/defence factor {:.0}%.\n{}\nDelivery: {}",s.actual.regular,s.authorised.regular,s.actual.ncos,s.authorised.ncos,s.actual.officers,s.authorised.officers,f64::from(s.combat_factor_basis_points)/100.,staffing_explanation(simulation.state()),replacement_status_text(simulation.state(), id, s.reason))),
            _=>None,
        };message.map(|message|(entity,message))
    });
    let target = candidate.as_ref().map(|row| row.0);
    if delay.target != target {
        delay.target = target;
        delay.elapsed = std::time::Duration::ZERO;
    } else if target.is_some() {
        delay.elapsed = delay.elapsed.saturating_add(time.delta());
    }
    let Some((_, message)) = candidate.filter(|_| delay.elapsed >= theme.tooltip_delay) else {
        *visibility = Visibility::Hidden;
        return;
    };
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
    text.0 = message;
    node.left = px((cursor.x + 16.).clamp(4., (size.x - 324.).max(4.)));
    node.top = px((cursor.y + 16.).clamp(4., (size.y - 264.).max(4.)));
    *visibility = Visibility::Visible;
}
