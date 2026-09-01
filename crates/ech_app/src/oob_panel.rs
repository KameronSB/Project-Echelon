use std::collections::{BTreeMap, BTreeSet};

use bevy::{
    input::mouse::AccumulatedMouseScroll, prelude::*, text::LineHeight, window::PrimaryWindow,
};
use ech_sim::{FormationId, FormationKind, FormationRecord, OrderOfBattle, SimTick, UnitId};

use crate::{
    operational_ui::{FormationSelection, InspectorState},
    readiness::derive_readiness,
    selection::MapSelection,
    simulation::{PresentationInvalidations, SimulationResource},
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
                    .chain()
                    .after(crate::clock::AuthoritativeTick),
            );
    }
}

/// Client-local OOB panel state. It is never copied into `GameState`.
#[derive(Clone, Debug, Resource)]
pub(crate) struct OobPanelState {
    visible: bool,
    expanded: BTreeSet<FormationId>,
    scroll_row: usize,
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

#[derive(Clone, Debug, Eq, PartialEq)]
struct OobHierarchyStamp {
    oob_version: u64,
    operational_revision: u64,
    expanded: BTreeSet<FormationId>,
    mode: OobViewMode,
}

#[derive(Default, Resource)]
struct OobPanelCache {
    hierarchy_stamp: Option<OobHierarchyStamp>,
    selection_revision: u64,
    scroll_row: usize,
    visible: bool,
    rows: Vec<OobRow>,
    visible_rows: Vec<OobRow>,
    status_dependencies: BTreeSet<UnitId>,
    status_dirty: bool,
    #[cfg(test)]
    hierarchy_rebuild_count: u64,
    #[cfg(test)]
    status_refresh_count: u64,
}

fn hierarchy_needs_rebuild(cache: &OobPanelCache, stamp: &OobHierarchyStamp) -> bool {
    cache.hierarchy_stamp.as_ref() != Some(stamp)
}

fn status_dependencies_changed(
    cache: &OobPanelCache,
    invalidations: &PresentationInvalidations,
) -> bool {
    invalidations
        .changed_units()
        .iter()
        .any(|unit_id| cache.status_dependencies.contains(unit_id))
}

#[derive(Component)]
struct OobPanelRoot;

#[derive(Component)]
struct OobPanelText;

#[derive(Component)]
struct OobPanelHeader;

fn row_index_at_ui_point(point: Vec2, row_count: usize) -> Option<usize> {
    if !point.is_finite()
        || point.y < PANEL_TOP + HEADER_HEIGHT
        || point.y >= PANEL_TOP + HEADER_HEIGHT + row_count as f32 * ROW_HEIGHT
    {
        return None;
    }
    Some(((point.y - PANEL_TOP - HEADER_HEIGHT) / ROW_HEIGHT).floor() as usize)
}

#[must_use]
pub(crate) fn cursor_over_oob_panel(
    cursor: Option<Vec2>,
    state: &OobPanelState,
    ui: crate::ui_theme::UiScaleContext,
) -> bool {
    state.visible && ui.contains_top_left(cursor, PANEL_LEFT, PANEL_TOP, PANEL_WIDTH, PANEL_HEIGHT)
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
                ..default()
            },
            BorderColor::all(Color::srgba(0.34, 0.42, 0.54, 0.9)),
            BackgroundColor(theme.panel_background),
        ))
        .with_children(|panel| {
            panel.spawn((
                Name::new("Order of battle header"),
                OobPanelHeader,
                Text::new("ORDER OF BATTLE   Command | O: hide"),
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
            panel.spawn((
                Name::new("Order of battle rows"),
                OobPanelText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(theme.body_size),
                    ..default()
                },
                LineHeight::Px(ROW_HEIGHT),
                TextColor(Color::WHITE),
                Node {
                    position_type: PositionType::Absolute,
                    top: px(HEADER_HEIGHT),
                    left: px(10.0),
                    right: px(8.0),
                    height: px(PANEL_HEIGHT - HEADER_HEIGHT),
                    overflow: Overflow::clip(),
                    ..default()
                },
            ));
        });
}

fn toggle_panel(keyboard: Res<ButtonInput<KeyCode>>, mut state: ResMut<OobPanelState>) {
    if keyboard.just_pressed(KeyCode::KeyO) {
        state.visible = !state.visible;
    }
}

