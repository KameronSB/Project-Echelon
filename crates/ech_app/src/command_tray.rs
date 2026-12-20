//! Compact command rosters. Stable identities are shared with the national manager.
//! Retain only a viewport of widgets and rebuild the list on membership changes.
use crate::{
    combat::CombatVisibilityPolicy,
    hud::{HudLayout, HudPanel},
    oob_panel::{BrowserFont, OobBrowserInput},
    operational_ui::{FormationSelection, InspectorState},
    personnel_ui,
    selection::{MapSelection, SelectionContext, SelectionModifiers, UnitSelectionAction},
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_theme::{OperationalUiTheme, UiInputCapture, UiPointerSurface, UiScaleContext},
};
use bevy::{
    input::{ButtonState, keyboard::KeyboardInput, mouse::AccumulatedMouseScroll},
    prelude::*,
    window::PrimaryWindow,
};
use ech_sim::{CountryId, FormationId, FormationKind, GameState, UnitId};

pub(crate) struct CommandTrayPlugin;
impl Plugin for CommandTrayPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<CommandTray>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                PreUpdate,
                input
                    .after(OobBrowserInput)
                    .after(crate::hud::refresh_layout)
                    .before(crate::ui_theme::route_ui_input),
            )
            .add_session_systems(Update, paint.after(crate::hud::HudApplied));
    }
}

const POOL: usize = 10;
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp(CountryId, CombatVisibilityPolicy, u64, u64, u64, u64);
struct Row {
    id: FormationId,
    unit: Option<UnitId>,
    name: String,
    key: String,
    marker: &'static str,
    availability: &'static str,
    count: usize,
    eligible: bool,
}
#[derive(Resource, Default)]
pub(crate) struct CommandTray {
    view: Option<Option<FormationId>>,
    stamp: Option<Stamp>,
    rows: Vec<Row>,
    filtered: Vec<usize>,
    search: String,
    offset: usize,
    cursor: Option<usize>,
    anchor: Option<FormationId>,
    focus: bool,
    typing: bool,
    hover: Option<Part>,
    press: Option<(Part, Vec2, SelectionModifiers)>,
    last_click: Option<(FormationId, f64)>,
}

