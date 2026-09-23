//! Retained, bounded macro presence UI. Every action is client-local selection or camera focus.
use crate::{
    macro_units::{FormationPresence, MacroKey, MacroSummary, MacroUnitCache},
    oob_panel::{BrowserFont, Selection},
    overview::Overview,
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_theme::{OperationalUiTheme, UiPointerSurface, UiScaleContext},
};
use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_sim::{FactionId, FormationId, UnitId, UnitRole};

const MAX_BADGES: usize = 24;
const BADGE_SIZE: Vec2 = Vec2::new(184.0, 62.0);
const ROWS: usize = 6;
const PANEL_SIZE: Vec2 = Vec2::new(420.0, 338.0);
const ROW_TOP: f32 = 110.0;
const ROW_HEIGHT: f32 = 28.0;

pub(crate) struct MacroOverviewUiPlugin;
impl Plugin for MacroOverviewUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<MacroUnitCache>()
            .init_session_resource::<MacroOverviewState>()
            .add_session_systems(Startup, setup)
            .add_session_systems(PreUpdate, interact.after(crate::ui_theme::route_ui_input))
            .add_session_systems(
                Update,
                crate::macro_units::update_macro_cache.after(crate::clock::AuthoritativeTick),
            )
            .add_session_systems(
                PostUpdate,
                update
                    .after(bevy::camera::CameraUpdateSystems)
                    .after(crate::overview::OverviewResolved)
                    .before(bevy::ui::UiSystems::Layout)
                    .in_set(crate::selection::PointerUiGeometryResolved),
            );
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Formations,
    Units,
    Macros,
}

#[derive(Default, Resource)]
pub(crate) struct MacroOverviewState {
    active: Option<MacroKey>,
    pinned: bool,
    open: bool,
    tab: Tab,
    page: usize,
    visible: Vec<MacroKey>,
}

impl MacroOverviewState {
    pub(crate) fn show_macro(&mut self, key: MacroKey) {
        self.active = Some(key);
        self.pinned = true;
        self.open = true;
        self.tab = Tab::Formations;
        self.page = 0;
    }
}

#[derive(Clone, Copy, Component)]
enum Widget {
    Badge(usize),
    Browse,
    Panel,
    Title,
    Counts,
    Hint,
    Formations,
    Units,
    Macros,
    Row(usize),
    Previous,
    Next,
    Page,
    Center,
    Zoom,
    Close,
}

#[derive(Component)]
struct MacroUiPart;

#[derive(Clone, Copy, Debug, Component)]
enum Action {
    None,
    Open(MacroKey),
    SelectFormation(FormationId),
    SelectUnit(UnitId),
    Browse,
    Tab(Tab),
    Previous,
    Next,
    Center,
    Zoom,
    Close,
}

fn setup(mut commands: Commands, theme: Res<OperationalUiTheme>, font: Res<BrowserFont>) {
    for slot in 0..MAX_BADGES {
        commands.spawn((
            button(Widget::Badge(slot), &theme, &font),
            UiPointerSurface,
            crate::units::CounterLabelObstacle,
            GlobalZIndex(12),
        ));
    }
    commands.spawn((
        button(Widget::Browse, &theme, &font),
        UiPointerSurface,
        crate::units::CounterLabelObstacle,
        GlobalZIndex(23),
    ));
    commands
        .spawn((
            Name::new("Macro presence breakdown"),
            Widget::Panel,
            MacroUiPart,
            Node {
                position_type: PositionType::Absolute,
                width: px(PANEL_SIZE.x),
                height: px(PANEL_SIZE.y),
                border: UiRect::all(px(1)),
                overflow: Overflow::clip(),
                display: Display::None,
                ..default()
            },
            Visibility::Hidden,
            BackgroundColor(theme.panel_background),
            theme.panel_border(),
            UiPointerSurface,
            crate::units::CounterLabelObstacle,
            GlobalZIndex(24),
        ))
        .with_children(|root| {
            for widget in [
                Widget::Title,
                Widget::Counts,
                Widget::Hint,
                Widget::Formations,
                Widget::Units,
                Widget::Macros,
                Widget::Previous,
                Widget::Next,
                Widget::Page,
                Widget::Center,
                Widget::Zoom,
                Widget::Close,
            ] {
                root.spawn(button(widget, &theme, &font));
            }
            for row in 0..ROWS {
                root.spawn(button(Widget::Row(row), &theme, &font));
            }
        });
}

