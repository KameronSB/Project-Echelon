use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use ech_core::MicroHexCoord;
use ech_sim::{
    CommandResult, DEFAULT_PLANNING_HORIZON, GameState, InvalidDestinationReason,
    MINUTES_PER_SIMULATION_TICK, OrderStatus, PlannedRoute, ReachableArea, RoutePlan, TravelTicks,
    UnitId, plan_route, reachable_area,
};

use crate::{
    map_layout::micro_hex_center_xz,
    selection::{MapSelection, SelectionResolved},
    simulation::SimulationResource,
    terrain::{TerrainTile, elevation_to_world_height},
};

pub(crate) struct MovementPresentationPlugin;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
struct MovementPreviewResolved;

impl Plugin for MovementPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MovementPlanningSettings>()
            .init_resource::<MovementPreview>()
            .init_resource::<OrderPresentation>()
            .init_resource::<RouteArrowConfig>()
            .init_resource::<RouteArrowCache>()
            .add_systems(Startup, setup_movement_presentation)
            .add_systems(
                PostUpdate,
                update_movement_preview
                    .after(SelectionResolved)
                    .in_set(MovementPreviewResolved),
            )
            .add_systems(
                PostUpdate,
                (
                    apply_map_highlighting,
                    update_route_arrows,
                    update_movement_readout,
                    update_order_presentation,
                )
                    .after(MovementPreviewResolved),
            );
    }
}

/// Presentation configuration passed explicitly into authoritative queries.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Resource)]
pub(crate) struct MovementPlanningSettings {
    pub(crate) horizon: TravelTicks,
}

