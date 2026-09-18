//! Client-local, retained battle inspection. A CombatId is exactly one target
//! engagement; no UI grouping, paging or selection participates in simulation.
use bevy::{ecs::system::SystemParam, input::mouse::AccumulatedMouseScroll};

use super::*;

const TITLE_HEIGHT: f32 = 38.0;
const ROW_HEIGHT: f32 = 42.0;
const ROW_TOP: f32 = 178.0;
const MAX_ROWS: usize = 9;

#[derive(Default, Resource)]
pub(super) struct BattleInspectorCache {
    key: Option<CombatDetailCacheKey>,
    view: Option<CombatDetailView>,
    rows: [Vec<BattleRow>; 2],
}

#[derive(Clone)]
struct BattleRow {
    label: String,
    action: BattleAction,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BattleAction {
    None,
    Close,
    Pin,
    Centre,
    SelectSide(usize),
    Unit(UnitId),
    Formation(ech_sim::FormationId),
    Previous,
    Next,
}

#[derive(Clone, Copy, Component)]
pub(super) enum BattleWidget {
    Root,
    Title,
    Summary,
    Side(usize),
    Row(usize, usize),
    Footer,
    Button(BattleAction),
    Tooltip,
}

type BattleWidgetQuery<'w, 's> = Query<
    'w,
    's,
    (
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
    let viewport = ui.logical_size();
    let size = Vec2::new(
        DETAIL_PANEL_WIDTH.min((viewport.x - 24.0).max(240.0)),
        DETAIL_PANEL_HEIGHT.min((viewport.y - DETAIL_PANEL_TOP - 112.0).max(260.0)),
    );
    let preferred = panel
        .position
        .unwrap_or(Vec2::new(viewport.x - size.x - 12.0, DETAIL_PANEL_TOP));
    BattleRect {
        min: preferred.clamp(
            Vec2::new(
                12.0,
                DETAIL_PANEL_TOP.min((viewport.y - size.y - 100.0).max(12.0)),
            ),
            (viewport - size - Vec2::new(12.0, 100.0)).max(Vec2::splat(12.0)),
        ),
        size,
    }
}

pub(super) fn panel_contains(
    panel: &CombatPanelState,
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
) -> bool {
    ui.cursor_to_ui(cursor)
        .is_some_and(|cursor| panel_rect(panel, ui).contains(cursor))
}

fn visible_rows(rect: BattleRect) -> usize {
    (((rect.size.y - ROW_TOP - 84.0) / ROW_HEIGHT).floor() as usize).clamp(1, MAX_ROWS)
}

fn widget_rect(widget: BattleWidget, panel: BattleRect) -> BattleRect {
    let w = panel.size.x;
    let h = panel.size.y;
    let column = (w - 30.0) * 0.5;
    let (x, y, width, height) = match widget {
        BattleWidget::Root => return panel,
        BattleWidget::Title => (10.0, 0.0, w - 126.0, TITLE_HEIGHT),
        BattleWidget::Summary => (12.0, 44.0, w - 24.0, 58.0),
        BattleWidget::Side(side) => (12.0 + side as f32 * (column + 6.0), 108.0, column, 42.0),
        BattleWidget::Row(side, row) => (
            12.0 + side as f32 * (column + 6.0),
            ROW_TOP + row as f32 * ROW_HEIGHT,
            column,
            ROW_HEIGHT - 3.0,
        ),
        BattleWidget::Footer => (12.0, h - 78.0, w - 24.0, 34.0),
        BattleWidget::Button(action) => match action {
            BattleAction::Close => (w - 42.0, 4.0, 34.0, 30.0),
            BattleAction::Pin => (w - 110.0, 4.0, 62.0, 30.0),
            BattleAction::Centre => (12.0, h - 38.0, 92.0, 28.0),
            BattleAction::SelectSide(side) => (110.0 + side as f32 * 108.0, h - 38.0, 102.0, 28.0),
            BattleAction::Previous => (w - 136.0, h - 38.0, 58.0, 28.0),
            BattleAction::Next => (w - 72.0, h - 38.0, 60.0, 28.0),
            _ => (0.0, 0.0, 0.0, 0.0),
        },
        BattleWidget::Tooltip => (0.0, 0.0, 310.0, 84.0),
    };
    BattleRect {
        min: Vec2::new(x, y),
        size: Vec2::new(width, height),
    }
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
                ..default()
            },
            BackgroundColor(theme.panel_background),
            BorderColor::all(theme.border),
            GlobalZIndex(40),
            Visibility::Hidden,
            crate::ui_theme::UiPointerSurface,
            bevy::ui::FocusPolicy::Block,
            BattleWidget::Root,
        ))
        .with_children(|parent| {
            let widgets = [
                BattleWidget::Title,
                BattleWidget::Summary,
                BattleWidget::Side(0),
                BattleWidget::Side(1),
                BattleWidget::Footer,
            ]
            .into_iter()
            .chain(
                (0..2).flat_map(|side| (0..MAX_ROWS).map(move |row| BattleWidget::Row(side, row))),
            )
            .chain(
                [
                    BattleAction::Close,
                    BattleAction::Pin,
                    BattleAction::Centre,
                    BattleAction::SelectSide(0),
                    BattleAction::SelectSide(1),
                    BattleAction::Previous,
                    BattleAction::Next,
                ]
                .into_iter()
                .map(BattleWidget::Button),
            );
            for widget in widgets {
                let mut child = parent.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(if matches!(widget, BattleWidget::Title) {
                            17.0
                        } else {
                            13.0
                        }),
                        ..default()
                    },
                    TextColor(theme.text),
                    Node {
                        position_type: PositionType::Absolute,
                        padding: UiRect::axes(px(5.0), px(3.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    widget,
                ));
                if matches!(widget, BattleWidget::Row(..) | BattleWidget::Button(..)) {
                    child.insert((Button, crate::ui_theme::UiButtonEnabled(true)));
                }
            }
        });
    commands.spawn((
        Name::new("Battle marker tooltip"),
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(theme.text),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::all(px(8.0)),
            width: px(310.0),
            height: px(84.0),
            ..default()
        },
        BackgroundColor(theme.tooltip_background),
        GlobalZIndex(50),
        Visibility::Hidden,
        BattleWidget::Tooltip,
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

fn compact_label(label: &str, limit: usize) -> String {
    if label.chars().count() <= limit {
        label.to_owned()
    } else {
        format!(
            "{}...",
            label
                .chars()
                .take(limit.saturating_sub(3))
                .collect::<String>()
        )
    }
}

fn side_rows(view: &CombatDetailView, side: ParticipantSide) -> Vec<BattleRow> {
    let mut rows = Vec::new();
    let mut previous = None;
    for participant in view.participants.iter().filter(|p| p.side == side) {
        let group = (
            participant.formation_id,
            participant.formation_label.as_str(),
        );
        if previous != Some(group) {
            rows.push(BattleRow {
                label: compact_label(&format!("{}  >", participant.formation_label), 33),
                action: participant
                    .formation_id
                    .map_or(BattleAction::None, BattleAction::Formation),
            });
            previous = Some(group);
        }
        let stat = |value: Option<u16>| {
            value.map_or_else(|| "unavailable".to_owned(), |value| value.to_string())
        };
        let state = match (view.status, participant.state) {
            (CombatStatus::Completed, ParticipantState::Active) => "FINISHED",
            (CombatStatus::Completed, ParticipantState::Reserve) => "FINAL RESERVE",
            (_, ParticipantState::Active) => "ENGAGED",
            (_, ParticipantState::Reserve) => "BATTLE RESERVE",
            (_, ParticipantState::Routed) => "ROUTED",
            (_, ParticipantState::Defeated) => "DEFEATED",
            (_, ParticipantState::Withdrawn) => "WITHDRAWN",
            (_, ParticipantState::Invalid) => "UNAVAILABLE",
        };
        rows.push(BattleRow {
            label: format!(
                "{}\n{}  STR {} ORG {}",
                compact_label(
                    &format!("{} | {}", participant.unit_id, participant.label),
                    33
                ),
                state,
                stat(participant.strength),
                stat(participant.organisation)
            ),
            action: BattleAction::Unit(participant.unit_id),
        });
    }
    rows
}

fn page_count(cache: &BattleInspectorCache, rows: usize) -> usize {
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
) {
    capture.panel_hovered = false;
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
    if let Some(offset) = panel.drag_offset {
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
    let pages = page_count(&cache, rows);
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
                    BattleWidget::Row(side, row) if row < rows => cache.rows[side]
                        .get(panel.page * rows + row)
                        .map(|row| row.action),
                    _ => None,
                }
            })
    })
    .flatten();
    if !hovered && keyboard_action.is_none() {
        return;
    }
    if hovered && scroll.delta.y != 0.0 {
        panel.page = if scroll.delta.y < 0.0 {
            (panel.page + 1).min(pages - 1)
        } else {
            panel.page.saturating_sub(1)
        };
    }
    if !mouse.just_pressed(MouseButton::Left) && keyboard_action.is_none() {
        return;
    }
    let local = cursor.map_or(Vec2::splat(-1.0), |cursor| cursor - rect.min);
    let actions = [
        BattleAction::Close,
        BattleAction::Pin,
        BattleAction::Centre,
        BattleAction::SelectSide(0),
        BattleAction::SelectSide(1),
        BattleAction::Previous,
        BattleAction::Next,
    ];
    let mut action = keyboard_action.or_else(|| {
        actions
            .into_iter()
            .find(|&action| widget_rect(BattleWidget::Button(action), rect).contains(local))
    });
    if action.is_none() && local.y >= 0.0 && local.y < TITLE_HEIGHT {
        panel.drag_offset = Some(local);
        return;
    }
    if action.is_none() {
        for side in 0..2 {
            for row in 0..rows {
                if widget_rect(BattleWidget::Row(side, row), rect).contains(local) {
                    action = cache.rows[side]
                        .get(panel.page * rows + row)
                        .map(|row| row.action);
                }
            }
        }
    }
    match action.unwrap_or(BattleAction::None) {
        BattleAction::Close => panel.close(),
        BattleAction::Pin => panel.toggle_pin(),
        BattleAction::Previous => panel.page = panel.page.saturating_sub(1),
        BattleAction::Next => panel.page = (panel.page + 1).min(pages - 1),
        BattleAction::Centre => {
            if let Some(view) = &cache.view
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
            if let Some(unit) = simulation.unit(id)
                && unit.is_on_map()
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
            if let Some(view) = &cache.view {
                let ids = view
                    .participants
                    .iter()
                    .filter(|p| {
                        p.side as usize == side
                            && simulation
                                .unit(p.unit_id)
                                .is_some_and(|unit| unit.is_on_map())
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
    units: Res<MapSelection>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut cache: ResMut<BattleInspectorCache>,
    mut widgets: BattleWidgetQuery,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.0);
    let rect = panel_rect(&panel, ui);
    let rows = visible_rows(rect);
    let key = CombatDetailCacheKey {
        selected: panel.selected(),
        pinned: panel.pinned,
        visible: panel.visible && overlay.enabled,
        combat_revision: simulation.state().combat_revision(),
        unit_revision: simulation.state().unit_state_revision(),
        operational_revision: simulation.state().operational_membership_revision(),
        policy: *policy,
        page: panel.page,
    };
    if cache.key != Some(key) {
        cache.view = (panel.visible && overlay.enabled)
            .then(|| panel.selected())
            .flatten()
            .and_then(|id| simulation.state().combat(id))
            .filter(|combat| policy.permits(combat.attacking_faction()))
            .map(|combat| build_visible_combat_detail_view(&simulation, combat, *policy));
        cache.rows = cache.view.as_ref().map_or_else(Default::default, |view| {
            [
                side_rows(view, ParticipantSide::Attacker),
                side_rows(view, ParticipantSide::Defender),
            ]
        });
        cache.key = Some(key);
    }
    let pages = page_count(&cache, rows);
    panel.page = panel.page.min(pages - 1);
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let row_tooltip = cursor.and_then(|cursor| {
        let local = cursor - rect.min;
        (0..2).find_map(|side| {
            (0..rows).find_map(|row| {
                if !widget_rect(BattleWidget::Row(side, row), rect).contains(local) { return None; }
                let row = cache.rows[side].get(panel.page * rows + row)?;
                let view = cache.view.as_ref()?;
                match row.action {
                    BattleAction::Unit(id) => {
                        let participant = view.participants.iter().find(|p| p.unit_id == id)?;
                        let stat = |value: Option<u16>| value.map_or_else(|| "unavailable".to_owned(), |value| value.to_string());
                        Some(format!("{}\nUnit {} | {}\n{:?} | origin ({}, {}) | axis {}\nSTR {} / ORG {}\nClick to select. Shift-click to add.",
                            compact_label(&participant.label, 80), participant.unit_id,
                            compact_label(&participant.formation_label, 80), participant.state,
                            participant.origin.q(), participant.origin.r(), participant.axis.map_or("-", HexDirection::technical_label), stat(participant.strength), stat(participant.organisation)))
                    }
                    BattleAction::Formation(id) => view.participants.iter().find(|p| p.formation_id == Some(id)).map(|p| format!("{}\nSelect whole formation (includes nonparticipants).\nExisting formation commands appear below.", compact_label(&p.formation_label, 110))),
                    _ => None,
                }
            })
        })
    });
    for (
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
            if let Some(label) = row_tooltip
                .as_ref()
                .filter(|_| panel.visible && overlay.enabled)
            {
                let size = Vec2::new(420.0_f32.min(ui.logical_size().x - 24.0), 148.0);
                let position = (cursor.unwrap_or(Vec2::ZERO) + Vec2::splat(16.0))
                    .min((ui.logical_size() - size - Vec2::splat(12.0)).max(Vec2::ZERO));
                node.left = px(position.x);
                node.top = px(position.y);
                node.width = px(size.x);
                node.height = px(size.y);
                *visibility = Visibility::Visible;
                if let Some(mut text) = text
                    && **text != *label
                {
                    **text = label.clone();
                }
                continue;
            }
            let hovered = capture
                .hovered
                .filter(|_| overlay.enabled)
                .filter(|_| !capture.panel_hovered)
                .and_then(|id| simulation.state().combat(id));
            *visibility = if hovered.is_some() {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            if let Some(combat) = hovered {
                let position = (cursor.unwrap_or(Vec2::ZERO) + Vec2::splat(16.0))
                    .min((ui.logical_size() - Vec2::new(322.0, 96.0)).max(Vec2::ZERO));
                node.left = px(position.x);
                node.top = px(position.y);
                node.width = px(310.0);
                node.height = px(84.0);
                if let Some(mut text) = text {
                    let count = |faction, value: usize| {
                        if policy.permits(faction) {
                            value.to_string()
                        } else {
                            "unavailable".to_owned()
                        }
                    };
                    let label = format!(
                        "BATTLE {} | ({}, {})\nEngaged: attackers {} / defenders {}\nClick to inspect | active local engagement",
                        combat.id(),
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
                    );
                    if **text != label {
                        **text = label;
                    }
                }
            }
            continue;
        }
        let Some(view) = cache.view.as_ref() else {
            *visibility = Visibility::Hidden;
            continue;
        };
        *visibility = Visibility::Inherited;
        let bounds = widget_rect(*widget, rect);
        node.left = px(bounds.min.x);
        node.top = px(bounds.min.y);
        node.width = px(bounds.size.x);
        node.height = px(bounds.size.y);
        let mut action = BattleAction::None;
        let mut enabled = true;
        let label = match *widget {
            BattleWidget::Root => {
                background.0 = theme.panel_background;
                continue;
            }
            BattleWidget::Title => {
                background.0 = theme.title_background;
                format!(
                    "BATTLE {}  |  {}",
                    view.id,
                    if view.status == CombatStatus::Active {
                        "ENGAGEMENT"
                    } else {
                        "ENDED"
                    }
                )
            }
            BattleWidget::Summary if view.status == CombatStatus::Completed => format!(
                "Objective ({}, {}) | {}\nAdvanced {} / remained {} | Started {}",
                view.target.q(),
                view.target.r(),
                view.completion_reason
                    .map_or("Ended", completion_reason_label),
                view.advanced.len(),
                view.remaining.len(),
                view.started,
            ),
            BattleWidget::Summary => format!(
                "Objective ({}, {}) | {:?}{}\nStarted {} | {} attack axes | pressure +{}%",
                view.target.q(),
                view.target.r(),
                view.status,
                view.completion_reason
                    .map_or_else(String::new, |reason| format!(" | {reason:?}")),
                view.started,
                view.active_axes,
                view.multi_axis_bonus_basis_points / 100
            ),
            BattleWidget::Side(side) => {
                background.0 = theme.title_background;
                let (label, faction, visible, active, reserves, strength, org) = if side == 0 {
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
                if visible {
                    let strength = strength
                        .map_or_else(|| "unavailable".to_owned(), |value| value.to_string());
                    let org =
                        org.map_or_else(|| "unavailable".to_owned(), |value| value.to_string());
                    format!(
                        "{label} | {faction:?}\n{} {active} / reserve {reserves}\nCurrent STR {strength} | ORG {org}",
                        if view.status == CombatStatus::Completed {
                            "At close: active"
                        } else {
                            "Engaged"
                        }
                    )
                } else {
                    format!("{label}\nInformation unavailable")
                }
            }
            BattleWidget::Row(side, row) => {
                let item = (row < rows)
                    .then(|| cache.rows[side].get(panel.page * rows + row))
                    .flatten();
                let Some(item) = item else {
                    *visibility = Visibility::Hidden;
                    continue;
                };
                action = item.action;
                enabled = match action {
                    BattleAction::Unit(id) => {
                        simulation.unit(id).is_some_and(|unit| unit.is_on_map())
                    }
                    BattleAction::None => false,
                    _ => true,
                };
                item.label.clone()
            }
            BattleWidget::Footer => format!(
                "Page {}/{} | Scroll or Prev/Next. Rows select command targets.\nBattle reserves only. Approaches/loss history not recorded.",
                panel.page + 1,
                pages
            ),
            BattleWidget::Button(button) => {
                action = button;
                match button {
                    BattleAction::Close => "X".to_owned(),
                    BattleAction::Pin => if panel.pinned { "Pinned" } else { "Pin" }.to_owned(),
                    BattleAction::Centre => "Centre".to_owned(),
                    BattleAction::SelectSide(side) => {
                        enabled = !cache.rows[side].is_empty();
                        if side == 0 {
                            "Select ATK"
                        } else {
                            "Select DEF"
                        }
                        .to_owned()
                    }
                    BattleAction::Previous => {
                        enabled = panel.page > 0;
                        "< Prev".to_owned()
                    }
                    BattleAction::Next => {
                        enabled = panel.page + 1 < pages;
                        "Next >".to_owned()
                    }
                    _ => String::new(),
                }
            }
            BattleWidget::Tooltip => unreachable!(),
        };
        if matches!(widget, BattleWidget::Button(..) | BattleWidget::Row(..)) {
            let hovered = cursor.is_some_and(|cursor| bounds.contains(cursor - rect.min));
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
                || (action == BattleAction::Pin && panel.pinned);
            background.0 = theme.button_color(interaction, enabled, selected);
            if let Some(mut button_enabled) = button_enabled
                && button_enabled.0 != enabled
            {
                button_enabled.0 = enabled;
            }
        }
        if let Some(mut text) = text
            && **text != label
        {
            **text = label;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(view.defender_strength, Some(0));
    }
}
