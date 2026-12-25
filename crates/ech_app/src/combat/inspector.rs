//! Client-local, retained battle inspection. A CombatId is exactly one target
//! engagement; no UI grouping, paging or selection participates in simulation.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use bevy::{ecs::system::SystemParam, input::mouse::AccumulatedMouseScroll};

use super::*;

const TITLE_HEIGHT: f32 = 38.0;
const ROW_HEIGHT: f32 = 58.0;
const ROW_TOP: f32 = 170.0;
const MAX_ROWS: usize = 9;
const HUD_BOTTOM: f32 = 184.0;

#[derive(Default, Resource)]
pub(super) struct BattleInspectorCache {
    key: Option<CombatDetailCacheKey>,
    view: Option<CombatDetailView>,
    rows: [Vec<BattleRow>; 2],
    rendered: Option<RenderStamp>,
    elapsed: Option<ech_sim::SimTick>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct RenderStamp {
    page: usize,
    rows: usize,
    pinned: bool,
    shown: bool,
    browse_side: usize,
    compact: bool,
    narrow: bool,
    timeline: bool,
}

#[derive(Clone)]
struct BattleRow {
    label: String,
    activity: String,
    icon: &'static str,
    strength: Option<(u16, u16)>,
    organisation: Option<(u16, u16)>,
    kind: BattleRowKind,
    action: BattleAction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BattleRowKind {
    Section,
    Formation,
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BattleAction {
    None,
    Close,
    Pin,
    Centre,
    SelectSide(usize),
    BrowseSide(usize),
    Unit(UnitId),
    Formation(ech_sim::FormationId),
    Previous,
    Next,
}

#[derive(Clone, Copy, Component)]
pub(super) enum BattleWidget {
    Root,
    Body,
    Title,
    Summary,
    Side(usize),
    SideMeter(usize, bool),
    Timeline,
    Row(usize, usize),
    RowIcon(usize, usize),
    RowName(usize, usize),
    RowActivity(usize, usize),
    RowBarTrack(usize, usize, bool),
    RowBarFill(usize, usize, bool),
    RowBarValue(usize, usize, bool),
    Footer,
    Button(BattleAction),
    Tooltip,
}

type BattleWidgetQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static BattleWidget,
        &'static mut Node,
        &'static mut Visibility,
        &'static mut BackgroundColor,
        Option<&'static mut Text>,
        Option<&'static mut crate::ui_theme::UiButtonEnabled>,
        Option<&'static Interaction>,
    ),
>;

#[derive(Clone, Copy)]
struct BattleRect {
    min: Vec2,
    size: Vec2,
}

impl BattleRect {
    fn contains(self, cursor: Vec2) -> bool {
        cursor.cmpge(self.min).all() && cursor.cmple(self.min + self.size).all()
    }
}

fn panel_rect(panel: &CombatPanelState, ui: crate::ui_theme::UiScaleContext) -> BattleRect {
    if let Some(rect) = panel.hud_bounds {
        return BattleRect {
            min: rect.min,
            size: rect.size(),
        };
    }
    let viewport = ui.logical_size();
    let top = DETAIL_PANEL_TOP.max(HUD_BOTTOM);
    let minimum_height = ROW_TOP + ROW_HEIGHT + 78.0;
    // The scenario controls are above every session panel. Reserve their band
    // before fitting the window, rather than pushing its title beneath them.
    // At the largest supported scale the battle footer takes precedence over
    // empty space above the bottom toolbar, keeping one complete row reachable.
    let bottom = (viewport.y - top - minimum_height).clamp(12.0, 100.0);
    let size = Vec2::new(
        DETAIL_PANEL_WIDTH.min((viewport.x - 24.0).max(240.0)),
        DETAIL_PANEL_HEIGHT.min((viewport.y - top - bottom).max(minimum_height)),
    );
    let minimum = Vec2::new(12.0, top);
    let maximum = (viewport - size - Vec2::new(12.0, bottom)).max(minimum);
    let preferred = panel
        .position
        .unwrap_or(Vec2::new(viewport.x - size.x - 12.0, top));
    BattleRect {
        min: preferred.clamp(minimum, maximum),
        size,
    }
}

pub(super) fn panel_contains(
    panel: &CombatPanelState,
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
) -> bool {
    panel.hud_visible != Some(false)
        && ui
            .cursor_to_ui(cursor)
            .is_some_and(|cursor| panel_rect(panel, ui).contains(cursor))
}

fn timeline_visible(rect: BattleRect) -> bool {
    rect.size.y >= 345.
}

fn roster_top(rect: BattleRect) -> f32 {
    let top = if compact(rect) { 164. } else { ROW_TOP };
    if timeline_visible(rect) {
        top + 30.
    } else {
        top
    }
}

fn visible_rows(rect: BattleRect) -> usize {
    let (row_top, footer) = (roster_top(rect), 78.);
    let height = if compact(rect) {
        rect.size.y.max(300.0)
    } else {
        rect.size.y
    };
    (((height - row_top - footer) / ROW_HEIGHT).floor() as usize).clamp(1, MAX_ROWS)
}

fn compact(rect: BattleRect) -> bool {
    rect.size.x < 600.0
}

fn row_slot(widget: BattleWidget) -> Option<(usize, usize)> {
    match widget {
        BattleWidget::Row(side, row)
        | BattleWidget::RowIcon(side, row)
        | BattleWidget::RowName(side, row)
        | BattleWidget::RowActivity(side, row)
        | BattleWidget::RowBarTrack(side, row, _)
        | BattleWidget::RowBarFill(side, row, _)
        | BattleWidget::RowBarValue(side, row, _) => Some((side, row)),
        _ => None,
    }
}

fn widget_rect(widget: BattleWidget, panel: BattleRect) -> BattleRect {
    let w = panel.size.x;
    let h = if compact(panel) {
        panel.size.y.max(300.0)
    } else {
        panel.size.y
    };
    let column = if compact(panel) {
        w - 24.0
    } else {
        (w - 30.0) * 0.5
    };
    let bar_width = (column - 52.0) * 0.5;
    let (x, y, width, height) = match widget {
        BattleWidget::Root => return panel,
        BattleWidget::Body => (0.0, 0.0, w, h),
        BattleWidget::Title => (
            0.0,
            0.0,
            if compact(panel) { w - 118.0 } else { w },
            TITLE_HEIGHT,
        ),
        BattleWidget::Summary => (12.0, 44.0, w - 24.0, 40.0),
        BattleWidget::Side(side) if compact(panel) => (
            12.0 + side as f32 * (w * 0.5 - 6.),
            114.0,
            w * 0.5 - 18.,
            46.0,
        ),
        BattleWidget::Side(side) => (12.0 + side as f32 * (column + 6.0), 90.0, column, 74.0),
        BattleWidget::SideMeter(side, organisation) => {
            let panel_width = if compact(panel) {
                w * 0.5 - 18.
            } else {
                column
            };
            let width = (panel_width - 14.) * 0.5;
            (
                16. + side as f32 * (panel_width + 6.) + if organisation { width + 6. } else { 0. },
                if compact(panel) { 152. } else { 157. },
                width,
                4.,
            )
        }
        BattleWidget::Timeline => (12., roster_top(panel) - 30., w - 24., 25.),
        BattleWidget::Row(side, row) => (
            12.0 + if compact(panel) {
                0.0
            } else {
                side as f32 * (column + 6.0)
            },
            roster_top(panel) + row as f32 * ROW_HEIGHT,
            column,
            ROW_HEIGHT - 3.0,
        ),
        // Retained structured children use coordinates local to their row.
        BattleWidget::RowIcon(..) => (4.0, 6.0, 32.0, 27.0),
        BattleWidget::RowName(..) => (40.0, 2.0, column - 46.0, 21.0),
        BattleWidget::RowActivity(..) => (40.0, 18.0, column - 46.0, 18.0),
        BattleWidget::RowBarTrack(_, _, organisation)
        | BattleWidget::RowBarFill(_, _, organisation) => (
            40.0 + if organisation { bar_width + 5.0 } else { 0.0 },
            49.0,
            bar_width,
            3.0,
        ),
        BattleWidget::RowBarValue(_, _, organisation) => (
            40.0 + if organisation { bar_width + 5.0 } else { 0.0 },
            34.0,
            bar_width,
            16.0,
        ),
        BattleWidget::Footer => (12.0, h - 76.0, w - 24.0, 38.0),
        BattleWidget::Button(action) => match action {
            BattleAction::Close => (w - 42.0, 4.0, 34.0, 30.0),
            BattleAction::Pin => (w - 112.0, 4.0, 64.0, 30.0),
            BattleAction::BrowseSide(side) => (
                12.0 + side as f32 * (w * 0.5 - 6.0),
                86.0,
                w * 0.5 - 18.0,
                26.0,
            ),
            BattleAction::Centre if compact(panel) => (12.0, h - 34.0, 64.0, 26.0),
            BattleAction::SelectSide(_) if compact(panel) => (82.0, h - 34.0, w - 228.0, 26.0),
            BattleAction::Centre => (12.0, h - 34.0, 76.0, 26.0),
            BattleAction::SelectSide(side) => (94.0 + side as f32 * 94.0, h - 34.0, 88.0, 26.0),
            BattleAction::Previous => (w - 134.0, h - 34.0, 56.0, 26.0),
            BattleAction::Next => (w - 72.0, h - 34.0, 60.0, 26.0),
            _ => (0.0, 0.0, 0.0, 0.0),
        },
        BattleWidget::Tooltip => (0.0, 0.0, 460.0, 168.0),
    };
    BattleRect {
        min: Vec2::new(x, y),
        size: Vec2::new(width, height),
    }
}

fn text_widget(widget: BattleWidget, theme: &crate::ui_theme::OperationalUiTheme) -> impl Bundle {
    let font_size = match widget {
        BattleWidget::Title => 17.0,
        BattleWidget::RowBarValue(..) | BattleWidget::RowActivity(..) => 11.5,
        BattleWidget::Footer | BattleWidget::Side(_) | BattleWidget::Timeline => 12.0,
        _ => 13.0,
    };
    (
        Text::new(""),
        if matches!(widget, BattleWidget::Button(..)) {
            TextLayout::no_wrap()
        } else {
            TextLayout::default()
        },
        crate::ui_theme::widgets::label(
            font_size,
            if matches!(
                widget,
                BattleWidget::Title | BattleWidget::RowName(..) | BattleWidget::Button(_)
            ) {
                620
            } else {
                480
            },
        ),
        TextColor(match widget {
            BattleWidget::Title | BattleWidget::Timeline | BattleWidget::RowIcon(..) => {
                theme.accent
            }
            BattleWidget::RowActivity(..) | BattleWidget::Footer => theme.secondary,
            _ => theme.text,
        }),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(
                px(4.0),
                px(if matches!(widget, BattleWidget::RowBarValue(..)) {
                    0.0
                } else {
                    2.0
                }),
            ),
            border_radius: BorderRadius::all(px(theme.corner)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(Color::NONE),
        widget,
    )
}
pub(super) fn setup_battle_inspector(
    mut commands: Commands,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
) {
    commands
        .spawn((
            Name::new("Battle inspector - retained native window"),
            Node {
                position_type: PositionType::Absolute,
                border: UiRect::all(px(1.0)),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(theme.panel_background),
            theme.panel_border(),
            GlobalZIndex(85),
            Visibility::Hidden,
            crate::ui_theme::UiPointerSurface,
            crate::ui_theme::UiKeyboardSurface,
            bevy::ui::FocusPolicy::Block,
            BattleWidget::Root,
            crate::hud::HudPanel::Battle,
            ScrollPosition::default(),
        ))
        .with_children(|root| {
            root.spawn((
                BattleWidget::Body,
                Node {
                    position_type: PositionType::Relative,
                    flex_shrink: 0.0,
                    ..default()
                },
                Visibility::Inherited,
                BackgroundColor(Color::NONE),
            ))
            .with_children(|parent| {
                for widget in [
                    BattleWidget::Title,
                    BattleWidget::Summary,
                    BattleWidget::Side(0),
                    BattleWidget::Side(1),
                    BattleWidget::Timeline,
                    BattleWidget::Footer,
                ] {
                    parent.spawn(text_widget(widget, &theme));
                }
                for side in 0..2 {
                    for org in [false, true] {
                        parent.spawn((
                            BattleWidget::SideMeter(side, org),
                            Node {
                                position_type: PositionType::Absolute,
                                ..default()
                            },
                            Visibility::Inherited,
                            BackgroundColor(Color::NONE),
                        ));
                    }
                    for row in 0..MAX_ROWS {
                        parent
                            .spawn((
                                Button,
                                crate::ui_theme::UiButtonEnabled(false),
                                Node {
                                    position_type: PositionType::Absolute,
                                    border: UiRect::left(px(2.0)),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                BackgroundColor(theme.button_normal),
                                theme.panel_border(),
                                BattleWidget::Row(side, row),
                            ))
                            .with_children(|parent| {
                                for widget in [
                                    BattleWidget::RowIcon(side, row),
                                    BattleWidget::RowName(side, row),
                                    BattleWidget::RowActivity(side, row),
                                ] {
                                    parent.spawn(text_widget(widget, &theme));
                                }
                                for organisation in [false, true] {
                                    for widget in [
                                        BattleWidget::RowBarTrack(side, row, organisation),
                                        BattleWidget::RowBarFill(side, row, organisation),
                                    ] {
                                        parent.spawn((
                                            Node {
                                                position_type: PositionType::Absolute,
                                                ..default()
                                            },
                                            BackgroundColor(Color::NONE),
                                            widget,
                                        ));
                                    }
                                    parent.spawn(text_widget(
                                        BattleWidget::RowBarValue(side, row, organisation),
                                        &theme,
                                    ));
                                }
                            });
                    }
                }
                for action in [
                    BattleAction::Close,
                    BattleAction::Pin,
                    BattleAction::Centre,
                    BattleAction::SelectSide(0),
                    BattleAction::SelectSide(1),
                    BattleAction::BrowseSide(0),
                    BattleAction::BrowseSide(1),
                    BattleAction::Previous,
                    BattleAction::Next,
                ] {
                    parent.spawn((
                        text_widget(BattleWidget::Button(action), &theme),
                        Button,
                        crate::ui_theme::UiButtonEnabled(true),
                        theme.panel_border(),
                    ));
                }
            });
        });
    commands.spawn((
        text_widget(BattleWidget::Tooltip, &theme),
        Name::new("Battle detail tooltip"),
        bevy::ui::FocusPolicy::Pass,
        GlobalZIndex(90),
        Visibility::Hidden,
    ));
}
fn completion_reason_label(reason: ech_sim::CombatCompletionReason) -> &'static str {
    match reason {
        ech_sim::CombatCompletionReason::DefendersRetreated => "Defenders retreated",
        ech_sim::CombatCompletionReason::DefendersDefeated => "Defenders defeated",
        ech_sim::CombatCompletionReason::AttackersLostCombatCapability => {
            "Attackers lost combat capability"
        }
        ech_sim::CombatCompletionReason::AttackersCancelled => "Attackers cancelled",
        ech_sim::CombatCompletionReason::NoValidParticipants => "No valid participants",
        ech_sim::CombatCompletionReason::CombatBecameInvalid => "Engagement no longer valid",
    }
}

fn participant_activity(
    view: &CombatDetailView,
    participant: &CombatParticipantView,
) -> &'static str {
    match (view.status, participant.state, participant.side) {
        (CombatStatus::Completed, ParticipantState::Active, _) => "FINISHED",
        (CombatStatus::Completed, ParticipantState::Reserve, _) => "FINAL BATTLE RESERVE",
        (_, ParticipantState::Active, ParticipantSide::Attacker) => "ATTACKING",
        (_, ParticipantState::Active, ParticipantSide::Defender) => "DEFENDING",
        (_, ParticipantState::Reserve, _) => "BATTLE RESERVE",
        (_, ParticipantState::Routed, _) => "ROUTED",
        (_, ParticipantState::Defeated, _) => "DEFEATED",
        (_, ParticipantState::Withdrawn, _) => "WITHDRAWN",
        (_, ParticipantState::Invalid, _) => "UNAVAILABLE",
    }
}

fn participant_section(state: ParticipantState) -> usize {
    match state {
        ParticipantState::Active => 0,
        ParticipantState::Reserve => 1,
        _ => 2,
    }
}

fn side_rows(view: &CombatDetailView, side: ParticipantSide) -> Vec<BattleRow> {
    let mut rows = Vec::new();
    for (section, heading) in [
        if view.status == CombatStatus::Completed {
            "ENGAGED AT CLOSE"
        } else {
            "ENGAGED"
        },
        if view.status == CombatStatus::Completed {
            "BATTLE RESERVES AT CLOSE"
        } else {
            "BATTLE RESERVES"
        },
        "NO LONGER ENGAGED",
    ]
    .into_iter()
    .enumerate()
    {
        let members = view
            .participants
            .iter()
            .filter(|p| p.side == side && participant_section(p.state) == section)
            .collect::<Vec<_>>();
        if members.is_empty() {
            continue;
        }
        // The fixed side heading already identifies engaged units. Dedicated
        // separators are reserved for battle reserves and former participants,
        // keeping a Battalion visible on the first compact page.
        if section > 0 {
            rows.push(BattleRow {
                label: format!("{heading}  |  {}", members.len()),
                activity: if section == 1 {
                    "Assigned to this engagement only".to_owned()
                } else {
                    String::new()
                },
                icon: "",
                strength: None,
                organisation: None,
                action: BattleAction::None,
                kind: BattleRowKind::Section,
            });
        }
        let mut previous = None;
        for participant in members {
            let group = (
                participant.formation_id,
                participant.formation_label.as_str(),
            );
            if previous != Some(group) {
                rows.push(BattleRow {
                    label: participant.formation_label.clone(),
                    activity: "Select full current formation >".to_owned(),
                    icon: "",
                    strength: None,
                    organisation: None,
                    action: participant
                        .formation_id
                        .map_or(BattleAction::None, BattleAction::Formation),
                    kind: BattleRowKind::Formation,
                });
                previous = Some(group);
            }
            rows.push(BattleRow {
                label: format!(
                    "{}  {}",
                    crate::military::symbol(ech_sim::FormationKind::BattalionFormation),
                    participant.label
                ),
                activity: participant.river_label.as_ref().map_or_else(
                    || participant_activity(view, participant).to_owned(),
                    |river| format!("{} | {river}", participant_activity(view, participant)),
                ),
                icon: participant.type_symbol,
                strength: participant.strength.zip(participant.maximum_strength),
                organisation: participant
                    .organisation
                    .zip(participant.maximum_organisation),
                action: BattleAction::Unit(participant.unit_id),
                kind: BattleRowKind::Unit,
            });
        }
    }
    rows
}

fn row_value(item: &BattleRow, organisation: bool) -> Option<(u16, u16)> {
    if organisation {
        item.organisation
    } else {
        item.strength
    }
}

fn condition_fraction(value: Option<(u16, u16)>) -> Option<f32> {
    value.and_then(|(current, maximum)| {
        (maximum > 0).then(|| (f32::from(current) / f32::from(maximum)).clamp(0.0, 1.0))
    })
}

fn condition_text(value: Option<(u16, u16)>, organisation: bool) -> String {
    let label = if organisation { "ORG" } else { "STR" };
    value.filter(|(_, maximum)| *maximum > 0).map_or_else(
        || format!("{label} unknown"),
        |(current, maximum)| format!("{label} {current}/{maximum}"),
    )
}

fn side_label(view: &CombatDetailView, side: usize) -> String {
    let (label, faction, visible, active, reserves, strength, organisation) = if side == 0 {
        (
            "ATTACKERS",
            view.attacking_faction,
            view.attackers_visible,
            view.active_attackers,
            view.reserve_attackers,
            view.attacker_strength,
            view.attacker_organisation,
        )
    } else {
        (
            "DEFENDERS",
            view.defending_faction,
            view.defenders_visible,
            view.active_defenders,
            view.reserve_defenders,
            view.defender_strength,
            view.defender_organisation,
        )
    };
    if !visible {
        return format!("{label}\nInformation unavailable");
    }
    let condition = |value: Option<u32>| {
        value.map_or_else(|| "unknown".to_owned(), |value| format!("{}%", value / 100))
    };
    format!(
        "{label} | {faction:?}\n{} {active} | Battle reserve {reserves}\nSTR {} | ORG {}\nCurrent engaged + battle reserve condition",
        if view.status == CombatStatus::Completed {
            "At close: active"
        } else {
            "Engaged"
        },
        condition(strength),
        condition(organisation),
    )
}

fn selectable_unit(
    simulation: &SimulationResource,
    policy: CombatVisibilityPolicy,
    id: UnitId,
) -> bool {
    simulation
        .unit(id)
        .is_some_and(|unit| unit.is_on_map() && policy.permits(unit.faction()))
}

fn selectable_formation(
    simulation: &SimulationResource,
    policy: CombatVisibilityPolicy,
    id: ech_sim::FormationId,
) -> bool {
    simulation
        .state()
        .oob()
        .formation(id)
        .is_some_and(|formation| policy.permits(formation.faction()))
}
fn page_count(
    cache: &BattleInspectorCache,
    rows: usize,
    panel: &CombatPanelState,
    rect: BattleRect,
) -> usize {
    if compact(rect)
        && let Some(side) = cache.rows.get(panel.browse_side)
    {
        return side.len().div_ceil(rows).max(1);
    }
    cache
        .rows
        .iter()
        .map(|side| side.len().div_ceil(rows))
        .max()
        .unwrap_or(1)
        .max(1)
}

#[derive(SystemParam)]
pub(super) struct BattleSelection<'w> {
    units: ResMut<'w, MapSelection>,
    formations: ResMut<'w, crate::operational_ui::FormationSelection>,
    inspector: ResMut<'w, crate::operational_ui::InspectorState>,
    toolbar: ResMut<'w, crate::toolbar::ToolbarState>,
    camera: ResMut<'w, crate::camera::CameraFocusRequest>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn battle_window_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<bevy::ui::UiScale>,
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    overlay: Res<CombatOverlaySettings>,
    focus: Res<crate::ui_theme::UiInputCapture>,
    interactions: Query<
        (
            &BattleWidget,
            &Interaction,
            &crate::ui_theme::UiButtonEnabled,
        ),
        Changed<Interaction>,
    >,
    cache: Res<BattleInspectorCache>,
    mut panel: ResMut<CombatPanelState>,
    mut capture: ResMut<CombatPointerCapture>,
    mut selection: BattleSelection,
    mut hud: Option<ResMut<crate::hud::HudLayout>>,
    mut scroll_roots: Query<(&crate::hud::HudPanel, &mut ScrollPosition)>,
) {
    capture.panel_hovered = false;
    panel.hud_bounds = hud
        .as_deref()
        .and_then(|hud| hud.rect(crate::hud::HudPanel::Battle));
    panel.hud_visible = hud
        .as_deref()
        .map(|hud| hud.visible(crate::hud::HudPanel::Battle));
    panel.hud_scroll = scroll_roots
        .iter_mut()
        .find_map(|(role, mut scroll)| {
            if *role != crate::hud::HudPanel::Battle {
                return None;
            }
            if let Some(rect) = panel.hud_bounds {
                let value = scroll.y.clamp(0.0, (300.0 - rect.height()).max(0.0));
                if scroll.y != value {
                    scroll.y = value;
                }
            }
            Some(scroll.y)
        })
        .unwrap_or(0.0);
    if panel.hud_visible == Some(false) {
        panel.drag_offset = None;
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.0);
    let cursor = ui.cursor_to_ui(window.cursor_position());
    if !panel.visible || !overlay.enabled {
        return;
    }
    let rect = panel_rect(&panel, ui);
    let hovered = cursor.is_some_and(|cursor| rect.contains(cursor));
    capture.panel_hovered = hovered || panel.drag_offset.is_some();
    if let Some(offset) = panel.drag_offset.filter(|_| hud.is_none()) {
        if mouse.pressed(MouseButton::Left) {
            if let Some(cursor) = cursor {
                panel.position = Some(cursor - offset);
            }
        } else {
            panel.drag_offset = None;
        }
        return;
    }
    let rows = visible_rows(rect);
    let pages = page_count(&cache, rows, &panel, rect);
    let keyboard_action = (focus.keyboard_focused()
        && (keyboard.just_pressed(KeyCode::Enter) || keyboard.just_pressed(KeyCode::Space)))
    .then(|| {
        interactions
            .iter()
            .find_map(|(widget, interaction, enabled)| {
                if *interaction != Interaction::Pressed || !enabled.0 {
                    return None;
                }
                match *widget {
                    BattleWidget::Button(action) => Some(action),
                    BattleWidget::Row(side, row)
                        if row < rows && (!compact(rect) || side == panel.browse_side) =>
                    {
                        cache.rows[side]
                            .get(panel.page * rows + row)
                            .map(|row| row.action)
                    }
                    _ => None,
                }
            })
    })
    .flatten();
    if !hovered && keyboard_action.is_none() {
        return;
    }
    if hovered && scroll.delta.y != 0.0 && (!compact(rect) || rect.size.y >= 300.0) {
        panel.page = if scroll.delta.y < 0.0 {
            (panel.page + 1).min(pages - 1)
        } else {
            panel.page.saturating_sub(1)
        };
    }
    if !mouse.just_pressed(MouseButton::Left) && keyboard_action.is_none() {
        return;
    }
    let local = cursor.map_or(Vec2::splat(-1.0), |cursor| {
        cursor - rect.min + Vec2::Y * panel.hud_scroll
    });
    let actions = [
        BattleAction::Close,
        BattleAction::Pin,
        BattleAction::Centre,
        BattleAction::SelectSide(0),
        BattleAction::SelectSide(1),
        BattleAction::BrowseSide(0),
        BattleAction::BrowseSide(1),
        BattleAction::Previous,
        BattleAction::Next,
    ];
    let mut action = keyboard_action.or_else(|| {
        actions.into_iter().find(|&action| {
            (!matches!(action, BattleAction::BrowseSide(_)) || compact(rect))
                && (!compact(rect) || !matches!(action, BattleAction::SelectSide(side) if side != panel.browse_side))
                && widget_rect(BattleWidget::Button(action), rect).contains(local)
        })
    });
    if hud.is_none() && action.is_none() && local.y >= 0.0 && local.y < TITLE_HEIGHT {
        panel.drag_offset = Some(local);
        return;
    }
    if action.is_none() {
        for side in 0..2 {
            if compact(rect) && side != panel.browse_side {
                continue;
            }
            for row in 0..rows {
                if widget_rect(BattleWidget::Row(side, row), rect).contains(local) {
                    action = cache.rows[side]
                        .get(panel.page * rows + row)
                        .map(|row| row.action);
                }
            }
        }
    }
    // Cached rows never bypass current visibility or stable-ID existence checks.
    let current_view = cache.view.as_ref().filter(|view| {
        panel.selected() == Some(view.id)
            && simulation.state().combat(view.id).is_some_and(|combat| {
                policy.permits(combat.attacking_faction())
                    || policy.permits(combat.defending_faction())
            })
    });
    match action.unwrap_or(BattleAction::None) {
        BattleAction::Close => {
            panel.close();
            if let Some(hud) = hud.as_deref_mut() {
                if selection.units.selected_unit().is_some()
                    || selection.formations.selected().is_some()
                {
                    hud.open_details(crate::hud::HudDetails::Selection);
                } else {
                    hud.open_browser();
                }
            }
        }
        BattleAction::Pin => panel.toggle_pin(),
        BattleAction::Previous => panel.page = panel.page.saturating_sub(1),
        BattleAction::Next => panel.page = (panel.page + 1).min(pages - 1),
        BattleAction::BrowseSide(side) => {
            panel.browse_side = side.min(1);
            panel.page = 0;
        }
        BattleAction::Centre => {
            if let Some(view) = current_view
                && let Some(tile) = simulation.tile(view.target)
            {
                let center = micro_hex_center_xz(view.target);
                selection.camera.0 = Some(Vec3::new(
                    center.x,
                    elevation_to_world_height(tile.elevation()),
                    center.y,
                ));
                selection.units.set_selected(Some(view.target));
            }
        }
        BattleAction::Unit(id) => {
            if current_view.is_some()
                && selectable_unit(&simulation, *policy, id)
                && let Some(unit) = simulation.unit(id)
            {
                selection.units.select_unit(
                    id,
                    unit.faction(),
                    keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight),
                );
                selection.units.set_selected(Some(unit.position()));
                selection.formations.clear();
                selection.inspector.focus_unit();
                selection
                    .toolbar
                    .activate(crate::toolbar::ToolbarContext::UnitSelection);
            }
        }
        BattleAction::Formation(id) => {
            if current_view.is_none() || !selectable_formation(&simulation, *policy, id) {
                return;
            }
            selection.formations.select(id);
            crate::operational_ui::select_descendant_units(
                id,
                false,
                &simulation,
                &mut selection.units,
            );
            selection.inspector.focus_formation();
            selection
                .toolbar
                .activate(crate::toolbar::ToolbarContext::FormationSelection);
        }
        BattleAction::SelectSide(side) => {
            if let Some(view) = current_view {
                let ids = view
                    .participants
                    .iter()
                    .filter(|p| {
                        p.side as usize == side && selectable_unit(&simulation, *policy, p.unit_id)
                    })
                    .map(|p| p.unit_id)
                    .collect::<Vec<_>>();
                if !ids.is_empty() {
                    selection.units.select_units(&ids, &simulation, false);
                    selection.formations.clear();
                    selection.inspector.focus_unit();
                    selection
                        .toolbar
                        .activate(crate::toolbar::ToolbarContext::UnitSelection);
                }
            }
        }
        BattleAction::None => {}
    }
}

fn set_bounds(node: &mut Node, bounds: BattleRect) {
    for (property, value) in [
        (&mut node.left, px(bounds.min.x)),
        (&mut node.top, px(bounds.min.y)),
        (&mut node.width, px(bounds.size.x)),
        (&mut node.height, px(bounds.size.y)),
    ] {
        if *property != value {
            *property = value;
        }
    }
}

fn marker_tooltip_label(combat: &ActiveCombat, policy: CombatVisibilityPolicy) -> String {
    let count = |faction, value: usize| {
        if policy.permits(faction) {
            value.to_string()
        } else {
            "unknown".into()
        }
    };
    format!(
        "Battle at ({}, {})\n{} attackers  ·  {} defenders engaged\nClick to inspect",
        combat.target().q(),
        combat.target().r(),
        count(
            combat.attacking_faction(),
            combat.active_attackers().count()
        ),
        count(
            combat.defending_faction(),
            combat.active_defenders().count()
        )
    )
}

fn participant_tooltip(view: &CombatDetailView, id: UnitId) -> Option<String> {
    let p = view.participants.iter().find(|p| p.unit_id == id)?;
    Some(format!(
        "{}   /   {}\nOperational command   {}\nOrganic command   {}\n{} | {}\n{} | {}\nOrigin ({}, {}) | axis {} | Shift-click adds",
        p.label,
        p.type_symbol,
        p.formation_label,
        p.organic_formation_label,
        participant_activity(view, p),
        p.duty_label,
        condition_text(p.strength.zip(p.maximum_strength), false),
        condition_text(p.organisation.zip(p.maximum_organisation), true),
        p.origin.q(),
        p.origin.r(),
        p.axis.map_or("-", HexDirection::technical_label),
    ))
}

fn row_tooltip(
    cache: &BattleInspectorCache,
    panel: &CombatPanelState,
    rect: BattleRect,
    rows: usize,
    cursor: Option<Vec2>,
) -> Option<String> {
    let local = cursor? - rect.min;
    if widget_rect(BattleWidget::Summary, rect).contains(local)
        && let Some(view) = cache.view.as_ref()
        && let Some(ground) = &view.ground_support
    {
        return Some(format!(
            "{} · ({}, {})\n{}",
            view.terrain_label,
            view.target.q(),
            view.target.r(),
            ground.tooltip
        ));
    }
    for side in 0..2 {
        if compact(rect) && side != panel.browse_side {
            continue;
        }
        for row in 0..rows {
            if !widget_rect(BattleWidget::Row(side, row), rect).contains(local) {
                continue;
            }
            let item = cache.rows[side].get(panel.page * rows + row)?;
            return match item.action {
                BattleAction::Unit(id) => participant_tooltip(cache.view.as_ref()?, id),
                BattleAction::Formation(_) => Some(format!(
                    "{}\nSelect the whole current operational formation,\nincluding its members outside this battle.",
                    item.label
                )),
                _ => None,
            };
        }
    }
    None
}

fn battle_summary(view: &CombatDetailView, fallback: &str, compact: bool) -> String {
    let tag = if compact { "" } else { "Microhex " };
    let location = format!(
        "{}  |  {tag}({}, {})",
        view.terrain_label,
        view.target.q(),
        view.target.r()
    );
    if let Some(ground) = &view.ground_support {
        let first = view.artillery.as_deref().unwrap_or(&location);
        return format!("{first}\n{}", ground.summary);
    }
    let detail = view.artillery.as_deref().unwrap_or(fallback);
    format!("{location}\n{detail}")
}

fn widget_label(
    widget: BattleWidget,
    view: Option<&CombatDetailView>,
    selected: Option<CombatId>,
    item: Option<&BattleRow>,
    pinned: bool,
    page: usize,
    pages: usize,
) -> Option<String> {
    Some(match widget {
        BattleWidget::Title => format!("  BATTLE {}  |  {}", selected.map_or_else(|| "?".to_owned(), |id| id.to_string()), view.map_or("UNAVAILABLE", |view| if view.status == CombatStatus::Active { "ENGAGEMENT" } else { "ENDED" })),
        BattleWidget::Summary => view.map_or_else(|| "Engagement unavailable\nThis window retains its selected battle identity.".to_owned(), |view| {
            battle_summary(view, &format!("Started {}", view.started), false)
        }),
        BattleWidget::Side(side) => view.map_or_else(|| "Information unavailable".to_owned(), |view| side_label(view, side)),
        BattleWidget::RowIcon(..) => item.map(|row| row.icon.to_owned())?,
        BattleWidget::RowName(..) => item.map(|row| row.label.clone())?,
        BattleWidget::RowActivity(..) => item.map(|row| row.activity.clone())?,
        BattleWidget::RowBarValue(_, _, organisation) => condition_text(row_value(item?, organisation), organisation),
        BattleWidget::Footer => view.map_or_else(|| "Selected engagement is unavailable. Close or pin this window.".to_owned(), |view| {
            let status = if view.status == CombatStatus::Completed {
                view.completion_reason.map_or("Ended", completion_reason_label).to_owned()
            } else if !view.attackers_visible {
                "Attack axes and modifier unavailable".to_owned()
            } else {
                format!("Attack axes  {} | Multi-axis pressure bonus +{}%", view.active_axes, view.multi_axis_bonus_basis_points / 100)
            };
            format!("{status}\nPage {}/{} | Wheel: page | STR: current/max | ORG: weighted by maximum strength", page + 1, pages)
        }),
        BattleWidget::Button(action) => match action {
            BattleAction::Close => "×",
            BattleAction::Pin => if pinned { "Pinned" } else { "Pin" },
            BattleAction::Centre => "Centre",
            BattleAction::SelectSide(0) => "Attackers",
            BattleAction::SelectSide(_) => "Defenders",
            BattleAction::BrowseSide(0) => "Attackers",
            BattleAction::BrowseSide(_) => "Defenders",
            BattleAction::Previous => "Prev",
            BattleAction::Next => "Next",
            _ => "",
        }.to_owned(),
        _ => return None,
    })
}
#[allow(clippy::too_many_arguments)]
pub(super) fn update_battle_inspector(
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    overlay: Res<CombatOverlaySettings>,
    mut panel: ResMut<CombatPanelState>,
    capture: Res<CombatPointerCapture>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<bevy::ui::UiScale>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    imported: Option<Res<crate::session::ImportedTerrain>>,
    units: Res<MapSelection>,
    formations: Res<crate::operational_ui::FormationSelection>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut cache: ResMut<BattleInspectorCache>,
    mut widgets: BattleWidgetQuery,
    hud: Option<Res<crate::hud::HudLayout>>,
    focus: Option<Res<crate::ui_theme::UiInputCapture>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.0);
    panel.hud_bounds = hud
        .as_deref()
        .and_then(|hud| hud.rect(crate::hud::HudPanel::Battle));
    panel.hud_visible = hud
        .as_deref()
        .map(|hud| hud.visible(crate::hud::HudPanel::Battle));
    if panel.hud_visible == Some(false) {
        let marker = capture
            .hovered
            .filter(|_| overlay.enabled)
            .and_then(|id| simulation.state().combat(id));
        for (_, widget, mut node, mut visibility, mut background, text, _, _) in &mut widgets {
            let marker = marker.filter(|_| matches!(widget, BattleWidget::Tooltip));
            visibility.set_if_neq(if marker.is_some() {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
            if let Some(marker) = marker {
                let size = Vec2::new(460.0_f32.min(ui.logical_size().x - 24.0), 78.0);
                let cursor = ui
                    .cursor_to_ui(window.cursor_position())
                    .unwrap_or(Vec2::ZERO);
                let position = (cursor + Vec2::splat(16.0))
                    .min((ui.logical_size() - size - Vec2::splat(12.0)).max(Vec2::ZERO));
                let bounds = BattleRect {
                    min: position,
                    size,
                };
                if node.left != px(position.x)
                    || node.top != px(position.y)
                    || node.width != px(size.x)
                    || node.height != px(size.y)
                {
                    set_bounds(&mut node, bounds);
                }
                background.set_if_neq(BackgroundColor(theme.tooltip_background));
                let label = marker_tooltip_label(marker, *policy);
                if let Some(mut text) = text
                    && **text != label
                {
                    **text = label;
                }
            }
        }
        // Do not retain an old refresh stamp while authoritative facts change hidden.
        if cache.key.is_some() {
            cache.key = None;
        }
        return;
    }
    let rect = panel_rect(&panel, ui);
    let rows = visible_rows(rect);
    let state = simulation.state();
    let key = CombatDetailCacheKey {
        selected: panel.selected(),
        visible: panel.visible && overlay.enabled,
        combat_revision: state.combat_revision(),
        unit_revision: state.unit_state_revision(),
        operational_revision: state.operational_membership_revision(),
        occupancy_revision: state.occupancy_revision(),
        structure_revision: state.oob_structure_revision(),
        assignment_boundary: state.oob().operational_revision_at(state.clock().elapsed()),
        map_revision: state.map_revision(),
        policy: *policy,
    };
    let facts_changed = cache.key != Some(key)
        || imported
            .as_ref()
            .is_some_and(|terrain| terrain.is_changed());
    if facts_changed {
        cache.view = (panel.visible && overlay.enabled)
            .then(|| panel.selected())
            .flatten()
            .and_then(|id| state.combat(id))
            .filter(|combat| {
                policy.permits(combat.attacking_faction())
                    || policy.permits(combat.defending_faction())
            })
            .map(|combat| build_visible_combat_detail_view(&simulation, combat, *policy));
        if let Some(view) = cache.view.as_mut()
            && let Some(cell) = imported
                .as_ref()
                .and_then(|terrain| terrain.0.as_ref())
                .and_then(|map| map.cells.get(&view.target))
        {
            view.terrain_label = cell.terrain_label().to_owned();
        }
        cache.rows = cache.view.as_ref().map_or_else(Default::default, |view| {
            [
                side_rows(view, ParticipantSide::Attacker),
                side_rows(view, ParticipantSide::Defender),
            ]
        });
        cache.key = Some(key);
    }
    let pages = page_count(&cache, rows, &panel, rect);
    let page = panel.page.min(pages - 1);
    if page != panel.page {
        panel.page = page;
    }
    let rendered = RenderStamp {
        page,
        rows,
        pinned: panel.pinned,
        shown: panel.visible && overlay.enabled,
        browse_side: panel.browse_side,
        compact: compact(rect),
        narrow: rect.size.x <= 350.,
        timeline: timeline_visible(rect),
    };
    let elapsed = simulation.clock().elapsed();
    let pulse_changed = cache.elapsed != Some(elapsed);
    if pulse_changed {
        cache.elapsed = Some(elapsed);
    }
    let content_changed = facts_changed || cache.rendered != Some(rendered);
    cache.rendered = Some(rendered);
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let keyboard = focus.and_then(|f| f.focused_button()).and_then(|entity| {
        let (_, widget, ..) = widgets.get_mut(entity).ok()?;
        if let BattleWidget::Row(..) = widget {
            let row = widget_rect(*widget, rect);
            Some(rect.min + row.min + row.size * 0.5 - Vec2::Y * panel.hud_scroll)
        } else {
            None
        }
    });
    let cursor = keyboard.or(cursor);
    let tooltip = (panel.visible && overlay.enabled)
        .then(|| {
            row_tooltip(
                &cache,
                &panel,
                rect,
                rows,
                cursor
                    .filter(|cursor| rect.contains(*cursor))
                    .map(|cursor| cursor + Vec2::Y * panel.hud_scroll),
            )
        })
        .flatten();
    for (
        _,
        widget,
        mut node,
        mut visibility,
        mut background,
        text,
        button_enabled,
        native_interaction,
    ) in &mut widgets
    {
        if matches!(widget, BattleWidget::Tooltip) {
            let marker = capture
                .hovered
                .filter(|_| overlay.enabled && !capture.panel_hovered)
                .and_then(|id| simulation.state().combat(id));
            let label = tooltip
                .clone()
                .or_else(|| marker.map(|combat| marker_tooltip_label(combat, *policy)));
            visibility.set_if_neq(if label.is_some() {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
            if let Some(label) = label {
                let size = Vec2::new(
                    460.0_f32.min(ui.logical_size().x - 24.0),
                    if tooltip.is_some() { 168.0 } else { 78.0 },
                );
                let position = (cursor.unwrap_or(Vec2::ZERO) + Vec2::splat(16.0))
                    .min((ui.logical_size() - size - Vec2::splat(12.0)).max(Vec2::ZERO));
                let bounds = BattleRect {
                    min: position,
                    size,
                };
                if node.left != px(bounds.min.x)
                    || node.top != px(bounds.min.y)
                    || node.width != px(bounds.size.x)
                    || node.height != px(bounds.size.y)
                {
                    set_bounds(&mut node, bounds);
                }
                background.set_if_neq(BackgroundColor(theme.tooltip_background));
                if let Some(mut text) = text
                    && **text != label
                {
                    **text = label;
                }
            }
            continue;
        }
        if !panel.visible || !overlay.enabled || panel.selected().is_none() {
            let placeholder = panel.hud_visible == Some(true)
                && matches!(
                    widget,
                    BattleWidget::Root | BattleWidget::Body | BattleWidget::Title
                );
            visibility.set_if_neq(if placeholder {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if placeholder {
                let bounds = if matches!(widget, BattleWidget::Root) {
                    rect
                } else if matches!(widget, BattleWidget::Title) {
                    BattleRect {
                        min: Vec2::new(12., 12.),
                        size: Vec2::new(rect.size.x - 24., 100.),
                    }
                } else {
                    widget_rect(*widget, rect)
                };
                if node.left != px(bounds.min.x)
                    || node.top != px(bounds.min.y)
                    || node.width != px(bounds.size.x)
                    || node.height != px(bounds.size.y)
                {
                    set_bounds(&mut node, bounds);
                }
                if let Some(mut text) = text {
                    let label = if overlay.enabled {
                        "BATTLE DETAILS\nSelect a battle marker."
                    } else {
                        "BATTLE DETAILS\nShow battles from Menu."
                    };
                    if **text != label {
                        **text = label.into();
                    }
                }
            }
            continue;
        }
        let hidden_side = match *widget {
            BattleWidget::Timeline => !timeline_visible(rect),
            BattleWidget::Button(BattleAction::SelectSide(side)) => {
                compact(rect) && side != panel.browse_side
            }
            BattleWidget::Button(BattleAction::BrowseSide(_)) => !compact(rect),
            _ => row_slot(*widget)
                .is_some_and(|(side, _)| compact(rect) && side != panel.browse_side),
        };
        if hidden_side {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let item = row_slot(*widget).and_then(|(side, row)| {
            (row < rows)
                .then(|| cache.rows[side].get(page * rows + row))
                .flatten()
        });
        let row_missing = row_slot(*widget).is_some() && item.is_none();
        let unit_detail = matches!(
            widget,
            BattleWidget::RowIcon(..)
                | BattleWidget::RowBarTrack(..)
                | BattleWidget::RowBarFill(..)
                | BattleWidget::RowBarValue(..)
        );
        if row_missing || unit_detail && item.is_some_and(|row| row.kind != BattleRowKind::Unit) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        let mut bounds = widget_rect(*widget, rect);
        if let BattleWidget::SideMeter(side, organisation) = *widget {
            let bps = cache
                .view
                .as_ref()
                .and_then(|view| side_condition(view, side, organisation));
            bounds.size.x *= (bps.unwrap_or(0) as f32 / 10_000.).clamp(0., 1.);
        }
        if let Some(item) = item
            && item.kind != BattleRowKind::Unit
        {
            if matches!(widget, BattleWidget::RowName(..)) {
                bounds.min.x = 8.0;
                bounds.min.y = 8.0;
                bounds.size.x = if compact(rect) {
                    rect.size.x - 40.0
                } else {
                    (rect.size.x - 30.0) * 0.5 - 16.0
                };
            }
            if matches!(widget, BattleWidget::RowActivity(..)) {
                bounds.min.x = 8.0;
                bounds.min.y = 30.0;
                bounds.size.x = if compact(rect) {
                    rect.size.x - 40.0
                } else {
                    (rect.size.x - 30.0) * 0.5 - 16.0
                };
            }
        }
        if let BattleWidget::RowBarFill(_, _, organisation) = *widget {
            bounds.size.x *= item
                .and_then(|item| condition_fraction(row_value(item, organisation)))
                .unwrap_or(0.0);
        }
        if node.left != px(bounds.min.x)
            || node.top != px(bounds.min.y)
            || node.width != px(bounds.size.x)
            || node.height != px(bounds.size.y)
        {
            set_bounds(&mut node, bounds);
        }
        let action = match *widget {
            BattleWidget::Button(action) => action,
            BattleWidget::Row(..) => item.map_or(BattleAction::None, |item| item.action),
            _ => BattleAction::None,
        };
        let view = cache.view.as_ref();
        let enabled = match action {
            BattleAction::None => false,
            BattleAction::Unit(id) => selectable_unit(&simulation, *policy, id),
            BattleAction::Formation(id) => selectable_formation(&simulation, *policy, id),
            BattleAction::SelectSide(side) => view.is_some_and(|view| {
                view.participants.iter().any(|p| {
                    p.side as usize == side && selectable_unit(&simulation, *policy, p.unit_id)
                })
            }),
            BattleAction::Centre => view.is_some(),
            BattleAction::Previous => page > 0,
            BattleAction::Next => page + 1 < pages,
            BattleAction::BrowseSide(_) => true,
            _ => true,
        };
        let colour = if matches!(widget, BattleWidget::Button(..) | BattleWidget::Row(..)) {
            let hovered = cursor.is_some_and(|cursor| {
                rect.contains(cursor)
                    && bounds.contains(cursor - rect.min + Vec2::Y * panel.hud_scroll)
            });
            let interaction = if native_interaction == Some(&Interaction::Pressed)
                || hovered && mouse.pressed(MouseButton::Left)
            {
                Interaction::Pressed
            } else if hovered {
                Interaction::Hovered
            } else {
                Interaction::None
            };
            let selected = matches!(action, BattleAction::Unit(id) if units.units().contains(id))
                || matches!(action, BattleAction::Formation(id) if formations.contains(id))
                || action == BattleAction::Pin && panel.pinned
                || matches!(action, BattleAction::BrowseSide(side) if side == panel.browse_side);
            if matches!(widget, BattleWidget::Row(..)) {
                let inset = px(if selected { 5.0 } else { 1.0 });
                if node.border.left != inset {
                    node.border.left = inset;
                }
            }
            if item.is_some_and(|item| item.kind == BattleRowKind::Section) {
                theme.title_background
            } else {
                theme.button_color(interaction, enabled, selected)
            }
        } else {
            match *widget {
                BattleWidget::Root => theme.panel_background,
                BattleWidget::Title | BattleWidget::Summary | BattleWidget::RowIcon(..) => {
                    theme.title_background
                }
                BattleWidget::Side(side) if side == panel.browse_side && compact(rect) => {
                    theme.selection_highlight
                }
                BattleWidget::Side(_) => theme.surface,
                BattleWidget::Timeline => theme.row_alternate,
                BattleWidget::RowBarTrack(..) => theme.tooltip_background,
                BattleWidget::RowBarFill(_, _, true) | BattleWidget::SideMeter(_, true) => {
                    theme.organisation
                }
                BattleWidget::RowBarFill(_, _, false) | BattleWidget::SideMeter(_, false) => {
                    theme.strength
                }
                _ => Color::NONE,
            }
        };
        background.set_if_neq(BackgroundColor(colour));
        if let Some(mut enabled_component) = button_enabled
            && enabled_component.0 != enabled
        {
            enabled_component.0 = enabled;
        }
        let short = !rendered.timeline && matches!(widget, BattleWidget::Summary) && view.is_some();
        if matches!(widget, BattleWidget::Timeline) || short {
            if (content_changed || pulse_changed)
                && let Some(mut text) = text
            {
                let title = view.map_or_else(
                    || "Timeline unavailable".to_owned(),
                    |v| {
                        let detail = timeline(v, elapsed, short);
                        if short {
                            battle_summary(v, &detail, true)
                        } else {
                            detail
                        }
                    },
                );
                if **text != title {
                    **text = title;
                }
            }
            continue;
        }
        if content_changed
            && let Some(mut text) = text
            && let Some(label) = dock_widget_label(*widget, rendered, view, pages).or_else(|| {
                widget_label(
                    *widget,
                    view,
                    panel.selected(),
                    item,
                    panel.pinned,
                    page,
                    pages,
                )
            })
            && **text != label
        {
            **text = label;
        }
    }
}

fn side_condition(view: &CombatDetailView, side: usize, org: bool) -> Option<u32> {
    match (side, org) {
        (0, false) => view.attacker_strength,
        (0, true) => view.attacker_organisation,
        (1, false) => view.defender_strength,
        (1, true) => view.defender_organisation,
        _ => None,
    }
}

fn compact_condition(view: &CombatDetailView, side: usize) -> String {
    let (visible, active, reserves) = if side == 0 {
        (
            view.attackers_visible,
            view.active_attackers,
            view.reserve_attackers,
        )
    } else {
        (
            view.defenders_visible,
            view.active_defenders,
            view.reserve_defenders,
        )
    };
    if !visible {
        return "Details unavailable".to_owned();
    }
    let label = |org| {
        side_condition(view, side, org)
            .map_or_else(|| "N/A".to_owned(), |value| format!("{}%", value / 100))
    };
    format!(
        "{active} active  ·  {reserves} reserve\nSTR {}   ORG {}",
        label(false),
        label(true)
    )
}

/// Elapsed game time and scheduled pulse come from this exact engagement.
/// A completed record reports advances instead of a projected win chance.
fn timeline(view: &CombatDetailView, elapsed: ech_sim::SimTick, short: bool) -> String {
    if view.status == CombatStatus::Completed {
        if !view.attackers_visible {
            return "Advance information unavailable".to_owned();
        }
        return format!(
            "{} advanced   ·   {} remained",
            view.advanced.len(),
            view.remaining.len()
        );
    }
    let minutes = |end: ech_sim::SimTick, start: ech_sim::SimTick| {
        end.value()
            .saturating_sub(start.value())
            .saturating_mul(ech_sim::MINUTES_PER_SIMULATION_TICK)
    };
    let duration = minutes(elapsed, view.start_tick);
    let next = minutes(view.next_resolution, elapsed);
    if short {
        return format!("{duration} min  ·  Next round in {next} min");
    }
    format!(
        "{} h {:02} min elapsed   ·   Next round in {next} min",
        duration / 60,
        duration % 60
    )
}

fn dock_widget_label(
    widget: BattleWidget,
    stamp: RenderStamp,
    view: Option<&CombatDetailView>,
    pages: usize,
) -> Option<String> {
    if !stamp.compact {
        return None;
    }
    match widget {
        BattleWidget::Title => view.map(|view| {
            if view.status == CombatStatus::Active {
                "  Battle in progress"
            } else {
                "  Battle ended"
            }
            .to_owned()
        }),
        BattleWidget::Side(side) => view.map(|view| compact_condition(view, side)),
        BattleWidget::Button(BattleAction::BrowseSide(side)) => view.map(|v| {
            let (role, visible, faction) = if side == 0 {
                ("Attackers", v.attackers_visible, v.attacking_faction)
            } else {
                ("Defenders", v.defenders_visible, v.defending_faction)
            };
            let prefix = if side == stamp.browse_side { "> " } else { "" };
            if visible {
                format!("{prefix}{role}  /  {faction}")
            } else {
                format!("{prefix}{role}")
            }
        }),
        BattleWidget::Button(BattleAction::SelectSide(_)) if stamp.narrow => {
            Some("Select side".into())
        }
        BattleWidget::Button(BattleAction::SelectSide(0)) => Some("Select attackers".into()),
        BattleWidget::Button(BattleAction::SelectSide(_)) => Some("Select defenders".into()),
        BattleWidget::Footer => view.map(|view| {
            let status = if view.status == CombatStatus::Completed {
                view.completion_reason
                    .map_or("Ended", completion_reason_label)
                    .to_owned()
            } else if !view.attackers_visible {
                "Attack axes and pressure unavailable".into()
            } else {
                format!(
                    "Attack axes  {}  ·  Pressure +{}%",
                    view.active_axes,
                    view.multi_axis_bonus_basis_points / 100
                )
            };
            format!(
                "{status}\nPage {}/{} · Wheel to browse",
                stamp.page + 1,
                pages
            )
        }),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_and_elapsed_time_use_actual_engagement_and_visibility() {
        let sim = super::super::tests::reserve_combat_fixture();
        let before = sim.state().clone();
        let combat = sim.state().combats().next().unwrap();
        let view = build_combat_detail_view(&sim, combat);
        let attack = compact_condition(&view, 0);
        assert!(attack.contains(&format!("{} active", view.active_attackers)));
        assert!(attack.contains("1 reserve"));
        assert!(timeline(&view, view.start_tick, false).contains("0 h 00 min elapsed"));
        assert!(timeline(&view, view.start_tick, true).contains("Next round"));
        let hidden = build_visible_combat_detail_view(
            &sim,
            combat,
            CombatVisibilityPolicy::for_factions(false, true),
        );
        assert_eq!(compact_condition(&hidden, 0), "Details unavailable");
        assert_eq!(side_condition(&hidden, 0, true), None);
        for width in [320., 380.] {
            let rect = BattleRect {
                min: Vec2::ZERO,
                size: Vec2::new(width, 480.),
            };
            let a = widget_rect(BattleWidget::Side(0), rect);
            let d = widget_rect(BattleWidget::Side(1), rect);
            let progress = widget_rect(BattleWidget::Timeline, rect);
            let row = widget_rect(BattleWidget::Row(0, 0), rect);
            assert!(a.min.x + a.size.x < d.min.x);
            assert!(d.min.y + d.size.y <= progress.min.y);
            assert!(progress.min.y + progress.size.y <= row.min.y);
        }
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn compact_dock_battle_geometry_keeps_rows_and_actions_inside_without_overlap() {
        for width in [320.0, 340.0, 380.0, 440.0] {
            for height in [300.0, 420.0, 600.0] {
                let rect = BattleRect {
                    min: Vec2::new(12.0, 110.0),
                    size: Vec2::new(width, height),
                };
                let last_row = widget_rect(BattleWidget::Row(0, visible_rows(rect) - 1), rect);
                let footer = widget_rect(BattleWidget::Footer, rect);
                assert!(last_row.min.y + last_row.size.y <= footer.min.y);
                let actions = [
                    BattleAction::Centre,
                    BattleAction::SelectSide(0),
                    BattleAction::Previous,
                    BattleAction::Next,
                ]
                .map(|action| widget_rect(BattleWidget::Button(action), rect));
                assert!(
                    actions
                        .windows(2)
                        .all(|pair| pair[0].min.x + pair[0].size.x <= pair[1].min.x)
                );
                for bounds in actions.into_iter().chain([
                    widget_rect(BattleWidget::Button(BattleAction::BrowseSide(0)), rect),
                    widget_rect(BattleWidget::Button(BattleAction::BrowseSide(1)), rect),
                ]) {
                    assert!(bounds.min.cmpge(Vec2::ZERO).all());
                    assert!((bounds.min + bounds.size).cmple(rect.size).all());
                }
            }
        }
    }

    #[test]
    fn hidden_dock_battle_bounds_release_map_pointer_without_erasing_selection() {
        let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1280.0, 720.0), 1.0);
        let mut panel = CombatPanelState::default();
        panel.select(CombatId::new(7));
        panel.hud_bounds = Some(Rect::from_corners(
            Vec2::new(12.0, 110.0),
            Vec2::new(392.0, 610.0),
        ));
        panel.hud_visible = Some(true);
        assert!(panel.contains_pointer(Some(Vec2::new(100.0, 200.0)), ui));
        panel.hud_visible = Some(false);
        assert!(!panel.contains_pointer(Some(Vec2::new(100.0, 200.0)), ui));
        assert_eq!(panel.selected(), Some(CombatId::new(7)));
        assert!(panel.pinned);
    }

    #[test]
    fn idle_input_preserves_responsive_anchor_and_explicit_drag_position() {
        let mut app = App::new();
        let simulation = super::super::tests::active_combat_fixture();
        let mut panel = CombatPanelState::default();
        panel.select(simulation.state().combats().next().unwrap().id());
        app.insert_resource(simulation);
        app.insert_resource(panel);
        app.init_resource::<ButtonInput<MouseButton>>();
        app.init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<AccumulatedMouseScroll>();
        app.init_resource::<bevy::ui::UiScale>();
        app.init_resource::<CombatOverlaySettings>();
        app.init_resource::<CombatVisibilityPolicy>();
        app.init_resource::<crate::ui_theme::UiInputCapture>();
        app.init_resource::<BattleInspectorCache>();
        app.init_resource::<CombatPointerCapture>();
        app.init_resource::<MapSelection>();
        app.init_resource::<crate::operational_ui::FormationSelection>();
        app.init_resource::<crate::operational_ui::InspectorState>();
        app.init_resource::<crate::toolbar::ToolbarState>();
        app.init_resource::<crate::camera::CameraFocusRequest>();
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.add_systems(Update, battle_window_input);

        for (width, height, scale) in [(1920, 1080, 1.0), (1366, 768, 0.75), (1920, 1080, 1.0)] {
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .resolution
                .set(width as f32, height as f32);
            app.world_mut().resource_mut::<bevy::ui::UiScale>().0 = scale;
            app.update();
            let panel = app.world().resource::<CombatPanelState>();
            assert_eq!(
                panel.position, None,
                "idle input must not convert viewport anchoring into a drag position"
            );
            let ui =
                crate::ui_theme::UiScaleContext::new(Vec2::new(width as f32, height as f32), scale);
            let rect = panel_rect(panel, ui);
            assert!((rect.min.x + rect.size.x + 12.0 - ui.logical_size().x).abs() < 0.01);
        }

        let dragged = Vec2::new(800.0, 200.0);
        app.world_mut().resource_mut::<CombatPanelState>().position = Some(dragged);
        app.update();
        let panel = app.world().resource::<CombatPanelState>();
        assert_eq!(panel.position, Some(dragged));
        assert_eq!(
            panel_rect(
                panel,
                crate::ui_theme::UiScaleContext::new(Vec2::new(1920.0, 1080.0), 1.0)
            )
            .min,
            dragged
        );
    }

    #[test]
    fn moved_window_clamps_to_viewport_and_does_not_capture_empty_ui() {
        for (viewport, scale) in [
            (Vec2::new(1366.0, 768.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(1366.0, 768.0), 1.5),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let panel = CombatPanelState {
                position: Some(Vec2::splat(50_000.0)),
                ..default()
            };
            let rect = panel_rect(&panel, ui);
            assert!((rect.min + rect.size).cmple(ui.logical_size()).all());
            assert!(rect.min.y >= HUD_BOTTOM);
            assert!(visible_rows(rect) > 0);
            assert!(!panel_contains(&panel, Some(Vec2::ZERO), ui));
        }
    }

    #[test]
    fn formation_rows_do_not_count_as_participants_or_operational_reserves() {
        let simulation = super::super::tests::reserve_combat_fixture();
        let combat = simulation.state().combats().next().unwrap();
        let before = simulation.state().clone();
        let view = build_combat_detail_view(&simulation, combat);
        let rows = side_rows(&view, ParticipantSide::Attacker);
        assert_eq!(
            rows.iter()
                .filter(|row| matches!(row.action, BattleAction::Unit(_)))
                .count(),
            7
        );
        assert_eq!(
            rows.iter()
                .filter(|row| row.label.contains("BATTLE RESERVE"))
                .count(),
            1
        );
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn hidden_faction_has_no_participant_identity_or_condition_rows() {
        let simulation = super::super::tests::active_combat_fixture();
        let combat = simulation.state().combats().next().unwrap();
        let view = build_visible_combat_detail_view(
            &simulation,
            combat,
            CombatVisibilityPolicy {
                side_a_visible: true,
                side_b_visible: false,
            },
        );
        assert!(side_rows(&view, ParticipantSide::Defender).is_empty());
        assert!(!view.defenders_visible);
        assert_eq!(view.defender_strength, None);
    }

    #[test]
    fn structured_rows_keep_battle_reserves_separate_and_condition_has_denominators() {
        let simulation = super::super::tests::reserve_combat_fixture();
        let view =
            build_combat_detail_view(&simulation, simulation.state().combats().next().unwrap());
        let rows = side_rows(&view, ParticipantSide::Attacker);
        let reserve_heading = rows
            .iter()
            .position(|row| {
                row.kind == BattleRowKind::Section && row.label.contains("BATTLE RESERVES")
            })
            .unwrap();
        let reserves = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.kind == BattleRowKind::Unit && row.activity == "BATTLE RESERVE")
            .collect::<Vec<_>>();
        assert_eq!(reserves.len(), 1);
        assert!(reserves[0].0 > reserve_heading);
        assert!(
            rows.iter()
                .filter(|row| row.kind == BattleRowKind::Unit)
                .all(|row| row.icon == "[X]")
        );
        assert_eq!(condition_text(Some((40, 80)), false), "STR 40/80");
        assert_eq!(condition_fraction(Some((40, 80))), Some(0.5));
        assert_eq!(condition_fraction(Some((20, 0))), None);
        assert_eq!(condition_fraction(None), None);
        assert_eq!(condition_text(None, true), "ORG unknown");
        assert!(side_label(&view, 0).contains("100%"));
        assert!(!side_label(&view, 0).contains("700%"));
    }

    #[test]
    fn every_visible_row_and_footer_fit_at_target_resolutions_and_increased_scale() {
        for (viewport, scale) in [
            (Vec2::new(1366.0, 768.0), 0.75),
            (Vec2::new(1366.0, 768.0), 1.25),
            (Vec2::new(1366.0, 768.0), 1.5),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(1920.0, 1080.0), 1.5),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let rect = panel_rect(&CombatPanelState::default(), ui);
            assert!((rect.min + rect.size).cmple(ui.logical_size()).all());
            assert!(
                rect.min.y >= HUD_BOTTOM,
                "the title must remain below the scenario controls"
            );
            let footer = widget_rect(BattleWidget::Footer, rect);
            let row = widget_rect(BattleWidget::Row(0, visible_rows(rect) - 1), rect);
            assert!(row.min.y + row.size.y <= footer.min.y);
            let actions = [
                BattleAction::Centre,
                BattleAction::SelectSide(0),
                BattleAction::SelectSide(1),
                BattleAction::Previous,
                BattleAction::Next,
            ]
            .map(|action| widget_rect(BattleWidget::Button(action), rect));
            assert!(
                actions
                    .windows(2)
                    .all(|pair| pair[0].min.x + pair[0].size.x <= pair[1].min.x)
            );
            for bounds in actions {
                assert!((bounds.min + bounds.size).cmple(rect.size).all());
            }
        }
    }

    #[test]
    fn footer_button_labels_fit_one_line_and_keep_side_meanings() {
        for (action, expected) in [
            (BattleAction::SelectSide(0), "Attackers"),
            (BattleAction::SelectSide(1), "Defenders"),
            (BattleAction::Previous, "Prev"),
            (BattleAction::Next, "Next"),
        ] {
            let label =
                widget_label(BattleWidget::Button(action), None, None, None, false, 0, 1).unwrap();
            assert_eq!(label, expected);
            assert!(!label.contains(char::is_whitespace));
        }
    }

    #[test]
    fn unavailable_identity_and_hidden_enemy_never_become_known_zero_condition() {
        let id = CombatId::new(987);
        let label = widget_label(BattleWidget::Title, None, Some(id), None, true, 0, 1).unwrap();
        assert!(label.contains("987") && label.contains("UNAVAILABLE"));
        let simulation = super::super::tests::active_combat_fixture();
        let policy = CombatVisibilityPolicy::for_factions(false, true);
        let view = build_visible_combat_detail_view(
            &simulation,
            simulation.state().combats().next().unwrap(),
            policy,
        );
        assert_eq!(view.attacker_strength, None);
        assert!(side_label(&view, 0).contains("unavailable"));
        let footer = widget_label(
            BattleWidget::Footer,
            Some(&view),
            Some(view.id),
            None,
            true,
            0,
            1,
        )
        .unwrap();
        assert!(footer.contains("modifier unavailable"));
        assert!(!footer.contains("+0%"));
        assert!(!selectable_unit(&simulation, policy, UnitId::new(1)));
        assert!(!selectable_unit(&simulation, policy, UnitId::new(u32::MAX)));
    }

    #[derive(Default, Resource)]
    struct WidgetWrites {
        nodes: usize,
        texts: usize,
    }

    fn record_widget_writes(
        nodes: Query<(), (With<BattleWidget>, Changed<Node>)>,
        texts: Query<(), (With<BattleWidget>, Changed<Text>)>,
        mut writes: ResMut<WidgetWrites>,
    ) {
        writes.nodes = nodes.iter().count();
        writes.texts = texts.iter().count();
    }

    fn inspector_app() -> App {
        let mut app = App::new();
        let simulation = super::super::tests::active_combat_fixture();
        let mut panel = CombatPanelState::default();
        panel.select(simulation.state().combats().next().unwrap().id());
        app.insert_resource(simulation);
        app.insert_resource(panel);
        app.init_resource::<CombatVisibilityPolicy>();
        app.init_resource::<CombatOverlaySettings>();
        app.init_resource::<CombatPointerCapture>();
        app.init_resource::<bevy::ui::UiScale>();
        app.init_resource::<crate::ui_theme::OperationalUiTheme>();
        app.init_resource::<MapSelection>();
        app.init_resource::<crate::operational_ui::FormationSelection>();
        app.init_resource::<ButtonInput<MouseButton>>();
        app.init_resource::<BattleInspectorCache>();
        app.init_resource::<WidgetWrites>();
        app.world_mut().spawn((
            Window {
                resolution: (1920, 1080).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.add_systems(Startup, setup_battle_inspector);
        app.add_systems(
            Update,
            (update_battle_inspector, record_widget_writes).chain(),
        );
        app
    }

    #[test]
    fn hidden_battle_pane_keeps_map_hover_tip_without_focusing_or_building_rows() {
        let mut app = inspector_app();
        app.init_resource::<crate::hud::HudLayout>();
        crate::hud::refresh_layout(app.world_mut());
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Terrain);
        crate::hud::refresh_layout(app.world_mut());
        let battle = app.world().resource::<CombatPanelState>().selected();
        app.world_mut()
            .resource_mut::<CombatPointerCapture>()
            .hovered = battle;
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.update();
        let tooltip = app
            .world_mut()
            .query::<(&BattleWidget, &Visibility, &Text)>()
            .iter(app.world())
            .find(|(widget, _, _)| matches!(widget, BattleWidget::Tooltip))
            .unwrap();
        assert_eq!(*tooltip.1, Visibility::Visible);
        assert!(tooltip.2.as_str().contains("Click to inspect"));
        assert_eq!(
            app.world().resource::<CombatPanelState>().selected(),
            battle
        );
        assert_eq!(
            app.world().resource::<crate::hud::HudLayout>().details(),
            crate::hud::HudDetails::Terrain
        );
        assert!(
            app.world()
                .resource::<BattleInspectorCache>()
                .rows
                .iter()
                .all(Vec::is_empty)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn explicit_empty_battle_pane_has_retained_player_instruction() {
        let mut app = inspector_app();
        app.world_mut().resource_mut::<CombatPanelState>().close();
        app.init_resource::<crate::hud::HudLayout>();
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Battle);
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        let title = app
            .world_mut()
            .query::<(&BattleWidget, &Visibility, &Text)>()
            .iter(app.world())
            .find(|(widget, _, _)| matches!(widget, BattleWidget::Title))
            .unwrap();
        assert_eq!(*title.1, Visibility::Inherited);
        assert!(title.2.as_str().contains("Select a battle marker"));
    }

    #[test]
    fn widgets_remain_pooled_and_idle_frames_do_not_dirty_layout_or_text() {
        let mut app = inspector_app();
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.update();
        let original_entities = app
            .world_mut()
            .query_filtered::<Entity, With<BattleWidget>>()
            .iter(app.world())
            .collect::<Vec<_>>();
        let row_count = app
            .world_mut()
            .query::<&BattleWidget>()
            .iter(app.world())
            .filter(|widget| matches!(widget, BattleWidget::Row(..)))
            .count();
        assert_eq!(row_count, 2 * MAX_ROWS);
        let bar_count = app
            .world_mut()
            .query::<&BattleWidget>()
            .iter(app.world())
            .filter(|widget| matches!(widget, BattleWidget::RowBarFill(..)))
            .count();
        assert_eq!(bar_count, 4 * MAX_ROWS);
        app.update();
        let writes = app.world().resource::<WidgetWrites>();
        assert_eq!(writes.nodes, 0);
        assert_eq!(writes.texts, 0);
        app.world_mut().resource_mut::<CombatPanelState>().page = 1;
        app.update();
        app.world_mut().resource_mut::<CombatPanelState>().close();
        app.update();
        app.world_mut()
            .resource_mut::<CombatPanelState>()
            .select(CombatId::new(u64::MAX));
        app.update();
        let current_entities = app
            .world_mut()
            .query_filtered::<Entity, With<BattleWidget>>()
            .iter(app.world())
            .collect::<Vec<_>>();
        assert_eq!(original_entities, current_entities);
        let root_visible = app
            .world_mut()
            .query::<(&BattleWidget, &Visibility)>()
            .iter(app.world())
            .find_map(|(widget, visibility)| {
                matches!(widget, BattleWidget::Root).then_some(*visibility)
            })
            .unwrap();
        assert_ne!(root_visible, Visibility::Hidden);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
}