fn scroll_panel(
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    cache: Res<OobPanelCache>,
    mut state: ResMut<OobPanelState>,
) {
    let over = windows.single().ok().is_some_and(|window| {
        cursor_over_oob_panel(
            window.cursor_position(),
            &state,
            crate::ui_theme::UiScaleContext::from_window(
                window,
                ui_scale.as_deref().map_or(1.0, |scale| scale.0),
            ),
        )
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
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_panel_click(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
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
    let ui = crate::ui_theme::UiScaleContext::from_window(
        window,
        ui_scale.as_deref().map_or(1.0, |scale| scale.0),
    );
    if !cursor_over_oob_panel(Some(cursor), &state, ui) {
        return;
    }
    let Some(cursor) = ui.screen_to_ui(cursor) else {
        return;
    };
    if cursor.y < PANEL_TOP + HEADER_HEIGHT {
        if cursor.x >= PANEL_LEFT + PANEL_WIDTH - 110.0 {
            state.mode = match state.mode {
                OobViewMode::Command => OobViewMode::Detailed,
                OobViewMode::Detailed => OobViewMode::Command,
            };
        }
        return;
    }
    let Some(row_index) = row_index_at_ui_point(cursor, cache.visible_rows.len()) else {
        return;
    };
    let Some(row) = cache.visible_rows.get(row_index).cloned() else {
        return;
    };
    let local_x = cursor.x - PANEL_LEFT;
    let expand_boundary = EXPAND_HIT_WIDTH + row.depth as f32 * INDENT_WIDTH;
    if row.expandable && local_x <= expand_boundary {
        if !state.expanded.insert(row.formation) {
            state.expanded.remove(&row.formation);
        }
        return;
    }

    let preserve_front_line = crate::frontline::selected_front_line_accepts_formation(
        &front_line,
        simulation.state(),
        row.formation,
    );
    let context = select_oob_row(
        &row,
        local_x >= PANEL_WIDTH - HQ_HIT_WIDTH,
        keyboard.pressed(KeyCode::ControlLeft) || keyboard.pressed(KeyCode::ControlRight),
        &simulation,
        OobRowSelection {
            units: &mut selection,
            formations: &mut formation_selection,
            inspector: &mut inspector,
            map_tool: &mut map_tool,
        },
    );
    if !preserve_front_line {
        front_line.cancel();
        front_line.select_order(None);
    }
    combat.close();
    toolbar.activate(if preserve_front_line {
        crate::toolbar::ToolbarContext::FrontLineSelection
    } else {
        context
    });
}

struct OobRowSelection<'a> {
    units: &'a mut MapSelection,
    formations: &'a mut FormationSelection,
    inspector: &'a mut InspectorState,
    map_tool: &'a mut crate::toolbar::ActiveMapTool,
}

fn select_oob_row(
    row: &OobRow,
    select_hq: bool,
    toggle: bool,
    simulation: &SimulationResource,
    selection: OobRowSelection<'_>,
) -> crate::toolbar::ToolbarContext {
    *selection.map_tool = crate::toolbar::ActiveMapTool::None;
    if select_hq
        && let Some(hq) = row.hq
        && let Some(unit) = simulation.unit(hq)
    {
        selection.units.select_unit(hq, unit.faction(), false);
        selection.inspector.focus_unit();
        selection.formations.clear();
        return crate::toolbar::ToolbarContext::UnitSelection;
    }
    if toggle {
        selection.formations.toggle_corps_candidate(
            row.formation,
            simulation.state().oob(),
            simulation.clock().elapsed(),
        );
    } else {
        selection.formations.select(row.formation);
    }
    selection.inspector.focus_formation();
    if selection.formations.is_empty() {
        crate::toolbar::ToolbarContext::Hidden
    } else {
        crate::toolbar::ToolbarContext::FormationSelection
    }
}

#[allow(clippy::type_complexity)]
fn rebuild_panel(
    simulation: Res<SimulationResource>,
    invalidations: Res<PresentationInvalidations>,
    state: Res<OobPanelState>,
    formation_selection: Res<FormationSelection>,
    mut cache: ResMut<OobPanelCache>,
    mut roots: Query<&mut Visibility, With<OobPanelRoot>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<OobPanelHeader>>,
        Query<&mut Text, (With<OobPanelText>, Without<OobPanelHeader>)>,
    )>,
) {
    let tick = simulation.clock().elapsed();
    let operational_revision = simulation.state().operational_membership_revision();
    let hierarchy_stamp = OobHierarchyStamp {
        oob_version: simulation.oob_version(),
        operational_revision,
        expanded: state.expanded.clone(),
        mode: state.mode,
    };
    let hierarchy_changed = hierarchy_needs_rebuild(&cache, &hierarchy_stamp);
    let status_changed = hierarchy_changed
        || cache.status_dirty
        || status_dependencies_changed(&cache, &invalidations);
    let selection_changed = cache.selection_revision != formation_selection.revision();
    let scroll_changed = hierarchy_changed || cache.scroll_row != state.scroll_row;
    let visibility_changed = cache.visible != state.visible;
    if !hierarchy_changed
        && !status_changed
        && !selection_changed
        && !scroll_changed
        && !visibility_changed
    {
        return;
    }
    if visibility_changed && let Ok(mut visibility) = roots.single_mut() {
        *visibility = if state.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    cache.visible = state.visible;
    if !state.visible {
        cache.status_dirty |= status_changed;
        return;
    }

    if hierarchy_changed {
        cache.rows = flatten_rows(
            simulation.state().oob(),
            &state.expanded,
            state.mode,
            tick,
            formation_selection.selected(),
        );
        cache.hierarchy_stamp = Some(hierarchy_stamp);
        #[cfg(test)]
        {
            cache.hierarchy_rebuild_count = cache.hierarchy_rebuild_count.saturating_add(1);
        }
    }
    if hierarchy_changed || scroll_changed {
        let maximum = cache.rows.len().saturating_sub(VIEWPORT_ROWS);
        let start = state.scroll_row.min(maximum);
        cache.visible_rows = cache
            .rows
            .iter()
            .skip(start)
            .take(VIEWPORT_ROWS)
            .cloned()
            .collect();
        cache.scroll_row = state.scroll_row;
    }
    if hierarchy_changed || status_changed || scroll_changed {
        // Only visible rows need presentation aggregates. This keeps a
        // readiness pulse from traversing every descendant set in a large,
        // expanded hierarchy; scrolling computes the newly visible slice.
        let readiness_ids = readiness_unit_ids_for_rows(
            simulation.state().oob(),
            &cache.visible_rows,
            state.mode,
            tick,
        );
        let mut dependencies = BTreeSet::new();
        for row in &mut cache.visible_rows {
            let ids = readiness_ids
                .get(&row.formation)
                .cloned()
                .unwrap_or_default();
            dependencies.extend(ids.iter().copied());
            let readiness = derive_readiness(simulation.state(), ids);
            row.personnel_bps = readiness.personnel_strength_bps;
            row.organisation_bps = readiness.organisation_bps;
        }
        cache.status_dependencies = dependencies;
        cache.status_dirty = false;
        #[cfg(test)]
        {
            cache.status_refresh_count = cache.status_refresh_count.saturating_add(1);
        }
    }
    cache.selection_revision = formation_selection.revision();
    let header = format!(
        "ORDER OF BATTLE   {} | {}",
        if state.mode == OobViewMode::Command {
            "Command"
        } else {
            "Details"
        },
        "O: hide",
    );
    let mut output = String::new();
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
        } else if formation_selection.contains(row.formation) {
            "+"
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
    if let Ok(mut text) = texts.p0().single_mut() {
        **text = header;
    }
    if let Ok(mut text) = texts.p1().single_mut() {
        **text = output;
    }
}

#[cfg(test)]
fn readiness_unit_ids(
    oob: &OrderOfBattle,
    formation: FormationId,
    hq: Option<UnitId>,
    mode: OobViewMode,
    tick: SimTick,
) -> Vec<UnitId> {
    let row = OobRow {
        formation,
        depth: 0,
        expandable: false,
        expanded: false,
        hq,
        label: String::new(),
        personnel_bps: 0,
        organisation_bps: 0,
    };
    readiness_unit_ids_for_rows(oob, &[row], mode, tick)
        .remove(&formation)
        .unwrap_or_default()
}

/// Builds readiness membership for every visible row in one formation pass.
/// Parent and child rows frequently overlap, so calling a descendant traversal
/// for each row would revisit a large subtree many times.
fn readiness_unit_ids_for_rows(
    oob: &OrderOfBattle,
    rows: &[OobRow],
    mode: OobViewMode,
    tick: SimTick,
) -> BTreeMap<FormationId, Vec<UnitId>> {
    let requested = rows
        .iter()
        .map(|row| row.formation)
        .collect::<BTreeSet<_>>();
    let mut result = requested
        .iter()
        .copied()
        .map(|formation| (formation, Vec::new()))
        .collect::<BTreeMap<_, _>>();

    for record in oob.formations() {
        let Some(unit_id) = record.unit() else {
            continue;
        };
        let mut cursor = Some(record);
        while let Some(current) = cursor {
            if mode == OobViewMode::Command && !current.is_active() {
                break;
            }
            if let Some(ids) = result.get_mut(&current.id()) {
                ids.push(unit_id);
            }
            cursor = match mode {
                OobViewMode::Command => oob.effective_parent(current.id(), tick),
                OobViewMode::Detailed => oob.administrative_parent(current.id()),
            };
        }
    }
    for row in rows {
        if let Some(hq) = row.hq
            && let Some(ids) = result.get_mut(&row.formation)
        {
            ids.push(hq);
        }
    }
    for ids in result.values_mut() {
        ids.sort_unstable();
        ids.dedup();
    }
    result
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
    use bevy::prelude::{App, Vec2};

    use super::{
        OobHierarchyStamp, OobPanelCache, OobPanelState, OobRowSelection, OobViewMode,
        flatten_rows, hierarchy_needs_rebuild, readiness_unit_ids, readiness_unit_ids_for_rows,
        rebuild_panel, row_index_at_ui_point, select_oob_row, setup_oob_panel,
        status_dependencies_changed,
    };
    use crate::{
        operational_ui::{FormationSelection, InspectorState},
        selection::MapSelection,
        simulation::{PresentationInvalidations, SimulationResource},
    };
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{FormationId, UnitId, build_provisional_scenario};
    use std::collections::BTreeSet;

    #[test]
    fn readiness_and_position_revisions_do_not_rebuild_hierarchy_geometry() {
        let stamp = OobHierarchyStamp {
            oob_version: 4,
            operational_revision: 9,
            expanded: BTreeSet::from([FormationId::new(100)]),
            mode: OobViewMode::Command,
        };
        let cache = OobPanelCache {
            hierarchy_stamp: Some(stamp.clone()),
            ..Default::default()
        };
        assert!(!hierarchy_needs_rebuild(&cache, &stamp));

        let mut expanded = stamp.clone();
        expanded.expanded.insert(FormationId::new(110));
        assert!(hierarchy_needs_rebuild(&cache, &expanded));
    }

    #[test]
    fn visible_status_dependencies_refresh_only_for_relevant_units() {
        let cache = OobPanelCache {
            status_dependencies: BTreeSet::from([UnitId::new(2), UnitId::new(7)]),
            ..Default::default()
        };
        let mut invalidations = crate::simulation::PresentationInvalidations::default();
        invalidations.mark_unit(UnitId::new(99));
        assert!(!status_dependencies_changed(&cache, &invalidations));

        invalidations.mark_unit(UnitId::new(7));
        assert!(status_dependencies_changed(&cache, &invalidations));
    }

    #[test]
    fn hidden_status_invalidation_is_refreshed_when_the_panel_reopens() {
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(
            build_provisional_scenario(
                generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
            )
            .unwrap(),
        ));
        app.insert_resource(crate::ui_theme::OperationalUiTheme::default());
        app.insert_resource(PresentationInvalidations::default());
        app.insert_resource(FormationSelection::default());
        app.insert_resource(OobPanelState::default());
        app.insert_resource(OobPanelCache::default());
        app.add_systems(bevy::prelude::Startup, setup_oob_panel);
        app.add_systems(bevy::prelude::Update, rebuild_panel);
        app.update();

        let dependency = app
            .world()
            .resource::<OobPanelCache>()
            .status_dependencies
            .iter()
            .next()
            .copied()
            .expect("the visible provisional OOB has readiness dependencies");
        let refreshes_before = app.world().resource::<OobPanelCache>().status_refresh_count;
        app.world_mut().resource_mut::<OobPanelState>().visible = false;
        app.world_mut()
            .resource_mut::<PresentationInvalidations>()
            .mark_unit(dependency);
        app.update();
        assert!(app.world().resource::<OobPanelCache>().status_dirty);

        app.insert_resource(PresentationInvalidations::default());
        app.world_mut().resource_mut::<OobPanelState>().visible = true;
        app.update();

        let cache = app.world().resource::<OobPanelCache>();
        assert!(!cache.status_dirty);
        assert_eq!(cache.status_refresh_count, refreshes_before + 1);
    }

    #[test]
    fn scaled_720p_row_centres_match_authored_visual_line_height() {
        let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1280.0, 720.0), 0.75);
        for row in 0..4 {
            let point_ui = Vec2::new(
                super::PANEL_LEFT + 100.0,
                super::PANEL_TOP + super::HEADER_HEIGHT + (row as f32 + 0.5) * super::ROW_HEIGHT,
            );
            let point_window = ui.ui_to_screen(point_ui).unwrap();
            assert_eq!(
                row_index_at_ui_point(ui.screen_to_ui(point_window).unwrap(), 4),
                Some(row)
            );
        }
        assert_eq!(
            row_index_at_ui_point(
                Vec2::new(
                    super::PANEL_LEFT + 100.0,
                    super::PANEL_TOP + super::HEADER_HEIGHT - 0.5,
                ),
                4,
            ),
            None
        );
    }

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
                FormationId::new(130),
                FormationId::new(112),
                FormationId::new(115),
                FormationId::new(200)
            ]
        );
        assert_eq!(
            state.oob().descendant_unit_ids(FormationId::new(110)),
            (1001..=1009).map(UnitId::new).collect::<Vec<_>>()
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
    fn command_readiness_uses_effective_descendants_while_details_remain_administrative() {
        let state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let formation = FormationId::new(110);
        let hq = Some(UnitId::new(1090));
        assert_eq!(
            readiness_unit_ids(
                state.oob(),
                formation,
                hq,
                OobViewMode::Command,
                ech_sim::SimTick::ZERO,
            ),
            (1001..=1009)
                .map(UnitId::new)
                .chain([UnitId::new(1090)])
                .collect::<Vec<_>>()
        );
        assert_eq!(
            readiness_unit_ids(
                state.oob(),
                formation,
                hq,
                OobViewMode::Detailed,
                ech_sim::SimTick::ZERO,
            ),
            (1001..=1009)
                .map(UnitId::new)
                .chain([UnitId::new(1090)])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn one_pass_visible_readiness_matches_individual_descendant_queries() {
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
            ]),
            OobViewMode::Command,
            ech_sim::SimTick::ZERO,
            None,
        );
        let batched = readiness_unit_ids_for_rows(
            state.oob(),
            &rows,
            OobViewMode::Command,
            ech_sim::SimTick::ZERO,
        );
        for row in rows {
            let mut expected = state
                .oob()
                .effective_descendant_unit_ids(row.formation, ech_sim::SimTick::ZERO);
            expected.extend(row.hq);
            expected.sort_unstable();
            expected.dedup();
            assert_eq!(batched.get(&row.formation), Some(&expected));
        }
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
                FormationId::new(113),
                FormationId::new(114),
                FormationId::new(130),
                FormationId::new(112),
                FormationId::new(115),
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
        let independent_regiment = rows
            .iter()
            .find(|row| row.formation == FormationId::new(112))
            .unwrap();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1001), ech_sim::FactionId::SideA, false);
        let mut formation_selection = FormationSelection::default();
        let mut inspector = InspectorState::default();
        let mut map_tool = crate::toolbar::ActiveMapTool::Attack;

        select_oob_row(
            division,
            false,
            false,
            &simulation,
            OobRowSelection {
                units: &mut selection,
                formations: &mut formation_selection,
                inspector: &mut inspector,
                map_tool: &mut map_tool,
            },
        );
        assert_eq!(formation_selection.selected(), Some(FormationId::new(110)));
        assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            vec![UnitId::new(1001)]
        );

        select_oob_row(
            independent_regiment,
            false,
            true,
            &simulation,
            OobRowSelection {
                units: &mut selection,
                formations: &mut formation_selection,
                inspector: &mut inspector,
                map_tool: &mut map_tool,
            },
        );
        assert_eq!(
            formation_selection.iter().collect::<Vec<_>>(),
            vec![FormationId::new(110), FormationId::new(112)]
        );
        select_oob_row(
            independent_regiment,
            false,
            true,
            &simulation,
            OobRowSelection {
                units: &mut selection,
                formations: &mut formation_selection,
                inspector: &mut inspector,
                map_tool: &mut map_tool,
            },
        );
        assert_eq!(
            formation_selection.iter().collect::<Vec<_>>(),
            vec![FormationId::new(110)]
        );

        map_tool = crate::toolbar::ActiveMapTool::Move;
        select_oob_row(
            division,
            true,
            false,
            &simulation,
            OobRowSelection {
                units: &mut selection,
                formations: &mut formation_selection,
                inspector: &mut inspector,
                map_tool: &mut map_tool,
            },
        );
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            vec![UnitId::new(1090)]
        );
        assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
    }
}
