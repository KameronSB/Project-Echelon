use std::collections::BTreeSet;

use bevy::{input::mouse::AccumulatedMouseScroll, prelude::*, window::PrimaryWindow};
use ech_sim::{FormationId, FormationKind, FormationRecord, OrderOfBattle, SimTick, UnitId};

use crate::{
    operational_ui::{FormationSelection, InspectorState},
    readiness::derive_readiness,
    selection::MapSelection,
    simulation::SimulationResource,
};

const PANEL_LEFT: f32 = 12.0;
const PANEL_TOP: f32 = 12.0;
const PANEL_WIDTH: f32 = 380.0;
const PANEL_HEIGHT: f32 = 360.0;
const HEADER_HEIGHT: f32 = 42.0;
const ROW_HEIGHT: f32 = 24.0;
const INDENT_WIDTH: f32 = 18.0;
const EXPAND_HIT_WIDTH: f32 = 34.0;
const HQ_HIT_WIDTH: f32 = 58.0;
const VIEWPORT_ROWS: usize = ((PANEL_HEIGHT - HEADER_HEIGHT) / ROW_HEIGHT) as usize;

pub(crate) struct OobPanelPlugin;

impl Plugin for OobPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OobPanelState>()
            .init_resource::<OobPanelCache>()
            .add_systems(Startup, setup_oob_panel)
            .add_systems(
                Update,
                (
                    toggle_panel,
                    scroll_panel,
                    handle_panel_click,
                    rebuild_panel,
                )
                    .chain(),
            );
    }
}

