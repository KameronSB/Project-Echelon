//! Retained, client-local command browser. No input here queues game commands.
use crate::session::SessionAppExt;
use crate::ui_button::UiInteraction as Interaction;
use crate::{
    operational_ui::{FormationSelection, InspectorFocus, InspectorState},
    selection::MapSelection,
    simulation::SimulationResource,
    ui_theme::{OperationalUiTheme, UiScaleContext},
};
use bevy::{
    ecs::system::SystemParam,
    input::{ButtonState, keyboard::KeyboardInput, mouse::AccumulatedMouseScroll},
    prelude::*,
    window::PrimaryWindow,
};
use ech_sim::FactionId;
use std::collections::{BTreeMap, BTreeSet};

mod model;
use model::{Catalog, Entry, Filter, Key, Summary, VisibleRow};
#[cfg(test)]
mod tests;

const LEFT: f32 = 12.0;
const TOP: f32 = 12.0;
const LIST_TOP: f32 = 170.0;
const ROW_HEIGHT: f32 = 72.0;
const FOOTER: f32 = 38.0;
const MAX_ROWS: usize = 12;
const MIN_HUD_CONTENT_HEIGHT: f32 = 300.0;

#[derive(Resource)]
pub(crate) struct BrowserFont(pub(crate) Handle<Font>);
impl FromWorld for BrowserFont {
    fn from_world(world: &mut World) -> Self {
        Self(world.resource_mut::<Assets<Font>>().add(Font::from_bytes(
            include_bytes!("../../../assets/fonts/NotoSans.ttf").to_vec(),
        )))
    }
}

pub(crate) struct OobPanelPlugin;
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct OobBrowserInput;
impl Plugin for OobPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Assets<Font>>()
            .init_resource::<BrowserFont>()
            .init_session_resource::<OobPanelState>()
            .init_session_resource::<BrowserCache>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                PreUpdate,
                browser_input
                    .in_set(OobBrowserInput)
                    .after(bevy::input::InputSystems)
                    .after(crate::hud::refresh_layout)
                    .before(crate::ui_theme::route_ui_input),
            )
            .add_session_systems(
                Update,
                update_browser
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::hud::HudApplied),
            );
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
enum Focus {
    #[default]
    None,
    Search,
    Tree,
}
#[derive(Clone, Copy, Debug)]
enum Action {
    Select(Key, bool),
    Range(Key, bool),
    Locate,
    Reveal,
}

