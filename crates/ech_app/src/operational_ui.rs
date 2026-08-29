use std::collections::BTreeSet;

use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::{FormationId, FormationKind, GameCommand, OrderStatus, SimTick, UnitId};

use crate::{
    oob_panel::OobPanelState,
    selection::MapSelection,
    simulation::{CommandQueue, PresentationInvalidations, SimulationResource},
};

const INSPECTOR_LEFT: f32 = 12.0;
const INSPECTOR_BOTTOM: f32 = 12.0;
const INSPECTOR_WIDTH: f32 = 380.0;
const INSPECTOR_HEIGHT: f32 = 250.0;
const ORDER_STRIP_BOTTOM: f32 = 12.0;
const ORDER_STRIP_WIDTH: f32 = 560.0;
const ORDER_STRIP_HEIGHT: f32 = 82.0;

pub(crate) struct OperationalUiPlugin;

impl Plugin for OperationalUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FormationSelection>()
            .init_resource::<InspectorState>()
            .init_resource::<FormationSummaryCache>()
            .init_resource::<DebugOverlayState>()
            .add_systems(Startup, setup_operational_ui)
            .add_systems(
                Update,
                (toggle_debug_overlay, handle_order_strip_click).chain(),
            )
            .add_systems(
                PostUpdate,
                (update_summary_cache, update_inspector, update_order_strip).chain(),
            );
    }
}

/// Client-local formation selection, separate from authoritative and unit selection state.
#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct FormationSelection {
    selected: Option<FormationId>,
    revision: u64,
}

impl FormationSelection {
    pub(crate) const fn selected(&self) -> Option<FormationId> {
        self.selected
    }

