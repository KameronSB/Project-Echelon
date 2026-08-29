use bevy::prelude::*;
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
    Route,
    Hovered,
    HoveredUnavailable,
    Selected,
}

#[derive(Resource)]
struct MapHighlightMaterials {
    route: Handle<StandardMaterial>,
    hovered: Handle<StandardMaterial>,
    hovered_unavailable: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

#[derive(Component)]
struct MovementReadout;

#[derive(Component)]
struct OrderStatusReadout;

#[derive(Component)]
struct DestinationMarker;

fn setup_movement_presentation(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    commands.insert_resource(MapHighlightMaterials {
        route: materials.add(StandardMaterial {
            base_color: Color::srgb(0.72, 0.3, 0.92),
            unlit: true,
            ..default()
        }),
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

    let destination_material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.86, 0.12),
        unlit: true,
        ..default()
    });
    let destination_mesh = meshes.add(Cuboid::new(0.3, 0.06, 0.3));

    commands.spawn((
        Name::new("Movement destination marker"),
        Mesh3d(destination_mesh),
        MeshMaterial3d(destination_material),
        Transform::from_xyz(0.0, -1000.0, 0.0),
        Visibility::Hidden,
        DestinationMarker,
    ));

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

    let issued_route: Option<&[MicroHexCoord]> = selection
        .single_selected_unit()
        .and_then(|id| simulation.order(id))
        .map(|order| order.remaining_path());

    for (tile, mut material) in &mut tiles {
        let desired = match map_highlight(
            selection.selected(),
            selection.hovered(),
            tile.coord(),
            &preview,
            issued_route,
        ) {
            MapHighlight::Base => tile.base_material(),
            MapHighlight::Route => highlight_materials.route.clone(),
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
    issued_route: Option<&[MicroHexCoord]>,
) -> MapHighlight {
    if selected == Some(coordinate) {
        MapHighlight::Selected
    } else if hovered == Some(coordinate) && preview.route.is_unavailable() {
        MapHighlight::HoveredUnavailable
    } else if hovered == Some(coordinate) {
        MapHighlight::Hovered
    } else if matches!(
        &preview.route,
        RoutePreview::Found(route) if route.path().contains(&coordinate)
    ) {
        MapHighlight::Route
    } else if let Some(path) = issued_route
        && path.contains(&coordinate)
    {
        MapHighlight::Route
    } else {
        MapHighlight::Base
    }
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
    mut markers: Query<&mut Transform, With<DestinationMarker>>,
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
        presentation.destination = Some(order.destination());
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

    let marker_pos = order_view.map(|order| {
        let center = micro_hex_center_xz(order.destination());
        let height = simulation
            .tile(order.destination())
            .map(|t| elevation_to_world_height(t.elevation()))
            .unwrap_or(0.0)
            + 0.15;
        Vec3::new(center.x, height, center.y)
    });

    if let Ok(mut transform) = markers.single_mut() {
        if let Some(pos) = marker_pos {
            transform.translation = pos;
        } else {
            transform.translation = Vec3::new(0.0, -1000.0, 0.0);
        }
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
            Some(CommandResult::DestinationEqualsOrigin { destination, .. }) => format!(
                "Order rejected: destination equals origin at q={}, r={}",
                destination.q(),
                destination.r()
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
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{
        DEFAULT_PLANNING_HORIZON, FactionId, GameState, MovementProfile, TravelTicks, Unit, UnitId,
        reachable_area,
    };

    use super::{
        MapHighlight, MovementPlanningSettings, MovementPreview, RoutePreview, format_travel_time,
        map_highlight, movement_readout, query_route_preview,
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
    fn highlight_precedence_is_selected_unavailable_hover_route_then_base() {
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
            map_highlight(Some(start), Some(destination), start, &preview, None),
            MapHighlight::Selected
        );
        assert_eq!(
            map_highlight(Some(start), Some(destination), destination, &preview, None),
            MapHighlight::Hovered
        );
        assert_eq!(
            map_highlight(None, None, start, &preview, None),
            MapHighlight::Route
        );

        let unavailable = MovementPreview {
            route: RoutePreview::Unreachable,
            ..preview
        };
        assert_eq!(
            map_highlight(None, Some(destination), destination, &unavailable, None),
            MapHighlight::HoveredUnavailable
        );

        // With no hover and no issued route, a reachable-but-not-on-route
        // coordinate is now Base (reachable display moved to outline overlays).
        let reachable_only = MovementPreview {
            route: RoutePreview::AwaitingDestination,
            ..unavailable.clone()
        };
        assert_eq!(
            map_highlight(None, None, destination, &reachable_only, None),
            MapHighlight::Base
        );
        assert_eq!(
            map_highlight(None, None, MicroHexCoord::new(9, 9), &reachable_only, None),
            MapHighlight::Base
        );

        // An issued route highlights its remaining path.
        let issued_path = [start, destination];
        assert_eq!(
            map_highlight(None, None, destination, &reachable_only, Some(&issued_path)),
            MapHighlight::Route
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
}