impl Default for MovementPlanningSettings {
    fn default() -> Self {
        Self {
            horizon: DEFAULT_PLANNING_HORIZON,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
enum RoutePreview {
    #[default]
    NoSelectedUnit,
    GroupMovementDeferred,
    AwaitingDestination,
    InvalidUnit,
    InvalidDestination(InvalidDestinationReason),
    Blocked(UnitId),
    Unreachable,
    Found(PlannedRoute),
}

impl RoutePreview {
    const fn is_unavailable(&self) -> bool {
        matches!(
            self,
            Self::InvalidUnit | Self::InvalidDestination(_) | Self::Blocked(_) | Self::Unreachable
        )
    }
}

/// Cached, presentation-only result for the current selected unit and hover.
#[derive(Clone, Debug, Default, Resource)]
struct MovementPreview {
    selected_unit: Option<UnitId>,
    selection_count: usize,
    hovered: Option<MicroHexCoord>,
    horizon: TravelTicks,
    reachable: Option<ReachableArea>,
    route: RoutePreview,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MapHighlight {
    Base,
    Hovered,
    HoveredUnavailable,
    Selected,
}

#[derive(Resource)]
struct MapHighlightMaterials {
    hovered: Handle<StandardMaterial>,
    hovered_unavailable: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

#[derive(Component)]
struct MovementReadout;

#[derive(Component)]
struct OrderStatusReadout;

/// Central presentation-only route geometry and colour configuration.
#[derive(Clone, Debug, Resource)]
pub(crate) struct RouteArrowConfig {
    pub(crate) ribbon_width: f32,
    pub(crate) arrowhead_size: f32,
    pub(crate) terrain_height_offset: f32,
    pub(crate) waypoint_marker_size: f32,
    pub(crate) preview_colour: Color,
    pub(crate) waiting_colour: Color,
    pub(crate) moving_colour: Color,
    pub(crate) blocked_colour: Color,
}

impl Default for RouteArrowConfig {
    fn default() -> Self {
        Self {
            ribbon_width: 0.16,
            arrowhead_size: 0.42,
            terrain_height_offset: 0.12,
            waypoint_marker_size: 0.26,
            preview_colour: Color::srgb(0.3, 0.82, 1.0),
            waiting_colour: Color::srgb(1.0, 0.78, 0.2),
            moving_colour: Color::srgb(0.2, 0.95, 0.45),
            blocked_colour: Color::srgb(1.0, 0.18, 0.12),
        }
    }
}

impl RouteArrowConfig {
    fn validate(&self) -> Result<(), &'static str> {
        if !self.ribbon_width.is_finite() || self.ribbon_width <= 0.0 {
            return Err("ribbon width must be positive");
        }
        if !self.arrowhead_size.is_finite() || self.arrowhead_size <= 0.0 {
            return Err("arrowhead size must be positive");
        }
        if !self.waypoint_marker_size.is_finite() || self.waypoint_marker_size <= 0.0 {
            return Err("waypoint marker size must be positive");
        }
        if !self.terrain_height_offset.is_finite() || self.terrain_height_offset < 0.0 {
            return Err("terrain height offset must be finite and non-negative");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
enum RouteArrowSurface {
    Preview,
    Active,
}

#[derive(Resource)]
struct RouteArrowMaterials {
    preview: Handle<StandardMaterial>,
    waiting: Handle<StandardMaterial>,
    moving: Handle<StandardMaterial>,
    blocked: Handle<StandardMaterial>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct RouteArrowStamp {
    selected: Option<UnitId>,
    preview_path: Vec<MicroHexCoord>,
    unit_coordinate: Option<MicroHexCoord>,
    plan_revision: Option<u64>,
    status: Option<OrderStatus>,
}

#[derive(Default, Resource)]
struct RouteArrowCache {
    stamp: Option<RouteArrowStamp>,
    rebuild_count: u64,
}

fn setup_movement_presentation(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    config: Res<RouteArrowConfig>,
) {
    if let Err(reason) = config.validate() {
        error!("invalid route-arrow configuration: {reason}");
    }
    commands.insert_resource(MapHighlightMaterials {
        hovered: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.72, 0.12),
            unlit: true,
            ..default()
        }),
        hovered_unavailable: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.26, 0.12),
            unlit: true,
            ..default()
        }),
        selected: materials.add(StandardMaterial {
            base_color: Color::srgb(0.1, 0.82, 0.95),
            unlit: true,
            ..default()
        }),
    });

    let route_materials = RouteArrowMaterials {
        preview: route_material(&mut materials, config.preview_colour),
        waiting: route_material(&mut materials, config.waiting_colour),
        moving: route_material(&mut materials, config.moving_colour),
        blocked: route_material(&mut materials, config.blocked_colour),
    };
    for surface in [RouteArrowSurface::Preview, RouteArrowSurface::Active] {
        commands.spawn((
            Name::new(match surface {
                RouteArrowSurface::Preview => "Movement route preview",
                RouteArrowSurface::Active => "Authoritative movement route",
            }),
            Mesh3d(meshes.add(empty_route_mesh())),
            MeshMaterial3d(match surface {
                RouteArrowSurface::Preview => route_materials.preview.clone(),
                RouteArrowSurface::Active => route_materials.waiting.clone(),
            }),
            Transform::default(),
            Visibility::Hidden,
            surface,
        ));
    }
    commands.insert_resource(route_materials);

    commands.spawn((
        Name::new("Movement route readout"),
        Text::new(movement_readout(
            None,
            DEFAULT_PLANNING_HORIZON,
            &RoutePreview::NoSelectedUnit,
        )),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(138),
            left: px(404),
            ..default()
        },
        crate::operational_ui::DevelopmentReadout,
        Visibility::Hidden,
        MovementReadout,
    ));

    commands.spawn((
        Name::new("Order status readout"),
        Text::new("No active order"),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(180),
            left: px(404),
            ..default()
        },
        crate::operational_ui::DevelopmentReadout,
        Visibility::Hidden,
        OrderStatusReadout,
    ));
}

fn update_movement_preview(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    settings: Res<MovementPlanningSettings>,
    mut preview: ResMut<MovementPreview>,
) {
    let selected_unit = selection.single_selected_unit();
    let selection_count = selection.units().len();
    let hovered = selection.hovered();
    let planning_changed = preview.selected_unit != selected_unit
        || preview.selection_count != selection_count
        || preview.horizon != settings.horizon;
    let destination_changed = preview.hovered != hovered;
    if !planning_changed && !destination_changed {
        return;
    }

    if planning_changed {
        preview.reachable = selected_unit
            .and_then(|unit_id| reachable_area(simulation.state(), unit_id, settings.horizon).ok());
    }
    preview.route = if selection_count > 1 {
        RoutePreview::GroupMovementDeferred
    } else {
        query_route_preview(simulation.state(), selected_unit, hovered, settings.horizon)
    };
    preview.selected_unit = selected_unit;
    preview.selection_count = selection_count;
    preview.hovered = hovered;
    preview.horizon = settings.horizon;
}

