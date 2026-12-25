//! Client-local HUD geometry and preferences. This module never submits game commands.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use crate::{
    session::SessionAppExt,
    ui_theme::{OperationalUiTheme, UiScaleContext},
};
use bevy::{input::mouse::AccumulatedMouseScroll, prelude::*, ui::UiScale, window::PrimaryWindow};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Mutex, mpsc},
};
mod opponent;
mod reference;
pub(crate) use opponent::{opponent_status, opponent_trace};
mod strategic;
#[cfg(debug_assertions)]
pub(crate) use strategic::probe_independent_badge;
use strategic::{StrategicControl, StripGeometry};

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum HudPanel {
    Reference,
    Clock,
    Oob,
    Inspector,
    Operations,
    Toolbar,
    Battle,
    Defensive,
    Relocation,
    Objective,
    CommandCards,
    CommandTray,
    TerrainLegend,
    TerrainDiagnostics,
    WorkDiagnostics,
    Menu,
    Strip,
    DockHeader,
    Terrain,
    DeveloperHeader,
    OwnershipDiagnostics,
    Feedback,
    Encounter,
    Personnel,
    Assignment,
    Command,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum HudDetails {
    Reference,
    #[default]
    Selection,
    Operations,
    Battle,
    Relocation,
    Objective,
    Mission,
    Defensive,
    Terrain,
    Developer,
    Personnel,
    Assignment,
    Command,
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct HudApplied;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DeveloperTab {
    Work,
    Terrain,
    Ownership,
}

type SelectionStamp = (
    Option<ech_sim::UnitId>,
    Option<ech_sim::FormationId>,
    crate::operational_ui::InspectorFocus,
    Option<crate::operational_ui::LocalInspection>,
);

/// Geometry is in authored UI coordinates, shared by rendering and manual adapters.
#[derive(Resource)]
pub(crate) struct HudLayout {
    rects: BTreeMap<HudPanel, Rect>,
    strip: StripGeometry,
    details: HudDetails,
    dock_open: bool,
    dock_width: f32,
    narrow: bool,
    browser_pane: bool,
    browser_open: bool,
    menu_open: bool,
    developer_tab: DeveloperTab,
    developer_return: Option<(HudDetails, bool, bool)>,
    reference_return: Option<(HudDetails, bool, bool)>,
    draft: bool,
    mission_peek: bool,
    mission_ended: bool,
    preference_revision: u64,
    selection_stamp: Option<SelectionStamp>,
    battle_stamp: Option<ech_sim::CombatId>,
    feedback: String,
}
impl Default for HudLayout {
    fn default() -> Self {
        let mut result = Self {
            rects: BTreeMap::new(),
            strip: StripGeometry::default(),
            details: HudDetails::Selection,
            dock_open: true,
            dock_width: 380.,
            narrow: false,
            browser_pane: true,
            browser_open: true,
            menu_open: false,
            developer_tab: DeveloperTab::Work,
            developer_return: None,
            reference_return: None,
            draft: false,
            mission_peek: false,
            mission_ended: false,
            preference_revision: 0,
            selection_stamp: None,
            battle_stamp: None,
            feedback: String::new(),
        };
        if let Ok(file) = std::fs::File::open(preference_path())
            && let Ok(bytes) = bounded_preferences(file)
            && bytes.len() <= 1024
            && let Ok(text) = std::str::from_utf8(&bytes)
        {
            let mut fields = text.split_whitespace();
            if fields.next() == Some("ech-hud-1") {
                if let Some(width) = fields
                    .next()
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|w| w.is_finite())
                {
                    result.dock_width = width.clamp(320., 440.);
                }
                result.dock_open = fields.next() != Some("closed");
            }
        }
        result
    }
}
impl HudLayout {
    pub(crate) fn rect(&self, panel: HudPanel) -> Option<Rect> {
        self.rects.get(&panel).copied()
    }
    pub(crate) fn visible(&self, panel: HudPanel) -> bool {
        self.rects.contains_key(&panel)
    }
    pub(crate) fn details(&self) -> HudDetails {
        self.details
    }
    pub(crate) fn narrow(&self) -> bool {
        self.narrow
    }
    pub(crate) fn set_dock_width(&mut self, width: f32) {
        self.dock_width = width.clamp(320., 440.);
        self.preference_revision = self.preference_revision.wrapping_add(1);
    }
    pub(crate) fn open_browser(&mut self) {
        if !self.draft {
            self.browser_pane = true;
            self.browser_open = true;
            self.dock_open = true;
        }
    }
    pub(crate) fn close_browser(&mut self) {
        if !self.draft {
            self.browser_pane = false;
            self.browser_open = false;
        }
    }
    pub(crate) fn dock_width(&self) -> f32 {
        self.dock_width
    }
    pub(crate) fn open_ownership(&mut self) {
        self.open_developer();
        if !self.draft {
            self.developer_tab = DeveloperTab::Ownership;
        }
    }
    pub(crate) fn toggle_ownership(&mut self) {
        if !self.draft
            && self.details == HudDetails::Developer
            && self.developer_tab == DeveloperTab::Ownership
        {
            self.close_developer();
        } else {
            self.open_ownership();
        }
    }
    pub(crate) fn open_developer(&mut self) {
        self.open_details(HudDetails::Developer);
    }
    pub(crate) fn open_details(&mut self, details: HudDetails) {
        if self.draft && details != self.details {
            self.feedback = "Confirm or cancel the current draft before switching panels.".into();
            return;
        }
        if details == HudDetails::Developer && self.details != HudDetails::Developer {
            self.developer_return = Some((self.details, self.browser_pane, self.dock_open));
        }
        self.details = details;
        self.dock_open = true;
        self.browser_pane = false;
    }
    fn close_developer(&mut self) {
        if let Some((details, browser_pane, dock_open)) = self.developer_return.take() {
            self.details = details;
            self.browser_pane = browser_pane;
            self.dock_open = dock_open;
        } else {
            self.details = HudDetails::Selection;
            self.browser_pane = self
                .selection_stamp
                .is_none_or(|s| s.0.is_none() && s.1.is_none() && s.3.is_none());
        }
    }
    pub(crate) fn contains_pointer(&self, cursor: Option<Vec2>, ui: UiScaleContext) -> bool {
        ui.cursor_to_ui(cursor)
            .is_some_and(|point| self.rects.values().any(|r| r.contains(point)))
    }
}

#[cfg(test)]
#[path = "hud_tests.rs"]
mod tests;

pub(crate) struct PlayerHudPlugin;
pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    target
        .contains::<strategic::StrategicControl>()
        .then_some(crate::context_help::Help::Dedicated)
}

