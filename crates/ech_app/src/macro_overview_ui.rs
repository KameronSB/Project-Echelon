//! Compact local formation presences with retained widgets and fixed macro anchors.
//! Browsing local members never creates a command group.
use std::collections::BTreeMap;

use crate::{
    counter_style::{
        self, CounterContent, CounterSymbol, MAX_COMBAT_ROWS, OPERATIONAL_SIZE, STACK_GAP,
        spawn_counter,
    },
    macro_units::{FormationPresence, MacroKey, MacroSummary, MacroUnitCache},
    oob_panel::{BrowserFont, Selection},
    overview::Overview,
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_theme::{OperationalUiTheme, UiPointerSurface, UiScaleContext},
};
use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_sim::{CombatProfileId, FactionId, FormationId, FormationKind, UnitId};

// Retained world widgets stay bounded; all omitted presence rows remain in the
// paged browser with exact hidden row/battalion totals.
const MAX_BADGES: usize = 32;
const ROWS: usize = 6;
const PANEL_SIZE: Vec2 = Vec2::new(440.0, 396.0);
const ROW_TOP: f32 = 164.0;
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
                    .after(crate::units::micro_stacks::MicroCountersResolved)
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
    /// None browses the entire macro; Some(None) is its unassigned local group.
    local_filter: Option<Option<FormationId>>,
    presentations: BTreeMap<(MacroKey, usize), PresenceDisplay>,
    presentation_generation: Option<u64>,
    overflow_content: BTreeMap<MacroKey, CounterContent>,
}