impl CommandTray {
    pub(crate) fn active(&self) -> Option<Option<FormationId>> {
        self.view
    }
    pub(crate) fn row_count(&self) -> usize {
        self.filtered.len()
    }
    fn row(&self, i: usize) -> Option<&Row> {
        self.rows.get(*self.filtered.get(i)?)
    }
    fn filter(&mut self) {
        let query = self.search.trim().to_lowercase();
        self.filtered.clear();
        self.filtered.extend(
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(i, row)| row.key.contains(&query).then_some(i)),
        );
        self.cursor = None;
        self.press = None;
        self.hover = None;
        self.last_click = None;
    }
    fn double_release(&mut self, id: FormationId, mods: SelectionModifiers, seconds: f64) -> bool {
        let prior = self.last_click.take();
        if !mods.unmodified() {
            return false;
        }
        if prior.is_some_and(|(previous, at)| previous == id && seconds - at < 0.38) {
            return true;
        }
        self.last_click = Some((id, seconds));
        false
    }
    fn refresh(&mut self, sim: &SimulationResource, policy: CombatVisibilityPolicy) {
        let Some(parent) = self.view else {
            return;
        };
        let Some(owner) = sim.strategic_country() else {
            *self = default();
            return;
        };
        let state = sim.state();
        let stamp = Stamp(
            owner,
            policy,
            state.oob_structure_revision(),
            state.operational_membership_revision(),
            state.independent_commands_revision(),
            state.manoeuvre_roster_revision(),
        );
        if self.stamp == Some(stamp) {
            return;
        }
        let oob = state.oob();
        let now = state.clock().elapsed();
        let allowed = |r: &ech_sim::FormationRecord| {
            r.is_active()
                && policy.permits(r.faction())
                && state.command_formation_country(r.id()) == Some(owner)
        };
        if self.stamp.is_some_and(|s| s.0 != owner)
            || parent.is_some_and(|id| !oob.formation(id).is_some_and(allowed))
        {
            *self = default();
            return;
        }
        self.stamp = Some(stamp);
        let records = match parent {
            Some(id) => oob.effective_children(id, now),
            None => oob
                .formations()
                .filter(|r| oob.effective_parent(r.id(), now).is_none())
                .collect(),
        };
        let roots = state.independent_commands(owner);
        self.rows.clear();
        for r in records.into_iter().filter(|r| allowed(r)) {
            let id = r.id();
            let root = roots
                .binary_search_by_key(&id, |row| row.formation)
                .ok()
                .and_then(|i| roots.get(i));
            let unit = r.unit();
            if unit.is_some_and(|u| state.unit(u).is_none_or(|u| !u.is_on_map())) {
                continue;
            }
            let count = root.map_or_else(
                || {
                    state
                        .effective_operational_manoeuvre_battalion_ids(id)
                        .len()
                },
                |row| row.battalions,
            );
            let eligible = crate::operational_ui::formation_is_command_candidate(r);
            let availability = if parent.is_some() {
                if r.administrative_parent() != parent {
                    if state
                        .battle_groups()
                        .any(|g| g.loans.iter().any(|loan| loan.formation == id))
                    {
                        "Temp. loan"
                    } else {
                        "Attached"
                    }
                } else if r.capabilities().is_independently_commandable() {
                    "Reports · command"
                } else {
                    "Reports"
                }
            } else if state.formation_kept_independent(id) {
                "Kept independent"
            } else if root.is_some_and(|row| {
                matches!(
                    row.blocked,
                    Some(ech_sim::CommandAssignmentRejection::NoLegalSuperior)
                )
            }) {
                if eligible {
                    "Form a command"
                } else {
                    "No superior"
                }
            } else if root.is_some_and(|row| row.blocked.is_some()) {
                "Blocked · review"
            } else if r.kind() == FormationKind::BattalionFormation {
                "Detached"
            } else if root.is_some() {
                "Available"
            } else {
                "Independent"
            };
            let marker = crate::military::symbol(r.kind());
            let name = r.technical_label().to_owned();
            let key = format!(
                "{marker} {name} #{} {:?} {availability}",
                id.value(),
                r.kind()
            )
            .to_lowercase();
            let key = if let Some(unit) = unit.and_then(|u| state.unit(u)) {
                format!(
                    "{key} #f{} #u{} {}",
                    id.value(),
                    unit.id().value(),
                    unit.technical_label().to_lowercase()
                )
            } else {
                format!("{key} #f{}", id.value())
            };
            self.rows.push(Row {
                id,
                unit,
                name,
                key,
                marker,
                availability,
                count,
                eligible,
            });
        }
        self.rows.sort_by_key(|row| row.id);
        self.filter();
    }

    fn scroll(&mut self, step: isize, n: usize) {
        self.offset = self
            .offset
            .saturating_add_signed(step)
            .min(self.filtered.len().saturating_sub(n));
    }
    fn navigate(&mut self, delta: isize, n: usize) {
        if self.filtered.is_empty() {
            return;
        }
        let i = self
            .cursor
            .map_or(self.offset, |i| i.saturating_add_signed(delta))
            .min(self.filtered.len() - 1);
        self.cursor = Some(i);
        self.offset = self.offset.clamp((i + 1).saturating_sub(n), i);
    }
}

pub(crate) fn open(world: &mut World, parent: Option<FormationId>) {
    if !world.contains_resource::<CommandTray>() {
        return;
    }
    if let Some(mut cache) = world.get_resource_mut::<crate::command_cards::CorpsCommandCardCache>()
    {
        cache.expand_shelf();
    }
    world.resource_scope(|world, mut tray: Mut<CommandTray>| {
        if tray.view != Some(parent) {
            *tray = CommandTray {
                view: Some(parent),
                ..default()
            };
        }
        if let Some(sim) = world.get_resource::<SimulationResource>() {
            tray.refresh(
                sim,
                world
                    .get_resource::<CombatVisibilityPolicy>()
                    .copied()
                    .unwrap_or_default(),
            );
        }
    });
}
pub(crate) fn close(world: &mut World) {
    if let Some(mut tray) = world.get_resource_mut::<CommandTray>() {
        *tray = default();
    }
}

pub(crate) fn close_reports(world: &mut World) {
    if world
        .get_resource::<CommandTray>()
        .is_some_and(|tray| matches!(tray.active(), Some(Some(_))))
    {
        close(world);
    }
}

#[cfg(test)]
pub(crate) fn contains(world: &World, id: FormationId) -> bool {
    world
        .resource::<CommandTray>()
        .rows
        .iter()
        .any(|r| r.id == id)
}