fn query_route_preview(
    state: &GameState,
    selected_unit: Option<UnitId>,
    hovered: Option<MicroHexCoord>,
    horizon: TravelTicks,
) -> RoutePreview {
    let Some(unit_id) = selected_unit else {
        return RoutePreview::NoSelectedUnit;
    };
    let Some(destination) = hovered else {
        return if state.unit(unit_id).is_some() {
            RoutePreview::AwaitingDestination
        } else {
            RoutePreview::InvalidUnit
        };
    };

    match plan_route(state, unit_id, destination, horizon) {
        Err(_) => RoutePreview::InvalidUnit,
        Ok(RoutePlan::InvalidDestination { reason, .. }) => {
            RoutePreview::InvalidDestination(reason)
        }
        Ok(RoutePlan::BlockedDestination { occupant, .. }) => RoutePreview::Blocked(occupant),
        Ok(RoutePlan::Unreachable { .. }) => RoutePreview::Unreachable,
        Ok(RoutePlan::Found(route)) => RoutePreview::Found(route),
    }
}

fn apply_map_highlighting(
    selection: Res<MapSelection>,
    preview: Res<MovementPreview>,
    simulation: Res<SimulationResource>,
    highlight_materials: Res<MapHighlightMaterials>,
    mut tiles: Query<(&TerrainTile, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !selection.is_changed()
        && !preview.is_changed()
        && !highlight_materials.is_changed()
        && !simulation.is_changed()
    {
        return;
    }

    for (tile, mut material) in &mut tiles {
        let desired = match map_highlight(
            selection.selected(),
            selection.hovered(),
            tile.coord(),
            &preview,
        ) {
            MapHighlight::Base => tile.base_material(),
            MapHighlight::Hovered => highlight_materials.hovered.clone(),
            MapHighlight::HoveredUnavailable => highlight_materials.hovered_unavailable.clone(),
            MapHighlight::Selected => highlight_materials.selected.clone(),
        };
        if material.0 != desired {
            material.0 = desired;
        }
    }
}

fn map_highlight(
    selected: Option<MicroHexCoord>,
    hovered: Option<MicroHexCoord>,
    coordinate: MicroHexCoord,
    preview: &MovementPreview,
) -> MapHighlight {
    if selected == Some(coordinate) {
        MapHighlight::Selected
    } else if hovered == Some(coordinate) && preview.route.is_unavailable() {
        MapHighlight::HoveredUnavailable
    } else if hovered == Some(coordinate) {
        MapHighlight::Hovered
    } else {
        MapHighlight::Base
    }
}

fn route_material(
    materials: &mut Assets<StandardMaterial>,
    colour: Color,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: colour,
        unlit: true,
        cull_mode: None,
        ..default()
    })
}

fn empty_route_mesh() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new())
    .with_inserted_indices(Indices::U32(Vec::new()))
}