fn button(widget: Widget, theme: &OperationalUiTheme, font: &BrowserFont) -> impl Bundle {
    (
        widget,
        MacroUiPart,
        Action::None,
        Button,
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(5), px(3)),
            border: UiRect::all(px(1)),
            overflow: Overflow::clip(),
            display: Display::None,
            ..default()
        },
        Visibility::Hidden,
        BackgroundColor(theme.button_normal),
        theme.panel_border(),
        Text::new(""),
        TextFont {
            font: font.0.clone().into(),
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(theme.text),
        crate::ui_theme::UiButtonEnabled(false),
    )
}

#[derive(SystemParam)]
struct Input<'w, 's> {
    simulation: Res<'w, SimulationResource>,
    cache: Res<'w, MacroUnitCache>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    settings: Res<'w, crate::camera::OperationalCameraSettings>,
    cameras: Query<'w, 's, &'static mut Projection, With<Camera3d>>,
    buttons: Query<
        'w,
        's,
        (&'static Interaction, &'static Action, &'static Visibility),
        Changed<Interaction>,
    >,
}

fn interact(
    mut input: Input,
    mut state: ResMut<MacroOverviewState>,
    mut selection: Selection,
    mut overview: ResMut<Overview>,
) {
    if !overview.enabled {
        return;
    }
    for (&interaction, &action, visibility) in &input.buttons {
        if *visibility == Visibility::Hidden {
            continue;
        }
        if interaction == Interaction::Hovered {
            if let Action::Open(key) = action
                && !state.pinned
                && state.active != Some(key)
            {
                state.active = Some(key);
                state.open = true;
                state.tab = Tab::Formations;
                state.page = 0;
            }
            continue;
        }
        if interaction != Interaction::Pressed {
            continue;
        }
        match action {
            Action::None => {}
            Action::Open(key) => {
                state.show_macro(key);
            }
            Action::SelectFormation(id) => {
                let toggle = input.keys.pressed(KeyCode::ControlLeft)
                    || input.keys.pressed(KeyCode::ControlRight);
                selection.select_formation(id, toggle, &input.simulation);
                state.pinned = true;
            }
            Action::SelectUnit(id) => {
                selection.select_unit(id, &input.simulation);
                state.pinned = true;
            }
            Action::Browse => {
                state.open = true;
                state.pinned = true;
                state.tab = Tab::Macros;
                state.page = 0;
            }
            Action::Tab(tab) => {
                state.tab = tab;
                state.page = 0;
                state.pinned = true;
            }
            Action::Previous => state.page = state.page.saturating_sub(1),
            Action::Next => state.page = state.page.saturating_add(1),
            Action::Center | Action::Zoom => {
                if let Some(geometry) = state
                    .active
                    .and_then(|key| input.cache.geometry.get(&key.macro_id))
                {
                    selection.center_camera(geometry.center);
                    if matches!(action, Action::Zoom) {
                        if let Ok(mut projection) = input.cameras.single_mut()
                            && let Projection::Orthographic(ortho) = &mut *projection
                        {
                            ortho.scale = input.settings.default_zoom_scale.clamp(
                                input.settings.minimum_zoom_scale,
                                input.settings.maximum_zoom_scale,
                            );
                        }
                        overview.force_micro();
                    }
                }
            }
            Action::Close => {
                state.open = false;
                state.pinned = false;
                state.active = None;
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Region {
    min: Vec2,
    max: Vec2,
}
impl Region {
    fn new(min: Vec2, size: Vec2) -> Self {
        Self {
            min,
            max: min + size,
        }
    }
    fn overlaps(self, other: Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    key: MacroKey,
    point: Vec2,
    selected: bool,
}

/// Badge placement only considers cached occupied macros and prior UI layout.
fn place_badges(
    candidates: &[Candidate],
    viewport: Vec2,
    blocked: &[Region],
) -> Vec<(Candidate, Region)> {
    let mut accepted = Vec::new();
    if viewport.x < BADGE_SIZE.x || viewport.y < BADGE_SIZE.y {
        return accepted;
    }
    for candidate in candidates {
        if accepted.len() == MAX_BADGES {
            break;
        }
        let offset = if candidate.key.faction == FactionId::SideA {
            -BADGE_SIZE.y - 3.0
        } else {
            3.0
        };
        let min = (candidate.point + Vec2::new(-BADGE_SIZE.x * 0.5, offset))
            .clamp(Vec2::ZERO, viewport - BADGE_SIZE);
        let region = Region::new(min, BADGE_SIZE);
        let spaced = Region {
            min: region.min - Vec2::splat(3.0),
            max: region.max + Vec2::splat(3.0),
        };
        if blocked.iter().any(|other| spaced.overlaps(*other))
            || accepted.iter().any(|(_, other)| spaced.overlaps(*other))
        {
            continue;
        }
        accepted.push((*candidate, region));
    }
    accepted
}

fn compact(text: &str, limit: usize) -> String {
    let short = text
        .replace("Infantry Division", "Inf Div")
        .replace("Infantry Regiment", "Inf Rgt")
        .replace("Division", "Div")
        .replace("Regiment", "Rgt")
        .replace("Brigade", "Bde");
    if short.chars().count() <= limit {
        short
    } else {
        let mut result = short
            .chars()
            .take(limit.saturating_sub(1))
            .collect::<String>();
        result.push('…');
        result
    }
}

fn fraction(formation: &FormationPresence) -> String {
    match formation.total_battalions {
        Some(total) => format!("{}/{}", formation.local_battalions, total),
        None => format!("{}/?", formation.local_battalions),
    }
}

fn badge_text(key: MacroKey, summary: &MacroSummary, selected: bool) -> String {
    let mut text = format!(
        "{} · {} BN · {} HQ{}",
        key.faction,
        summary.battalions,
        summary.headquarters,
        if selected { " · selected" } else { "" }
    );
    for formation in summary.formations.iter().take(2) {
        text.push_str(&format!(
            "\n{} {}",
            compact(&formation.label, 22),
            fraction(formation)
        ));
    }
    if summary.formations.len() > 2 {
        text.push_str(&format!("  +{}", summary.formations.len() - 2));
    }
    text
}

fn page_range(count: usize, page: &mut usize) -> std::ops::Range<usize> {
    *page = (*page).min(count.saturating_sub(1) / ROWS);
    let start = *page * ROWS;
    start..(start + ROWS).min(count)
}

#[derive(SystemParam)]
struct View<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    scale: Res<'w, UiScale>,
    theme: Res<'w, OperationalUiTheme>,
    simulation: Res<'w, SimulationResource>,
    cache: Res<'w, MacroUnitCache>,
    overview: Res<'w, Overview>,
    selection: Res<'w, crate::selection::MapSelection>,
    formations: Res<'w, crate::operational_ui::FormationSelection>,
}

type Obstacles<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        &'static Visibility,
        &'static Node,
    ),
    (
        Or<(
            With<UiPointerSurface>,
            With<crate::units::CounterLabelObstacle>,
        )>,
        Without<MacroUiPart>,
    ),
>;
type Widgets<'w, 's> = Query<
    'w,
    's,
    (
        &'static Widget,
        &'static mut Node,
        &'static mut Visibility,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
        Option<&'static mut Text>,
        Option<&'static mut Action>,
        Option<&'static mut crate::ui_theme::UiButtonEnabled>,
    ),
    With<MacroUiPart>,
>;

fn update(
    view: View,
    mut state: ResMut<MacroOverviewState>,
    obstacles: Obstacles,
    mut widgets: Widgets,
) {
    let Some((window, (camera, transform))) =
        view.windows.single().ok().zip(view.cameras.single().ok())
    else {
        return;
    };
    let ui = UiScaleContext::from_window(window, view.scale.0);
    let viewport = ui.logical_size();
    let panel_left = 408.0_f32.min((viewport.x - PANEL_SIZE.x - 12.0).max(12.0));
    let panel = Region::new(Vec2::new(panel_left, 46.0), PANEL_SIZE);
    let browse = Region::new(Vec2::new(panel_left, 12.0), Vec2::new(310.0, 28.0));
    let pixel_scale = view.scale.0 * window.scale_factor();
    let mut blocked = obstacles
        .iter()
        .filter_map(|(computed, transform, inherited, visibility, node)| {
            if *visibility == Visibility::Hidden
                || !inherited.get()
                || node.display == Display::None
            {
                return None;
            }
            let half = computed.size() * 0.5;
            let corners = [
                -half,
                half,
                Vec2::new(-half.x, half.y),
                Vec2::new(half.x, -half.y),
            ]
            .map(|point| transform.affine().transform_point2(point) / pixel_scale);
            Some(Region {
                min: corners
                    .into_iter()
                    .fold(Vec2::splat(f32::INFINITY), Vec2::min),
                max: corners
                    .into_iter()
                    .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max),
            })
        })
        .collect::<Vec<_>>();
    blocked.push(browse);
    if state.open {
        blocked.push(panel);
    }
    let mut candidates = Vec::new();
    if view.overview.enabled {
        for (&key, summary) in &view.cache.summaries {
            let Some(geometry) = view.cache.geometry.get(&key.macro_id) else {
                continue;
            };
            let Ok(projected) = camera.world_to_viewport(transform, geometry.center) else {
                continue;
            };
            let Some(point) = ui.screen_to_ui(projected) else {
                continue;
            };
            let screen_extent = [
                geometry.minimum,
                geometry.maximum,
                Vec2::new(geometry.minimum.x, geometry.maximum.y),
                Vec2::new(geometry.maximum.x, geometry.minimum.y),
            ]
            .into_iter()
            .filter_map(|corner| {
                camera
                    .world_to_viewport(transform, Vec3::new(corner.x, geometry.center.y, corner.y))
                    .ok()
            })
            .filter_map(|corner| ui.screen_to_ui(corner))
            .fold(
                Region {
                    min: point,
                    max: point,
                },
                |mut bounds, corner| {
                    bounds.min = bounds.min.min(corner);
                    bounds.max = bounds.max.max(corner);
                    bounds
                },
            );
            if !screen_extent.overlaps(Region::new(Vec2::ZERO, viewport)) {
                continue;
            }
            let selected = view
                .selection
                .units()
                .iter()
                .any(|unit| summary.units.binary_search(&unit).is_ok())
                || summary
                    .formations
                    .iter()
                    .any(|f| f.formation.is_some_and(|id| view.formations.contains(id)));
            candidates.push(Candidate {
                key,
                point,
                selected,
            });
        }
    }
    state.visible = candidates.iter().map(|candidate| candidate.key).collect();
    candidates.sort_by(|a, b| {
        (!a.selected)
            .cmp(&!b.selected)
            .then_with(|| {
                a.point
                    .distance_squared(viewport * 0.5)
                    .total_cmp(&b.point.distance_squared(viewport * 0.5))
            })
            .then_with(|| a.key.cmp(&b.key))
    });
    let badges = place_badges(&candidates, viewport, &blocked);
    if state
        .active
        .is_some_and(|key| !view.cache.summaries.contains_key(&key))
    {
        state.active = None;
        state.tab = Tab::Macros;
        state.page = 0;
    }
    let active = state.active.and_then(|key| view.cache.summaries.get(&key));
    let row_count = match state.tab {
        Tab::Formations => active.map_or(0, |summary| summary.formations.len()),
        Tab::Units => active.map_or(0, |summary| summary.units.len()),
        Tab::Macros => state.visible.len(),
    };
    let range = page_range(row_count, &mut state.page);
    for (widget, mut node, mut visibility, mut background, mut border, text, action, enabled) in
        &mut widgets
    {
        let mut content = String::new();
        let mut next_action = Action::None;
        let mut selected = false;
        let mut region = Region::new(Vec2::ZERO, Vec2::ZERO);
        let mut show = view.overview.enabled;
        match *widget {
            Widget::Badge(slot) => {
                if let Some((candidate, placed)) = badges.get(slot) {
                    region = *placed;
                    if let Some(summary) = view.cache.summaries.get(&candidate.key) {
                        content = badge_text(candidate.key, summary, candidate.selected);
                    }
                    next_action = Action::Open(candidate.key);
                    selected = candidate.selected || state.active == Some(candidate.key);
                    *border = BorderColor::all(if candidate.key.faction == FactionId::SideA {
                        Color::srgb(0.35, 0.68, 0.94)
                    } else {
                        Color::srgb(0.91, 0.43, 0.33)
                    });
                } else {
                    show = false;
                }
            }
            Widget::Browse => {
                region = browse;
                content = format!(
                    "MACRO UNITS · {} / {} visible · Browse",
                    badges.len(),
                    candidates.len()
                );
                next_action = Action::Browse;
            }
            Widget::Panel => {
                region = panel;
                show &= state.open;
            }
            widget => {
                show &= state.open;
                let (left, top, width, height) = match widget {
                    Widget::Title => {
                        content = state.active.map_or_else(
                            || "VISIBLE MACRO PRESENCE".into(),
                            |key| format!("MACRO {} · Side {}", key.macro_id, key.faction),
                        );
                        (8., 8., 365., 24.)
                    }
                    Widget::Close => {
                        content = "×".into();
                        next_action = Action::Close;
                        (380., 8., 28., 24.)
                    }
                    Widget::Counts => {
                        content = active.map_or_else(
                            || {
                                format!(
                                    "{} occupied visible macro/faction summaries",
                                    candidates.len()
                                )
                            },
                            |summary| {
                                format!(
                                    "{} combat battalions · {} physical HQs",
                                    summary.battalions, summary.headquarters
                                )
                            },
                        );
                        (8., 34., 400., 24.)
                    }
                    Widget::Hint => {
                        content = "Presence = local / current members, including reserves".into();
                        (8., 60., 400., 22.)
                    }
                    Widget::Formations => {
                        content = "Formations".into();
                        next_action = Action::Tab(Tab::Formations);
                        selected = state.tab == Tab::Formations;
                        (8., 84., 116., 24.)
                    }
                    Widget::Units => {
                        content = "Local units".into();
                        next_action = Action::Tab(Tab::Units);
                        selected = state.tab == Tab::Units;
                        (130., 84., 116., 24.)
                    }
                    Widget::Macros => {
                        content = "Visible macros".into();
                        next_action = Action::Tab(Tab::Macros);
                        selected = state.tab == Tab::Macros;
                        (252., 84., 156., 24.)
                    }
                    Widget::Row(slot) => {
                        if let Some(index) = range.clone().nth(slot) {
                            (content, next_action, selected) =
                                row_content(&view, &state, active, index);
                        } else {
                            show = false;
                        }
                        (
                            8.,
                            ROW_TOP + slot as f32 * ROW_HEIGHT,
                            400.,
                            ROW_HEIGHT - 2.,
                        )
                    }
                    Widget::Previous => {
                        content = "Prev".into();
                        if state.page > 0 {
                            next_action = Action::Previous;
                        }
                        (8., 284., 54., 24.)
                    }
                    Widget::Page => {
                        content = format!(
                            "{}–{} / {}",
                            if row_count == 0 { 0 } else { range.start + 1 },
                            range.end,
                            row_count
                        );
                        (68., 284., 148., 24.)
                    }
                    Widget::Next => {
                        content = "Next".into();
                        if range.end < row_count {
                            next_action = Action::Next;
                        }
                        (220., 284., 54., 24.)
                    }
                    Widget::Center => {
                        content = "Center".into();
                        if active.is_some() {
                            next_action = Action::Center;
                        }
                        (280., 284., 60., 24.)
                    }
                    Widget::Zoom => {
                        content = "Zoom in".into();
                        if active.is_some() {
                            next_action = Action::Zoom;
                        }
                        (346., 284., 62., 24.)
                    }
                    _ => {
                        show = false;
                        (0., 0., 0., 0.)
                    }
                };
                region = Region::new(Vec2::new(left, top), Vec2::new(width, height));
            }
        }
        node.left = px(region.min.x);
        node.top = px(region.min.y);
        node.width = px((region.max - region.min).x);
        node.height = px((region.max - region.min).y);
        node.display = if show { Display::Flex } else { Display::None };
        *visibility = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(mut text) = text {
            text.0 = content;
        }
        if let Some(mut action) = action {
            *action = next_action;
        }
        if let Some(mut enabled) = enabled {
            enabled.0 = show && !matches!(next_action, Action::None);
        }
        *background = BackgroundColor(if matches!(widget, Widget::Panel) {
            view.theme.panel_background
        } else if selected {
            view.theme.selection_highlight
        } else if matches!(next_action, Action::None) {
            view.theme.panel_background
        } else {
            view.theme.button_normal
        });
    }
}

fn row_content(
    view: &View,
    state: &MacroOverviewState,
    active: Option<&MacroSummary>,
    index: usize,
) -> (String, Action, bool) {
    match state.tab {
        Tab::Formations => active
            .and_then(|summary| summary.formations.get(index))
            .map(|formation| {
                (
                    format!("{}  {}", compact(&formation.label, 44), fraction(formation)),
                    formation
                        .formation
                        .map_or(Action::None, Action::SelectFormation),
                    formation
                        .formation
                        .is_some_and(|id| view.formations.contains(id)),
                )
            }),
        Tab::Units => active
            .and_then(|summary| summary.units.get(index))
            .and_then(|id| view.simulation.unit(*id))
            .map(|unit| {
                let duty = view.simulation.state().unit_duty(unit.id());
                let suffix = if unit.role() == UnitRole::Headquarters {
                    "HQ"
                } else if duty.is_some_and(|d| d.role == ech_sim::UnitDutyRole::Reserve) {
                    "BN · reserve"
                } else {
                    "BN"
                };
                (
                    format!("{} · {}", compact(unit.technical_label(), 42), suffix),
                    Action::SelectUnit(unit.id()),
                    view.selection.units().contains(unit.id()),
                )
            }),
        Tab::Macros => state.visible.get(index).and_then(|key| {
            view.cache.summaries.get(key).map(|summary| {
                (
                    format!(
                        "{} · {} · {} BN · {} HQ",
                        key.macro_id, key.faction, summary.battalions, summary.headquarters
                    ),
                    Action::Open(*key),
                    state.active == Some(*key),
                )
            })
        }),
    }
    .unwrap_or_else(|| ("Unavailable".into(), Action::None, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macro_units::MacroId;

    #[test]
    fn dense_badges_are_bounded_and_never_overlap_panels_or_each_other() {
        let candidates = (0..100)
            .map(|id| Candidate {
                key: MacroKey {
                    macro_id: MacroId::Imported(id),
                    faction: FactionId::SideA,
                },
                point: Vec2::new(
                    (id % 10) as f32 * 200. + 100.,
                    (id / 10) as f32 * 80. + 100.,
                ),
                selected: false,
            })
            .collect::<Vec<_>>();
        let blocked = Region::new(Vec2::ZERO, Vec2::new(400., 900.));
        let accepted = place_badges(&candidates, Vec2::new(2000., 1000.), &[blocked]);
        assert_eq!(accepted.len(), MAX_BADGES);
        for (index, (_, region)) in accepted.iter().enumerate() {
            assert!(!region.overlaps(blocked));
            assert!(
                accepted
                    .iter()
                    .skip(index + 1)
                    .all(|(_, other)| !region.overlaps(*other))
            );
        }
    }

    #[test]
    fn breakdown_paging_covers_every_overflow_row_and_clamps_after_removal() {
        let mut seen = Vec::new();
        for mut page in 0..5 {
            seen.extend(page_range(29, &mut page));
        }
        assert_eq!(seen, (0..29).collect::<Vec<_>>());
        let mut page = usize::MAX;
        assert_eq!(page_range(3, &mut page), 0..3);
        assert_eq!(page, 0);
        assert_eq!(page_range(0, &mut page), 0..0);
    }

    #[test]
    fn overview_rows_reuse_global_selection_without_orders_or_camera_side_effects() {
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let mut app = App::new();
        app.insert_resource(simulation)
            .init_resource::<MacroUnitCache>()
            .init_resource::<MacroOverviewState>()
            .init_resource::<Overview>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::selection::MapSelection>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::operational_ui::InspectorState>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<crate::camera::CameraFocusRequest>()
            .init_resource::<crate::camera::OperationalCameraSettings>()
            .init_resource::<crate::simulation::CommandQueue>()
            .add_systems(Update, interact);
        app.world_mut().resource_mut::<Overview>().enabled = true;
        app.world_mut()
            .resource_mut::<crate::selection::MapSelection>()
            .select_unit(UnitId::new(1001), FactionId::SideA, false);
        let row = app
            .world_mut()
            .spawn((
                Interaction::Pressed,
                Action::SelectFormation(FormationId::new(110)),
                Visibility::Inherited,
            ))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .selected(),
            Some(FormationId::new(110))
        );
        assert_eq!(
            app.world()
                .resource::<crate::selection::MapSelection>()
                .units()
                .len(),
            1
        );
        assert_eq!(
            app.world()
                .resource::<crate::selection::MapSelection>()
                .selected_unit(),
            Some(UnitId::new(1001))
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );

        *app.world_mut()
            .entity_mut(row)
            .get_mut::<Interaction>()
            .unwrap() = Interaction::None;
        app.update();
        app.world_mut()
            .entity_mut(row)
            .insert((Interaction::Pressed, Action::SelectUnit(UnitId::new(1002))));
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::selection::MapSelection>()
                .selected_unit(),
            Some(UnitId::new(1002))
        );
        assert!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .is_empty()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
    }

    #[test]
    fn compact_fraction_preserves_unknown_denominator_and_limits_formation_badges() {
        let formation = FormationPresence {
            formation: Some(FormationId::new(110)),
            label: "1st Infantry Division".into(),
            local_battalions: 6,
            total_battalions: Some(9),
            units: Vec::new(),
        };
        let mut summary = MacroSummary {
            battalions: 6,
            formations: vec![formation.clone(); 5],
            ..default()
        };
        let key = MacroKey {
            macro_id: MacroId::Imported(7),
            faction: FactionId::SideA,
        };
        let text = badge_text(key, &summary, false);
        assert!(text.contains("1st Inf Div 6/9"));
        assert_eq!(text.lines().count(), 3);
        assert!(text.ends_with("+3"));
        summary.formations[0].total_battalions = None;
        assert!(badge_text(key, &summary, false).contains("6/?"));
    }
}