pub(crate) fn toggle(world: &mut World, parent: Option<FormationId>) {
    if world
        .get_resource::<CommandTray>()
        .is_some_and(|t| t.view == Some(parent))
    {
        *world.resource_mut::<CommandTray>() = default();
    } else {
        open(world, parent);
    }
}
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Title,
    Previous,
    Next,
    Close,
    Search,
    All,
    Clear,
    Manage,
    Row(usize),
}
const CONTROLS: [Part; 8] = [
    Part::Title,
    Part::Previous,
    Part::Next,
    Part::Close,
    Part::Search,
    Part::All,
    Part::Clear,
    Part::Manage,
];

#[derive(Clone, Copy)]
struct Layout {
    area: Rect,
    n: usize,
    step: f32,
}
impl Layout {
    fn new(area: Rect) -> Self {
        let body = area.height() - 62.;
        // Keep both direct reports visible in the shortest 1280 x 720
        // layout at 2x scale, with 31 logical pixels per hit area.
        let n = ((body / 33.) as usize).clamp(1, POOL);
        Self {
            area,
            n,
            step: (body / n as f32).min(38.),
        }
    }
    fn bounds(self, p: Part) -> Option<Rect> {
        let w = self.area.width() - 5.;
        let (x, y, x2, y2) = match p {
            Part::Title => (5., 4., w - 129., 30.),
            Part::Previous => (w - 126., 4., w - 96., 30.),
            Part::Next => (w - 93., 4., w - 63., 30.),
            Part::Close => (w - 60., 4., w, 30.),
            Part::Search => (5., 32., w - 190., 57.),
            Part::All => (w - 187., 32., w - 141., 57.),
            Part::Clear => (w - 138., 32., w - 86., 57.),
            Part::Manage => (w - 83., 32., w, 57.),
            Part::Row(i) if i < self.n => {
                let y = 60. + i as f32 * self.step;
                (5., y, w, y + self.step - 2.)
            }
            _ => return None,
        };
        Some(Rect::new(x, y, x2, y2))
    }
    fn at(self, point: Vec2) -> Option<Part> {
        CONTROLS
            .into_iter()
            .chain((0..self.n).map(Part::Row))
            .find(|p| {
                self.bounds(*p)
                    .is_some_and(|r| r.contains(point - self.area.min))
            })
    }
    fn centre(self, p: Part) -> Option<Vec2> {
        Some(self.area.min + self.bounds(p)?.center())
    }
}
fn layout(world: &World) -> Option<Layout> {
    Some(Layout::new(
        world
            .get_resource::<HudLayout>()?
            .rect(HudPanel::CommandTray)?,
    ))
}
pub(crate) fn probe_open(world: &World) -> Option<Option<FormationId>> {
    world.get_resource::<CommandTray>()?.active()
}
pub(crate) fn probe_row(world: &World, id: FormationId) -> Option<Vec2> {
    let tray = world.get_resource::<CommandTray>()?;
    let l = layout(world)?;
    let i = (0..l.n).find(|i| tray.row(tray.offset + i).is_some_and(|row| row.id == id))?;
    l.centre(Part::Row(i))
}
pub(crate) fn probe_next(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Next)
}
pub(crate) fn hit(world: &World, point: Vec2) -> Option<Option<FormationId>> {
    let tray = world.get_resource::<CommandTray>()?;
    match layout(world)?.at(point)? {
        Part::Title => tray.view,
        Part::Row(i) => Some(Some(tray.row(tray.offset + i)?.id)),
        _ => None,
    }
}
pub(crate) fn cancel_click(world: &mut World) {
    if let Some(mut tray) = world.get_resource_mut::<CommandTray>() {
        tray.press = None;
        tray.last_click = None;
    }
}
pub(crate) fn pressed_row(world: &World) -> Option<FormationId> {
    let tray = world.get_resource::<CommandTray>()?;
    let (Part::Row(index), _, _) = tray.press? else {
        return None;
    };
    Some(tray.row(tray.offset + index)?.id)
}
pub(crate) fn drag_scroll(world: &mut World, point: Vec2) {
    if let Some(l) = layout(world)
        && l.area.contains(point)
        && let Some(mut tray) = world.get_resource_mut::<CommandTray>()
    {
        if point.y < l.area.min.y + 77. {
            tray.scroll(-1, l.n);
        } else if point.y > l.area.max.y - 18. {
            tray.scroll(1, l.n);
        }
    }
}
pub(crate) fn probe_manage(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Manage)
}
pub(crate) fn probe_close(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Close)
}