#[allow(clippy::too_many_arguments)]
fn update_route_arrows(
    selection: Res<MapSelection>,
    preview: Res<MovementPreview>,
    simulation: Res<SimulationResource>,
    config: Res<RouteArrowConfig>,
    route_materials: Res<RouteArrowMaterials>,
    mut cache: ResMut<RouteArrowCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: Query<(
        &RouteArrowSurface,
        &Mesh3d,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Visibility,
    )>,
) {
    let selected = selection.single_selected_unit();
    let preview_path = match &preview.route {
        RoutePreview::Found(route) => route.path().to_vec(),
        _ => Vec::new(),
    };
    let unit_coordinate = selected.and_then(|id| simulation.unit(id).map(|unit| unit.position()));
    let plan = selected.and_then(|id| simulation.order(id));
    let stamp = RouteArrowStamp {
        selected,
        preview_path: preview_path.clone(),
        unit_coordinate,
        plan_revision: plan.map(|plan| plan.revision()),
        status: plan.map(|plan| plan.status()),
    };
    if !route_arrow_needs_rebuild(&cache, &stamp, config.is_changed()) {
        return;
    }
    cache.stamp = Some(stamp);
    cache.rebuild_count = cache.rebuild_count.saturating_add(1);

    let active_path = plan.map_or(&[][..], |plan| plan.remaining_path());
    let waypoints = plan
        .map(|plan| {
            plan.waypoints()
                .map(|waypoint| waypoint.coordinate())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let active_visible = plan.is_some_and(|plan| {
        plan.status().is_active() && (!active_path.is_empty() || !waypoints.is_empty())
    });
    let active_material = match plan.map(|plan| plan.status()) {
        Some(OrderStatus::Blocked) => route_materials.blocked.clone(),
        Some(OrderStatus::Moving) => route_materials.moving.clone(),
        _ => route_materials.waiting.clone(),
    };

    for (surface, mesh_handle, mut material, mut visibility) in &mut surfaces {
        let (path, markers, visible, desired_material) = match surface {
            RouteArrowSurface::Preview => (
                preview_path.as_slice(),
                &[][..],
                !preview_path.is_empty(),
                route_materials.preview.clone(),
            ),
            RouteArrowSurface::Active => (
                active_path,
                waypoints.as_slice(),
                active_visible,
                active_material.clone(),
            ),
        };
        if let Some(mut mesh) = meshes.get_mut(&mesh_handle.0) {
            *mesh = build_route_mesh(simulation.state(), path, markers, &config);
        }
        material.0 = desired_material;
        *visibility = if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn route_arrow_needs_rebuild(
    cache: &RouteArrowCache,
    stamp: &RouteArrowStamp,
    config_changed: bool,
) -> bool {
    config_changed || cache.stamp.as_ref() != Some(stamp)
}

fn build_route_mesh(
    state: &GameState,
    path: &[MicroHexCoord],
    waypoint_markers: &[MicroHexCoord],
    config: &RouteArrowConfig,
) -> Mesh {
    let mut positions = Vec::<[f32; 3]>::new();
    let mut indices = Vec::<u32>::new();
    let points = path
        .iter()
        .filter_map(|&coordinate| route_world_position(state, coordinate, config))
        .collect::<Vec<_>>();
    for pair in points.windows(2) {
        let from = pair[0];
        let to = pair[1];
        let direction = Vec2::new(to.x - from.x, to.z - from.z).normalize_or_zero();
        let side = Vec3::new(-direction.y, 0.0, direction.x) * config.ribbon_width * 0.5;
        push_quad(
            &mut positions,
            &mut indices,
            from - side,
            from + side,
            to + side,
            to - side,
        );
    }
    if let [.., previous, destination] = points.as_slice() {
        let direction =
            Vec2::new(destination.x - previous.x, destination.z - previous.z).normalize_or_zero();
        let back = Vec3::new(direction.x, 0.0, direction.y) * config.arrowhead_size;
        let side = Vec3::new(-direction.y, 0.0, direction.x) * config.arrowhead_size * 0.65;
        push_triangle(
            &mut positions,
            &mut indices,
            *destination,
            *destination - back + side,
            *destination - back - side,
        );
    }
    for &coordinate in waypoint_markers {
        if let Some(center) = route_world_position(state, coordinate, config) {
            let radius = config.waypoint_marker_size * 0.5;
            push_quad(
                &mut positions,
                &mut indices,
                center + Vec3::new(0.0, 0.01, -radius),
                center + Vec3::new(radius, 0.01, 0.0),
                center + Vec3::new(0.0, 0.01, radius),
                center + Vec3::new(-radius, 0.01, 0.0),
            );
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    empty_route_mesh()
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices))
}

fn route_world_position(
    state: &GameState,
    coordinate: MicroHexCoord,
    config: &RouteArrowConfig,
) -> Option<Vec3> {
    let tile = state.map().get(coordinate)?;
    let center = micro_hex_center_xz(coordinate);
    Some(Vec3::new(
        center.x,
        elevation_to_world_height(tile.elevation()) + config.terrain_height_offset,
        center.y,
    ))
}

fn push_quad(
    positions: &mut Vec<[f32; 3]>,
    indices: &mut Vec<u32>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
) {
    let Ok(base) = u32::try_from(positions.len()) else {
        return;
    };
    positions.extend([a.to_array(), b.to_array(), c.to_array(), d.to_array()]);
    indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_triangle(positions: &mut Vec<[f32; 3]>, indices: &mut Vec<u32>, a: Vec3, b: Vec3, c: Vec3) {
    let Ok(base) = u32::try_from(positions.len()) else {
        return;
    };
    positions.extend([a.to_array(), b.to_array(), c.to_array()]);
    indices.extend([base, base + 1, base + 2]);
}

fn update_movement_readout(
    preview: Res<MovementPreview>,
    mut readouts: Query<&mut Text, With<MovementReadout>>,
) {
    if !preview.is_changed() {
        return;
    }
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    **text = movement_readout(preview.hovered, preview.horizon, &preview.route);
}

fn movement_readout(
    destination: Option<MicroHexCoord>,
    horizon: TravelTicks,
    route: &RoutePreview,
) -> String {
    let horizon = format_travel_time(horizon);
    match route {
        RoutePreview::NoSelectedUnit => {
            format!("Movement planning: select a unit\nPlanning horizon: {horizon}")
        }
        RoutePreview::GroupMovementDeferred => {
            format!("Movement planning: group movement deferred\nPlanning horizon: {horizon}")
        }
        RoutePreview::AwaitingDestination => {
            format!("Route preview: hover a destination\nPlanning horizon: {horizon}")
        }
        RoutePreview::InvalidUnit => {
            format!(
                "Route preview: unavailable\nReason: selected unit is invalid\nPlanning horizon: {horizon}"
            )
        }
        RoutePreview::InvalidDestination(InvalidDestinationReason::AbsentCoordinate) => format!(
            "Route preview: unavailable\nReason: coordinate is absent\nPlanning horizon: {horizon}"
        ),
        RoutePreview::InvalidDestination(InvalidDestinationReason::UntraversableTile) => format!(
            "Route preview: unavailable\nReason: terrain is untraversable\nPlanning horizon: {horizon}"
        ),
        RoutePreview::Blocked(occupant) => format!(
            "Route preview: unavailable\nReason: occupied by unit {occupant}\nPlanning horizon: {horizon}"
        ),
        RoutePreview::Unreachable => format!(
            "Route preview: unavailable\nReason: outside horizon or disconnected\nPlanning horizon: {horizon}"
        ),
        RoutePreview::Found(found) => {
            let destination = destination
                .map(|coordinate| format!("q={}, r={}", coordinate.q(), coordinate.r()))
                .unwrap_or_else(|| "--".to_owned());
            format!(
                "Route preview: {destination}\nEstimated travel: {} ({} ticks)\nPlanning horizon: {horizon}",
                format_travel_time(found.total_duration()),
                found.total_duration()
            )
        }
    }
}

fn format_travel_time(duration: TravelTicks) -> String {
    let total_minutes = u128::from(duration.value()) * u128::from(MINUTES_PER_SIMULATION_TICK);
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;
    match (hours, minutes) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// Cached presentation view of the selected unit's active movement order.
#[derive(Clone, Default, Resource)]
struct OrderPresentation {
    structure_version: u64,
    selected_unit: Option<UnitId>,
    status: Option<OrderStatus>,
    destination: Option<MicroHexCoord>,
    remaining: Option<TravelTicks>,
}

fn update_order_presentation(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    clock_control: Res<crate::clock::ClockControl>,
    outcome: Res<crate::simulation::CommandOutcome>,
    mut presentation: ResMut<OrderPresentation>,
    mut readouts: Query<&mut Text, With<OrderStatusReadout>>,
) {
    let version = simulation.structure_version();
    let selected = selection.single_selected_unit();
    let needs_update = presentation.structure_version != version
        || presentation.selected_unit != selected
        || selection.is_changed()
        || outcome.is_changed();

    if !needs_update {
        return;
    }

    presentation.structure_version = version;
    presentation.selected_unit = selected;
    presentation.status = None;
    presentation.destination = None;
    presentation.remaining = None;

    let order_view = selected.and_then(|id| simulation.order(id));
    if let Some(order) = order_view {
        presentation.status = Some(order.status());
        presentation.destination = order.destination();
        presentation.remaining = Some(order.estimated_remaining(simulation.state()));
    }

    let paused = clock_control.is_paused();

    let text = order_status_text(
        presentation.status,
        presentation.destination,
        presentation.remaining,
        paused,
        outcome.result.as_ref(),
    );

    if let Ok(mut readout) = readouts.single_mut()
        && readout.as_str() != text
    {
        **readout = text;
    }
}

fn order_status_text(
    status: Option<OrderStatus>,
    destination: Option<MicroHexCoord>,
    remaining: Option<TravelTicks>,
    paused: bool,
    last_result: Option<&CommandResult>,
) -> String {
    let Some(status) = status else {
        return match last_result {
            Some(CommandResult::EnemyOccupiedDestination { destination, .. }) => format!(
                "Order rejected: combat not implemented at q={}, r={}",
                destination.q(),
                destination.r()
            ),
            Some(CommandResult::BlockedDestination { destination, .. }) => format!(
                "Order rejected: occupied at q={}, r={}",
                destination.q(),
                destination.r()
            ),
            Some(CommandResult::UnreachableDestination { destination, .. }) => format!(
                "Order rejected: unreachable at q={}, r={}",
                destination.q(),
                destination.r()
            ),
            Some(CommandResult::InvalidWaypoint {
                waypoint, reason, ..
            }) => format!(
                "Order rejected: invalid waypoint at q={}, r={} ({reason:?})",
                waypoint.q(),
                waypoint.r()
            ),
            _ => "No active order".to_owned(),
        };
    };

    let status_label = match status {
        OrderStatus::Waiting => "Waiting",
        OrderStatus::Moving => "Moving",
        OrderStatus::Blocked => "Blocked",
        OrderStatus::Completed => "Completed",
        OrderStatus::Cancelled => "Cancelled",
    };

    let paused_suffix = if paused && status.is_active() {
        " (paused)"
    } else {
        ""
    };

    match (destination, remaining) {
        (Some(dest), Some(eta)) => {
            let eta = format_travel_time(eta);
            format!(
                "Order: {status_label}{paused_suffix}\nDestination: q={}, r={}\nETA: {eta}",
                dest.q(),
                dest.r()
            )
        }
        _ => format!("Order: {status_label}{paused_suffix}"),
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{
        DEFAULT_PLANNING_HORIZON, FactionId, GameState, MovementProfile, TravelTicks, Unit, UnitId,
        reachable_area,
    };

    use super::{
        MapHighlight, MovementPlanningSettings, MovementPreview, RouteArrowCache, RouteArrowConfig,
        RouteArrowStamp, RouteArrowSurface, RoutePreview, build_route_mesh, format_travel_time,
        map_highlight, movement_readout, query_route_preview, route_arrow_needs_rebuild,
        route_world_position,
    };

    fn state() -> GameState {
        let start = MicroHexCoord::new(-2, 1);
        let destination = MicroHexCoord::new(-1, 1);
        let mut map = MicroHexMap::new();
        for coordinate in [start, destination] {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(35),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        state
            .insert_unit(Unit::new(
                UnitId::new(1001),
                FactionId::SideA,
                "A-01",
                start,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
    }

    #[test]
    fn default_planning_horizon_is_twenty_four_game_hours() {
        assert_eq!(
            MovementPlanningSettings::default().horizon,
            TravelTicks::new(96)
        );
        assert_eq!(format_travel_time(TravelTicks::new(96)), "24h");
    }

    #[test]
    fn travel_time_formatting_handles_tick_hour_and_day_boundaries() {
        assert_eq!(format_travel_time(TravelTicks::ZERO), "0m");
        assert_eq!(format_travel_time(TravelTicks::new(1)), "15m");
        assert_eq!(format_travel_time(TravelTicks::new(3)), "45m");
        assert_eq!(format_travel_time(TravelTicks::new(4)), "1h");
        assert_eq!(format_travel_time(TravelTicks::new(5)), "1h 15m");
        assert_eq!(format_travel_time(TravelTicks::new(96)), "24h");
    }

    #[test]
    fn route_estimate_remains_consistent_with_the_fifteen_minute_tick() {
        // 46 ticks * 15 minutes = 690 minutes = 11 hours 30 minutes.
        assert_eq!(format_travel_time(TravelTicks::new(46)), "11h 30m");
        // The planning horizon stays 96 ticks = 24 game hours.
        assert_eq!(format_travel_time(DEFAULT_PLANNING_HORIZON), "24h");
    }

    #[test]
    fn movement_preview_queries_do_not_mutate_authoritative_game_state() {
        let state = state();
        let original = state.clone();
        let unit = UnitId::new(1001);
        let destination = MicroHexCoord::new(-1, 1);

        let _ = reachable_area(&state, unit, TravelTicks::new(96)).unwrap();
        let preview =
            query_route_preview(&state, Some(unit), Some(destination), TravelTicks::new(96));

        assert!(matches!(preview, RoutePreview::Found(_)));
        assert_eq!(state, original);
        assert_eq!(
            state.unit(unit).unwrap().position(),
            MicroHexCoord::new(-2, 1)
        );
    }

    #[test]
    fn route_paths_do_not_replace_terrain_materials() {
        let state = state();
        let start = MicroHexCoord::new(-2, 1);
        let destination = MicroHexCoord::new(-1, 1);
        let area = reachable_area(&state, UnitId::new(1001), TravelTicks::new(96)).unwrap();
        let route = query_route_preview(
            &state,
            Some(UnitId::new(1001)),
            Some(destination),
            TravelTicks::new(96),
        );
        let preview = MovementPreview {
            selected_unit: Some(UnitId::new(1001)),
            selection_count: 1,
            hovered: Some(destination),
            horizon: TravelTicks::new(96),
            reachable: Some(area),
            route,
        };

        assert_eq!(
            map_highlight(Some(start), Some(destination), start, &preview),
            MapHighlight::Selected
        );
        assert_eq!(
            map_highlight(Some(start), Some(destination), destination, &preview),
            MapHighlight::Hovered
        );
        assert_eq!(
            map_highlight(None, None, start, &preview),
            MapHighlight::Base
        );

        let unavailable = MovementPreview {
            route: RoutePreview::Unreachable,
            ..preview
        };
        assert_eq!(
            map_highlight(None, Some(destination), destination, &unavailable),
            MapHighlight::HoveredUnavailable
        );

        // With no hover and no issued route, a reachable-but-not-on-route
        // coordinate is now Base (reachable display moved to outline overlays).
        let reachable_only = MovementPreview {
            route: RoutePreview::AwaitingDestination,
            ..unavailable.clone()
        };
        assert_eq!(
            map_highlight(None, None, destination, &reachable_only),
            MapHighlight::Base
        );
        assert_eq!(
            map_highlight(None, None, MicroHexCoord::new(9, 9), &reachable_only),
            MapHighlight::Base
        );
    }

    #[test]
    fn route_readout_reports_destination_ticks_and_formatted_duration() {
        let state = state();
        let destination = MicroHexCoord::new(-1, 1);
        let preview = query_route_preview(
            &state,
            Some(UnitId::new(1001)),
            Some(destination),
            TravelTicks::new(96),
        );

        assert_eq!(
            movement_readout(Some(destination), TravelTicks::new(96), &preview),
            "Route preview: q=-1, r=1\nEstimated travel: 1h 30m (6 ticks)\nPlanning horizon: 24h"
        );
    }

    #[test]
    fn route_geometry_is_deterministic_and_uses_terrain_height_offset() {
        let state = state();
        let config = RouteArrowConfig::default();
        let path = [MicroHexCoord::new(-2, 1), MicroHexCoord::new(-1, 1)];
        let first = build_route_mesh(&state, &path, &[path[1]], &config);
        let second = build_route_mesh(&state, &path, &[path[1]], &config);
        assert_eq!(
            first.attribute(Mesh::ATTRIBUTE_POSITION),
            second.attribute(Mesh::ATTRIBUTE_POSITION)
        );
        let destination = route_world_position(&state, path[1], &config).unwrap();
        assert_eq!(
            destination.y,
            crate::terrain::elevation_to_world_height(
                state.map().get(path[1]).unwrap().elevation()
            ) + config.terrain_height_offset
        );
        let positions = first
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        // One quad, one arrowhead, and one four-vertex waypoint diamond.
        assert_eq!(positions.len(), 11);
    }

    #[test]
    fn route_arrow_rebuild_is_change_driven() {
        let stamp = RouteArrowStamp {
            selected: Some(UnitId::new(1)),
            preview_path: vec![MicroHexCoord::new(0, 0)],
            unit_coordinate: Some(MicroHexCoord::new(0, 0)),
            plan_revision: Some(7),
            status: Some(ech_sim::OrderStatus::Moving),
        };
        let mut cache = RouteArrowCache::default();
        assert!(route_arrow_needs_rebuild(&cache, &stamp, false));
        cache.stamp = Some(stamp.clone());
        assert!(!route_arrow_needs_rebuild(&cache, &stamp, false));
        assert!(route_arrow_needs_rebuild(&cache, &stamp, true));
    }

    #[test]
    fn route_presentation_uses_two_batched_entities() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.insert_resource(RouteArrowConfig::default());
        app.add_systems(Startup, super::setup_movement_presentation);
        app.update();
        let surfaces = app
            .world_mut()
            .query::<&RouteArrowSurface>()
            .iter(app.world())
            .count();
        assert_eq!(surfaces, 2);
    }
}