impl MacroOverviewState {
    pub(crate) fn show_macro(&mut self, key: MacroKey) {
        self.active = Some(key);
        self.local_filter = None;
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

/// Map counters resolve hits against their current projected rectangles.
#[derive(Component)]
pub(crate) struct MacroCounter;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
enum Action {
    None,
    Open(MacroKey),
    LocalPresence(MacroKey, Option<FormationId>),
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
        let entity = spawn_counter(&mut commands, OPERATIONAL_SIZE);
        commands.entity(entity).insert((
            Widget::Badge(slot),
            MacroUiPart,
            MacroCounter,
            Action::None,
            Button,
            crate::ui_theme::UiButtonEnabled(false),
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
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    settings: Res<'w, crate::camera::OperationalCameraSettings>,
    cameras: Query<'w, 's, &'static mut Projection, With<Camera3d>>,
    buttons: Query<
        'w,
        's,
        (
            &'static Interaction,
            &'static Action,
            &'static Visibility,
            Option<&'static MacroCounter>,
        ),
        Changed<Interaction>,
    >,
}

fn interact(
    mut input: Input,
    mut state: ResMut<MacroOverviewState>,
    mut selection: Selection,
    mut overview: ResMut<Overview>,
) {
    if !overview.enabled
        || input.mouse.as_ref().is_some_and(|mouse| {
            mouse.pressed(MouseButton::Middle) || mouse.pressed(MouseButton::Right)
        })
    {
        return;
    }
    for (&interaction, &action, visibility, counter) in &input.buttons {
        if counter.is_some() || *visibility == Visibility::Hidden {
            continue;
        }
        if interaction == Interaction::Hovered {
            if !state.pinned {
                match action {
                    Action::LocalPresence(key, formation)
                        if state.active != Some(key) || state.local_filter != Some(formation) =>
                    {
                        state.active = Some(key);
                        state.local_filter = Some(formation);
                        state.open = true;
                        state.tab = Tab::Units;
                        state.page = 0;
                    }
                    _ => {}
                }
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
            Action::LocalPresence(key, formation) => {
                state.show_macro(key);
                state.local_filter = Some(formation);
                state.tab = Tab::Units;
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
                if tab != Tab::Units {
                    state.local_filter = None;
                }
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
    fn contains(self, point: Vec2) -> bool {
        point.cmpge(self.min).all() && point.cmple(self.max).all()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Entry {
    Formation(usize),
    Overflow { rows: usize, battalions: usize },
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    key: MacroKey,
    point: Vec2,
    selected: bool,
    entry: Entry,
    slot: usize,
}

/// Stable local slots are independent of visibility and selection. Overflow
/// reports both omitted rows and their exact combat-battalion sum.
fn entries(summary: &MacroSummary) -> Vec<Entry> {
    let mut result = (0..summary.formations.len().min(MAX_COMBAT_ROWS))
        .map(Entry::Formation)
        .collect::<Vec<_>>();
    let hidden = &summary.formations[summary.formations.len().min(MAX_COMBAT_ROWS)..];
    if !hidden.is_empty() {
        result.push(Entry::Overflow {
            rows: hidden.len(),
            battalions: hidden
                .iter()
                .map(|formation| formation.local_battalions)
                .sum(),
        });
    }
    result
}

/// Cull whole widgets at their geographical slots. A selected presence wins
/// collisions between macro counters, then stable map identity/slot wins. The
/// winner remains at its own anchor; suppressed entries stay in the browser.
fn place_badges(
    candidates: &[Candidate],
    viewport: Region,
    blocked: &[Region],
) -> Vec<(Candidate, Region)> {
    let mut ordered = candidates.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|candidate| (!candidate.selected, candidate.key, candidate.slot));
    let mut accepted: Vec<(Candidate, Region)> = Vec::new();
    for candidate in ordered {
        if accepted.len() == MAX_BADGES {
            break;
        }
        let x = if candidate.key.faction == FactionId::SideA {
            -OPERATIONAL_SIZE.x - 3.0
        } else {
            3.0
        };
        let offset = Vec2::new(
            x,
            candidate.slot as f32 * (OPERATIONAL_SIZE.y + STACK_GAP) - 4.0,
        );
        let region = Region::new(candidate.point + offset, OPERATIONAL_SIZE);
        if region.min.x < viewport.min.x
            || region.min.y < viewport.min.y
            || region.max.x > viewport.max.x
            || region.max.y > viewport.max.y
        {
            continue;
        }
        let spaced = Region {
            min: region.min - Vec2::splat(STACK_GAP * 0.5),
            max: region.max + Vec2::splat(STACK_GAP * 0.5),
        };
        if blocked.iter().any(|other| spaced.overlaps(*other))
            || accepted.iter().any(|(_, other)| spaced.overlaps(*other))
        {
            continue;
        }
        accepted.push((*candidate, region));
    }
    accepted.sort_by_key(|(candidate, _)| (candidate.key, candidate.slot));
    accepted
}

/// Counts physical battalions once, including both local overflow and collided
/// entries. A rendered overflow control does not pretend its members are rows.
fn hidden_presence_counts(
    cache: &MacroUnitCache,
    visible: &[MacroKey],
    badges: &[(Candidate, Region)],
) -> (usize, usize) {
    let mut rows = 0;
    let mut battalions = 0;
    for key in visible {
        if let Some(summary) = cache.summaries.get(key) {
            for (index, formation) in summary.formations.iter().enumerate() {
                if !badges.iter().any(|(candidate, _)| {
                    candidate.key == *key && candidate.entry == Entry::Formation(index)
                }) {
                    rows += 1;
                    battalions += formation.local_battalions;
                }
            }
        }
    }
    (rows, battalions)
}

#[derive(Clone)]
struct PresenceDisplay {
    content: CounterContent,
    identity: String,
    statistics: String,
    description: String,
}

fn echelon(kind: FormationKind) -> Option<&'static str> {
    match kind {
        FormationKind::BattalionFormation => Some("II"),
        FormationKind::Regiment => Some("III"),
        FormationKind::Brigade => Some("X"),
        FormationKind::Division => Some("XX"),
        FormationKind::ArmyCorps => Some("XXX"),
        FormationKind::Army => Some("XXXX"),
        FormationKind::Force | FormationKind::ArmyGroup | FormationKind::AdHocGroup => None,
    }
}

fn presentation(
    key: MacroKey,
    presence: &FormationPresence,
    simulation: &SimulationResource,
) -> PresenceDisplay {
    let state = simulation.state();
    let mut activities = BTreeMap::new();
    let mut profiles = std::collections::BTreeSet::new();
    for id in &presence.units {
        if let Some(unit) = state.unit(*id) {
            *activities
                .entry(crate::units::micro_stacks::activity(unit, state))
                .or_insert(0usize) += 1;
            profiles.insert(unit.combat_profile_id());
        }
    }
    let activity = if activities.len() == 1 {
        activities
            .keys()
            .next()
            .map_or("-", |activity| activity.mark())
    } else {
        "*"
    };
    let readiness = crate::readiness::derive_readiness(state, presence.units.iter().copied());
    let symbol = if profiles.len() == 1 && profiles.contains(&CombatProfileId::InfantryBattalion) {
        CounterSymbol::Infantry
    } else {
        CounterSymbol::Mixed
    };
    let formation = presence.formation.and_then(|id| state.oob().formation(id));
    let echelon = formation.and_then(|formation| echelon(formation.kind()));
    let command = formation.map_or_else(
        || "No common formation".to_owned(),
        |formation| {
            state
                .oob()
                .effective_parent(formation.id(), state.clock().elapsed())
                .map_or_else(
                    || "Independent (no effective parent)".to_owned(),
                    |parent| compact(parent.technical_label(), 42),
                )
        },
    );
    let detail = activities
        .iter()
        .map(|(activity, count)| format!("{} {}", activity.label(), count))
        .collect::<Vec<_>>()
        .join("; ");
    let basis = if presence.total_battalions.is_some() {
        "Total: effective on-map BN incl. reserves; HQs excluded."
    } else {
        "Total unknown; local on-map BN only. HQs excluded."
    };
    PresenceDisplay {
        content: CounterContent {
            faction: key.faction,
            symbol,
            echelon,
            count: fraction(presence),
            activity,
            bars: Some((
                f32::from(readiness.personnel_strength_bps) / 10000.0,
                f32::from(readiness.organisation_bps) / 10000.0,
            )),
            selected: false,
        },
        identity: format!(
            "LOCAL {} | {}",
            formation.map_or("aggregate", |formation| formation.kind().technical_label()),
            compact(&presence.label, 32),
        ),
        statistics: format!(
            "{} BN | {} | STR {}.{:02}% ORG {}.{:02}%",
            fraction(presence),
            if symbol == CounterSymbol::Infantry {
                "Infantry"
            } else {
                "Mixed type"
            },
            readiness.personnel_strength_bps / 100,
            readiness.personnel_strength_bps % 100,
            readiness.organisation_bps / 100,
            readiness.organisation_bps % 100,
        ),
        description: format!("Effective command: {command}\nActivities: {detail}\n{basis}",),
    }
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
    mouse: Res<'w, ButtonInput<MouseButton>>,
    hq_hover: Res<'w, crate::units::micro_stacks::MicroCounterHover>,
    micro_regions: Res<'w, crate::units::micro_stacks::MicroCounterRegions>,
    battle: Res<'w, crate::combat::CombatPanelState>,
    tray: Res<'w, crate::selection::StackTrayState>,
}

type Surfaces<'w, 's> = Query<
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
        With<UiPointerSurface>,
        Without<MacroUiPart>,
        Without<crate::units::CounterIdentityLabel>,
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
        Option<&'static mut CounterContent>,
        Option<&'static mut counter_style::CounterAnchor>,
        Option<&'static Interaction>,
        Option<&'static mut Action>,
        Option<&'static mut crate::ui_theme::UiButtonEnabled>,
    ),
    With<MacroUiPart>,
>;

fn update(
    view: View,
    mut state: ResMut<MacroOverviewState>,
    mut widgets: Widgets,
    surfaces: Surfaces,
    mut capture: ResMut<crate::ui_theme::UiInputCapture>,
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
    let viewport_rect = camera.logical_viewport_rect().unwrap_or(Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(window.width(), window.height()),
    ));
    let projection_viewport = Region {
        min: ui.screen_to_ui(viewport_rect.min).unwrap_or(Vec2::ZERO),
        max: ui.screen_to_ui(viewport_rect.max).unwrap_or(viewport),
    };
    if state.presentation_generation != Some(view.cache.generation) || view.simulation.is_changed()
    {
        state.presentations.clear();
        state.overflow_content.clear();
        for (&key, summary) in &view.cache.summaries {
            for entry in entries(summary) {
                if let Entry::Overflow { rows, battalions } = entry {
                    state.overflow_content.insert(
                        key,
                        CounterContent {
                            faction: key.faction,
                            symbol: CounterSymbol::Mixed,
                            echelon: None,
                            count: format!("+{rows}r/{battalions}b"),
                            activity: "+",
                            bars: None,
                            selected: false,
                        },
                    );
                }
            }
            for (index, presence) in summary.formations.iter().enumerate() {
                state
                    .presentations
                    .insert((key, index), presentation(key, presence, &view.simulation));
            }
        }
        state.presentation_generation = Some(view.cache.generation);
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
            if point.x < projection_viewport.min.x
                || point.y < projection_viewport.min.y
                || point.x > projection_viewport.max.x
                || point.y > projection_viewport.max.y
            {
                continue;
            }
            for (slot, entry) in entries(summary).into_iter().enumerate() {
                let members: &[FormationPresence] = match entry {
                    Entry::Formation(index) => &summary.formations[index..=index],
                    Entry::Overflow { .. } => &summary.formations[MAX_COMBAT_ROWS..],
                };
                let selected = members.iter().any(|formation| {
                    formation
                        .formation
                        .is_some_and(|id| view.formations.contains(id))
                        || view
                            .selection
                            .units()
                            .iter()
                            .any(|id| formation.units.binary_search(&id).is_ok())
                });
                candidates.push(Candidate {
                    key,
                    point,
                    selected,
                    entry,
                    slot,
                });
            }
        }
    }
    state.visible = candidates.iter().map(|candidate| candidate.key).collect();
    state.visible.dedup();
    let mut blocked = vec![browse];
    if state.open {
        blocked.push(panel);
    }
    let pixel_scale = view.scale.0 * window.scale_factor();
    blocked.extend(surfaces.iter().filter_map(
        |(computed, transform, inherited, visibility, node)| {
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
        },
    ));
    blocked.extend(
        view.micro_regions
            .hqs
            .iter()
            .map(|&(min, max)| Region { min, max }),
    );
    if let Some((min, max)) = view.micro_regions.navigation {
        blocked.push(Region { min, max });
    }
    let badges = place_badges(&candidates, projection_viewport, &blocked);
    let (hidden_rows, hidden_battalions) =
        hidden_presence_counts(&view.cache, &state.visible, &badges);
    let hidden_selected = candidates.iter().any(|candidate| {
        candidate.selected
            && !badges
                .iter()
                .any(|(shown, _)| shown.key == candidate.key && shown.slot == candidate.slot)
    });
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let physical_cursor = window.physical_cursor_position();
    let panel_hovered = cursor
        .is_some_and(|cursor| browse.contains(cursor) || (state.open && panel.contains(cursor)))
        || surfaces
            .iter()
            .any(|(computed, transform, inherited, visibility, node)| {
                *visibility != Visibility::Hidden
                    && inherited.get()
                    && node.display != Display::None
                    && physical_cursor
                        .is_some_and(|cursor| computed.contains_point(*transform, cursor))
            })
        || view.hq_hover.unit.is_some()
        || view.battle.contains_pointer(window.cursor_position(), ui)
        || view.tray.blocks_map_pointer(window.cursor_position(), ui);
    let hovered = if panel_hovered {
        None
    } else {
        cursor.and_then(|cursor| {
            badges
                .iter()
                .rposition(|(_, region)| region.contains(cursor))
        })
    };
    if let Some((candidate, _)) = hovered.and_then(|index| badges.get(index)) {
        capture.capture_pointer();
        let pressed = view.mouse.just_pressed(MouseButton::Left)
            && !view.mouse.pressed(MouseButton::Middle)
            && !view.mouse.pressed(MouseButton::Right);
        if pressed || !state.pinned {
            let filter = match candidate.entry {
                Entry::Formation(index) => view
                    .cache
                    .summaries
                    .get(&candidate.key)
                    .and_then(|summary| summary.formations.get(index))
                    .map(|formation| formation.formation),
                Entry::Overflow { .. } => None,
            };
            if state.active != Some(candidate.key) || state.local_filter != filter {
                state.page = 0;
            }
            state.active = Some(candidate.key);
            state.local_filter = filter;
            state.open = true;
            state.tab = Tab::Units;
            state.pinned |= pressed;
        }
    }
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
        Tab::Units => local_units(active, state.local_filter).len(),
        Tab::Macros => state.visible.len(),
    };
    let range = page_range(row_count, &mut state.page);
    let local_display = state
        .local_filter
        .and_then(|filter| {
            active.and_then(|summary| {
                summary
                    .formations
                    .iter()
                    .position(|presence| presence.formation == filter)
            })
        })
        .and_then(|index| {
            state
                .active
                .and_then(|key| state.presentations.get(&(key, index)))
        });
    for (
        widget,
        mut node,
        mut visibility,
        mut background,
        mut border,
        text,
        counter,
        anchor,
        _interaction,
        action,
        enabled,
    ) in &mut widgets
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
                    if let Some(mut anchor) = anchor {
                        anchor.set_if_neq(counter_style::CounterAnchor(Some(
                            candidate.point - region.min,
                        )));
                    }
                    let next_content = match candidate.entry {
                        Entry::Formation(index) => {
                            if let Some(presence) = view
                                .cache
                                .summaries
                                .get(&candidate.key)
                                .and_then(|summary| summary.formations.get(index))
                            {
                                next_action =
                                    Action::LocalPresence(candidate.key, presence.formation);
                            }
                            state
                                .presentations
                                .get(&(candidate.key, index))
                                .map(|display| &display.content)
                        }
                        Entry::Overflow { .. } => {
                            next_action = Action::Open(candidate.key);
                            state.overflow_content.get(&candidate.key)
                        }
                    };
                    selected = candidate.selected;
                    if let (Some(mut counter), Some(next_content)) = (counter, next_content) {
                        // Compare cached content with only the local selection bit masked.
                        // A camera-only frame does not clone/rebuild display strings.
                        if !counter.same_summary(next_content) {
                            *counter = next_content.clone();
                        }
                        if counter.selected != selected {
                            counter.selected = selected;
                        }
                    }
                    *border =
                        BorderColor::all(counter_style::outline(selected, hovered == Some(slot)));
                } else {
                    show = false;
                }
            }
            Widget::Browse => {
                region = browse;
                selected = hidden_selected;
                content = if hidden_selected {
                    format!(
                        "+{} rows/{} BN [selected in browser]",
                        hidden_rows, hidden_battalions
                    )
                } else {
                    format!(
                        "LOCAL {} | hidden {} rows / {} BN | Browse",
                        badges.len(),
                        hidden_rows,
                        hidden_battalions
                    )
                };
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
                        content = local_display.map_or_else(
                            || {
                                state.active.map_or_else(
                                    || "VISIBLE MACRO PRESENCE".into(),
                                    |key| {
                                        format!(
                                            "LOCAL | Macro {} | Side {}",
                                            key.macro_id, key.faction
                                        )
                                    },
                                )
                            },
                            |display| display.identity.clone(),
                        );
                        (8., 8., 365., 24.)
                    }
                    Widget::Close => {
                        content = "×".into();
                        next_action = Action::Close;
                        (404., 8., 28., 24.)
                    }
                    Widget::Counts => {
                        content = local_display.map_or_else(
                            || {
                                active.map_or_else(
                                    || {
                                        format!(
                                            "{} occupied visible macro/faction summaries",
                                            state.visible.len()
                                        )
                                    },
                                    |summary| {
                                        format!(
                                            "Macro totals: {} combat BN | {} physical HQs",
                                            summary.battalions, summary.headquarters
                                        )
                                    },
                                )
                            },
                            |display| display.statistics.clone(),
                        );
                        (8., 34., 400., 24.)
                    }
                    Widget::Hint => {
                        content = local_display.map_or_else(
                            || "LOCAL fractions: current effective on-map combat BN, including reserves.\nPhysical HQs are separate. Overflow +2r/9b = 2 rows / 9 BN.\nFormations tab explicitly selects the whole formation.".into(),
                            |display| display.description.clone());
                        (8., 60., 424., 66.)
                    }
                    Widget::Formations => {
                        content = "Whole formations".into();
                        next_action = Action::Tab(Tab::Formations);
                        selected = state.tab == Tab::Formations;
                        (8., 134., 142., 24.)
                    }
                    Widget::Units => {
                        content = "Local units".into();
                        next_action = Action::Tab(Tab::Units);
                        selected = state.tab == Tab::Units;
                        (154., 134., 116., 24.)
                    }
                    Widget::Macros => {
                        content = "Visible macros".into();
                        next_action = Action::Tab(Tab::Macros);
                        selected = state.tab == Tab::Macros;
                        (274., 134., 158., 24.)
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
                            424.,
                            ROW_HEIGHT - 2.,
                        )
                    }
                    Widget::Previous => {
                        content = "Prev".into();
                        if state.page > 0 {
                            next_action = Action::Previous;
                        }
                        (8., 348., 54., 24.)
                    }
                    Widget::Page => {
                        content = format!(
                            "{}–{} / {}",
                            if row_count == 0 { 0 } else { range.start + 1 },
                            range.end,
                            row_count
                        );
                        (68., 348., 148., 24.)
                    }
                    Widget::Next => {
                        content = "Next".into();
                        if range.end < row_count {
                            next_action = Action::Next;
                        }
                        (220., 348., 54., 24.)
                    }
                    Widget::Center => {
                        content = "Center".into();
                        if active.is_some() {
                            next_action = Action::Center;
                        }
                        (280., 348., 60., 24.)
                    }
                    Widget::Zoom => {
                        content = "Zoom in".into();
                        if active.is_some() {
                            next_action = Action::Zoom;
                        }
                        (346., 348., 62., 24.)
                    }
                    _ => {
                        show = false;
                        (0., 0., 0., 0.)
                    }
                };
                region = Region::new(Vec2::new(left, top), Vec2::new(width, height));
            }
        }
        if node.left != px(region.min.x) {
            node.left = px(region.min.x);
        }
        if node.top != px(region.min.y) {
            node.top = px(region.min.y);
        }
        if node.width != px((region.max - region.min).x) {
            node.width = px((region.max - region.min).x);
        }
        if node.height != px((region.max - region.min).y) {
            node.height = px((region.max - region.min).y);
        }
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        visibility.set_if_neq(if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(mut text) = text
            && text.0 != content
        {
            text.0 = content;
        }
        if let Some(mut action) = action {
            action.set_if_neq(next_action);
        }
        if let Some(mut enabled) = enabled {
            let next_enabled = show && !matches!(next_action, Action::None);
            if enabled.0 != next_enabled {
                enabled.0 = next_enabled;
            }
        }
        background.set_if_neq(BackgroundColor(if matches!(widget, Widget::Badge(_)) {
            // The shared face image owns faction fill; hover/selection remain
            // independent outlines instead of replacing that identity colour.
            counter_style::background()
        } else if matches!(widget, Widget::Panel) {
            view.theme.panel_background
        } else if selected {
            view.theme.selection_highlight
        } else if matches!(next_action, Action::None) {
            view.theme.panel_background
        } else {
            view.theme.button_normal
        }));
    }
}