#[derive(bevy::ecs::system::SystemParam)]
struct Select<'w> {
    sim: Res<'w, SimulationResource>,
    policy: Res<'w, CombatVisibilityPolicy>,
    selection: SelectionContext<'w>,
    units: ResMut<'w, MapSelection>,
    inspector: ResMut<'w, InspectorState>,
    camera: ResMut<'w, crate::camera::CameraFocusRequest>,
}
impl Select<'_> {
    fn row(&mut self, t: &mut CommandTray, index: usize, mods: SelectionModifiers, seconds: f64) {
        let Some(row) = t.row(index) else {
            return;
        };
        let (id, unit) = (row.id, row.unit);
        let double = t.double_release(id, mods, seconds);
        let anchor = t
            .anchor
            .and_then(|a| t.filtered.iter().position(|i| t.rows[*i].id == a));
        if mods.shift
            && let Some(a) = anchor
        {
            let list = t.filtered[a.min(index)..=a.max(index)]
                .iter()
                .map(|i| &t.rows[*i]);
            if let Some(primary) = unit {
                self.selection.select_physical_range(
                    primary,
                    list.filter_map(|r| r.unit),
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    mods.control,
                );
            } else {
                self.selection.select_command_range(
                    id,
                    list.filter(|r| r.unit.is_none()).map(|r| r.id),
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    mods.control,
                );
            }
        } else {
            if let Some(u) = unit {
                self.selection.select_physical_unit(
                    u,
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    if mods.control {
                        UnitSelectionAction::Toggle
                    } else {
                        UnitSelectionAction::Replace
                    },
                );
            } else {
                self.selection.select_explicit_formation(
                    id,
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    mods.control,
                );
            }
            t.anchor = Some(id);
        }
        t.cursor = Some(index);
        if double
            && let Some(u) = unit
                .or_else(|| self.sim.state().oob().formation(id)?.hq_unit())
                .and_then(|u| self.sim.unit(u))
                .filter(|u| u.is_on_map())
        {
            self.camera.0 = crate::units::unit_world_position(u, self.sim.state());
        }
    }
    fn all(&mut self, t: &CommandTray) {
        let mut ids = t
            .filtered
            .iter()
            .map(|i| &t.rows[*i])
            .filter(|r| r.eligible)
            .map(|r| r.id)
            .peekable();
        if let Some(id) = ids.peek().copied() {
            self.selection.select_command_range(
                id,
                ids,
                &self.sim,
                *self.policy,
                &mut self.units,
                &mut self.inspector,
                false,
            );
        } else {
            let mut units = t.filtered.iter().filter_map(|i| t.rows[*i].unit).peekable();
            if let Some(primary) = units.peek().copied() {
                self.selection.select_physical_range(
                    primary,
                    units,
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    false,
                );
            }
        }
    }
    fn clear(&mut self) {
        self.units.clear_units();
        self.units.set_selected(None);
        if let Some(formations) = self.selection.formations.as_deref_mut() {
            formations.clear();
        }
        self.selection.activate_hq_selection(false);
        self.inspector.focus_unit();
    }
}