    pub(crate) fn select(&mut self, id: FormationId) {
        if self.selected != Some(id) {
            self.selected = Some(id);
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum InspectorFocus {
    #[default]
    Unit,
    Formation,
}

#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct InspectorState {
    focus: InspectorFocus,
}

impl InspectorState {
    pub(crate) const fn focus(&self) -> InspectorFocus {
        self.focus
    }

    pub(crate) fn focus_formation(&mut self) {
        self.focus = InspectorFocus::Formation;
    }

    pub(crate) fn focus_unit(&mut self) {
        self.focus = InspectorFocus::Unit;
    }
}

#[derive(Component)]
struct InspectorText;

#[derive(Component)]
struct OrderStripText;

/// Marks optional development diagnostics controlled by F3.
#[derive(Component)]
pub(crate) struct DevelopmentReadout;

#[derive(Clone, Copy, Debug, Default, Resource)]
struct DebugOverlayState {
    visible: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct FormationSummary {
    formation: FormationId,
    label: String,
    kind: FormationKind,
    administrative_parent: Option<String>,
    operational_parent: Option<String>,
    hq: Option<(UnitId, ech_core::MicroHexCoord, Option<OrderStatus>)>,
    organic_units: usize,
    attached_units: usize,
    detached_units: usize,
    idle_units: usize,
    moving_units: usize,
    blocked_units: usize,
    engaged_units: usize,
    current_strength: u32,
    maximum_strength: u32,
    current_organisation: u32,
    maximum_organisation: u32,
    organic: Vec<String>,
    attached: Vec<String>,
    detached: Vec<String>,
    dependencies: BTreeSet<UnitId>,
}

#[derive(Resource)]
struct FormationSummaryCache {
    selection_revision: u64,
    oob_version: u64,
    operational_revision: u64,
    summary: Option<FormationSummary>,
    rebuild_count: u64,
}

impl Default for FormationSummaryCache {
    fn default() -> Self {
        Self {
            selection_revision: u64::MAX,
            oob_version: u64::MAX,
            operational_revision: u64::MAX,
            summary: None,
            rebuild_count: 0,
        }
    }
}

pub(crate) fn cursor_over_inspector(cursor: Option<Vec2>, window_height: f32) -> bool {
    cursor.is_some_and(|cursor| {
        cursor.is_finite()
            && cursor.x >= INSPECTOR_LEFT
            && cursor.x <= INSPECTOR_LEFT + INSPECTOR_WIDTH
            && cursor.y >= window_height - INSPECTOR_BOTTOM - INSPECTOR_HEIGHT
            && cursor.y <= window_height - INSPECTOR_BOTTOM
    })
}

fn order_strip_left(_window_width: f32) -> f32 {
    404.0
}

pub(crate) fn cursor_over_order_strip(
    cursor: Option<Vec2>,
    window_width: f32,
    window_height: f32,
) -> bool {
    cursor.is_some_and(|cursor| {
        let left = order_strip_left(window_width);
        cursor.is_finite()
            && cursor.x >= left
            && cursor.x <= left + ORDER_STRIP_WIDTH
            && cursor.y >= window_height - ORDER_STRIP_BOTTOM - ORDER_STRIP_HEIGHT
            && cursor.y <= window_height - ORDER_STRIP_BOTTOM
    })
}

pub(crate) fn cursor_over_operational_ui(
    cursor: Option<Vec2>,
    window_width: f32,
    window_height: f32,
    panel: &OobPanelState,
) -> bool {
    crate::clock::cursor_over_clock_panel(cursor, window_width)
        || crate::oob_panel::cursor_over_oob_panel(cursor, window_width, panel)
        || cursor_over_inspector(cursor, window_height)
        || cursor_over_order_strip(cursor, window_width, window_height)
}

fn setup_operational_ui(mut commands: Commands) {
    commands.spawn((
        Name::new("Formation and unit inspector"),
        InspectorText,
        Text::new("INSPECTOR\n\nSelect a unit or formation"),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: px(INSPECTOR_LEFT),
            bottom: px(INSPECTOR_BOTTOM),
            width: px(INSPECTOR_WIDTH),
            height: px(INSPECTOR_HEIGHT),
            padding: UiRect::all(px(10.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.05, 0.07, 0.88)),
    ));

    commands.spawn((
        Name::new("Contextual order strip"),
        OrderStripText,
        Text::new("ORDERS\n[SELECT UNITS]  [HALT DISABLED]  GROUP MOVE UNAVAILABLE"),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: px(404.0),
            bottom: px(ORDER_STRIP_BOTTOM),
            width: px(ORDER_STRIP_WIDTH),
            height: px(ORDER_STRIP_HEIGHT),
            padding: UiRect::all(px(10.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.05, 0.07, 0.9)),
    ));
}

fn toggle_debug_overlay(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<DebugOverlayState>,
    mut readouts: Query<&mut Visibility, With<DevelopmentReadout>>,
) {
    if !keyboard.just_pressed(KeyCode::F3) {
        return;
    }
    state.visible = !state.visible;
    for mut visibility in &mut readouts {
        *visibility = if state.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn handle_order_strip_click(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    formation_selection: Res<FormationSelection>,
    simulation: Res<SimulationResource>,
    mut unit_selection: ResMut<MapSelection>,
    mut queue: ResMut<CommandQueue>,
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
    if !cursor_over_order_strip(Some(cursor), window.width(), window.height()) {
        return;
    }
    let local_x = cursor.x - order_strip_left(window.width());
    if local_x < 180.0 {
        if let Some(formation) = formation_selection.selected() {
            let additive =
                keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
            select_descendant_units(formation, additive, &simulation, &mut unit_selection);
        }
    } else if local_x < 330.0
        && let Some(unit_id) = unit_selection.single_selected_unit()
        && simulation
            .order(unit_id)
            .is_some_and(|order| order.status().is_active())
    {
        queue.push(GameCommand::ClearMovementPlan { unit_id });
    }
}

fn select_descendant_units(
    formation: FormationId,
    additive: bool,
    simulation: &SimulationResource,
    selection: &mut MapSelection,
) {
    let ids = simulation.state().oob().descendant_unit_ids(formation);
    selection.select_units(&ids, simulation, additive);
}

fn update_summary_cache(
    simulation: Res<SimulationResource>,
    selection: Res<FormationSelection>,
    invalidations: Res<PresentationInvalidations>,
    mut cache: ResMut<FormationSummaryCache>,
) {
    let tick = simulation.clock().elapsed();
    let operational_revision = simulation.state().oob().operational_revision_at(tick);
    let dependencies_changed = cache
        .summary
        .as_ref()
        .is_some_and(|summary| summary_dependencies_changed(summary, &invalidations));
    let needs_rebuild = cache.selection_revision != selection.revision()
        || cache.oob_version != simulation.oob_version()
        || cache.operational_revision != operational_revision
        || dependencies_changed;
    if !needs_rebuild {
        return;
    }
    cache.selection_revision = selection.revision();
    cache.oob_version = simulation.oob_version();
    cache.operational_revision = operational_revision;
    cache.summary = selection
        .selected()
        .and_then(|id| build_formation_summary(&simulation, id, tick));
    cache.rebuild_count = cache.rebuild_count.saturating_add(1);
}

fn summary_dependencies_changed(
    summary: &FormationSummary,
    invalidations: &PresentationInvalidations,
) -> bool {
    invalidations
        .changed_units()
        .iter()
        .any(|unit| summary.dependencies.contains(unit))
}

fn build_formation_summary(
    simulation: &SimulationResource,
    formation: FormationId,
    tick: SimTick,
) -> Option<FormationSummary> {
    let oob = simulation.state().oob();
    let record = oob.formation(formation)?;
    let mut subtree = BTreeSet::new();
    let mut stack = vec![formation];
    while let Some(id) = stack.pop() {
        if subtree.insert(id) {
            stack.extend(oob.children(id).map(|child| child.id()));
        }
    }

    let organic_ids = oob
        .descendant_unit_ids(formation)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut attached_ids = BTreeSet::new();
    let mut detached_ids = BTreeSet::new();
    let mut attached = Vec::new();
    let mut detached = Vec::new();
    for candidate in oob.formations() {
        let Some(assignment) = oob.active_operational_assignment(candidate.id(), tick) else {
            continue;
        };
        let assignee_inside = subtree.contains(&candidate.id());
        let parent_inside = subtree.contains(&assignment.operational_parent);
        if !assignee_inside && parent_inside {
            attached.push(candidate.technical_label().to_owned());
            attached_ids.extend(oob.descendant_unit_ids(candidate.id()));
        } else if assignee_inside && candidate.id() != formation && !parent_inside {
            detached.push(candidate.technical_label().to_owned());
            detached_ids.extend(oob.descendant_unit_ids(candidate.id()));
        }
    }
    attached.sort();
    detached.sort();

    let effective_ids = organic_ids
        .difference(&detached_ids)
        .copied()
        .chain(attached_ids.iter().copied())
        .collect::<BTreeSet<_>>();
    let mut idle_units = 0;
    let mut moving_units = 0;
    let mut blocked_units = 0;
    let mut engaged_units = 0;
    let mut current_strength = 0_u32;
    let mut maximum_strength = 0_u32;
    let mut current_organisation = 0_u32;
    let mut maximum_organisation = 0_u32;
    for unit in &effective_ids {
        if let Some(record) = simulation.unit(*unit) {
            current_strength =
                current_strength.saturating_add(u32::from(record.strength().value()));
            maximum_strength =
                maximum_strength.saturating_add(u32::from(record.maximum_strength().value()));
            current_organisation =
                current_organisation.saturating_add(u32::from(record.organisation().value()));
            maximum_organisation = maximum_organisation
                .saturating_add(u32::from(record.maximum_organisation().value()));
        }
        if simulation.state().engagement_for_unit(*unit).is_some() {
            engaged_units += 1;
            continue;
        }
        match simulation.order(*unit).map(|order| order.status()) {
            Some(OrderStatus::Waiting | OrderStatus::Moving) => moving_units += 1,
            Some(OrderStatus::Blocked) => blocked_units += 1,
            _ => idle_units += 1,
        }
    }

    let administrative_parent = oob
        .administrative_parent(formation)
        .map(|parent| parent.technical_label().to_owned());
    let operational_parent = oob
        .active_operational_assignment(formation, tick)
        .filter(|assignment| record.administrative_parent() != Some(assignment.operational_parent))
        .and_then(|assignment| oob.formation(assignment.operational_parent))
        .map(|parent| parent.technical_label().to_owned());
    let hq = record.hq_unit().and_then(|id| {
        simulation.unit(id).map(|unit| {
            (
                id,
                unit.position(),
                simulation.order(id).map(|order| order.status()),
            )
        })
    });
    let mut dependencies = effective_ids;
    dependencies.extend(organic_ids.iter().copied());
    if let Some((hq, _, _)) = hq {
        dependencies.insert(hq);
    }

    Some(FormationSummary {
        formation,
        label: record.technical_label().to_owned(),
        kind: record.kind(),
        administrative_parent,
        operational_parent,
        hq,
        organic_units: organic_ids.len(),
        attached_units: attached_ids.len(),
        detached_units: detached_ids.len(),
        idle_units,
        moving_units,
        blocked_units,
        engaged_units,
        current_strength,
        maximum_strength,
        current_organisation,
        maximum_organisation,
        organic: oob
            .children(formation)
            .map(|child| child.technical_label().to_owned())
            .collect(),
        attached,
        detached,
        dependencies,
    })
}

fn update_inspector(
    cache: Res<FormationSummaryCache>,
    focus: Res<InspectorState>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut text: Query<&mut Text, With<InspectorText>>,
) {
    let output = if focus.focus == InspectorFocus::Formation {
        cache.summary.as_ref().map_or_else(
            || "FORMATION INSPECTOR\n\nSelect a formation".to_owned(),
            |summary| formation_summary_text(summary, selection.units().len()),
        )
    } else if let Some(id) = selection.selected_unit() {
        if let Some(unit) = simulation.unit(id) {
            let status = simulation.state().engagement_for_unit(id).map_or_else(
                || {
                    simulation.order(id).map_or("Idle".to_owned(), |order| {
                        order_status_label(order.status()).to_owned()
                    })
                },
                |combat_id| {
                    simulation.state().combat(combat_id).map_or_else(
                        || "Engaged".to_owned(),
                        |combat| {
                            format!(
                                "Engaged in {combat_id} at ({}, {})",
                                combat.target().q(),
                                combat.target().r()
                            )
                        },
                    )
                },
            );
            format!(
                "UNIT INSPECTOR\n\n{} [{}]\nFaction: {:?}\nLocation: ({}, {})\nOrder: {status}\nStrength: {}/{}\nOrganisation: {}/{}\nDisposition: {:?}\nSelected units: {}",
                unit.technical_label(),
                id,
                unit.faction(),
                unit.position().q(),
                unit.position().r(),
                unit.strength().value(),
                unit.maximum_strength().value(),
                unit.organisation().value(),
                unit.maximum_organisation().value(),
                unit.disposition(),
                selection.units().len()
            )
        } else {
            "UNIT INSPECTOR\n\nSelected unit is unavailable".to_owned()
        }
    } else {
        "INSPECTOR\n\nSelect a unit or formation".to_owned()
    };
    if let Ok(mut current) = text.single_mut()
        && current.as_str() != output
    {
        **current = output;
    }
}

fn formation_summary_text(summary: &FormationSummary, selection_count: usize) -> String {
    let admin = summary.administrative_parent.as_deref().unwrap_or("None");
    let operational = summary
        .operational_parent
        .as_deref()
        .unwrap_or("Administrative");
    let hq = summary.hq.map_or_else(
        || "None".to_owned(),
        |(id, coordinate, status)| {
            format!(
                "{} at ({}, {}) - {}",
                id,
                coordinate.q(),
                coordinate.r(),
                status.map_or("Idle", order_status_label)
            )
        },
    );
    format!(
        "FORMATION INSPECTOR\n\n{} [{}] ({})\nAdmin: {admin}\nOperational: {operational}\nHQ: {hq}\nOrganic {}  Attached {}  Detached {}\nIdle {}  Moving {}  Blocked {}  Engaged {}\nStrength {}/{}  Organisation {}/{}\nSelected units: {}\nOrganic: {}\nAttached: {}\nDetached: {}",
        summary.label,
        summary.formation,
        summary.kind.technical_label(),
        summary.organic_units,
        summary.attached_units,
        summary.detached_units,
        summary.idle_units,
        summary.moving_units,
        summary.blocked_units,
        summary.engaged_units,
        summary.current_strength,
        summary.maximum_strength,
        summary.current_organisation,
        summary.maximum_organisation,
        selection_count,
        composition_label(&summary.organic),
        composition_label(&summary.attached),
        composition_label(&summary.detached),
    )
}

fn composition_label(entries: &[String]) -> String {
    if entries.is_empty() {
        "None".to_owned()
    } else {
        entries.join(", ")
    }
}

fn order_status_label(status: OrderStatus) -> &'static str {
    match status {
        OrderStatus::Waiting => "Waiting",
        OrderStatus::Moving => "Moving",
        OrderStatus::Blocked => "Blocked",
        OrderStatus::Completed => "Completed",
        OrderStatus::Cancelled => "Cancelled",
    }
}

fn update_order_strip(
    formation_selection: Res<FormationSelection>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut text: Query<&mut Text, With<OrderStripText>>,
) {
    let descendants = formation_selection.selected().map_or(0, |id| {
        simulation.state().oob().descendant_unit_ids(id).len()
    });
    let select_label = if descendants == 0 {
        "SELECT UNITS DISABLED".to_owned()
    } else {
        format!("SELECT {descendants} UNITS")
    };
    let (halt, status) = if selection.units().len() > 1 {
        ("HALT DISABLED", "Group movement unavailable".to_owned())
    } else if let Some(id) = selection.single_selected_unit() {
        let status = simulation
            .order(id)
            .map_or("Idle", |order| order_status_label(order.status()));
        let halt = if simulation
            .order(id)
            .is_some_and(|order| order.status().is_active())
        {
            "HALT"
        } else {
            "HALT DISABLED"
        };
        (halt, format!("Unit {id}: {status}"))
    } else {
        ("HALT DISABLED", "No unit selected".to_owned())
    };
    let output = format!("ORDERS\n[{select_label}]  [{halt}]  [GROUP MOVE DISABLED]\n{status}");
    if let Ok(mut current) = text.single_mut()
        && current.as_str() != output
    {
        **current = output;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::SimulationResource;
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{
        CommandResult, FactionId, FormationId, GameCommand, MovementProfile, Unit,
        build_provisional_scenario,
    };

    fn simulation() -> SimulationResource {
        SimulationResource::new(
            build_provisional_scenario(
                generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
            )
            .unwrap(),
        )
    }

    #[test]
    fn formation_summary_reflects_detached_operational_regiment() {
        let simulation = simulation();
        let summary =
            build_formation_summary(&simulation, FormationId::new(110), SimTick::ZERO).unwrap();
        assert_eq!(summary.organic_units, 4);
        assert_eq!(summary.detached_units, 2);
        assert_eq!(summary.attached_units, 0);
        assert_eq!(summary.idle_units, 2);
        assert_eq!(summary.detached, vec!["A Regiment 2"]);
    }

    #[test]
    fn ui_regions_consume_inspector_and_order_strip_input() {
        assert!(cursor_over_inspector(Some(Vec2::new(20.0, 600.0)), 720.0));
        assert!(cursor_over_order_strip(
            Some(Vec2::new(500.0, 680.0)),
            1280.0,
            720.0
        ));
    }

    #[test]
    fn summary_cache_does_not_require_unconditional_rebuilds() {
        let simulation = simulation();
        let summary =
            build_formation_summary(&simulation, FormationId::new(110), SimTick::ZERO).unwrap();
        let mut invalidations = PresentationInvalidations::default();
        invalidations.mark_unit(UnitId::new(2001));
        assert!(!summary_dependencies_changed(&summary, &invalidations));
        invalidations.mark_unit(UnitId::new(1001));
        assert!(summary_dependencies_changed(&summary, &invalidations));
    }

    #[test]
    fn descendant_unit_selection_is_explicit_and_excludes_hq() {
        let simulation = simulation();
        let mut selection = MapSelection::default();
        select_descendant_units(FormationId::new(110), false, &simulation, &mut selection);
        assert_eq!(selection.units().len(), 4);
        assert!(!selection.units().contains(UnitId::new(1090)));
    }

    #[test]
    fn moving_and_blocked_counts_follow_authoritative_orders() {
        let destination = ech_core::MicroHexCoord::new(-2, -2);
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        for id in 9001..=9003 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    format!("STACK-{id}"),
                    destination,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        let mut simulation = SimulationResource::new(state);
        for unit_id in [UnitId::new(1001), UnitId::new(1002)] {
            assert!(matches!(
                simulation.apply_command(&GameCommand::ReplaceMovementPlan {
                    unit_id,
                    destination,
                }),
                CommandResult::MovementPlanReplaced { .. }
            ));
        }
        let waiting =
            build_formation_summary(&simulation, FormationId::new(110), SimTick::ZERO).unwrap();
        assert_eq!(waiting.moving_units, 2);
        for _ in 0..100 {
            simulation.advance_one_tick();
        }
        let blocked = build_formation_summary(
            &simulation,
            FormationId::new(110),
            simulation.clock().elapsed(),
        )
        .unwrap();
        assert_eq!(blocked.blocked_units, 1);
    }

    #[test]
    fn debug_readouts_toggle_with_f3() {
        let mut app = App::new();
        app.init_resource::<DebugOverlayState>()
            .insert_resource(ButtonInput::<KeyCode>::default())
            .add_systems(Update, toggle_debug_overlay);
        let entity = app
            .world_mut()
            .spawn((DevelopmentReadout, Visibility::Hidden))
            .id();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F3);
        app.update();
        assert!(app.world().resource::<DebugOverlayState>().visible);
        assert_eq!(
            app.world().entity(entity).get::<Visibility>(),
            Some(&Visibility::Visible)
        );
    }

    #[test]
    fn additive_descendant_selection_rejects_the_opposing_faction() {
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(2001), FactionId::SideB, false);
        let simulation = simulation();
        select_descendant_units(FormationId::new(110), true, &simulation, &mut selection);
        assert_eq!(selection.units().faction(), Some(FactionId::SideB));
        assert_eq!(selection.units().len(), 1);
    }
}