impl Plugin for PlayerHudPlugin {
    fn build(&self, app: &mut App) {
        strategic::install(app);
        app.init_resource::<HudLayout>()
            .init_resource::<PreferenceWriter>()
            .init_resource::<HudTextCache>()
            .init_resource::<HudWarnings>()
            .init_resource::<HudFeedbackCache>()
            .add_session_systems(Startup, setup)
            .add_systems(
                PreUpdate,
                refresh_layout
                    .after(crate::ui_theme::update_ui_scale)
                    .before(crate::ui_theme::route_ui_input),
            )
            .add_systems(
                PreUpdate,
                handle_actions
                    .after(crate::ui_theme::route_ui_input)
                    .before(crate::session::interact),
            )
            .add_systems(
                Update,
                (
                    refresh_layout,
                    update_text,
                    scroll_panels.run_if(strategic::scroll_outside_tooltip),
                    write_preferences,
                )
                    .chain()
                    .in_set(HudApplied),
            )
            .add_systems(Update, (apply_layout, navigation_faces).after(HudApplied))
            .add_systems(
                PostUpdate,
                apply_layout
                    .in_set(HudApplied)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}
#[derive(Component, Clone, Copy)]
pub(crate) enum HudAction {
    Reference,
    Dock,
    CloseDetails,
    Browser,
    Details(HudDetails),
    Menu,
    Restore,
    Developer(DeveloperTab),
    NextOffensiveDetail,
    Supply,
    Mission,
    LocateObjective,
}
#[derive(Component)]
struct DeveloperDetailButton;
#[derive(Component)]
struct ObjectiveStatus;
#[derive(Component)]
struct LocateMissionObjective;
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum TopControl {
    Designer,
    View,
    Tint,
    Objectives,
    Supply,
    Strategic(StrategicControl),
}
#[derive(Component)]
struct SupplyButtonText;
#[derive(Component)]
struct ObjectiveButtonText;
#[derive(Component)]
struct TerrainText;
#[derive(Component)]
struct OwnershipText;
#[derive(Component)]
struct FeedbackText;
#[derive(Component)]
struct FeedbackRow(usize);

const FEEDBACK_FONT_SIZE: f32 = 14.;
const FEEDBACK_ROW_HEIGHT: f32 = 18.;
const FEEDBACK_SOURCE_CHARS: usize = 512;
const FEEDBACK_LINE_CHARS: usize = 220;

/// Five bounded client-visible summaries. Canonical feedback sources remain unchanged.
#[derive(Default, Resource)]
struct HudFeedbackCache {
    sources: [String; 5],
    latest: Option<usize>,
    receipt_revision: Option<u64>,
}

pub(crate) fn clear_controlled_faction_feedback(world: &mut World) {
    world.insert_resource(crate::selection::ContextualOrderFeedback::default());
    world.insert_resource(HudFeedbackCache::default());
    if let Some(mut hud) = world.get_resource_mut::<HudLayout>() {
        hud.feedback.clear();
    }
    if let Some(mut warnings) = world.get_resource_mut::<HudWarnings>() {
        warnings.message.clear();
    }
    for mut text in world
        .query_filtered::<&mut Text, With<FeedbackText>>()
        .iter_mut(world)
    {
        text.0.clear();
    }
}
impl HudFeedbackCache {
    fn lines(&mut self, sources: [&str; 5], warning: &str, width: f32) -> [String; 2] {
        for (index, source) in sources.into_iter().enumerate() {
            if !self.sources[index]
                .chars()
                .eq(source.chars().take(FEEDBACK_SOURCE_CHARS))
            {
                self.sources[index].clear();
                self.sources[index].extend(source.chars().take(FEEDBACK_SOURCE_CHARS));
                if !self.sources[index].is_empty() {
                    // Simultaneous changes prefer command feedback over retained tool status.
                    self.latest = Some(index);
                } else if self.latest == Some(index) {
                    self.latest = None;
                }
            }
        }
        let notification = self.latest.map_or("", |index| self.sources[index].as_str());
        let status = if !warning.is_empty() {
            warning
        } else {
            self.sources
                .iter()
                .enumerate()
                .rev()
                .find(|(index, source)| {
                    Some(*index) != self.latest
                        && !source.is_empty()
                        && (*index != 4 || self.receipt_revision.is_none())
                })
                .map_or("", |(_, source)| source.as_str())
        };
        let budget = feedback_budget(width);
        [
            feedback_line(notification, budget),
            feedback_line(status, budget),
        ]
    }
}

// Reserve two thirds of an em per character for the proportional HUD font.
// Both rows also have an independent no-wrap clip for unusually wide glyphs.
fn feedback_budget(width: f32) -> usize {
    (((width - 16.).max(0.) * 1.5 / FEEDBACK_FONT_SIZE).floor() as usize).min(FEEDBACK_LINE_CHARS)
}

fn feedback_line(message: &str, budget: usize) -> String {
    let mut output = String::new();
    let mut count = 0;
    let mut pending_space = false;
    for character in message.chars().take(FEEDBACK_SOURCE_CHARS) {
        if character.is_whitespace() {
            pending_space = !output.is_empty();
            continue;
        }
        let needed = 1 + usize::from(pending_space);
        if count + needed > budget {
            if budget > 0 {
                while count >= budget {
                    output.pop();
                    count -= 1;
                }
                output.push('…');
            }
            break;
        }
        if pending_space {
            output.push(' ');
            count += 1;
            pending_space = false;
        }
        output.push(character);
        count += 1;
    }
    output
}
#[derive(Resource, Default)]
struct HudTextCache {
    ownership: Option<OwnershipStamp>,
    mission: Option<MissionStamp>,
    opponent: Option<(ech_sim::CountryId, u64, u64)>,
}
/// Per-session key for the visible mission text. The immutable map, named target
/// and rules are bound when the session installs and reset together in setup.
#[derive(Clone, Copy, PartialEq, Eq)]
struct MissionStamp {
    tick: ech_sim::SimTick,
    paused: bool,
    holding: bool,
    progress: u64,
    outcome: Option<ech_sim::EncounterOutcome>,
    control: Option<ech_sim::TerritorialControl>,
    combat: Option<ech_sim::CombatId>,
}
struct OwnershipStamp {
    unit: Option<ech_sim::UnitId>,
    formation: Option<ech_sim::FormationId>,
    line: Option<ech_sim::FrontLineOrderId>,
    revisions: [u64; 8],
    sector_revision: u64,
    defence: String,
    offensive: String,
}

fn button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: HudAction,
    left: f32,
    top: f32,
    width: f32,
    theme: &OperationalUiTheme,
) {
    parent
        .spawn((
            Button,
            action,
            crate::ui_theme::UiButtonEnabled(true),
            crate::ui_theme::UiPointerSurface,
            Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(top),
                width: px(width),
                height: px(28),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(theme.text),
        ));
}
fn root_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        overflow: Overflow::clip(),
        ..default()
    }
}
fn setup(
    mut commands: Commands,
    mut images: Option<ResMut<Assets<Image>>>,
    (theme, active_review): (
        Res<OperationalUiTheme>,
        Option<Res<crate::session::ActiveReview>>,
    ),

    mut hud: ResMut<HudLayout>,
    mut text_cache: ResMut<HudTextCache>,
    mut warnings: ResMut<HudWarnings>,
    mut feedback: ResMut<HudFeedbackCache>,
) {
    hud.details = HudDetails::Selection;
    hud.browser_pane = true;
    hud.browser_open = true;
    hud.menu_open = false;
    hud.draft = false;
    hud.mission_peek = false;
    hud.mission_ended = false;
    hud.selection_stamp = None;
    hud.battle_stamp = None;
    hud.developer_return = None;
    hud.reference_return = None;
    hud.feedback.clear();
    *text_cache = HudTextCache::default();
    *warnings = HudWarnings::default();
    *feedback = HudFeedbackCache::default();
    commands
        .spawn((
            Name::new("Strategic instruments"),
            HudPanel::Strip,
            Node {
                border: UiRect::bottom(px(2.)),
                ..root_node()
            },
            BorderColor::all(theme.border),
            BackgroundColor(crate::ui_theme::GRAPHITE),
            GlobalZIndex(17),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_children(|parent| {
            button(parent, "Panels", HudAction::Dock, 8., 6., 82., &theme);
            button(parent, "Menu", HudAction::Menu, 8., 36., 82., &theme);
            strategic::spawn_controls(parent, &theme, images.as_deref_mut());
            parent
                .spawn((
                    Button,
                    TopControl::Designer,
                    crate::designer::Action::Open,
                    crate::ui_theme::UiButtonEnabled(true),
                    crate::ui_theme::UiPointerSurface,
                    Node {
                        position_type: PositionType::Absolute,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_child((
                    Text::new("Designer  F2"),
                    crate::ui_theme::widgets::label(13., 620),
                    TextColor(theme.accent),
                ));
            for (label, action, marker) in [
                (
                    "View: Auto",
                    crate::session::Action::Overview,
                    TopControl::View,
                ),
                (
                    "Terrain only: off",
                    crate::session::Action::TerrainOnly,
                    TopControl::Tint,
                ),
            ] {
                parent
                    .spawn((
                        Button,
                        action,
                        marker,
                        crate::ui_theme::UiButtonEnabled(true),
                        crate::ui_theme::UiPointerSurface,
                        Node {
                            position_type: PositionType::Absolute,
                            height: px(28),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(theme.button_normal),
                    ))
                    .with_child((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(14.),
                            ..default()
                        },
                        TextColor(theme.text),
                    ));
            }
            parent
                .spawn((
                    Button,
                    TopControl::Objectives,
                    HudAction::Mission,
                    crate::ui_theme::UiButtonEnabled(true),
                    crate::ui_theme::UiPointerSurface,
                    Node {
                        position_type: PositionType::Absolute,
                        height: px(28),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_child((
                    ObjectiveButtonText,
                    Text::new("Objectives / status"),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(theme.text),
                ));
            parent
                .spawn((
                    Button,
                    TopControl::Supply,
                    HudAction::Supply,
                    crate::ui_theme::UiButtonEnabled(false),
                    crate::ui_theme::UiPointerSurface,
                    Node {
                        position_type: PositionType::Absolute,
                        height: px(28),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_child((
                    SupplyButtonText,
                    Text::new("Supply overlay · off"),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(theme.text),
                ));
        });
    commands
        .spawn((
            Name::new("Command dock tabs"),
            HudPanel::DockHeader,
            root_node(),
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_children(|parent| {
            for (title, action, x, w) in [
                ("OOB", HudAction::Browser, 3., 40.),
                (
                    "Inspect",
                    HudAction::Details(HudDetails::Selection),
                    46.,
                    53.,
                ),
                ("Battle", HudAction::Details(HudDetails::Battle), 102., 47.),
                (
                    "Terrain",
                    HudAction::Details(HudDetails::Terrain),
                    152.,
                    53.,
                ),
                ("Keys F1", HudAction::Reference, 208., 59.),
                ("Close", HudAction::CloseDetails, 270., 47.),
            ] {
                button(parent, title, action, x, 4., w, &theme);
            }
        });

    reference::spawn(
        &mut commands,
        &theme,
        active_review.as_ref().and_then(|guide| guide.0),
    );
    commands
        .spawn((
            Name::new("Encounter objectives"),
            HudPanel::Encounter,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10)),
                row_gap: px(8),
                overflow: Overflow::scroll_y(),
                ..root_node()
            },
            ScrollPosition::default(),
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_children(|parent| {
            crate::ui_theme::widgets::heading(parent, "Mission brief", &theme);
            parent
                .spawn((
                    LocateMissionObjective,
                    Button,
                    HudAction::LocateObjective,
                    crate::ui_theme::UiButtonEnabled(false),
                    crate::ui_theme::UiPointerSurface,
                    Node {
                        display: Display::None,
                        width: px(158.),
                        height: px(30.),
                        flex_shrink: 0.,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_child((
                    Text::new("Locate objective"),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(theme.text),
                ));
            parent.spawn((
                ObjectiveStatus,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(15.),
                    ..default()
                },
                TextColor(theme.text),
                Node {
                    flex_shrink: 0.,
                    ..default()
                },
            ));
        });
    commands
        .spawn((
            Name::new("Terrain details"),
            HudPanel::Terrain,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10.)),
                row_gap: px(theme.spacing),
                overflow: Overflow::scroll_y(),
                ..root_node()
            },
            ScrollPosition::default(),
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_children(|p| {
            crate::ui_theme::widgets::heading(p, "Terrain survey", &theme);
            p.spawn((
                TerrainText,
                Text::new("Select a map hex to inspect terrain."),
                TextFont {
                    font_size: FontSize::Px(15.),
                    ..default()
                },
                TextColor(theme.text),
                Node {
                    flex_shrink: 0.,
                    ..default()
                },
            ));
        });
    commands
        .spawn((
            Name::new("Developer drawer — private observations"),
            HudPanel::DeveloperHeader,
            root_node(),
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("DEVELOPER • private diagnostic observations"),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(Color::srgb(1., 0.75, 0.35)),
            ));
            for (index, (label, tab)) in [
                ("Work / AI", DeveloperTab::Work),
                ("Terrain / GIS", DeveloperTab::Terrain),
                ("Ownership", DeveloperTab::Ownership),
            ]
            .into_iter()
            .enumerate()
            {
                button(
                    parent,
                    label,
                    HudAction::Developer(tab),
                    6. + index as f32 * 104.,
                    22.,
                    100.,
                    &theme,
                );
            }
            parent
                .spawn((
                    Button,
                    HudAction::NextOffensiveDetail,
                    DeveloperDetailButton,
                    crate::ui_theme::UiButtonEnabled(false),
                    crate::ui_theme::UiPointerSurface,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(6),
                        top: px(54),
                        width: px(300),
                        height: px(28),
                        display: Display::None,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_child((
                    Text::new("Next offensive detail"),
                    TextFont {
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextColor(theme.text),
                ));
        });
    commands
        .spawn((
            Name::new("Developer ownership observations"),
            HudPanel::OwnershipDiagnostics,
            Node {
                overflow: Overflow::scroll_y(),
                ..root_node()
            },
            ScrollPosition::default(),
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_child((
            OwnershipText,
            crate::ui_theme::widgets::Technical,
            Text::new("Select a unit or formation."),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(theme.text),
            Node {
                width: percent(100),
                padding: UiRect::all(px(8)),
                flex_shrink: 0.,
                ..default()
            },
        ));
    commands
        .spawn((
            Name::new("Player feedback"),
            HudPanel::Feedback,
            crate::ui_theme::UiPointerSurface,
            BorderColor::all(theme.accent),
            Node {
                padding: UiRect::left(px(8.)),
                border: UiRect::left(px(3.)),
                flex_direction: FlexDirection::Column,
                ..root_node()
            },
            BackgroundColor(theme.panel_background),
            GlobalZIndex(31),
        ))
        .with_children(|parent| {
            for row in 0..2 {
                parent.spawn((
                    FeedbackText,
                    FeedbackRow(row),
                    Text::new(""),
                    TextLayout::no_wrap(),
                    TextFont {
                        font_size: FontSize::Px(FEEDBACK_FONT_SIZE),
                        ..default()
                    },
                    TextColor(if row == 0 {
                        theme.text
                    } else {
                        theme.secondary
                    }),
                    Node {
                        width: percent(100.),
                        height: px(FEEDBACK_ROW_HEIGHT),
                        flex_shrink: 0.,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                ));
            }
        });
}

pub(crate) fn refresh_layout(world: &mut World) {
    update_warnings(world);
    let playing = !crate::session::menu_visible(world);
    let Some(window) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .iter(world)
        .next()
    else {
        return;
    };
    let size =
        UiScaleContext::from_window(window, world.get_resource::<UiScale>().map_or(1., |s| s.0))
            .logical_size();
    let unit = world
        .get_resource::<crate::selection::MapSelection>()
        .and_then(|s| s.selected_unit());
    let formation = world
        .get_resource::<crate::operational_ui::FormationSelection>()
        .and_then(|s| s.selected());
    let focus = world
        .get_resource::<crate::operational_ui::InspectorState>()
        .map_or(crate::operational_ui::InspectorFocus::Unit, |s| s.focus());
    let local_inspection = world
        .get_resource::<crate::operational_ui::InspectorState>()
        .and_then(|s| s.local_inspection());
    let local = local_inspection.is_some();
    let battle = world
        .get_resource::<crate::combat::CombatPanelState>()
        .and_then(|s| s.selected());
    let context = world
        .get_resource::<crate::toolbar::ToolbarState>()
        .map_or(crate::toolbar::ToolbarContext::Hidden, |s| s.context());
    let draft_details = if world
        .get_resource::<crate::relocation::RelocationUi>()
        .is_some_and(|s| s.drafting)
    {
        Some(HudDetails::Relocation)
    } else if world
        .get_resource::<crate::frontline_objective::ObjectiveTool>()
        .is_some_and(|s| s.draft_active())
    {
        Some(HudDetails::Objective)
    } else if world
        .get_resource::<crate::defensive::DefensivePanel>()
        .is_some_and(|s| s.is_drawing())
    {
        Some(HudDetails::Defensive)
    } else if world
        .get_resource::<crate::offensive::OffensiveTool>()
        .is_some_and(|s| s.draft_active())
    {
        Some(HudDetails::Operations)
    } else if world
        .get_resource::<crate::frontline::FrontLineToolState>()
        .is_some_and(|s| s.blocks_map_orders())
    {
        Some(HudDetails::Selection)
    } else {
        None
    };
    let player_feedback = world
        .get_resource::<crate::selection::ContextualOrderFeedback>()
        .map_or_else(String::new, |f| f.message().to_owned());
    let objective_feedback = world
        .get_resource::<crate::frontline_objective::ObjectiveTool>()
        .is_some_and(|f| f.player_feedback().is_some());
    let defensive_feedback = world
        .get_resource::<crate::defensive::DefensivePanel>()
        .is_some_and(|f| f.player_feedback().is_some());
    let relocation_feedback = world
        .get_resource::<crate::relocation::RelocationUi>()
        .map_or_else(String::new, |f| f.feedback.clone());
    let warning_visible = world
        .get_resource::<HudWarnings>()
        .is_some_and(|w| !w.message.is_empty());
    let wide_organisation = crate::personnel_ui::wide_organisation(world);
    let shelf = world
        .get_resource::<crate::command_cards::CorpsCommandCardCache>()
        .map(|c| (c.collapsed(), c.desired_cards(), c.compact_cards()));
    let offensive_selected = world
        .get_resource::<crate::offensive::OffensiveTool>()
        .is_some_and(|t| t.selected.is_some());
    let reference_encounter =
        crate::session::active_scenario(world) == Some(crate::session::Scenario::ItalyEncounter);
    let terminal = world
        .get_resource::<crate::simulation::SimulationResource>()
        .and_then(|s| s.state().playable_encounter())
        .is_some_and(|encounter| encounter.terminal());
    let browsing_tree = world
        .get_resource::<crate::oob_panel::OobPanelState>()
        .is_some_and(crate::oob_panel::OobPanelState::browsing_tree);
    let tray = world
        .get_resource::<crate::command_tray::CommandTray>()
        .and_then(|t| t.active().map(|parent| (parent.is_none(), t.row_count())));
    let (single_width, single_height, wrapped_height) = crate::toolbar::room_size(world);
    let mut hud = world.resource_mut::<HudLayout>();
    let opening = hud.selection_stamp.is_none() && reference_encounter;
    if hud.draft && draft_details.is_none() {
        hud.feedback.clear();
        hud.mission_peek = false;
    }
    hud.draft = draft_details.is_some();
    if let Some(details) = draft_details {
        hud.details = details;
        hud.dock_open = true;
        hud.browser_pane = false;
        hud.menu_open = false;
    }
    let stamp = (unit, formation, focus, local_inspection);
    if hud.selection_stamp != Some(stamp) {
        hud.selection_stamp = Some(stamp);
        if !hud.draft
            // A compact dock cannot show the tree and inspector together.
            // Keep the tree for consecutive clicks until Inspect is requested.
            && !(hud.narrow && browsing_tree && hud.visible(HudPanel::Oob))
            && (hud.details != HudDetails::Assignment || hud.browser_pane || !hud.dock_open)
            && !(hud.details == HudDetails::Operations
                && formation.is_some()
                && unit.is_none()
                && !hud.browser_pane)
            && (unit.is_some() || formation.is_some() || local)
        {
            hud.open_details(HudDetails::Selection);
        }
    }
    if battle != hud.battle_stamp {
        hud.battle_stamp = battle;
        if battle.is_some() && !hud.draft {
            hud.open_details(HudDetails::Battle);
        }
    }
    if (opening || terminal && !hud.mission_ended) && playing {
        if hud.draft {
            hud.mission_peek = true;
        } else {
            hud.open_details(HudDetails::Mission);
        }
    }
    hud.mission_ended = terminal;
    hud.rects.clear();
    if !playing {
        return;
    }
    hud.strip.resize(size.x);
    let strip_height = hud.strip.height();
    let width = hud.dock_width().min((size.x - 32.).max(320.));
    hud.narrow = size.x < (2. * width + 744.).max(1460.) || size.y < 700.;
    hud.rects.insert(
        HudPanel::Strip,
        Rect::from_corners(Vec2::ZERO, Vec2::new(size.x, strip_height)),
    );
    hud.rects.insert(
        HudPanel::Clock,
        Rect::new((size.x - 388.).max(96.), 4., (size.x - 8.).max(100.), 64.),
    );
    let feedback_height = if hud.feedback.is_empty()
        && player_feedback.is_empty()
        && relocation_feedback.is_empty()
        && !objective_feedback
        && !defensive_feedback
        && !warning_visible
    {
        0.
    } else if !hud.dock_open && size.y - strip_height < 204. && shelf.is_some() {
        // Keep the admission result visible. Reopening Panels also exposes
        // the second line of detail on the shortest logical windows.
        18.
    } else {
        36.
    };
    if feedback_height > 0. {
        hud.rects.insert(
            HudPanel::Feedback,
            Rect::from_corners(
                Vec2::new(8., size.y - feedback_height),
                Vec2::new(size.x - 8., size.y),
            ),
        );
    }
    if hud.menu_open {
        hud.rects.insert(
            HudPanel::Menu,
            Rect::from_corners(
                Vec2::new((size.x - 350.).max(8.), strip_height + 4.),
                Vec2::new(size.x - 8., (strip_height + 480.).min(size.y - 8.)),
            ),
        );
    }
    if hud.draft && hud.mission_peek {
        let left = (8. + width + 8.).max(size.x - 360.);
        let right = size.x - 8.;
        if right > left {
            hud.rects.insert(
                HudPanel::Encounter,
                Rect::from_corners(
                    Vec2::new(left, strip_height + 6.),
                    Vec2::new(
                        right,
                        (strip_height + 416.).min(size.y - feedback_height - 8.),
                    ),
                ),
            );
        }
    }
    let managing = hud.dock_open && !hud.browser_pane && hud.details == HudDetails::Assignment;
    let has_selection = unit.is_some()
        || formation.is_some()
        || local
        || context != crate::toolbar::ToolbarContext::Hidden;
    let show_details = hud.dock_open
        && !hud.browser_pane
        && (has_selection || hud.details != HudDetails::Selection);
    let right = show_details && !hud.narrow && !managing && !hud.mission_peek;
    let show_oob = hud.dock_open && hud.browser_open && !managing && (!show_details || right);
    let top = strip_height + 6.;
    let bottom = size.y - 8. - feedback_height;
    let side_width = if managing && wide_organisation {
        (size.x - 16.).min(878.)
    } else {
        width
    };
    let dock_x = if right { size.x - width - 8. } else { 8. };
    let header_height = 36.;
    let body_top = top + header_height + 2.;
    let map_left = if show_oob || hud.dock_open && !right {
        side_width + 16.
    } else {
        8.
    };
    let map_right = if right {
        size.x - width - 16.
    } else {
        size.x - 8.
    };
    let map_width = (map_right - map_left).max(0.);
    let deck = !(hud.menu_open || managing && wide_organisation);
    let mut deck_top = bottom;
    if deck
        && !hud.draft
        && let Some((collapsed, desired, compact_cards)) = shelf
        && let Some(rect) = crate::command_cards::shelf_rect(
            Vec2::new(map_right + 8., size.y),
            map_left,
            feedback_height,
            collapsed,
            desired,
            compact_cards,
        )
        && rect.min.y > top + if hud.dock_open { 96. } else { 0. }
    {
        deck_top = rect.min.y - 5.;
        hud.rects.insert(HudPanel::CommandCards, rect);
    }
    // A short or narrow window borrows the dock or the lower shelf while a roster
    // is open. Keep all pointer hit tests on the exact displayed rectangles.
    if let Some((independent, rows)) = tray.filter(|_| !hud.menu_open && !managing && !hud.draft) {
        let borrow_dock = map_width < 394.;
        let left = if borrow_dock { 8. } else { map_left };
        let available = if borrow_dock { size.x - 16. } else { map_width };
        let minimum_height = if independent { 123. } else { 103. };
        if borrow_dock || deck_top - top < minimum_height {
            hud.rects.remove(&HudPanel::CommandCards);
            deck_top = bottom;
        }
        let header = if independent { 92. } else { 66. };
        let height = (header + 38. * rows.clamp(1, 10) as f32).min(deck_top - top);
        let width = available.min(556.);
        // Anchor to the window centre, independent of how many cards a
        // Ctrl-click adds. Clamp to the currently available dock space.
        let x = ((size.x - width) * 0.5)
            .max(left)
            .min(left + available - width);
        if height >= (if independent { 123. } else { 82. }) && width >= 300. {
            hud.rects.insert(
                HudPanel::CommandTray,
                Rect::new(x, deck_top - height, x + width, deck_top),
            );
            if borrow_dock {
                return;
            }
        }
    }
    let bar = deck
        && !hud.visible(HudPanel::CommandTray)
        && context != crate::toolbar::ToolbarContext::Hidden
        && (!show_details
            || matches!(
                hud.details,
                HudDetails::Selection
                    | HudDetails::Operations
                    | HudDetails::Battle
                    | HudDetails::Objective
                    | HudDetails::Relocation
                    | HudDetails::Defensive
            ));
    let stack = map_width < 520.;
    let mut content_bottom = bottom;
    if bar && (!stack || show_details || hud.draft) && (deck_top - top >= 32. || stack) {
        let bar_width = if stack {
            size.x - 16.
        } else {
            map_width.min(1070.)
        };
        let left = if stack {
            8.
        } else {
            map_left + (map_width - bar_width) * 0.5
        };
        if stack {
            hud.rects.remove(&HudPanel::CommandCards);
            deck_top = bottom;
        }
        let h = (if bar_width >= single_width {
            single_height
        } else {
            wrapped_height
        })
        .min((deck_top - body_top - 56.).max(30.));
        if h > 0. {
            hud.rects.insert(
                HudPanel::Toolbar,
                Rect::new(left, deck_top - h, left + bar_width, deck_top),
            );
            if stack {
                content_bottom = deck_top - h - 3.;
            }
        }
    }
    if !hud.dock_open {
        return;
    }
    hud.rects.insert(
        HudPanel::DockHeader,
        Rect::new(dock_x, top, dock_x + side_width, top + header_height),
    );
    if show_oob {
        hud.rects.insert(
            HudPanel::Oob,
            Rect::new(
                8.,
                if right { top } else { body_top },
                width + 8.,
                content_bottom,
            ),
        );
    }
    if show_details {
        let rect = Rect::new(dock_x, body_top, dock_x + side_width, content_bottom);
        let panel = match hud.details {
            HudDetails::Reference => HudPanel::Reference,
            HudDetails::Operations => HudPanel::Operations,
            HudDetails::Selection => HudPanel::Inspector,
            HudDetails::Battle => HudPanel::Battle,
            HudDetails::Relocation => HudPanel::Relocation,
            HudDetails::Mission => HudPanel::Encounter,
            HudDetails::Objective => {
                if context == crate::toolbar::ToolbarContext::FrontLineObjective {
                    HudPanel::Objective
                } else {
                    HudPanel::Encounter
                }
            }
            HudDetails::Defensive => HudPanel::Defensive,
            HudDetails::Terrain => HudPanel::Terrain,
            HudDetails::Developer => HudPanel::DeveloperHeader,
            HudDetails::Personnel => HudPanel::Personnel,
            HudDetails::Assignment => HudPanel::Assignment,
            HudDetails::Command => HudPanel::Command,
        };
        if hud.details == HudDetails::Developer {
            let header_height =
                if hud.developer_tab == DeveloperTab::Ownership && offensive_selected {
                    86.
                } else {
                    54.
                };
            hud.rects.insert(
                HudPanel::DeveloperHeader,
                Rect::from_corners(rect.min, Vec2::new(rect.max.x, rect.min.y + header_height)),
            );
            let body = Rect::from_corners(
                Vec2::new(rect.min.x, rect.min.y + header_height + 2.),
                rect.max,
            );
            let role = match hud.developer_tab {
                DeveloperTab::Work => HudPanel::WorkDiagnostics,
                DeveloperTab::Terrain => HudPanel::TerrainDiagnostics,
                DeveloperTab::Ownership => HudPanel::OwnershipDiagnostics,
            };
            hud.rects.insert(role, body);
        } else if hud.details == HudDetails::Terrain {
            let detail_height = (rect.height() * 0.4).clamp(48., 170.);
            hud.rects.insert(
                panel,
                Rect::from_corners(rect.min, Vec2::new(rect.max.x, rect.min.y + detail_height)),
            );
            hud.rects.insert(
                HudPanel::TerrainLegend,
                Rect::from_corners(
                    Vec2::new(rect.min.x, rect.min.y + detail_height + 2.),
                    rect.max,
                ),
            );
        } else {
            hud.rects.insert(panel, rect);
        }
    }
}
fn apply_layout(
    hud: Res<HudLayout>,
    mut roots: Query<(&HudPanel, &mut Node, &mut Visibility), Without<TopControl>>,
    mut controls: Query<(&TopControl, &mut Node), Without<HudPanel>>,
) {
    for (role, mut node) in &mut controls {
        let Some(rect) = hud.strip.rect(*role) else {
            continue;
        };
        let (left, top, control_width) = (rect.min.x, rect.min.y, rect.width());
        if node.height != px(rect.height()) {
            node.height = px(rect.height());
        }
        if (node.left, node.top, node.width) != (px(left), px(top), px(control_width)) {
            node.left = px(left);
            node.top = px(top);
            node.width = px(control_width);
        }
    }
    for (role, mut node, mut visibility) in &mut roots {
        if let Some(rect) = hud.rect(*role) {
            if node.position_type != PositionType::Absolute
                || node.left != px(rect.min.x)
                || node.top != px(rect.min.y)
                || node.right != Val::Auto
                || node.bottom != Val::Auto
                || node.width != px(rect.width())
                || node.height != px(rect.height())
                || node.max_height != px(rect.height())
                || node.display != Display::Flex
            {
                node.position_type = PositionType::Absolute;
                node.left = px(rect.min.x);
                node.top = px(rect.min.y);
                node.right = Val::Auto;
                node.bottom = Val::Auto;
                node.width = px(rect.width());
                node.height = px(rect.height());
                node.max_height = px(rect.height());
                node.display = Display::Flex;
            }
            if *visibility != Visibility::Visible {
                *visibility = Visibility::Visible;
            }
        } else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }
}
pub(crate) fn handle_actions(world: &mut World) {
    if crate::session::menu_visible(world)
        || world
            .get_resource::<crate::save_load::SaveLoad>()
            .is_some_and(|s| s.blocks_gameplay())
    {
        return;
    }
    let actions = world
        .query_filtered::<(
            &Interaction,
            &HudAction,
            Option<&crate::ui_theme::UiButtonEnabled>,
        ), Changed<Interaction>>()
        .iter(world)
        .filter_map(|(i, a, enabled)| {
            (*i == Interaction::Pressed && enabled.is_none_or(|enabled| enabled.0)).then_some(*a)
        })
        .collect::<Vec<_>>();
    let keyboard = world.resource::<ButtonInput<KeyCode>>();
    let reference = keyboard.just_pressed(KeyCode::F1)
        && world
            .get_resource::<crate::ui_theme::UiInputCapture>()
            .is_none_or(|c| !c.keyboard_focused());
    let toggle_developer = keyboard.just_pressed(KeyCode::F3)
        && world
            .get_resource::<crate::ui_theme::UiInputCapture>()
            .is_none_or(|c| !c.keyboard_focused());
    let escape = keyboard.just_pressed(KeyCode::Escape)
        && world
            .get_resource::<crate::ui_theme::UiInputCapture>()
            .is_none_or(|c| !c.keyboard_focused());
    let playable = world
        .get_resource::<crate::simulation::SimulationResource>()
        .is_some_and(|s| s.state().playable_encounter().is_some());
    let opponent = world
        .get_resource::<crate::simulation::SimulationResource>()
        .is_some_and(|s| s.state().opponent().is_some());
    let tray_available = world.contains_resource::<crate::command_tray::CommandTray>();
    let independent = actions
        .iter()
        .any(|action| matches!(action, HudAction::Details(HudDetails::Assignment)));
    let review = crate::personnel_ui::review_visible(world);
    let (consume_escape, next_detail, toggle_supply, locate) = {
        let mut hud = world.resource_mut::<HudLayout>();
        let mut next_detail = false;
        let mut toggle_supply = false;
        let mut locate = false;
        if reference {
            hud.toggle_reference(review);
        }
        if toggle_developer {
            if hud.draft {
                hud.feedback =
                    "Confirm or cancel the current draft before opening Developer.".into();
            } else if hud.details == HudDetails::Developer {
                hud.close_developer();
            } else {
                hud.open_developer();
            }
        }
        let consume_escape =
            escape && (hud.mission_peek || hud.menu_open && !hud.draft || hud.reference_open());
        if consume_escape && hud.mission_peek {
            hud.mission_peek = false;
        } else if consume_escape && !hud.menu_open {
            hud.toggle_reference(false);
        } else if consume_escape {
            hud.menu_open = false;
        }
        for action in actions {
            let mission_action =
                playable && matches!(action, HudAction::Mission | HudAction::LocateObjective);
            if hud.draft
                && !mission_action
                && !matches!(action, HudAction::Details(d) if d == hud.details)
            {
                hud.feedback =
                    "Confirm or cancel the current draft before changing the layout.".into();
                continue;
            }
            hud.feedback.clear();
            match action {
                HudAction::Reference => hud.toggle_reference(review),
                HudAction::CloseDetails if hud.reference_open() => hud.toggle_reference(false),
                HudAction::Dock => {
                    hud.dock_open = !hud.dock_open;
                    hud.preference_revision = hud.preference_revision.wrapping_add(1);
                }
                HudAction::CloseDetails => {
                    if hud.browser_pane
                        || !hud.browser_open
                        || (hud.details == HudDetails::Selection
                            && !hud.visible(HudPanel::Inspector))
                    {
                        hud.dock_open = false;
                    } else {
                        hud.browser_pane = true;
                    }
                }
                HudAction::Browser => {
                    hud.browser_open = true;
                    hud.browser_pane = true;
                    hud.dock_open = true;
                }
                HudAction::Details(HudDetails::Assignment) if tray_available => {
                    hud.menu_open = false;
                    if hud.details == HudDetails::Assignment {
                        hud.browser_pane = true;
                    }
                }
                HudAction::Details(d) => {
                    hud.open_details(d);
                    hud.menu_open = false;
                }
                HudAction::Mission if playable && hud.draft => hud.mission_peek = !hud.mission_peek,
                HudAction::Mission if playable || opponent => hud.open_details(HudDetails::Mission),
                HudAction::Mission => hud.open_details(HudDetails::Objective),
                HudAction::LocateObjective => locate = playable && hud.visible(HudPanel::Encounter),
                HudAction::Menu => hud.menu_open = !hud.menu_open,
                HudAction::Restore => {
                    hud.dock_width = 380.;
                    hud.dock_open = true;
                    hud.browser_pane = true;
                    hud.browser_open = true;
                    hud.details = HudDetails::Selection;
                    hud.developer_return = None;
                    hud.menu_open = false;
                    hud.preference_revision = hud.preference_revision.wrapping_add(1);
                }
                HudAction::Developer(tab) => hud.developer_tab = tab,
                HudAction::NextOffensiveDetail => next_detail = true,
                HudAction::Supply => toggle_supply = !toggle_supply,
            }
        }
        (consume_escape, next_detail, toggle_supply, locate)
    };
    if independent && tray_available && !world.resource::<HudLayout>().draft {
        crate::command_tray::toggle(world, None);
    } else if independent && world.resource::<HudLayout>().details() == HudDetails::Assignment {
        crate::personnel_ui::open_independent(world);
    }
    if locate {
        crate::playable_encounter::locate_objective(world);
    }
    if toggle_supply
        && world
            .get_resource::<crate::simulation::SimulationResource>()
            .is_some_and(|simulation| simulation.state().supply_config().is_some())
        && let Some(mut view) = world.get_resource_mut::<crate::supply_view::SupplyView>()
    {
        view.enabled = !view.enabled;
    }
    if next_detail
        && let Some(mut tool) = world.get_resource_mut::<crate::offensive::OffensiveTool>()
        && tool.selected.is_some()
    {
        crate::toolbar::next_operational_detail(&mut tool);
    }
    if consume_escape {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear_just_pressed(KeyCode::Escape);
    }
}
pub(crate) fn add_restore_button(world: &mut World, root: Entity, theme: &OperationalUiTheme) {
    for (title, action) in [
        (
            "Relocate formation",
            HudAction::Details(HudDetails::Relocation),
        ),
        (
            "Defensive orders",
            HudAction::Details(HudDetails::Defensive),
        ),
        (
            "Developer  ·  F3",
            HudAction::Details(HudDetails::Developer),
        ),
        ("Restore layout", HudAction::Restore),
    ] {
        let button = world
            .spawn((
                Button,
                action,
                crate::ui_theme::UiButtonEnabled(true),
                crate::ui_theme::UiPointerSurface,
                Node {
                    width: percent(100),
                    height: px(32),
                    flex_shrink: 0.,
                    padding: UiRect::all(px(6)),
                    ..default()
                },
                BackgroundColor(theme.button_normal),
            ))
            .id();
        let label = world
            .spawn((
                Text::new(title),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(theme.text),
            ))
            .id();
        world.entity_mut(button).add_child(label);
        world.entity_mut(root).add_child(button);
    }
}

fn navigation_faces(
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    mut buttons: Query<
        (
            &HudAction,
            &Interaction,
            &mut BackgroundColor,
            Option<&crate::ui_theme::UiButtonEnabled>,
        ),
        Without<StrategicControl>,
    >,
) {
    for (a, i, mut bg, enabled) in &mut buttons {
        let selected = match a {
            HudAction::Reference => hud.reference_open(),
            HudAction::Dock => hud.dock_open,
            HudAction::Details(d) => !hud.browser_pane && *d == hud.details,
            HudAction::Browser => hud.browser_pane,
            HudAction::Menu => hud.menu_open,
            HudAction::Developer(d) => *d == hud.developer_tab,
            _ => false,
        };
        bg.set_if_neq(BackgroundColor(theme.button_color(
            *i,
            enabled.is_none_or(|e| e.0),
            selected,
        )));
    }
}

fn update_text(world: &mut World) {
    let supply_available = world
        .get_resource::<crate::simulation::SimulationResource>()
        .is_some_and(|simulation| simulation.state().supply_config().is_some());
    let supply_enabled = world
        .get_resource::<crate::supply_view::SupplyView>()
        .is_some_and(|view| view.enabled);
    let supply_label = if !supply_available {
        "Supply: n/a"
    } else if supply_enabled {
        "Supply overlay · on"
    } else {
        "Supply overlay · off"
    };
    for (control, mut enabled) in world
        .query::<(&TopControl, &mut crate::ui_theme::UiButtonEnabled)>()
        .iter_mut(world)
    {
        if matches!(control, TopControl::Supply) && enabled.0 != supply_available {
            enabled.0 = supply_available;
        }
    }
    for mut text in world
        .query_filtered::<&mut Text, With<SupplyButtonText>>()
        .iter_mut(world)
    {
        if text.0 != supply_label {
            text.0 = supply_label.into();
        }
    }
    world.init_resource::<HudFeedbackCache>();
    let width = world
        .resource::<HudLayout>()
        .rect(HudPanel::Feedback)
        .map_or(0., |rect| rect.width());
    let feedback = world.resource_scope(|world, mut cache: Mut<HudFeedbackCache>| {
        let context = world.get_resource::<crate::selection::ContextualOrderFeedback>();
        let receipt = context.filter(|f| !f.receipt_detail().is_empty());
        let revision = receipt.map(|f| f.revision());
        if cache.receipt_revision != revision && receipt.is_some() {
            // A fresh admission can have the same text as an earlier one while paused.
            cache.sources[4].clear();
        }
        cache.receipt_revision = revision;
        let sources = [
            world.resource::<HudLayout>().feedback.as_str(),
            world
                .get_resource::<crate::frontline_objective::ObjectiveTool>()
                .and_then(|f| f.player_feedback())
                .unwrap_or(""),
            world
                .get_resource::<crate::defensive::DefensivePanel>()
                .and_then(|f| f.player_feedback())
                .unwrap_or(""),
            world
                .get_resource::<crate::relocation::RelocationUi>()
                .map_or("", |f| f.feedback.as_str()),
            context.map_or("", |f| f.message()),
        ];
        let warning = world
            .get_resource::<HudWarnings>()
            .map_or("", |w| w.message.as_str());
        let mut lines = cache.lines(sources, warning, width);
        if cache.latest == Some(4) && warning.is_empty() {
            lines[1] = feedback_line(
                receipt.map_or("", |f| f.receipt_detail()),
                feedback_budget(width),
            );
        }
        lines
    });
    let encounter = world.resource::<HudLayout>().visible(HudPanel::Encounter);
    let ownership = world
        .resource::<HudLayout>()
        .visible(HudPanel::OwnershipDiagnostics);
    let terrain = world.resource::<HudLayout>().visible(HudPanel::Terrain);
    let detail_enabled = ownership
        && world
            .get_resource::<crate::offensive::OffensiveTool>()
            .is_some_and(|t| t.selected.is_some());
    for (mut node, mut enabled) in world.query_filtered::<(&mut Node, &mut crate::ui_theme::UiButtonEnabled), With<DeveloperDetailButton>>().iter_mut(world) {
        let display = if detail_enabled { Display::Flex } else { Display::None };
        if node.display != display { node.display = display; }
        if enabled.0 != detail_enabled { enabled.0 = detail_enabled; }
    }
    for (row, mut text) in world
        .query_filtered::<(&FeedbackRow, &mut Text), With<FeedbackText>>()
        .iter_mut(world)
    {
        if text.0 != feedback[row.0] {
            text.0.clone_from(&feedback[row.0]);
        }
    }
    let playable = world
        .get_resource::<crate::simulation::SimulationResource>()
        .and_then(|s| s.state().playable_encounter().map(|e| (s, e)));
    let locate_available = encounter && playable.is_some();
    let mission_stamp = playable.filter(|_| encounter).map(|(sim, e)| MissionStamp {
        tick: sim.clock().elapsed(),
        paused: world
            .get_resource::<crate::clock::ClockControl>()
            .is_none_or(|c| c.is_paused()),
        holding: e.hold_started_at.is_some(),
        progress: e.hold_progress,
        outcome: e.outcome,
        control: sim.state().control_at(e.rules.objective),
        combat: sim.state().active_combat_at(e.rules.objective),
    });
    let installed = world.get_resource::<crate::simulation::SimulationResource>();
    let opponent = installed.and_then(|s| s.state().opponent());
    let opponent_stamp = installed
        .filter(|_| encounter)
        .and_then(|s| opponent.map(|p| (p.country, p.reviews, s.clock().elapsed().value())));
    let status_label = playable.map_or_else(
        || opponent.map_or_else(|| "Objectives / status".to_owned(), opponent::caption),
        |(s, e)| match e.outcome {
            Some(ech_sim::EncounterOutcome::AttackerVictory { .. }) => "Mission | DEFEAT".into(),
            Some(ech_sim::EncounterOutcome::DefenderVictory { .. }) => "Mission | VICTORY".into(),
            None => {
                let name = world
                    .get_resource::<crate::session::V3PlayablePresentation>()
                    .and_then(|cache| cache.0.as_ref())
                    .map_or("Mission", |binding| binding.name.as_str());
                format!(
                    "{} | {} left",
                    name,
                    crate::session::simulation_duration(
                        e.rules
                            .deadline_ticks
                            .saturating_sub(s.clock().elapsed().value())
                    )
                )
            }
        },
    );
    for (mut node, mut enabled) in world.query_filtered::<(&mut Node, &mut crate::ui_theme::UiButtonEnabled), With<LocateMissionObjective>>().iter_mut(world) {
        let display = if locate_available { Display::Flex } else { Display::None };
        if node.display != display { node.display = display; }
        if enabled.0 != locate_available { enabled.0 = locate_available; }
    }
    for mut text in world
        .query_filtered::<&mut Text, With<ObjectiveButtonText>>()
        .iter_mut(world)
    {
        if text.0 != status_label {
            text.0.clone_from(&status_label);
        }
    }
    let cache = world.resource::<HudTextCache>();
    if encounter
        && ((mission_stamp.is_none() && opponent_stamp.is_none())
            || cache.mission != mission_stamp
            || cache.opponent != opponent_stamp)
    {
        let label = crate::session::hud_objective_status(world);
        for mut text in world
            .query_filtered::<&mut Text, With<ObjectiveStatus>>()
            .iter_mut(world)
        {
            if text.0 != label {
                text.0.clone_from(&label);
            }
        }
        let mut cache = world.resource_mut::<HudTextCache>();
        cache.mission = mission_stamp;
        cache.opponent = opponent_stamp;
    }
    if terrain {
        let coordinate = world
            .get_resource::<crate::selection::MapSelection>()
            .and_then(|s| s.selected());
        let label = coordinate.map_or_else(
            || "Select a map hex to inspect terrain.".to_owned(),
            |c| {
                let detail = world
                    .get_resource::<crate::session::ImportedTerrain>()
                    .and_then(|i| i.0.as_ref())
                    .and_then(|data| data.cells.get(&c))
                    .map(|cell| {
                        format!(
                            "{}\nElevation {:.0} m | relief {} m",
                            cell.terrain_label(),
                            cell.mean_elevation_m(),
                            cell.relief_m
                        )
                    })
                    .unwrap_or_else(|| {
                        world
                            .get_resource::<crate::simulation::SimulationResource>()
                            .and_then(|s| s.tile(c))
                            .map_or_else(
                                || "Terrain unavailable".into(),
                                |tile| {
                                    format!(
                                        "{:?} | elevation {:?}",
                                        tile.terrain(),
                                        tile.elevation()
                                    )
                                },
                            )
                    });
                format!(
                    "Selected terrain\nMicro hex ({}, {})\n{}{}\nNorth is up at initial rotation.",
                    c.q(),
                    c.r(),
                    detail,
                    world
                        .get_resource::<crate::session::V3PlayablePresentation>()
                        .and_then(|cache| cache.0.as_ref())
                        .filter(|binding| binding.target == c)
                        .map_or_else(String::new, |binding| format!(
                            "\n{} [{}] | global {}\nScenario target: this one cell.",
                            binding.name, binding.place_id, binding.target_global_id,
                        )),
                )
            },
        );
        for mut text in world
            .query_filtered::<&mut Text, With<TerrainText>>()
            .iter_mut(world)
        {
            if text.0 != label {
                text.0.clone_from(&label);
            }
        }
    }
    if ownership {
        let simulation = world.get_resource::<crate::simulation::SimulationResource>();
        let unit = world
            .get_resource::<crate::selection::MapSelection>()
            .and_then(|s| s.selected_unit());
        let formation = world
            .get_resource::<crate::operational_ui::FormationSelection>()
            .and_then(|s| s.selected());
        let revisions = simulation.map_or([0; 8], |s| {
            let state = s.state();
            [
                state.unit_state_revision(),
                state.occupancy_revision(),
                state.oob_structure_revision(),
                state.operational_membership_revision(),
                state.control_revision(),
                state.clock().elapsed().value(),
                state.front_line_revision(),
                state.offensive_plan_revision(),
            ]
        });
        let sectors = world.get_resource::<crate::frontline::army_sectors::ArmySectorOverlay>();
        let sector_revision = sectors.map_or(0, |s| s.rebuilds);
        let defence_text = world
            .get_resource::<crate::defensive::DefensivePanel>()
            .map_or("", |d| d.diagnostic_text());
        let offensive_text = world
            .get_resource::<crate::offensive::OffensiveTool>()
            .map_or("", |o| o.inspector.as_str());
        let line = world
            .get_resource::<crate::frontline::FrontLineToolState>()
            .and_then(|f| f.selected_order());
        if world
            .resource::<HudTextCache>()
            .ownership
            .as_ref()
            .is_some_and(|stamp| {
                stamp.unit == unit
                    && stamp.formation == formation
                    && stamp.line == line
                    && stamp.revisions == revisions
                    && stamp.sector_revision == sector_revision
                    && stamp.defence == defence_text
                    && stamp.offensive == offensive_text
            })
        {
            return;
        }
        let defence_text = defence_text.to_owned();
        let offensive_text = offensive_text.to_owned();
        let mut label = simulation.map_or_else(String::new, |s| {
            crate::operational_ui::developer_inspector_text(s.state(), unit, formation)
        });
        label.push_str("\n\n");
        label.push_str(&crate::operational_ui::developer_frontline_text(world));
        if let Some(sectors) = world
            .get_resource::<crate::frontline::army_sectors::ArmySectorOverlay>()
            .filter(|s| !s.legend.is_empty())
        {
            label.push_str("\n\n");
            label.push_str(&sectors.legend);
        }
        if let Some(offensive) = world.get_resource::<crate::offensive::OffensiveTool>() {
            label.push_str("\n\nOFFENSIVE OBSERVATIONS\n");
            label.push_str(&offensive.inspector);
        }
        if let Some(defence) = world.get_resource::<crate::defensive::DefensivePanel>() {
            label.push_str("\n\nDEFENCE OBSERVATIONS\n");
            label.push_str(defence.diagnostic_text());
        }
        world.resource_mut::<HudTextCache>().ownership = Some(OwnershipStamp {
            unit,
            formation,
            line,
            revisions,
            sector_revision,
            defence: defence_text,
            offensive: offensive_text,
        });
        for mut text in world
            .query_filtered::<&mut Text, With<OwnershipText>>()
            .iter_mut(world)
        {
            if text.0 != label {
                text.0.clone_from(&label);
            }
        }
    }
}
fn scroll_panels(
    group: Option<Res<crate::battle_groups::BattleGroupUi>>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    hud: Res<HudLayout>,
    mut roots: Query<(&HudPanel, &ComputedNode, &mut ScrollPosition)>,
) {
    if scroll.delta.y == 0.
        || group
            .as_deref()
            .is_some_and(crate::battle_groups::BattleGroupUi::blocks_simulation)
    {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = UiScaleContext::from_window(window, scale.0);
    let Some(cursor) = ui.cursor_to_ui(window.cursor_position()) else {
        return;
    };
    for (panel, node, mut position) in &mut roots {
        if *panel != HudPanel::Menu && hud.rect(HudPanel::Menu).is_some_and(|r| r.contains(cursor))
        {
            continue;
        }
        if hud.rect(*panel).is_some_and(|r| {
            r.contains(cursor)
                && *panel != HudPanel::Inspector
                && (!matches!(panel, HudPanel::Oob | HudPanel::Battle) || r.height() < 300.)
        }) {
            let max =
                ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.);
            position.y = (position.y - scroll.delta.y * 28.).clamp(0., max);
        }
    }
}
fn bounded_preferences(file: std::fs::File) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(1024);
    file.take(1025).read_to_end(&mut bytes)?;
    Ok(bytes)
}
#[derive(Resource, Default)]
struct HudWarnings {
    stamp: Option<(ech_sim::FrontLineOrderId, u64, Option<u64>, Option<u64>)>,
    message: String,
}
fn update_warnings(world: &mut World) {
    let Some(simulation) = world.get_resource::<crate::simulation::SimulationResource>() else {
        return;
    };
    let state = simulation.state();
    let line = world
        .get_resource::<crate::frontline::FrontLineToolState>()
        .and_then(|f| f.selected_order())
        .or_else(|| {
            world
                .get_resource::<crate::operational_ui::FormationSelection>()
                .and_then(|f| f.selected())
                .and_then(|id| {
                    state
                        .front_line_order_for_formation(id)
                        .map(ech_sim::FrontLineOrder::id)
                })
        });
    let line = line.filter(|id| {
        state
            .front_line_order(*id)
            .is_some_and(|order| simulation.can_command_faction(order.owning_faction()))
    });
    let stamp = line.map(|id| {
        (
            id,
            state.front_line_revision(),
            state.front_line_projection_revision(id),
            state.front_line_effective_generation(id),
        )
    });
    if world
        .get_resource::<HudWarnings>()
        .is_some_and(|w| w.stamp == stamp)
    {
        return;
    }
    let message = line.map_or_else(String::new, |id| {
        match state.committed_effective_front_line_result(id) {
            None => "Frontline pending reconciliation. Open Inspect or Orders for details.".into(),
            Some(ech_sim::EffectiveFrontLineResult::Unresolved { reason, .. }) => format!(
                "UNRESOLVED frontline: {}. Open Inspect or Orders.",
                crate::frontline::unresolved_reason_text(*reason)
            ),
            Some(ech_sim::EffectiveFrontLineResult::Resolved { .. }) => String::new(),
        }
    });
    if world.contains_resource::<HudWarnings>() {
        let mut warnings = world.resource_mut::<HudWarnings>();
        warnings.stamp = stamp;
        warnings.message = message;
    }
}
fn preference_path() -> PathBuf {
    std::env::var_os("ECH_HUD_PREFS_DIRECTORY")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("Project Echelon")
        })
        .join("hud-layout-v1.txt")
}
#[derive(Default, Resource)]
struct PreferenceWriter {
    revision: u64,
    job: Option<Mutex<mpsc::Receiver<Result<(), String>>>>,
}
fn write_preferences(hud: Res<HudLayout>, mut writer: ResMut<PreferenceWriter>) {
    if let Some(job) = &writer.job {
        match job
            .lock()
            .map_err(|_| mpsc::TryRecvError::Disconnected)
            .and_then(|j| j.try_recv())
        {
            Ok(Err(e)) => {
                eprintln!("Project Echelon HUD preferences: {e}");
                writer.job = None;
            }
            Ok(Ok(())) | Err(mpsc::TryRecvError::Disconnected) => writer.job = None,
            Err(mpsc::TryRecvError::Empty) => return,
        }
    }
    if writer.revision == hud.preference_revision {
        return;
    }
    writer.revision = hud.preference_revision;
    let data = format!(
        "ech-hud-1 {} {}\n",
        hud.dock_width,
        if hud.dock_open { "open" } else { "closed" }
    );
    let path = preference_path();
    let (sender, receiver) = mpsc::channel();
    writer.job = Some(Mutex::new(receiver));
    std::thread::spawn(move || {
        let result = (|| {
            let parent = path
                .parent()
                .ok_or_else(|| "Missing preference directory".to_owned())?;
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            let temp = path.with_extension(format!("{}.tmp", std::process::id()));
            std::fs::write(&temp, data).map_err(|e| e.to_string())?;
            std::fs::rename(temp, path).map_err(|e| e.to_string())
        })();
        let _ = sender.send(result);
    });
}