#[allow(clippy::too_many_arguments)]
fn input(
    mut commands: Commands,
    mut t: ResMut<CommandTray>,
    hud: Res<HudLayout>,
    mut select: Select,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut text: MessageReader<KeyboardInput>,
    mut capture: ResMut<UiInputCapture>,
    time: Res<Time>,
    save: Option<Res<crate::save_load::SaveLoad>>,
    group: Option<Res<crate::battle_groups::BattleGroupUi>>,
) {
    if t.view.is_none() {
        text.clear();
        return;
    }
    let Some(area) = hud.rect(HudPanel::CommandTray) else {
        text.clear();
        *t = default();
        return;
    };
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = UiScaleContext::from_window(window, scale.0);
    let cursor = ui.cursor_to_ui(window.cursor_position());
    if !window.focused
        || save.is_some_and(|s| s.blocks_gameplay())
        || group.is_some_and(|g| g.blocks_simulation())
        || crate::hierarchy_input::gesture::over_menu(Some(&hud), cursor)
        || select
            .selection
            .combat
            .as_deref()
            .is_some_and(|b| b.contains_pointer(window.cursor_position(), ui))
    {
        t.press = None;
        t.focus = false;
        t.typing = false;
        t.last_click = None;
        t.hover = None;
        text.clear();
        return;
    }
    t.refresh(&select.sim, *select.policy);
    if t.view.is_none() {
        return;
    }
    let l = Layout::new(area);
    let hover = cursor.and_then(|point| l.at(point));
    t.hover = hover;
    t.scroll(0, l.n);
    let mods = SelectionModifiers::from_keys(Some(&keys));
    if cursor.is_some_and(|p| area.contains(p)) && scroll.delta.y != 0. {
        t.scroll(if scroll.delta.y < 0. { 1 } else { -1 }, l.n);
        t.press = None;
        t.last_click = None;
        capture.capture_pointer();
    }
    if mouse.just_pressed(MouseButton::Left) {
        t.press = hover.zip(cursor).map(|(p, x)| (p, x, mods));
        if !matches!(hover, Some(Part::Row(_))) {
            t.last_click = None;
        }
        t.focus = hover.is_some();
        t.typing = hover == Some(Part::Search);
    }
    if mouse.just_pressed(MouseButton::Right) {
        t.focus = false;
        t.typing = false;
        t.press = None;
        t.last_click = None;
    }
    if let Some((p, origin, m)) = t.press {
        if cursor.is_none_or(|x| x.distance_squared(origin) > 36.) {
            t.press = None;
            t.last_click = None;
        } else if mouse.just_released(MouseButton::Left) {
            t.press = None;
            if hover == Some(p) {
                match p {
                    Part::Row(i) => {
                        let index = t.offset + i;
                        select.row(&mut t, index, m, time.elapsed_secs_f64());
                    }
                    Part::All => select.all(&t),
                    Part::Clear => select.clear(),
                    Part::Next => {
                        if t.offset + l.n >= t.filtered.len() {
                            t.offset = 0;
                        } else {
                            t.scroll(l.n as isize, l.n);
                        }
                    }
                    Part::Previous => t.scroll(-(l.n as isize), l.n),
                    Part::Close => *t = default(),
                    Part::Manage => {
                        *t = default();
                        commands.queue(|world: &mut World| {
                            world
                                .resource_mut::<HudLayout>()
                                .open_details(crate::hud::HudDetails::Assignment);
                            personnel_ui::open_independent(world)
                        });
                    }
                    Part::Search | Part::Title => {}
                }
            } else {
                t.last_click = None;
            }
        }
    }
    let typing = t.typing;
    let mut consume = typing;
    if typing {
        let mut changed = false;
        if keys.just_pressed(KeyCode::Backspace) {
            changed = t.search.pop().is_some();
        }
        for event in text.read() {
            if event.state == ButtonState::Pressed
                && let Some(value) = &event.text
            {
                for c in value.chars().filter(|c| !c.is_control()) {
                    if t.search.len() < 96 {
                        t.search.push(c);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            t.offset = 0;
            t.filter();
        }
    } else {
        text.clear();
    }
    if keys.just_pressed(KeyCode::Escape)
        && !mouse.pressed(MouseButton::Left)
        && t.view.is_some()
        && (t.focus || !capture.keyboard_focused())
    {
        if typing {
            t.typing = false;
        } else {
            *t = default();
        }
        consume = true;
    } else if t.focus {
        for (key, delta) in [
            (KeyCode::ArrowDown, 1),
            (KeyCode::ArrowUp, -1),
            (KeyCode::PageDown, l.n as isize),
            (KeyCode::PageUp, -(l.n as isize)),
        ] {
            if keys.just_pressed(key) {
                t.navigate(delta, l.n);
                t.typing = false;
                consume = true;
            }
        }
        if keys.just_pressed(KeyCode::Enter) && mods.shift && !typing {
            if let Some(row) = t.row(t.cursor.unwrap_or(t.offset)) {
                let target = row.id;
                commands.queue(move |world: &mut World| {
                    personnel_ui::propose_card_assignment(world, target);
                });
            }
            consume = true;
        } else if keys.just_pressed(KeyCode::Enter) && !mods.shift {
            let index = t.cursor.unwrap_or(t.offset);
            select.row(&mut t, index, mods, time.elapsed_secs_f64());
            t.typing = false;
            consume = true;
        }
        if keys.just_pressed(KeyCode::KeyF) && mods.control {
            t.typing = true;
            consume = true;
        }
    }
    if consume {
        capture.set_browser_keyboard(true);
        keys.clear();
    }
}

fn setup(mut commands: Commands, font: Res<BrowserFont>, theme: Res<OperationalUiTheme>) {
    commands
        .spawn((
            Name::new("Command roster"),
            HudPanel::CommandTray,
            UiPointerSurface,
            Node {
                display: Display::None,
                overflow: Overflow::clip(),
                ..default()
            },
            GlobalZIndex(27),
            Visibility::Hidden,
            BackgroundColor(theme.panel_background),
        ))
        .with_children(|p| {
            for part in CONTROLS.into_iter().chain((0..POOL).map(Part::Row)) {
                p.spawn((
                    part,
                    Text::new(""),
                    TextFont {
                        font: font.0.clone().into(),
                        font_size: if matches!(part, Part::Title) {
                            15.0.into()
                        } else {
                            13.0.into()
                        },
                        ..default()
                    },
                    TextLayout::no_wrap(),
                    TextColor(theme.text),
                    Node {
                        position_type: PositionType::Absolute,
                        overflow: Overflow::clip(),
                        padding: UiRect::axes(px(6.), px(4.)),
                        border: UiRect::left(px(3.)),
                        ..default()
                    },
                    BackgroundColor(theme.surface),
                    BorderColor::all(theme.surface),
                ));
            }
        });
}

fn fit(s: &str, len: usize) -> String {
    if s.chars().count() <= len {
        return s.to_owned();
    }
    let left = len.saturating_sub(6);
    format!(
        "{}…{}",
        s.chars().take(left).collect::<String>(),
        s.chars()
            .skip(s.chars().count().saturating_sub(5))
            .collect::<String>()
    )
}

/// A short window can lend the entire shelf to this tray. Preserve the
/// reporting line even while its parent portrait is covered.
fn reports_title(state: &GameState, view: Option<FormationId>, limit: usize) -> String {
    let Some(record) = view.and_then(|id| state.oob().formation(id)) else {
        return fit("Independent Commands", limit);
    };
    let name = record.technical_label();
    if matches!(
        record.kind(),
        FormationKind::ArmyCorps | FormationKind::Army
    ) && let Some(parent) = state
        .oob()
        .effective_parent(record.id(), state.clock().elapsed())
    {
        let parent = parent.technical_label();
        let available = limit.saturating_sub(3);
        let half = available / 2;
        let path = format!("{} > {}", fit(parent, half), fit(name, available - half));
        if path.chars().count() + 10 <= limit {
            return format!("Reports · {path}");
        }
        return path;
    }
    fit(&format!("Reports · {name}"), limit)
}

fn line(state: &GameState, row: &Row, width: f32, selected: bool) -> String {
    let duty = crate::command_cards::operation_status(state, row.id);
    let name = fit(&row.name, ((width - 235.) / 7.4).clamp(10., 38.) as usize);
    let indicator = if selected { ">" } else { " " };
    let role = row
        .unit
        .and_then(|u| state.unit(u))
        .map(crate::military::role)
        .unwrap_or("");
    let activity = if duty == "No front" || duty == "Holding" {
        String::new()
    } else {
        format!("  ·  {duty}")
    };
    format!(
        "{indicator} {}{role}  {name}    {} Bn    {}{activity}",
        row.marker, row.count, row.availability
    )
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn paint(
    mut t: ResMut<CommandTray>,
    hud: Res<HudLayout>,
    sim: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    theme: Res<OperationalUiTheme>,
    formations: Res<FormationSelection>,
    units: Res<MapSelection>,
    roster: Option<Res<personnel_ui::PersonnelUi>>,
    mut sources: Local<crate::command_cards::AssignmentSources>,
    mut parts: Query<(
        &Part,
        &mut Node,
        &mut Text,
        &mut TextColor,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    let Some(area) = hud.rect(HudPanel::CommandTray) else {
        return;
    };
    t.refresh(&sim, *policy);
    let Some(view) = t.view else {
        return;
    };
    let l = Layout::new(area);
    t.scroll(0, l.n);
    let state = sim.state();
    sources.refresh(&formations, &units, &sim, roster.as_deref());
    for (&part, mut node, mut text, mut color, mut bg, mut border) in &mut parts {
        let row = if let Part::Row(i) = part {
            t.row(t.offset + i)
        } else {
            None
        };
        let visible = !matches!(part, Part::Row(_)) || row.is_some() || part == Part::Row(0);
        let Some(r) = l.bounds(part).filter(|_| visible) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        if node.display != Display::Flex
            || node.left != px(r.min.x)
            || node.top != px(r.min.y)
            || node.width != px(r.width())
            || node.height != px(r.height())
        {
            node.display = Display::Flex;
            node.left = px(r.min.x);
            node.top = px(r.min.y);
            node.width = px(r.width());
            node.height = px(r.height());
            node.padding.top = px(((r.height() - 17.) * 0.5).max(0.));
        }
        let selected = row.is_some_and(|row| {
            formations.contains(row.id) || row.unit.is_some_and(|u| units.units().contains(u))
        });
        let focus = matches!(part,Part::Row(i) if t.focus&&t.cursor==Some(t.offset+i))
            || part == Part::Search && t.typing;
        let active = t.hover == Some(part) || focus;
        let availability = row.and_then(|row| sources.level(&sim, row.id));
        let label = match part {
            Part::Title => {
                let n = t.filtered.len();
                let suffix = if n > l.n {
                    format!("{}–{}/{n}", t.offset + 1, (t.offset + l.n).min(n))
                } else {
                    n.to_string()
                };
                let limit = ((r.width() - 33.) / 8.) as usize;
                let title =
                    reports_title(state, view, limit.saturating_sub(suffix.chars().count()));
                format!("{title}   {suffix}")
            }
            Part::Search if t.typing => format!("{}|", t.search),
            Part::Search if t.search.is_empty() => "Search roster…".into(),
            Part::Search => t.search.clone(),
            Part::All => "All".into(),
            Part::Clear => "Clear".into(),
            Part::Manage => "Organise".into(),
            Part::Previous => "<".into(),
            Part::Next => ">".into(),
            Part::Close => "Close".into(),
            Part::Row(_) => row.map_or_else(
                || "No matching commands".into(),
                |row| {
                    let prefix = availability.map_or("", |a| a.mark());
                    format!(
                        "{prefix}{}",
                        line(
                            state,
                            row,
                            r.width() - if prefix.is_empty() { 0. } else { 14. },
                            selected
                        )
                    )
                },
            ),
        };
        if text.0 != label {
            text.0 = label;
        }
        let surface = if selected {
            theme.selection_highlight
        } else if active {
            theme.button_hovered
        } else if part == Part::Title {
            theme.panel_background
        } else if row.is_some() {
            theme.surface
        } else {
            theme.button_normal
        };
        let accent = if focus || selected {
            theme.focus
        } else {
            availability.map_or_else(
                || row.map_or(surface, |row| crate::military::accent(row.id)),
                |a| a.color(&theme),
            )
        };
        let ink = if selected || part == Part::Title {
            theme.accent
        } else {
            theme.text
        };
        if color.0 != ink {
            color.0 = ink;
        }
        if bg.0 != surface {
            bg.0 = surface;
        }
        if border.left != accent {
            *border = BorderColor::all(accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roster_double_click_only_locates_after_two_unmodified_releases() {
        let mut tray = CommandTray::default();
        let id = FormationId::new(110);
        let ctrl = SelectionModifiers {
            control: true,
            ..default()
        };
        assert!(!tray.double_release(id, ctrl, 0.0));
        assert!(!tray.double_release(id, default(), 0.1));
        assert!(tray.double_release(id, default(), 0.2));
        assert!(!tray.double_release(id, default(), 1.0));
        tray.filter();
        assert!(!tray.double_release(id, default(), 1.1));
    }

    #[test]
    fn roster_pages_clamp_and_every_click_round_trips_in_bounded_space() {
        for height in [82., 104., 164., 256., 446.] {
            let layout = Layout::new(Rect::new(42., 188., 598., 188. + height));
            let mut tray = CommandTray {
                filtered: (0..20_000).collect(),
                ..default()
            };
            assert!(layout.n <= POOL);
            tray.scroll(30_000, layout.n);
            assert_eq!(tray.offset + layout.n, 20_000);
            tray.navigate(1, layout.n);
            tray.navigate(-20_000, layout.n);
            assert_eq!(tray.cursor, Some(0));
            assert_eq!(tray.offset, 0);
            for part in CONTROLS.into_iter().chain((0..layout.n).map(Part::Row)) {
                let centre = layout.centre(part).unwrap();
                assert!(layout.area.contains(centre));
                assert_eq!(layout.at(centre), Some(part));
            }
            assert!(layout.centre(Part::Row(layout.n)).is_none());
        }
    }
}