fn local_units(summary: Option<&MacroSummary>, filter: Option<Option<FormationId>>) -> &[UnitId] {
    let Some(summary) = summary else {
        return &[];
    };
    match filter {
        None => &summary.units,
        Some(formation) => summary
            .formations
            .iter()
            .find(|presence| presence.formation == formation)
            .map_or(&[], |presence| presence.units.as_slice()),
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
                    format!(
                        "Whole: {}  {} local",
                        compact(&formation.label, 32),
                        fraction(formation)
                    ),
                    formation
                        .formation
                        .map_or(Action::None, Action::SelectFormation),
                    formation
                        .formation
                        .is_some_and(|id| view.formations.contains(id)),
                )
            }),
        Tab::Units => local_units(active, state.local_filter)
            .get(index)
            .and_then(|id| view.simulation.unit(*id))
            .map(|unit| {
                let activity = crate::units::micro_stacks::activity(unit, view.simulation.state());
                let strength = u32::from(unit.strength().value()) * 100
                    / u32::from(unit.maximum_strength().value()).max(1);
                let organisation = u32::from(unit.organisation().value()) * 100
                    / u32::from(unit.maximum_organisation().value()).max(1);
                (
                    format!(
                        "{} | {} | S{} O{}",
                        compact(unit.technical_label(), 25),
                        activity.label(),
                        strength,
                        organisation
                    ),
                    Action::SelectUnit(unit.id()),
                    view.selection.units().contains(unit.id()),
                )
            }),
        Tab::Macros => state.visible.get(index).and_then(|key| {
            view.cache.summaries.get(key).map(|summary| {
                let selected = summary
                    .units
                    .iter()
                    .any(|id| view.selection.units().contains(*id))
                    || summary.formations.iter().any(|presence| {
                        presence
                            .formation
                            .is_some_and(|id| view.formations.contains(id))
                    });
                (
                    format!(
                        "{} | {} | {} BN | {} HQ{}",
                        key.macro_id,
                        key.faction,
                        summary.battalions,
                        summary.headquarters,
                        if selected { " [selected]" } else { "" }
                    ),
                    Action::Open(*key),
                    selected || state.active == Some(*key),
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
    fn macro_presence_hover_reports_local_fraction_and_current_command_without_mutation() {
        let mut state = SimulationResource::provisional().state().clone();
        let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
        let formation = state.oob().formation(FormationId::new(110)).unwrap();
        let presence = FormationPresence {
            formation: Some(formation.id()),
            label: formation.technical_label().to_owned(),
            local_battalions: 2,
            total_battalions: Some(9),
            units: vec![UnitId::new(1001), UnitId::new(1002)],
        };
        let parent_name = compact(state.oob().formation(corps).unwrap().technical_label(), 42);
        let simulation = SimulationResource::new(state);
        let before = simulation.state().clone();
        let display = presentation(
            MacroKey {
                macro_id: MacroId::Imported(7),
                faction: FactionId::SideA,
            },
            &presence,
            &simulation,
        );
        assert_eq!(display.content.count, "2/9");
        assert_eq!(display.content.echelon, Some("XX"));
        assert!(display.identity.starts_with("LOCAL Division |"));
        assert!(display.statistics.contains("2/9 BN"));
        assert!(display.statistics.contains("STR 100.00% ORG 100.00%"));
        assert!(display.description.contains(&parent_name));
        assert!(display.description.contains("Holding 2"));
        for absent in [
            "Routed",
            "Withdrawing",
            "Attacking",
            "Defending",
            "Moving",
            "Blocked",
        ] {
            assert!(!display.description.contains(absent));
        }
        assert!(
            display
                .description
                .contains("effective on-map BN incl. reserves")
        );
        assert!(display.description.contains("HQs excluded"));
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn macro_presence_hover_preserves_unknown_totals_and_independent_identity() {
        let map = SimulationResource::provisional().state().map().clone();
        let encounter =
            ech_sim::build_defensive_encounter(map, ech_sim::DefensiveEncounterCase::Overextended)
                .unwrap();
        let simulation = SimulationResource::new(encounter.state);
        let key = MacroKey {
            macro_id: MacroId::Imported(7),
            faction: FactionId::SideA,
        };
        let mut presence = FormationPresence {
            formation: Some(encounter.player_formation),
            label: "Encounter Regiment".into(),
            local_battalions: 2,
            total_battalions: Some(3),
            units: vec![UnitId::new(1001), UnitId::new(1002)],
        };
        let independent = presentation(key, &presence, &simulation);
        assert_eq!(independent.content.echelon, Some("III"));
        assert!(independent.identity.starts_with("LOCAL Regiment |"));
        assert!(
            independent
                .description
                .contains("Independent (no effective parent)")
        );

        presence.formation = None;
        presence.total_battalions = None;
        presence.label = "Unassigned battalions".into();
        let unknown = presentation(key, &presence, &simulation);
        assert_eq!(unknown.content.count, "2/?");
        assert_eq!(unknown.content.echelon, None);
        assert!(unknown.identity.starts_with("LOCAL aggregate |"));
        assert!(unknown.description.contains("No common formation"));
        assert!(unknown.description.contains("Total unknown"));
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
    fn macro_counter_slots_are_stable_and_offscreen_widgets_are_culled_without_clamping() {
        let candidate = Candidate {
            key: MacroKey {
                macro_id: MacroId::Imported(7),
                faction: FactionId::SideA,
            },
            point: Vec2::new(300., 200.),
            selected: false,
            entry: Entry::Formation(0),
            slot: 0,
        };
        let viewport = Region::new(Vec2::ZERO, Vec2::new(1000., 800.));
        let before = place_badges(&[candidate], viewport, &[]);
        assert_eq!(before.len(), 1);
        let mut selected = candidate;
        selected.selected = true;
        assert_eq!(
            place_badges(&[selected], viewport, &[])[0].1.min,
            before[0].1.min
        );
        let mut away = candidate;
        away.point = Vec2::new(-100., 200.);
        assert!(place_badges(&[away], viewport, &[]).is_empty());
        assert_eq!(
            place_badges(&[candidate], viewport, &[])[0].1.min,
            before[0].1.min
        );
    }

    #[test]
    fn macro_collision_culling_keeps_fixed_slots_selected_priority_and_complete_browser_counts() {
        let viewport = Region::new(Vec2::ZERO, Vec2::new(1000., 800.));
        let first = Candidate {
            key: MacroKey {
                macro_id: MacroId::Imported(7),
                faction: FactionId::SideA,
            },
            point: Vec2::new(300., 200.),
            selected: false,
            entry: Entry::Formation(0),
            slot: 0,
        };
        let mut second = first;
        second.key.macro_id = MacroId::Imported(8);
        second.point.x += 6.0;
        let stable = place_badges(&[second, first], viewport, &[]);
        assert_eq!(stable.len(), 1);
        assert_eq!(stable[0].0.key, first.key);
        second.selected = true;
        let selected = place_badges(&[first, second], viewport, &[]);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].0.key, second.key);
        assert_eq!(
            selected[0].1.min,
            place_badges(&[second], viewport, &[])[0].1.min
        );
        let blocked = place_badges(&[first, second], viewport, &[selected[0].1]);
        assert!(blocked.is_empty());
        let mut cache = MacroUnitCache::default();
        for key in [first.key, second.key] {
            cache.summaries.insert(
                key,
                MacroSummary {
                    battalions: 2,
                    formations: vec![FormationPresence {
                        formation: Some(FormationId::new(110)),
                        label: "Test".into(),
                        local_battalions: 2,
                        total_battalions: Some(4),
                        units: vec![],
                    }],
                    ..default()
                },
            );
        }
        assert_eq!(
            hidden_presence_counts(&cache, &[first.key, second.key], &selected),
            (1, 2)
        );
        assert_eq!(
            hidden_presence_counts(&cache, &[first.key, second.key], &blocked),
            (2, 4)
        );
        // Returning to the same view restores the same winner and screen slot.
        assert_eq!(
            place_badges(&[second, first], viewport, &[])[0].1.min,
            selected[0].1.min
        );
    }

    #[test]
    fn macro_overflow_counts_rows_and_battalions_and_every_member_remains_accessible() {
        let formations = (0..5)
            .map(|index| FormationPresence {
                formation: Some(FormationId::new(index + 100)),
                label: format!("Group {index}"),
                local_battalions: index as usize + 1,
                total_battalions: Some(9),
                units: (0..=index)
                    .map(|unit| UnitId::new(1000 + index * 10 + unit))
                    .collect(),
            })
            .collect::<Vec<_>>();
        let summary = MacroSummary {
            battalions: 15,
            formations,
            ..default()
        };
        let rows = entries(&summary);
        assert_eq!(rows.len(), MAX_COMBAT_ROWS + 1);
        assert_eq!(
            rows.last(),
            Some(&Entry::Overflow {
                rows: 2,
                battalions: 9
            })
        );
        for formation in &summary.formations {
            assert_eq!(
                local_units(Some(&summary), Some(formation.formation)),
                formation.units
            );
        }
        assert_eq!(fraction(&summary.formations[1]), "2/9");
        assert!(local_units(Some(&summary), Some(None)).is_empty());
        assert_eq!(echelon(FormationKind::AdHocGroup), None);
        assert_eq!(echelon(FormationKind::Division), Some("XX"));
    }
}