#[derive(Clone, Debug, Resource)]
pub(crate) struct OobPanelState {
    visible: bool,
    width: f32,
    expanded: BTreeSet<Key>,
    filter_collapsed: BTreeSet<Key>,
    scroll: usize,
    hud_scroll: f32,
    scope: Option<FactionId>,
    search: String,
    filter: Filter,
    focus: Focus,
    focused_row: Option<Key>,
    range_anchor: Option<Key>,
    pressed_formation: Option<ech_sim::FormationId>,
    pending: Vec<Action>,
    dirty: bool,
    last_selection: Option<Key>,
    selection_hidden: bool,
    follow_selection: bool,
    revealed: Option<Key>,
}
impl Default for OobPanelState {
    fn default() -> Self {
        Self {
            visible: true,
            width: 380.0,
            expanded: BTreeSet::new(),
            filter_collapsed: BTreeSet::new(),
            scroll: 0,
            hud_scroll: 0.0,
            scope: Some(FactionId::SideA),
            search: String::new(),
            filter: Filter::All,
            focus: Focus::None,
            focused_row: None,
            range_anchor: None,
            pressed_formation: None,
            pending: Vec::new(),
            dirty: true,
            last_selection: None,
            selection_hidden: false,
            follow_selection: true,
            revealed: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Layout {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    viewport_top: f32,
    viewport_height: f32,
    rows: usize,
}
impl Layout {
    fn new(state: &OobPanelState, ui: UiScaleContext) -> Self {
        let viewport = ui.logical_size();
        let width = state.width.min((viewport.x - 24.0).max(200.0));
        // Reserve the inspector and its persistent selection summary strip.
        let height = (viewport.y - 386.0).clamp(0.0, 700.0);
        let rows = ((height - LIST_TOP - FOOTER).max(0.0) / ROW_HEIGHT).floor() as usize;
        Self {
            left: LEFT,
            top: TOP,
            width,
            height,
            viewport_top: TOP,
            viewport_height: height,
            rows: rows.min(MAX_ROWS),
        }
    }
    fn for_hud(
        state: &OobPanelState,
        ui: UiScaleContext,
        hud: Option<&crate::hud::HudLayout>,
    ) -> Self {
        let Some(rect) = hud.and_then(|hud| hud.rect(crate::hud::HudPanel::Oob)) else {
            return Self::new(state, ui);
        };
        let height = rect.height().max(MIN_HUD_CONTENT_HEIGHT);
        let scroll = if rect.height() < MIN_HUD_CONTENT_HEIGHT {
            state.hud_scroll.clamp(0.0, height - rect.height())
        } else {
            0.0
        };
        Self {
            left: rect.min.x,
            top: rect.min.y - scroll,
            width: rect.width(),
            height,
            viewport_top: rect.min.y,
            viewport_height: rect.height(),
            rows: (((height - LIST_TOP - FOOTER).max(0.0) / ROW_HEIGHT).floor() as usize)
                .min(MAX_ROWS),
        }
    }
    fn contains(self, p: Vec2) -> bool {
        p.x >= self.left
            && p.x <= self.left + self.width
            && p.y >= self.viewport_top
            && p.y <= self.viewport_top + self.viewport_height
    }
    fn row(self, p: Vec2) -> Option<usize> {
        let y = p.y - self.top - LIST_TOP;
        (y >= 0.0 && y < self.rows as f32 * ROW_HEIGHT).then(|| (y / ROW_HEIGHT) as usize)
    }
}

pub(crate) fn cursor_over_oob_panel(
    cursor: Option<Vec2>,
    state: &OobPanelState,
    ui: UiScaleContext,
) -> bool {
    let layout = Layout::new(state, ui);
    state.visible && ui.contains_top_left(cursor, LEFT, TOP, layout.width, layout.height)
}

#[derive(Default, Resource)]
struct BrowserCache {
    hidden_dirty: bool,
    structure: Option<(u64, u64, u64, crate::combat::CombatVisibilityPolicy)>,
    catalog: Catalog,
    summaries: BTreeMap<Key, Summary>,
    rows: Vec<VisibleRow>,
    structure_builds: u64,
    summary_builds: u64,
    painted: Option<Paint>,
    /// A changed tooltip needs one more pass after Bevy measures its text.
    settle_tooltip: bool,
}

/// A map pan or an unrelated pointer move does not relayout the hierarchy.
#[derive(PartialEq)]
struct Paint {
    layout: Layout,
    scroll: usize,
    follow: bool,
    focused: Option<Key>,
    focus: Focus,
    marked: [bool; MAX_ROWS],
    selected: Option<Key>,
    local: Option<Vec2>,
    pressed: bool,
    screen: Vec2,
    shown: bool,
}

#[derive(Component)]
struct Meter {
    slot: usize,
    organisation: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Component)]
enum Widget {
    Root,
    Body,
    Title,
    Hide,
    Scope,
    Narrow,
    Widen,
    Search,
    All,
    Combat,
    Reserve,
    Attention,
    Follow,
    Notice,
    Locate,
    Previous,
    Next,
    Position,
    Empty,
    Scrollbar,
    Row(usize),
    Symbol(usize),
    Chevron(usize),
    Name(usize),
    Count(usize),
    Condition(usize),
    Badge(usize),
    Officer(usize),
    Guide(usize),
    Track(usize),
    Tooltip,
}

fn setup(mut commands: Commands, theme: Res<OperationalUiTheme>, mut fonts: ResMut<Assets<Font>>) {
    let font = fonts.add(Font::from_bytes(
        include_bytes!("../../../assets/fonts/NotoSans.ttf").to_vec(),
    ));
    // Embedded for reproducibility: never resolve an installed OS font.
    commands
        .spawn((
            Name::new("Order of Battle command browser"),
            Widget::Root,
            crate::hud::HudPanel::Oob,
            crate::ui_theme::UiPointerSurface,
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                overflow: Overflow::scroll_y(),
                border: UiRect::all(px(1)),
                ..default()
            },
            theme.panel_border(),
            BackgroundColor(theme.panel_background),
            ScrollPosition::default(),
        ))
        .with_children(|root| {
            root.spawn((
                Widget::Body,
                Node {
                    position_type: PositionType::Relative,
                    flex_shrink: 0.0,
                    ..default()
                },
            ))
            .with_children(|panel| {
                for widget in [
                    Widget::Title,
                    Widget::Hide,
                    Widget::Scope,
                    Widget::Narrow,
                    Widget::Widen,
                    Widget::Search,
                    Widget::All,
                    Widget::Combat,
                    Widget::Reserve,
                    Widget::Attention,
                    Widget::Follow,
                    Widget::Notice,
                    Widget::Locate,
                    Widget::Previous,
                    Widget::Next,
                    Widget::Position,
                    Widget::Empty,
                    Widget::Scrollbar,
                ] {
                    spawn_text(panel, widget, &font, &theme);
                }
                crate::personnel_ui::spawn_organisation_entry(panel, &theme);
                for slot in 0..MAX_ROWS {
                    panel
                        .spawn((
                            Widget::Row(slot),
                            Node {
                                position_type: PositionType::Absolute,
                                border: UiRect::all(px(1)),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            theme.panel_border(),
                            BackgroundColor(theme.panel_background),
                        ))
                        .with_children(|row| {
                            for widget in [
                                Widget::Chevron(slot),
                                Widget::Symbol(slot),
                                Widget::Name(slot),
                                Widget::Count(slot),
                                Widget::Condition(slot),
                                Widget::Badge(slot),
                                Widget::Officer(slot),
                            ] {
                                spawn_text(row, widget, &font, &theme);
                            }
                            row.spawn((
                                Widget::Guide(slot),
                                Node {
                                    position_type: PositionType::Absolute,
                                    border: UiRect {
                                        left: px(1.),
                                        bottom: px(1.),
                                        ..default()
                                    },
                                    ..default()
                                },
                                theme.panel_border(),
                                BackgroundColor(Color::NONE),
                            ));
                            row.spawn((
                                Widget::Track(slot),
                                Node {
                                    position_type: PositionType::Absolute,
                                    justify_content: JustifyContent::SpaceBetween,
                                    ..default()
                                },
                                theme.panel_border(),
                                BackgroundColor(Color::NONE),
                            ))
                            .with_children(|tracks| {
                                for (organisation, color) in
                                    [(false, theme.strength), (true, theme.organisation)]
                                {
                                    let inner =
                                        crate::ui_theme::widgets::meter(tracks, color, px(62.));
                                    tracks
                                        .commands()
                                        .entity(inner)
                                        .insert(Meter { slot, organisation });
                                }
                            });
                        });
                }
            });
        });
    commands.spawn((
        Widget::Tooltip,
        GlobalZIndex(45),
        Text::default(),
        TextFont {
            font: font.into(),
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(theme.text),
        BackgroundColor(theme.tooltip_background),
        theme.panel_border(),
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::all(px(10)),
            border: UiRect::all(px(1)),
            max_width: px(460),
            ..default()
        },
    ));
}
fn spawn_text(
    parent: &mut ChildSpawnerCommands,
    widget: Widget,
    font: &Handle<Font>,
    theme: &OperationalUiTheme,
) {
    parent.spawn((
        widget,
        Text::default(),
        TextFont {
            font: font.into(),
            font_size: FontSize::Px(match widget {
                Widget::Title => theme.heading_size,
                Widget::Name(_) | Widget::Chevron(_) => 15.,
                Widget::Condition(_) | Widget::Badge(_) | Widget::Officer(_) | Widget::Count(_) => {
                    13.
                }
                _ => theme.body_size,
            }),
            weight: if matches!(widget, Widget::Title | Widget::Name(_) | Widget::Symbol(_)) {
                bevy::text::FontWeight::SEMIBOLD
            } else {
                default()
            },
            ..default()
        },
        TextColor(theme.text),
        TextLayout::no_wrap().with_justify(
            if matches!(widget, Widget::Symbol(_) | Widget::Chevron(_)) {
                Justify::Center
            } else {
                Justify::Left
            },
        ),
        Node {
            position_type: PositionType::Absolute,
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(Color::NONE),
        theme.panel_border(),
    ));
}

fn control_rect(widget: Widget, l: Layout) -> (f32, f32, f32, f32) {
    let w = l.width;
    let extra = ((w - 320.) * 0.25).max(0.);
    match widget {
        Widget::Title => (10.0, 6.0, w - 154.0, 30.0),
        Widget::Hide => (w - 50.0, 5.0, 44.0, 28.0),
        Widget::Scope => (8.0, 40.0, w - 84.0, 26.0),
        Widget::Narrow => (w - 70.0, 40.0, 28.0, 26.0),
        Widget::Widen => (w - 38.0, 40.0, 28.0, 26.0),
        Widget::Search => (8.0, 73.0, w - 16.0, 30.0),
        Widget::All => (8.0, 110.0, 42.0 + extra, 26.0),
        Widget::Combat => (56.0 + extra, 110.0, 76.0 + extra, 26.0),
        Widget::Reserve => (137.0 + 2. * extra, 110.0, 76.0 + extra, 26.0),
        Widget::Attention => (218.0 + 3. * extra, 110.0, w - 226.0 - 3. * extra, 26.0),
        Widget::Follow => (8.0, 140.0, 108.0, 25.0),
        Widget::Notice => (122.0, 140.0, w - 130.0, 25.0),
        Widget::Locate => (8.0, l.height - 32.0, 100.0, 26.0),
        Widget::Previous => (w - 66.0, l.height - 32.0, 26.0, 26.0),
        Widget::Next => (w - 36.0, l.height - 32.0, 26.0, 26.0),
        Widget::Position => (116.0, l.height - 29.0, w - 188.0, 24.0),
        Widget::Empty => (16.0, LIST_TOP + 12.0, w - 32.0, 72.0),
        _ => (0.0, 0.0, 0.0, 0.0),
    }
}
fn in_rect(p: Vec2, r: (f32, f32, f32, f32)) -> bool {
    p.x >= r.0 && p.x < r.0 + r.2 && p.y >= r.1 && p.y < r.1 + r.3
}

#[allow(clippy::too_many_arguments)]
fn browser_input(
    mut state: ResMut<OobPanelState>,
    cache: Res<BrowserCache>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mouse: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut text: MessageReader<KeyboardInput>,
    mut capture: ResMut<crate::ui_theme::UiInputCapture>,
    battle: Res<crate::combat::CombatPanelState>,
    mut gesture: Local<crate::selection::UiSelectionGesture<Key>>,
    motion: Option<Res<crate::selection::CameraGestureMotion>>,
    mut hud: Option<ResMut<crate::hud::HudLayout>>,
    mut scroll_roots: Query<(&crate::hud::HudPanel, &mut ScrollPosition)>,
) {
    let Ok(window) = windows.single() else {
        text.clear();
        return;
    };
    let ui = UiScaleContext::from_window(window, scale.0);
    state.hud_scroll = scroll_roots
        .iter_mut()
        .find_map(|(panel, mut scroll)| {
            if *panel != crate::hud::HudPanel::Oob {
                return None;
            }
            if let Some(rect) = hud
                .as_deref()
                .and_then(|hud| hud.rect(crate::hud::HudPanel::Oob))
            {
                let value = scroll
                    .y
                    .clamp(0.0, (MIN_HUD_CONTENT_HEIGHT - rect.height()).max(0.0));
                if scroll.y != value {
                    scroll.y = value;
                }
            }
            Some(scroll.y)
        })
        .unwrap_or(0.0);
    let l = Layout::for_hud(&state, ui, hud.as_deref());
    let shown = hud
        .as_deref()
        .map_or(state.visible, |hud| hud.visible(crate::hud::HudPanel::Oob));
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let over = shown
        && cursor.is_some_and(|p| l.contains(p))
        && !battle.contains_pointer(window.cursor_position(), ui);
    let was_focused = state.focus != Focus::None;
    if mouse.just_pressed(MouseButton::Left) {
        state.focus = Focus::None;
        if over && let Some(point) = cursor {
            let local = point - Vec2::new(l.left, l.top);
            let control = [
                Widget::Hide,
                Widget::Scope,
                Widget::Narrow,
                Widget::Widen,
                Widget::Search,
                Widget::All,
                Widget::Combat,
                Widget::Reserve,
                Widget::Attention,
                Widget::Follow,
                Widget::Notice,
                Widget::Locate,
                Widget::Previous,
                Widget::Next,
            ]
            .into_iter()
            .find(|w| in_rect(local, control_rect(*w, l)));
            match control {
                Some(Widget::Hide) => {
                    state.visible = false;
                    if let Some(hud) = hud.as_deref_mut() {
                        hud.close_browser();
                    }
                }
                Some(Widget::Scope) => {
                    state.scope = match state.scope {
                        Some(FactionId::SideA) => Some(FactionId::SideB),
                        Some(FactionId::SideB) => None,
                        None => Some(FactionId::SideA),
                    };
                    state.scroll = 0;
                    state.revealed = None;
                    state.filter_collapsed.clear();
                    state.dirty = true;
                }
                Some(Widget::Narrow) => {
                    state.width = if hud.is_some() {
                        (l.width - 20.0).max(320.0)
                    } else {
                        (state.width - 20.0).max(340.0)
                    };
                    if let Some(hud) = hud.as_deref_mut() {
                        hud.set_dock_width(state.width);
                    }
                }
                Some(Widget::Widen) => {
                    state.width = if hud.is_some() {
                        (l.width + 20.0).min(440.0)
                    } else {
                        (state.width + 20.0).min(380.0)
                    };
                    if let Some(hud) = hud.as_deref_mut() {
                        hud.set_dock_width(state.width);
                    }
                }
                Some(Widget::Search) => state.focus = Focus::Search,
                Some(Widget::All | Widget::Combat | Widget::Reserve | Widget::Attention) => {
                    state.filter = match control {
                        Some(Widget::Combat) => Filter::Combat,
                        Some(Widget::Reserve) => Filter::Reserve,
                        Some(Widget::Attention) => Filter::Attention,
                        _ => Filter::All,
                    };
                    state.scroll = 0;
                    state.filter_collapsed.clear();
                    state.revealed = None;
                    state.dirty = true;
                }
                Some(Widget::Follow) => {
                    state.follow_selection = !state.follow_selection;
                    if state.follow_selection {
                        state.last_selection = None;
                    }
                }
                Some(Widget::Notice) => {
                    if state.revealed.is_some() {
                        state.revealed = None;
                        state.dirty = true;
                    } else {
                        state.pending.push(Action::Reveal);
                    }
                }
                Some(Widget::Locate) => state.pending.push(Action::Locate),
                Some(Widget::Previous) => state.scroll = state.scroll.saturating_sub(l.rows.max(1)),
                Some(Widget::Next) => {
                    state.scroll =
                        (state.scroll + l.rows.max(1)).min(cache.rows.len().saturating_sub(l.rows))
                }
                _ => {
                    if let Some(row) = l.row(point).and_then(|i| cache.rows.get(state.scroll + i)) {
                        state.focus = Focus::Tree;
                        state.focused_row = Some(row.key);
                        if let Some(entry) = cache.catalog.entries.get(&row.key)
                            && local.x < 32.0 + indent(entry)
                            && !entry.children.is_empty()
                        {
                            toggle_expansion(&mut state, row.key);
                        }
                    }
                }
            }
        }
    }
    let target = over.then_some(cursor).flatten().and_then(|point| {
        let row = l
            .row(point)
            .and_then(|i| cache.rows.get(state.scroll + i))?;
        let entry = cache.catalog.entries.get(&row.key)?;
        let disclosure = point.x - l.left < 32.0 + indent(entry) && !entry.children.is_empty();
        (!disclosure).then_some(row.key)
    });
    if mouse.just_pressed(MouseButton::Left) {
        state.pressed_formation = target.and_then(|key| {
            let entry = cache.catalog.entries.get(&key)?;
            match key {
                Key::Formation(id) if entry.unit.is_none() => Some(id),
                _ => None,
            }
        });
    }
    if !shown
        || !window.focused
        || keys.pressed(KeyCode::Escape)
        || scroll.delta != Vec2::ZERO
        || mouse.pressed(MouseButton::Right)
        || (!mouse.pressed(MouseButton::Left) && !mouse.just_released(MouseButton::Left))
    {
        state.pressed_formation = None;
    }
    if let Some((key, modifiers)) = gesture.observe(
        &mouse,
        target,
        cursor,
        crate::selection::SelectionModifiers::from_keys(Some(&keys)),
        window.focused
            && motion.as_deref().is_none_or(|motion| !motion.moving)
            && !keys.pressed(KeyCode::Escape)
            && scroll.delta == Vec2::ZERO,
    ) {
        state.select_row(key, modifiers);
    }
    if over
        && scroll.delta.y != 0.0
        && (hud.is_none() || l.viewport_height >= MIN_HUD_CONTENT_HEIGHT)
    {
        state.scroll = if scroll.delta.y > 0.0 {
            state.scroll.saturating_sub(3)
        } else {
            (state.scroll + 3).min(cache.rows.len().saturating_sub(l.rows))
        };
    }
    if state.focus != Focus::Search
        && keys.just_pressed(KeyCode::KeyO)
        && (!capture.keyboard_focused() || was_focused)
    {
        state.visible = !shown;
        if let Some(hud) = hud.as_deref_mut() {
            if state.visible {
                hud.open_browser();
            } else {
                hud.close_browser();
            }
        }
        state.focus = if state.visible {
            Focus::Tree
        } else {
            Focus::None
        };
    }
    let input_focus = state.focus;
    if shown && input_focus == Focus::Search {
        for event in text.read().filter(|e| e.state == ButtonState::Pressed) {
            if event.key_code == KeyCode::Backspace {
                if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
                    state.search.clear();
                    state.filter_collapsed.clear();
                } else {
                    state.search.pop();
                }
                state.dirty = true;
                state.revealed = None;
                state.filter_collapsed.clear();
                state.scroll = 0;
            } else if !keys.pressed(KeyCode::ControlLeft)
                && !keys.pressed(KeyCode::ControlRight)
                && let Some(value) = &event.text
            {
                for ch in value.chars().filter(|c| !c.is_control()) {
                    if state.search.chars().count() < 80 {
                        state.search.push(ch);
                    }
                }
                state.dirty = true;
                state.revealed = None;
                state.filter_collapsed.clear();
                state.scroll = 0;
            }
        }
        if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Tab) {
            state.focus = Focus::Tree;
            state.focused_row = cache.rows.first().map(|r| r.key);
        }
    } else {
        text.clear();
    }
    if shown && input_focus == Focus::Tree {
        navigate_tree(&mut state, &cache, &keys, l.rows);
        if keys.just_pressed(KeyCode::Tab) {
            state.focus = Focus::Search;
        }
    }
    if shown
        && hud.is_some()
        && l.viewport_height < MIN_HUD_CONTENT_HEIGHT
        && state.focus == Focus::Tree
        && keys.get_just_pressed().any(|key| {
            matches!(
                key,
                KeyCode::ArrowUp
                    | KeyCode::ArrowDown
                    | KeyCode::ArrowLeft
                    | KeyCode::ArrowRight
                    | KeyCode::Enter
                    | KeyCode::Tab
            )
        })
    {
        for (panel, mut scroll) in &mut scroll_roots {
            if *panel != crate::hud::HudPanel::Oob {
                continue;
            }
            let bottom = LIST_TOP + ROW_HEIGHT;
            let value = if scroll.y > LIST_TOP {
                LIST_TOP
            } else if scroll.y + l.viewport_height < bottom {
                bottom - l.viewport_height
            } else {
                scroll.y
            };
            let value = value.clamp(0.0, l.height - l.viewport_height);
            if scroll.y != value {
                scroll.y = value;
            }
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.focus = Focus::None;
    }
    if !shown {
        state.focus = Focus::None;
    }
    let owns_keyboard = was_focused || state.focus != Focus::None;
    capture.set_browser_keyboard(owns_keyboard);
    if owns_keyboard {
        keys.clear();
    }
}
fn indent(entry: &Entry) -> f32 {
    entry.depth.min(6) as f32 * 12.0
}
impl OobPanelState {
    pub(crate) fn browsing_tree(&self) -> bool {
        self.focus == Focus::Tree
    }

    pub(crate) fn pressed_formation(&self) -> Option<ech_sim::FormationId> {
        self.pressed_formation
    }

    fn select_row(&mut self, key: Key, modifiers: crate::selection::SelectionModifiers) {
        self.pending.push(if modifiers.shift {
            Action::Range(key, modifiers.control)
        } else {
            Action::Select(key, modifiers.control)
        });
    }

    pub(crate) fn for_player(faction: FactionId) -> Self {
        Self {
            scope: Some(faction),
            ..Self::default()
        }
    }

    /// Native evidence changes only browser filters to expose one real row.
    /// The actual pointer gesture still goes through ordinary OOB selection.
    pub(crate) fn configure_hierarchy_probe_view(&mut self, name: &str) {
        self.search = name.into();
        self.filter = Filter::All;
        self.scope = Some(FactionId::SideA);
        self.scroll = 0;
        self.hud_scroll = 0.0;
        self.focus = Focus::None;
        self.follow_selection = false;
        self.revealed = None;
        self.dirty = true;
    }

    /// Reveals the current inspection target without changing filters or authority.
    pub(crate) fn request_reveal_selected(&mut self) {
        self.visible = true;
        self.pending.push(Action::Reveal);
    }

    fn filtering(&self) -> bool {
        !self.search.trim().is_empty() || self.filter != Filter::All
    }
    fn expanded_for_view(&self, key: Key) -> bool {
        if self.filtering() {
            !self.filter_collapsed.contains(&key)
        } else {
            self.expanded.contains(&key)
        }
    }
}
fn toggle_expansion(state: &mut OobPanelState, key: Key) {
    if state.filtering() {
        if !state.filter_collapsed.insert(key) {
            state.filter_collapsed.remove(&key);
        }
    } else if !state.expanded.insert(key) {
        state.expanded.remove(&key);
    }
    state.dirty = true;
}

fn navigate_tree(
    state: &mut OobPanelState,
    cache: &BrowserCache,
    keys: &ButtonInput<KeyCode>,
    count: usize,
) {
    let Some(mut index) = state
        .focused_row
        .and_then(|key| cache.rows.iter().position(|r| r.key == key))
        .or((!cache.rows.is_empty()).then_some(0))
    else {
        return;
    };
    if keys.just_pressed(KeyCode::ArrowDown) {
        index = (index + 1).min(cache.rows.len() - 1);
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        index = index.saturating_sub(1);
    }
    let key = cache.rows[index].key;
    state.focused_row = Some(key);
    if let Some(entry) = cache.catalog.entries.get(&key) {
        if keys.just_pressed(KeyCode::ArrowRight) && !entry.children.is_empty() {
            if !state.expanded_for_view(key) {
                toggle_expansion(state, key);
            } else {
                state.focused_row = cache
                    .rows
                    .iter()
                    .skip(index + 1)
                    .find(|r| {
                        cache
                            .catalog
                            .entries
                            .get(&r.key)
                            .is_some_and(|e| e.parent == Some(key))
                    })
                    .map(|r| r.key)
                    .or(Some(key));
            }
        }
        if keys.just_pressed(KeyCode::ArrowLeft) {
            if !entry.children.is_empty() && state.expanded_for_view(key) {
                toggle_expansion(state, key);
            } else {
                state.focused_row = entry.parent;
            }
        }
    }
    if keys.just_pressed(KeyCode::Enter) {
        state.select_row(
            key,
            crate::selection::SelectionModifiers::from_keys(Some(keys)),
        );
    }
    if keys.get_just_pressed().any(|k| {
        matches!(
            k,
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight
        )
    }) {
        scroll_to(state, &cache.rows, state.focused_row, count);
    }
}
fn scroll_to(state: &mut OobPanelState, rows: &[VisibleRow], key: Option<Key>, count: usize) {
    if let Some(index) = key.and_then(|k| rows.iter().position(|r| r.key == k)) {
        if index < state.scroll {
            state.scroll = index;
        } else if index >= state.scroll + count.max(1) {
            state.scroll = index + 1 - count.max(1);
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct Selection<'w> {
    units: ResMut<'w, MapSelection>,
    inspector: ResMut<'w, InspectorState>,
    context: crate::selection::SelectionContext<'w>,
    policy: Option<Res<'w, crate::combat::CombatVisibilityPolicy>>,
    camera: ResMut<'w, crate::camera::CameraFocusRequest>,
}
impl Selection<'_> {
    fn key(&self, catalog: &Catalog) -> Option<Key> {
        if self.inspector.focus() == InspectorFocus::Formation {
            self.context
                .formations
                .as_deref()
                .and_then(FormationSelection::selected)
                .map(Key::Formation)
                .filter(|key| catalog.entries.contains_key(key))
        } else {
            self.units
                .units()
                .primary()
                .and_then(|id| catalog.unit_keys.get(&id).copied())
        }
    }
    fn select(&mut self, entry: &Entry, toggle: bool, sim: &SimulationResource) {
        self.select_identity(entry.unit, entry.key, toggle, sim);
    }

    /// Build an inclusive visible command range on explicit Shift activation.
    /// Command and physical rows share a list, but never share a range.
    fn select_range(
        &mut self,
        anchor: Option<Key>,
        end: Key,
        additive: bool,
        cache: &BrowserCache,
        sim: &SimulationResource,
    ) -> bool {
        let Key::Formation(primary) = end else {
            return false;
        };
        let Some(anchor) = anchor.filter(|key| matches!(key, Key::Formation(_))) else {
            return false;
        };
        let find = |key| cache.rows.iter().position(|row| row.key == key);
        let Some((i, j)) = find(anchor).zip(find(end)) else {
            return false;
        };
        let ids = cache.rows[i.min(j)..=i.max(j)]
            .iter()
            .filter_map(|row| match row.key {
                Key::Formation(id) if cache.catalog.entries.get(&row.key)?.unit.is_none() => {
                    Some(id)
                }
                _ => None,
            });
        self.context.select_command_range(
            primary,
            ids,
            sim,
            self.policy.as_deref().copied().unwrap_or_default(),
            &mut self.units,
            &mut self.inspector,
            additive,
        )
    }

    fn select_identity(
        &mut self,
        unit: Option<ech_sim::UnitId>,
        key: Key,
        toggle: bool,
        sim: &SimulationResource,
    ) {
        let policy = self.policy.as_deref().copied().unwrap_or_default();
        if let Some(id) = unit {
            self.context.select_physical_unit(
                id,
                sim,
                policy,
                &mut self.units,
                &mut self.inspector,
                if toggle {
                    crate::selection::UnitSelectionAction::Toggle
                } else {
                    crate::selection::UnitSelectionAction::Replace
                },
            );
        } else if let Key::Formation(id) = key {
            self.context.select_explicit_formation(
                id,
                sim,
                policy,
                &mut self.units,
                &mut self.inspector,
                toggle,
            );
        }
    }
}

type Widgets<'w, 's> = Query<
    'w,
    's,
    (
        &'static Widget,
        &'static ComputedNode,
        &'static mut Node,
        Option<&'static mut Text>,
        &'static mut Visibility,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
        Option<&'static mut TextColor>,
    ),
>;

#[allow(clippy::too_many_arguments)]
fn update_browser(
    sim: Res<SimulationResource>,
    mut state: ResMut<OobPanelState>,
    mut cache: ResMut<BrowserCache>,
    mut selection: Selection,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    theme: Res<OperationalUiTheme>,
    mouse: Res<ButtonInput<MouseButton>>,
    visibility_policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    scroll_roots: Query<(&crate::hud::HudPanel, &ScrollPosition)>,
    mut widgets: Widgets,
    mut meters: Query<(&Meter, &mut Node), Without<Widget>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = UiScaleContext::from_window(window, scale.0);
    state.hud_scroll = scroll_roots
        .iter()
        .find_map(|(panel, scroll)| (*panel == crate::hud::HudPanel::Oob).then_some(scroll.y))
        .unwrap_or(0.0);
    let l = Layout::for_hud(&state, ui, hud.as_deref());
    let shown = hud
        .as_deref()
        .map_or(state.visible, |hud| hud.visible(crate::hud::HudPanel::Oob));
    if !shown && state.pending.is_empty() {
        cache.hidden_dirty |= sim.is_changed();
        cache.painted = None;
        for (_, _, _, _, mut visibility, _, _, _) in &mut widgets {
            visibility.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    let policy = visibility_policy.as_deref().copied().unwrap_or_default();
    let stamp = (
        sim.oob_version(),
        sim.state().operational_membership_revision(),
        sim.state().battle_group_revision(),
        policy,
    );
    let structural = cache.structure != Some(stamp);
    if structural {
        cache.catalog = Catalog::build(sim.state(), policy);
        cache.structure = Some(stamp);
        cache.structure_builds += 1;
        state
            .expanded
            .retain(|key| cache.catalog.entries.contains_key(key));
        state.dirty = true;
    }
    if structural || sim.is_changed() || cache.hidden_dirty {
        cache.painted = None;
        cache.summaries = model::summaries(sim.state(), &cache.catalog);
        cache.summary_builds += 1;
        cache.hidden_dirty = false;
        if state.filter != Filter::All {
            state.dirty = true;
        }
    }
    let mut reveal = false;
    for action in std::mem::take(&mut state.pending) {
        match action {
            Action::Select(key, toggle) | Action::Range(key, toggle) => {
                if matches!(action, Action::Range(..))
                    && selection.select_range(state.range_anchor, key, toggle, &cache, &sim)
                {
                    continue;
                }
                if let Some(entry) = cache.catalog.entries.get(&key) {
                    selection.select(entry, toggle, &sim);
                    state.range_anchor = entry.unit.is_none().then_some(key);
                }
            }
            Action::Locate => {
                if let Some(entry) = selection
                    .key(&cache.catalog)
                    .and_then(|k| cache.catalog.entries.get(&k))
                    && let Some(unit) = entry
                        .unit
                        .or(entry.host)
                        .and_then(|id| sim.unit(id))
                        .filter(|u| u.is_on_map())
                {
                    selection.camera.0 = crate::units::unit_world_position(unit, sim.state());
                }
            }
            Action::Reveal => {
                if let Some(entry) = selection
                    .key(&cache.catalog)
                    .and_then(|k| cache.catalog.entries.get(&k))
                {
                    state.scope = Some(entry.faction);
                }
                state.dirty = true;
                reveal = true;
            }
        }
    }
    // Remove only stale client references; legitimate defeated records stay inspectable.
    if let Some(formations) = selection.context.formations.as_deref_mut() {
        formations.retain_existing(sim.state().oob());
    }
    let valid_units = selection
        .units
        .units()
        .iter()
        .filter(|id| sim.unit(*id).is_some())
        .collect::<Vec<_>>();
    if valid_units.len() != selection.units.units().len() {
        selection.units.select_units(&valid_units, &sim, false);
    }
    let selected = selection.key(&cache.catalog);
    let changed_selection = selected != state.last_selection;
    if changed_selection {
        let had_reveal = state.revealed.take().is_some();
        state.dirty |= had_reveal;
    }
    if reveal {
        state.revealed = selected;
    }
    let follow = reveal || (state.follow_selection && (changed_selection || structural));
    if follow {
        if let Some(key) = selected {
            if let Some(entry) = cache.catalog.entries.get(&key)
                && state.scope.is_some()
            {
                state.scope = Some(entry.faction);
            }
            for ancestor in cache.catalog.ancestors(key) {
                state.expanded.insert(ancestor);
                state.filter_collapsed.remove(&ancestor);
            }
        }
        state.dirty = true;
    }
    state.last_selection = selected;
    if state.dirty {
        cache.painted = None;
        cache.rows = model::visible_rows(
            &cache.catalog,
            &cache.summaries,
            &state.expanded,
            state.scope,
            &state.search,
            state.filter,
            state.revealed,
        );
        if state.filtering() {
            let rows = cache
                .rows
                .iter()
                .filter(|r| {
                    !cache
                        .catalog
                        .ancestors(r.key)
                        .iter()
                        .any(|key| state.filter_collapsed.contains(key))
                })
                .cloned()
                .collect();
            cache.rows = rows;
        }
        state.dirty = false;
    }
    if cache.painted.is_none() || changed_selection {
        state.selection_hidden =
            selected.is_some_and(|key| !cache.rows.iter().any(|r| r.key == key));
    }
    if follow {
        scroll_to(&mut state, &cache.rows, selected, l.rows);
    }
    state.scroll = state.scroll.min(cache.rows.len().saturating_sub(l.rows));
    if cache.painted.is_none()
        && state
            .focused_row
            .is_some_and(|key| !cache.rows.iter().any(|r| r.key == key))
    {
        state.focused_row = cache.rows.first().map(|r| r.key);
    }
    let cursor = if selection
        .context
        .combat
        .as_deref()
        .is_some_and(|battle| battle.contains_pointer(window.cursor_position(), ui))
    {
        None
    } else {
        ui.cursor_to_ui(window.cursor_position())
    };
    let local = cursor
        .filter(|p| l.contains(*p))
        .map(|p| p - Vec2::new(l.left, l.top));
    if widgets.is_empty() {
        cache.painted = None;
        return;
    }
    let marked = std::array::from_fn(|slot| {
        let Some(entry) = cache
            .rows
            .get(state.scroll + slot)
            .and_then(|r| cache.catalog.entries.get(&r.key))
        else {
            return false;
        };
        if let Some(unit) = entry.unit {
            selection.units.units().contains(unit)
        } else {
            matches!(entry.key,Key::Formation(id) if selection.context.formations.as_deref().is_some_and(|f|f.contains(id)))
        }
    });
    let paint = Paint {
        layout: l,
        scroll: state.scroll,
        follow: state.follow_selection,
        focused: state.focused_row,
        focus: state.focus,
        marked,
        selected,
        local,
        pressed: mouse.pressed(MouseButton::Left),
        screen: ui.logical_size(),
        shown,
    };
    if cache.painted.as_ref() == Some(&paint) && !cache.settle_tooltip && !theme.is_changed() {
        return;
    }
    cache.painted = Some(paint);
    let mut settle_tooltip = false;
    for (gauge, mut node) in &mut meters {
        let Some(summary) = cache
            .rows
            .get(state.scroll + gauge.slot)
            .and_then(|r| cache.summaries.get(&r.key))
        else {
            continue;
        };
        let bps = if gauge.organisation {
            summary.readiness.organisation_bps
        } else {
            summary.readiness.personnel_strength_bps
        };
        let value = (summary.readiness.maximum_personnel > 0).then_some(f32::from(bps) / 10_000.);
        crate::ui_theme::widgets::fill(&mut node, value);
    }
    let hovered_row = cursor
        .filter(|p| l.contains(*p))
        .and_then(|p| l.row(p))
        .and_then(|i| cache.rows.get(state.scroll + i));
    let locate = selected
        .and_then(|k| cache.catalog.entries.get(&k))
        .and_then(|e| e.unit.or(e.host))
        .and_then(|id| sim.unit(id))
        .is_some_and(|u| u.is_on_map());
    for (widget, computed, mut node, text, mut visibility, mut background, mut border, color) in
        &mut widgets
    {
        let mut label = String::new();
        let mut tint = theme.text;
        *visibility = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        background.0 = Color::NONE;
        *border = theme.panel_border();
        if *widget == Widget::Root {
            node.left = px(l.left);
            node.top = px(l.viewport_top);
            node.width = px(l.width);
            node.height = px(l.viewport_height);
            background.0 = theme.panel_background;
            continue;
        }
        if *widget == Widget::Body {
            node.left = px(0.0);
            node.top = px(0.0);
            node.width = px(l.width);
            node.height = px(l.height);
            continue;
        }
        if *widget == Widget::Tooltip {
            if shown
                && let Some(point) = cursor
                && let Some(tip) = tooltip(hovered_row, local, l, &cache, locate)
            {
                label = tip;
                node.left =
                    px((l.left + l.width + 8.0).min((ui.logical_size().x - 460.0).max(0.0)));
                let measured_height =
                    (computed.size.y * computed.inverse_scale_factor()).max(190.0);
                node.top = px(point
                    .y
                    .min((ui.logical_size().y - measured_height - 12.0).max(12.0)));
                node.max_height = px((ui.logical_size().y - 24.0).max(0.0));
                node.overflow = Overflow::clip();
                node.width = px(460.0_f32.min(ui.logical_size().x));
                background.0 = theme.tooltip_background;
            } else {
                *visibility = Visibility::Hidden;
            }
        } else if let Some((slot, part)) = row_part(*widget) {
            let row = (slot < l.rows)
                .then(|| cache.rows.get(state.scroll + slot))
                .flatten();
            let Some(row) = row else {
                *visibility = Visibility::Hidden;
                continue;
            };
            let Some(entry) = cache.catalog.entries.get(&row.key) else {
                *visibility = Visibility::Hidden;
                continue;
            };
            let Some(summary) = cache.summaries.get(&row.key) else {
                *visibility = Visibility::Hidden;
                continue;
            };
            let x = indent(entry);
            let primary = selected == Some(row.key);
            let matching_selected = primary || marked.get(slot).copied().unwrap_or(false);
            let hovered = hovered_row.is_some_and(|r| r.key == row.key);
            let focused = state.focus == Focus::Tree && state.focused_row == Some(row.key);
            let badge_left = l.width - 127.0;
            let condition_left = 24.0 + x.min((badge_left - 196.).max(0.));
            let middle_left = 65. + x;
            let (left, top, width, height) = match part {
                0 => (
                    5.0,
                    LIST_TOP + slot as f32 * ROW_HEIGHT,
                    l.width - 12.0,
                    ROW_HEIGHT - 3.0,
                ),
                1 => (23.0 + x, 4.0, 37.0, 21.0),
                2 => (2.0 + x, 3.0, 20.0, 22.0),
                3 => (middle_left, 2.0, (l.width - 134.0 - x).max(40.0), 23.0),
                4 => (l.width - 67.0, 4.0, 47.0, 22.0),
                5 => (
                    condition_left,
                    42.0,
                    (badge_left - 8.0 - condition_left).max(0.0),
                    17.0,
                ),
                6 => (badge_left, 42.0, 103.0, 21.0),
                7 => (
                    middle_left,
                    23.0,
                    (l.width - middle_left - 23.).max(40.),
                    19.0,
                ),
                8 => (x - 6., 0., 9., 15.),
                _ => (condition_left, 60., 132., 5.),
            };
            node.left = px(left);
            node.top = px(top);
            node.width = px(width);
            node.height = px(height);
            match part {
                0 => {
                    background.0 = if hovered {
                        theme.button_color(
                            if mouse.pressed(MouseButton::Left) {
                                Interaction::Pressed
                            } else {
                                Interaction::Hovered
                            },
                            true,
                            matching_selected,
                        )
                    } else if matching_selected {
                        theme.selection_highlight
                    } else if entry.unit.is_some() {
                        theme.row_alternate
                    } else {
                        theme.surface
                    };
                    node.border = if focused {
                        UiRect::all(px(2.))
                    } else {
                        UiRect::left(px(3.))
                    };
                    *border = BorderColor::all(if focused {
                        theme.focus
                    } else if matching_selected {
                        theme.accent
                    } else {
                        Color::NONE
                    });
                }
                1 => {
                    label = entry.symbol.into();
                    tint = if entry.symbol == "HQ" {
                        theme.text
                    } else {
                        theme.accent
                    };
                    background.0 = theme.title_background;
                    node.border_radius = BorderRadius::all(px(theme.corner));
                }
                2 => {
                    label = if entry.children.is_empty() {
                        ""
                    } else if state.expanded_for_view(row.key) {
                        "−"
                    } else {
                        "+"
                    }
                    .into();
                    tint = theme.secondary;
                }
                3 => {
                    let mut name = model::display_name(&entry.name);
                    if let Some(designation) = entry.unit_name.as_ref() {
                        name = format!("{designation} · {name}");
                    }
                    if matching_selected {
                        name.insert_str(0, if primary { "> " } else { "+ " });
                    }
                    label = elide(&name, ((width / 7.9) as usize).max(6));
                    if row.context || matching_selected {
                        tint = theme.accent;
                    }
                }
                4 => {
                    if entry.unit.is_none() {
                        label = format!("{} bn", summary.battalions);
                    } else if let Some(duty) = &summary.duty {
                        label = [
                            duty.manual_protected.then_some("M"),
                            duty.committed.then_some("C"),
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    }
                    tint = theme.secondary;
                }
                5 => {
                    label = if entry.symbol == "HQ" {
                        "Physical HQ".into()
                    } else {
                        summary.condition()
                    };
                    tint = theme.secondary;
                }
                6 => {
                    label = summary.badge();
                    if summary.attention() {
                        label.insert_str(0, "! ");
                        tint = theme.warning;
                    } else if summary.readiness.engaged_count > 0 {
                        tint = theme.critical;
                    } else {
                        tint = theme.secondary;
                    }
                    label = elide(&label, 15);
                }
                7 => {
                    tint = theme.muted;
                    label = if let Some(duty) = &summary.duty {
                        if entry.symbol == "HQ" {
                            "Command post".into()
                        } else {
                            duty.role.label().into()
                        }
                    } else if let Key::Formation(id) = entry.key {
                        let state = sim.state();
                        let leader = state.commander_for_formation(id).map_or_else(
                            || {
                                if state.named_commanders_enabled() {
                                    "Vacant"
                                } else {
                                    "Unnamed command"
                                }
                            },
                            |officer| officer.name.as_str(),
                        );
                        let status = crate::command_cards::operation_status(state, id);
                        let detail = if row.context { "Ancestor" } else { status };
                        let short = elide(leader, ((width - 85.).max(55.) / 7.) as usize);
                        format!("{short}   ·   {detail}")
                    } else {
                        "Unit".into()
                    };
                }
                8 if entry.depth == 0 => *visibility = Visibility::Hidden,
                9 if summary.readiness.maximum_personnel == 0 => *visibility = Visibility::Hidden,
                _ => {}
            }
        } else {
            let r = control_rect(*widget, l);
            node.left = px(r.0);
            node.top = px(r.1);
            node.width = px(r.2);
            node.height = px(r.3);
            let selected_control = matches!(
                (*widget, state.filter),
                (Widget::All, Filter::All)
                    | (Widget::Combat, Filter::Combat)
                    | (Widget::Reserve, Filter::Reserve)
                    | (Widget::Attention, Filter::Attention)
            ) || (*widget == Widget::Follow && state.follow_selection);
            let hovered = local.is_some_and(|p| in_rect(p, r));
            let interactive = matches!(
                widget,
                Widget::Hide
                    | Widget::Scope
                    | Widget::Narrow
                    | Widget::Widen
                    | Widget::Search
                    | Widget::All
                    | Widget::Combat
                    | Widget::Reserve
                    | Widget::Attention
                    | Widget::Follow
                    | Widget::Notice
                    | Widget::Locate
                    | Widget::Previous
                    | Widget::Next
            );
            if interactive {
                node.padding = UiRect::axes(px(6), px(3));
                node.border = if selected_control {
                    UiRect::bottom(px(2.))
                } else {
                    UiRect::default()
                };
                if selected_control {
                    *border = BorderColor::all(theme.accent);
                }
                node.border_radius = BorderRadius::all(px(theme.corner));
                background.0 = theme.button_color(
                    if hovered && mouse.pressed(MouseButton::Left) {
                        Interaction::Pressed
                    } else if hovered {
                        Interaction::Hovered
                    } else {
                        Interaction::None
                    },
                    *widget != Widget::Locate || locate,
                    selected_control,
                );
            }
            match widget {
                Widget::Title => {
                    label = "Order of Battle".into();
                    node.border = UiRect::left(px(3.));
                    node.padding = UiRect::left(px(6.));
                    *border = BorderColor::all(theme.accent);
                }
                Widget::Hide => label = "Hide".into(),
                Widget::Scope => {
                    label = match state.scope {
                        Some(faction) if !policy.permits(faction) => "Side not inspectable",
                        Some(FactionId::SideA) => "Side A | command tree",
                        Some(FactionId::SideB) => "Side B | command tree",
                        None if !policy.permits(FactionId::SideA)
                            && !policy.permits(FactionId::SideB) =>
                        {
                            "No inspectable sides"
                        }
                        None if hud.is_some() => "Inspectable sides",
                        None => "Inspectable sides - DEBUG",
                    }
                    .into()
                }
                Widget::Narrow => label = "-".into(),
                Widget::Widen => label = "+".into(),
                Widget::Search => {
                    label = if state.search.is_empty() {
                        tint = theme.muted;
                        "Search formations and units…".into()
                    } else {
                        format!(
                            "{}{}",
                            elide(&state.search, 38),
                            if state.focus == Focus::Search {
                                "|"
                            } else {
                                ""
                            }
                        )
                    };
                    background.0 = theme.title_background;
                    node.border = UiRect::all(px(1));
                    if state.focus == Focus::Search {
                        *border = BorderColor::all(theme.focus);
                    }
                }
                Widget::All => label = "All".into(),
                Widget::Combat => label = "Combat".into(),
                Widget::Reserve => label = "Reserve".into(),
                Widget::Attention => label = "Attention".into(),
                Widget::Follow => {
                    label = if state.follow_selection {
                        "Following"
                    } else {
                        "Follow off"
                    }
                    .into()
                }
                Widget::Notice => {
                    label = if state.revealed.is_some() {
                        "Clear reveal".into()
                    } else if state.selection_hidden {
                        "Reveal hidden selection".into()
                    } else {
                        "Reveal selected".into()
                    }
                }
                Widget::Locate => {
                    label = if selected
                        .and_then(|k| cache.catalog.entries.get(&k))
                        .is_some_and(|e| e.unit.is_some())
                    {
                        "Centre unit"
                    } else {
                        "Locate HQ"
                    }
                    .into();
                    if !locate {
                        tint = theme.disabled_tint;
                    }
                }
                Widget::Previous => label = "<".into(),
                Widget::Next => label = ">".into(),
                Widget::Position => {
                    label = format!(
                        "{}–{}  /  {}",
                        if cache.rows.is_empty() {
                            0
                        } else {
                            state.scroll + 1
                        },
                        (state.scroll + l.rows).min(cache.rows.len()),
                        cache.rows.len()
                    )
                }
                Widget::Empty => {
                    label = if state.scope.is_some_and(|faction| !policy.permits(faction)) {
                        "This side is not inspectable"
                    } else {
                        "No matching entries"
                    }
                    .into();
                    if !cache.rows.is_empty() {
                        *visibility = Visibility::Hidden;
                    }
                }
                Widget::Scrollbar => {
                    if cache.rows.len() <= l.rows {
                        *visibility = Visibility::Hidden;
                    }
                    let track = l.rows as f32 * ROW_HEIGHT;
                    let fraction = (l.rows as f32 / cache.rows.len().max(1) as f32).min(1.0);
                    node.left = px(l.width - 4.0);
                    node.width = px(3);
                    node.top =
                        px(LIST_TOP + track * state.scroll as f32 / cache.rows.len().max(1) as f32);
                    node.height = px((track * fraction).max(6.0));
                    background.0 = theme.accent;
                }
                _ => {}
            }
        }
        if let Some(mut text) = text
            && **text != label
        {
            if *widget == Widget::Tooltip {
                settle_tooltip = true;
            }
            **text = label;
        }
        if let Some(mut color) = color {
            color.0 = tint;
        }
    }
    cache.settle_tooltip = settle_tooltip;
}
fn row_part(widget: Widget) -> Option<(usize, u8)> {
    match widget {
        Widget::Row(i) => Some((i, 0)),
        Widget::Symbol(i) => Some((i, 1)),
        Widget::Chevron(i) => Some((i, 2)),
        Widget::Name(i) => Some((i, 3)),
        Widget::Count(i) => Some((i, 4)),
        Widget::Condition(i) => Some((i, 5)),
        Widget::Badge(i) => Some((i, 6)),
        Widget::Officer(i) => Some((i, 7)),
        Widget::Guide(i) => Some((i, 8)),
        Widget::Track(i) => Some((i, 9)),
        _ => None,
    }
}
fn elide(label: &str, count: usize) -> String {
    let chars = label.chars().collect::<Vec<_>>();
    if chars.len() <= count {
        return label.into();
    }
    let tail = 8.min(count / 2);
    format!(
        "{}\u{2026}{}",
        chars.iter().take(count - tail - 1).collect::<String>(),
        chars.iter().skip(chars.len() - tail).collect::<String>()
    )
}
fn tooltip(
    row: Option<&VisibleRow>,
    local: Option<Vec2>,
    l: Layout,
    cache: &BrowserCache,
    locate: bool,
) -> Option<String> {
    if let Some(row) = row {
        let entry = cache.catalog.entries.get(&row.key)?;
        let s = cache.summaries.get(&row.key)?;
        let full_name = entry.unit_name.as_ref().map_or_else(
            || entry.name.clone(),
            |designation| format!("{designation} | {}", entry.name),
        );
        if let Some(duty) = &s.duty {
            let formation_name = |id: Option<ech_sim::FormationId>| {
                id.and_then(|id| cache.catalog.entries.get(&Key::Formation(id)))
                    .map_or("None assigned", |entry| entry.name.as_str())
            };
            let destination = duty.destination.map_or_else(
                || "No destination assigned".into(),
                |cell| format!("({}, {})", cell.q(), cell.r()),
            );
            let supported = if duty.role == ech_sim::UnitDutyRole::Headquarters {
                format!(
                    "\nSupports: {}\nPhysical HQ excluded from battalion and reserve totals.",
                    duty.headquarters_formations
                        .iter()
                        .map(|id| formation_name(Some(*id)))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                String::new()
            };
            return Some(format!(
                "{full_name}\n{}   ·   {}\n{}\nController    {}\nReserve owner    {}\n{}   ·   {}\nDestination    {destination}\n{}{supported}\nM  Protected orders    C  Retained commitment",
                duty.role.label(),
                duty.execution.label(),
                s.condition(),
                formation_name(duty.controller),
                formation_name(duty.reserve_owner),
                if duty.manual_protected {
                    "Manual protection"
                } else {
                    "Automatic authority"
                },
                if duty.committed {
                    "Committed"
                } else {
                    "No current commitment"
                },
                duty.reason,
            ));
        }
        return Some(format!(
            "{}\n{}   ·   {}\n{} effective battalions  ·  HQs excluded\nEngaged {}   Moving {}   Blocked {}   Routed {}   Defeated {}\nStationary {}   Protected {}\nReserves    {} uncommitted   {} committed\nOwners    {} direct   {} subordinate   {} other\nCtrl toggles  ·  Shift selects range  ·  Drag selection to a card",
            full_name,
            s.condition(),
            if row.context {
                "Parent of match"
            } else {
                "Full roster"
            },
            s.battalions,
            s.readiness.engaged_count,
            s.readiness.moving_count,
            s.readiness.blocked_count,
            s.readiness.routed_count,
            s.readiness.defeated_count,
            s.holding,
            s.manual,
            s.reserve_uncommitted,
            s.reserve_committed,
            s.reserve_direct,
            s.reserve_descendant,
            s.reserve_other_owner,
        ));
    }
    let p = local?;
    if in_rect(p, control_rect(Widget::Locate, l)) {
        return Some(
            if locate {
                "Centre the map on the selected unit or its command HQ."
            } else {
                "No on-map HQ/command host or unit is available for this selection."
            }
            .into(),
        );
    }
    if in_rect(p, control_rect(Widget::Scope, l)) {
        return Some("Cycle Side A, Side B and all visible sides. Command authority stays with the controlled country.".into());
    }
    if in_rect(p, control_rect(Widget::Search, l)) {
        return Some("Search by full name. Ctrl+Backspace clears the search.\nTab enters the tree. Arrows navigate, Enter selects, Escape releases focus.".into());
    }
    if in_rect(p, control_rect(Widget::Attention, l)) {
        return Some("Existing blocked movement, routed/defeated battalions or critical frontage gaps. Holding alone is not a warning. Counts describe the full roster.".into());
    }
    if in_rect(p, control_rect(Widget::Follow, l)) {
        return Some("Follow the selected command through the tree. Search, filters and map position stay unchanged.".into());
    }
    if in_rect(p, control_rect(Widget::Notice, l)) {
        return Some("Reveal the selected entry and its superiors even when filtered out. Click again to restore the filter.".into());
    }
    if in_rect(p, control_rect(Widget::Reserve, l)) {
        return Some("Show reserve battalions and their superiors, including committed and protected reserves. Physical HQs are excluded.".into());
    }
    None
}

impl OobPanelState {
    /// Native verification selects ordinary units; this configures only the view.
    pub(crate) fn configure_unit_duty_probe(&mut self, stage: usize) {
        self.filter = if matches!(stage, 0 | 3) {
            Filter::Reserve
        } else {
            Filter::All
        };
        self.search.clear();
        self.filter_collapsed.clear();
        self.revealed = None;
        self.dirty = true;
    }

    /// Native probe changes presentation only; the probe checks exact GameState equality.
    pub(crate) fn configure_probe(&mut self, stage: usize) {
        self.search = match stage {
            1 => "Battalion 1",
            2 => "zzzz no matches",
            _ => "",
        }
        .into();
        self.filter = if stage == 4 {
            Filter::Combat
        } else {
            Filter::All
        };
        self.scope = if stage == 5 {
            None
        } else {
            Some(FactionId::SideA)
        };
        self.dirty = true;
        self.scroll = 0;
        self.focus = if stage == 1 {
            Focus::Search
        } else {
            Focus::None
        };
        if stage == 0 {
            self.expanded
                .extend([110, 111].map(|id| Key::Formation(ech_sim::FormationId::new(id))));
            self.focus = Focus::Tree;
            self.focused_row = Some(Key::Formation(ech_sim::FormationId::new(10001)));
            self.pending.push(Action::Select(
                Key::Formation(ech_sim::FormationId::new(110)),
                false,
            ));
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct BrowserDiagnostics<'w> {
    cache: Res<'w, BrowserCache>,
}

/// Read-only native evidence target for an already-visible stable formation row.
pub(crate) fn probe_formation_row_point(
    world: &mut World,
    formation: ech_sim::FormationId,
) -> Option<Vec2> {
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    let slot = {
        let panel = world.resource::<OobPanelState>();
        if !panel.visible {
            return None;
        }
        world
            .resource::<BrowserCache>()
            .rows
            .iter()
            .skip(panel.scroll)
            .take(MAX_ROWS)
            .position(|row| row.key == Key::Formation(formation))?
    };
    world
        .query::<(
            &Widget,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &Node,
        )>()
        .iter(world)
        .find(|(widget, node, _, inherited, layout)| {
            **widget == Widget::Name(slot)
                && node.size().min_element() > 0.
                && inherited.get()
                && layout.display != Display::None
        })
        .map(|(_, _, transform, _, _)| transform.affine().translation / scale)
}
impl BrowserDiagnostics<'_> {
    pub(crate) fn counts(&self) -> (usize, usize, u64, u64) {
        (
            self.cache.catalog.entries.len(),
            self.cache.rows.len(),
            self.cache.structure_builds,
            self.cache.summary_builds,
        )
    }
}