/// Client-local OOB panel state. It is never copied into `GameState`.
#[derive(Clone, Debug, Resource)]
pub(crate) struct OobPanelState {
    visible: bool,
    expanded: BTreeSet<FormationId>,
    scroll_row: usize,
    revision: u64,
    mode: OobViewMode,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum OobViewMode {
    #[default]
    Command,
    Detailed,
}

impl Default for OobPanelState {
    fn default() -> Self {
        Self {
            visible: true,
            expanded: BTreeSet::new(),
            scroll_row: 0,
            revision: 0,
            mode: OobViewMode::Command,
        }
    }
}

#[derive(Clone, Debug)]
struct OobRow {
    formation: FormationId,
    depth: usize,
    expandable: bool,
    expanded: bool,
    hq: Option<UnitId>,
    label: String,
    personnel_bps: u16,
    organisation_bps: u16,
}

#[derive(Default, Resource)]
struct OobPanelCache {
    revision: u64,
    oob_version: u64,
    operational_revision: u64,
    selection_revision: u64,
    structure_version: u64,
    rows: Vec<OobRow>,
    visible_rows: Vec<OobRow>,
}

#[derive(Component)]
struct OobPanelRoot;

#[derive(Component)]
struct OobPanelText;

#[must_use]
pub(crate) fn cursor_over_oob_panel(
    cursor: Option<Vec2>,
    _window_width: f32,
    state: &OobPanelState,
) -> bool {
    let Some(cursor) = cursor.filter(|_| state.visible) else {
        return false;
    };
    cursor.is_finite()
        && cursor.x >= PANEL_LEFT
        && cursor.x <= PANEL_LEFT + PANEL_WIDTH
        && cursor.y >= PANEL_TOP
        && cursor.y <= PANEL_TOP + PANEL_HEIGHT
}

fn setup_oob_panel(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    mut state: ResMut<OobPanelState>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
) {
    for record in simulation.state().oob().formations().filter(|record| {
        matches!(
            record.kind(),
            FormationKind::Force | FormationKind::Army | FormationKind::ArmyCorps
        )
    }) {
        state.expanded.insert(record.id());
    }
    state.revision = state.revision.saturating_add(1);

    commands
        .spawn((
            Name::new("Order of battle panel"),
            OobPanelRoot,
            Node {
                position_type: PositionType::Absolute,
                top: px(PANEL_TOP),
                left: px(PANEL_LEFT),
                width: px(PANEL_WIDTH),
                height: px(PANEL_HEIGHT),
                padding: UiRect::all(px(10.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.34, 0.42, 0.54, 0.9)),
            BackgroundColor(theme.panel_background),
        ))
        .with_child((
            Name::new("Order of battle rows"),
            OobPanelText,
            Text::new("ORDER OF BATTLE   Command | Details"),
            TextFont {
                font_size: FontSize::Px(theme.heading_size),
                ..default()
            },
            TextColor(Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                top: px(8.0),
                left: px(10.0),
                ..default()
            },
        ));
}

fn toggle_panel(keyboard: Res<ButtonInput<KeyCode>>, mut state: ResMut<OobPanelState>) {
    if keyboard.just_pressed(KeyCode::KeyO) {
        state.visible = !state.visible;
        state.revision = state.revision.saturating_add(1);
    }
}

fn scroll_panel(
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cache: Res<OobPanelCache>,
    mut state: ResMut<OobPanelState>,
) {
    let over = windows.single().ok().is_some_and(|window| {
        cursor_over_oob_panel(window.cursor_position(), window.width(), &state)
    });
    if !over || scroll.delta.y == 0.0 {
        return;
    }
    let maximum = cache.rows.len().saturating_sub(VIEWPORT_ROWS);
    let next = if scroll.delta.y > 0.0 {
        state.scroll_row.saturating_sub(3)
    } else {
        state.scroll_row.saturating_add(3).min(maximum)
    };
    if next != state.scroll_row {
        state.scroll_row = next;
        state.revision = state.revision.saturating_add(1);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_panel_click(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    simulation: Res<SimulationResource>,
    cache: Res<OobPanelCache>,
    mut state: ResMut<OobPanelState>,
    mut selection: ResMut<MapSelection>,
    mut formation_selection: ResMut<FormationSelection>,
    mut inspector: ResMut<InspectorState>,
    mut toolbar: ResMut<crate::toolbar::ToolbarState>,
    mut map_tool: ResMut<crate::toolbar::ActiveMapTool>,
    mut front_line: ResMut<crate::frontline::FrontLineToolState>,
    mut combat: ResMut<crate::combat::CombatPanelState>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    if !cursor_over_oob_panel(Some(cursor), window.width(), &state) {
        return;
    }
    if cursor.y < PANEL_TOP + HEADER_HEIGHT {
        if cursor.x >= PANEL_LEFT + PANEL_WIDTH - 110.0 {
            state.mode = match state.mode {
                OobViewMode::Command => OobViewMode::Detailed,
                OobViewMode::Detailed => OobViewMode::Command,
            };
            state.revision = state.revision.saturating_add(1);
        }
        return;
    }
    let row_index = ((cursor.y - PANEL_TOP - HEADER_HEIGHT) / ROW_HEIGHT) as usize;
    let Some(row) = cache.visible_rows.get(row_index).cloned() else {
        return;
    };
    let local_x = cursor.x - PANEL_LEFT;
    let expand_boundary = EXPAND_HIT_WIDTH + row.depth as f32 * INDENT_WIDTH;
    if row.expandable && local_x <= expand_boundary {
        if !state.expanded.insert(row.formation) {
            state.expanded.remove(&row.formation);
        }
        state.revision = state.revision.saturating_add(1);
        return;
    }

    let context = select_oob_row(
        &row,
        local_x >= PANEL_WIDTH - HQ_HIT_WIDTH,
        &simulation,
        &mut selection,
        &mut formation_selection,
        &mut inspector,
        &mut map_tool,
    );
    front_line.cancel();
    front_line.select_order(None);
    combat.close();
    toolbar.activate(context);
}

fn select_oob_row(
    row: &OobRow,
    select_hq: bool,
    simulation: &SimulationResource,
    selection: &mut MapSelection,
    formation_selection: &mut FormationSelection,
    inspector: &mut InspectorState,
    map_tool: &mut crate::toolbar::ActiveMapTool,
) -> crate::toolbar::ToolbarContext {
    *map_tool = crate::toolbar::ActiveMapTool::None;
    if select_hq
        && let Some(hq) = row.hq
        && let Some(unit) = simulation.unit(hq)
    {
        selection.select_unit(hq, unit.faction(), false);
        inspector.focus_unit();
        formation_selection.clear();
        return crate::toolbar::ToolbarContext::UnitSelection;
    }
    formation_selection.select(row.formation);
    inspector.focus_formation();
    crate::toolbar::ToolbarContext::FormationSelection
}

fn rebuild_panel(
    simulation: Res<SimulationResource>,
    state: Res<OobPanelState>,
    formation_selection: Res<FormationSelection>,
    mut cache: ResMut<OobPanelCache>,
    mut roots: Query<&mut Visibility, With<OobPanelRoot>>,
    mut texts: Query<&mut Text, With<OobPanelText>>,
) {
    let tick = simulation.clock().elapsed();
    let operational_revision = simulation.state().oob().operational_revision_at(tick);
    if cache.revision == state.revision
        && cache.oob_version == simulation.oob_version()
        && cache.operational_revision == operational_revision
        && cache.selection_revision == formation_selection.revision()
        && cache.structure_version == simulation.structure_version()
    {
        return;
    }
    cache.revision = state.revision;
    cache.oob_version = simulation.oob_version();
    cache.operational_revision = operational_revision;
    cache.selection_revision = formation_selection.revision();
    cache.structure_version = simulation.structure_version();
    if let Ok(mut visibility) = roots.single_mut() {
        *visibility = if state.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if !state.visible {
        return;
    }

    cache.rows = flatten_rows(
        simulation.state().oob(),
        &state.expanded,
        state.mode,
        tick,
        formation_selection.selected(),
    );
    for row in &mut cache.rows {
        let mut ids = simulation.state().oob().descendant_unit_ids(row.formation);
        if let Some(hq) = row.hq {
            ids.push(hq);
        }
        let readiness = derive_readiness(simulation.state(), ids);
        row.personnel_bps = readiness.personnel_strength_bps;
        row.organisation_bps = readiness.organisation_bps;
    }
    let maximum = cache.rows.len().saturating_sub(VIEWPORT_ROWS);
    let start = state.scroll_row.min(maximum);
    cache.visible_rows = cache
        .rows
        .iter()
        .skip(start)
        .take(VIEWPORT_ROWS)
        .cloned()
        .collect();
    let mut output = format!(
        "ORDER OF BATTLE   {} | {}\n\n",
        if state.mode == OobViewMode::Command {
            "Command"
        } else {
            "Details"
        },
        "O: hide",
    );
    for row in &cache.visible_rows {
        let indent = "  ".repeat(row.depth);
        let marker = if row.expandable {
            if row.expanded { "v" } else { ">" }
        } else {
            "-"
        };
        let hq = if row.hq.is_some() { "  [HQ]" } else { "" };
        let selected = if formation_selection.selected() == Some(row.formation) {
            "*"
        } else {
            " "
        };
        output.push_str(&format!(
            "{selected}{indent}{marker} {}{hq}  S{} O{}\n",
            row.label,
            readiness_meter(row.personnel_bps),
            readiness_meter(row.organisation_bps),
        ));
    }
    if let Ok(mut text) = texts.single_mut() {
        **text = output;
    }
}

fn flatten_rows(
    oob: &OrderOfBattle,
    expanded: &BTreeSet<FormationId>,
    mode: OobViewMode,
    tick: SimTick,
    _selected: Option<FormationId>,
) -> Vec<OobRow> {
    let mut rows = Vec::new();
    let mut stack = oob
        .formations()
        .filter(|record| match mode {
            OobViewMode::Command => oob.effective_parent(record.id(), tick).is_none(),
            OobViewMode::Detailed => record.administrative_parent().is_none(),
        })
        .map(|record| (record.id(), 0usize))
        .collect::<Vec<_>>();
    stack.reverse();
    while let Some((id, depth)) = stack.pop() {
        let Some(record) = oob.formation(id) else {
            continue;
        };
        let children = visible_children(oob, record, mode, tick);
        let is_expanded = expanded.contains(&id);
        rows.push(OobRow {
            formation: id,
            depth,
            expandable: !children.is_empty(),
            expanded: is_expanded,
            hq: record.hq_unit(),
            label: format!(
                "{} ({})",
                record.technical_label(),
                record.kind().technical_label()
            ),
            personnel_bps: 0,
            organisation_bps: 0,
        });
        if is_expanded {
            stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
        }
    }
    rows
}

fn readiness_meter(basis_points: u16) -> String {
    let filled = usize::from(basis_points.min(10_000)) / 2_000;
    format!("[{}{}]", "#".repeat(filled), "-".repeat(5 - filled))
}

fn visible_children(
    oob: &OrderOfBattle,
    parent: &FormationRecord,
    mode: OobViewMode,
    tick: SimTick,
) -> Vec<FormationId> {
    match mode {
        OobViewMode::Detailed => oob.children(parent.id()).map(FormationRecord::id).collect(),
        OobViewMode::Command => {
            let direct = oob.effective_children(parent.id(), tick);
            if matches!(
                parent.kind(),
                FormationKind::Division | FormationKind::Brigade | FormationKind::Regiment
            ) {
                return direct.into_iter().map(FormationRecord::id).collect();
            }
            let mut visible = Vec::new();
            let mut stack = direct
                .into_iter()
                .rev()
                .map(FormationRecord::id)
                .collect::<Vec<_>>();
            while let Some(id) = stack.pop() {
                let Some(record) = oob.formation(id) else {
                    continue;
                };
                if command_visible(record) {
                    visible.push(id);
                } else {
                    stack.extend(
                        oob.effective_children(id, tick)
                            .into_iter()
                            .rev()
                            .map(FormationRecord::id),
                    );
                }
            }
            visible
        }
    }
}

fn command_visible(record: &FormationRecord) -> bool {
    matches!(
        record.kind(),
        FormationKind::Force
            | FormationKind::ArmyGroup
            | FormationKind::Army
            | FormationKind::ArmyCorps
    ) || record.capabilities().is_independently_commandable()
}

#[cfg(test)]
mod tests {
    use super::{OobViewMode, flatten_rows, select_oob_row};
    use crate::{
        operational_ui::{FormationSelection, InspectorState},
        selection::MapSelection,
        simulation::SimulationResource,
    };
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{FormationId, UnitId, build_provisional_scenario};
    use std::collections::BTreeSet;

    #[test]
    fn command_rows_hide_organic_details_and_follow_operational_parentage() {
        let state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let expanded = BTreeSet::from([
            FormationId::new(100),
            FormationId::new(101),
            FormationId::new(102),
        ]);
        assert_eq!(
            flatten_rows(
                state.oob(),
                &expanded,
                OobViewMode::Command,
                ech_sim::SimTick::ZERO,
                None,
            )
            .iter()
            .map(|row| row.formation)
            .collect::<Vec<_>>(),
            vec![
                FormationId::new(100),
                FormationId::new(101),
                FormationId::new(102),
                FormationId::new(110),
                FormationId::new(112),
                FormationId::new(200)
            ]
        );
        assert_eq!(
            state.oob().descendant_unit_ids(FormationId::new(110)),
            vec![
                UnitId::new(1001),
                UnitId::new(1002),
                UnitId::new(1003),
                UnitId::new(1004)
            ]
        );
    }

    #[test]
    fn hq_is_explicit_and_not_implicitly_in_descendant_battalions() {
        let state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            state
                .oob()
                .formation(FormationId::new(110))
                .unwrap()
                .hq_unit(),
            Some(UnitId::new(1090))
        );
        assert!(
            !state
                .oob()
                .descendant_unit_ids(FormationId::new(110))
                .contains(&UnitId::new(1090))
        );
    }

    #[test]
    fn detailed_expansion_reveals_administrative_children() {
        let state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let rows = flatten_rows(
            state.oob(),
            &BTreeSet::from([
                FormationId::new(100),
                FormationId::new(101),
                FormationId::new(102),
                FormationId::new(110),
            ]),
            OobViewMode::Detailed,
            ech_sim::SimTick::ZERO,
            None,
        );
        assert_eq!(
            rows.iter().map(|row| row.formation).collect::<Vec<_>>(),
            vec![
                FormationId::new(100),
                FormationId::new(101),
                FormationId::new(102),
                FormationId::new(110),
                FormationId::new(111),
                FormationId::new(112),
                FormationId::new(200),
            ]
        );
    }

    #[test]
    fn formation_and_hq_row_selection_have_distinct_results() {
        let state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let simulation = SimulationResource::new(state);
        let rows = flatten_rows(
            simulation.state().oob(),
            &BTreeSet::from([
                FormationId::new(100),
                FormationId::new(101),
                FormationId::new(102),
            ]),
            OobViewMode::Command,
            ech_sim::SimTick::ZERO,
            None,
        );
        let division = rows
            .iter()
            .find(|row| row.formation == FormationId::new(110))
            .unwrap();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1001), ech_sim::FactionId::SideA, false);
        let mut formation_selection = FormationSelection::default();
        let mut inspector = InspectorState::default();
        let mut map_tool = crate::toolbar::ActiveMapTool::Attack;

        select_oob_row(
            division,
            false,
            &simulation,
            &mut selection,
            &mut formation_selection,
            &mut inspector,
            &mut map_tool,
        );
        assert_eq!(formation_selection.selected(), Some(FormationId::new(110)));
        assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            vec![UnitId::new(1001)]
        );

        map_tool = crate::toolbar::ActiveMapTool::Move;
        select_oob_row(
            division,
            true,
            &simulation,
            &mut selection,
            &mut formation_selection,
            &mut inspector,
            &mut map_tool,
        );
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            vec![UnitId::new(1090)]
        );
        assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
    }
}
