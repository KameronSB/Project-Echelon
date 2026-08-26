use bevy::prelude::*;
use ech_core::MicroHexCoord;
use ech_sim::{
    DEFAULT_PLANNING_HORIZON, GameState, InvalidDestinationReason, MINUTES_PER_SIMULATION_TICK,
    PlannedRoute, ReachableArea, RoutePlan, TravelTicks, UnitId, plan_route, reachable_area,
};

use crate::{
    selection::{MapSelection, SelectionResolved},
    simulation::SimulationResource,
    terrain::TerrainTile,
};

pub(crate) struct MovementPresentationPlugin;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
struct MovementPreviewResolved;

impl Plugin for MovementPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MovementPlanningSettings>()
            .init_resource::<MovementPreview>()
            .add_systems(Startup, setup_movement_presentation)
            .add_systems(
                PostUpdate,
                update_movement_preview
                    .after(SelectionResolved)
                    .in_set(MovementPreviewResolved),
            )
            .add_systems(
                PostUpdate,
                (apply_map_highlighting, update_movement_readout).after(MovementPreviewResolved),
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
    hovered: Option<MicroHexCoord>,
    horizon: TravelTicks,
    reachable: Option<ReachableArea>,
    route: RoutePreview,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MapHighlight {
    Base,
    Reachable,
    Route,
    Hovered,
    HoveredUnavailable,
    Selected,
}

#[derive(Resource)]
struct MapHighlightMaterials {
    reachable: Handle<StandardMaterial>,
    route: Handle<StandardMaterial>,
    hovered: Handle<StandardMaterial>,
    hovered_unavailable: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

#[derive(Component)]
struct MovementReadout;

fn setup_movement_presentation(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(MapHighlightMaterials {
        reachable: materials.add(StandardMaterial {
            base_color: Color::srgb(0.16, 0.68, 0.34),
            unlit: true,
            ..default()
        }),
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
            top: px(148),
            left: px(12),
            ..default()
        },
        MovementReadout,
    ));
}

fn update_movement_preview(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    settings: Res<MovementPlanningSettings>,
    mut preview: ResMut<MovementPreview>,
) {
    let selected_unit = selection.selected_unit();
    let hovered = selection.hovered();
    let planning_changed =
        preview.selected_unit != selected_unit || preview.horizon != settings.horizon;
    let destination_changed = preview.hovered != hovered;
    if !planning_changed && !destination_changed {
        return;
    }

    if planning_changed {
        preview.reachable = selected_unit
            .and_then(|unit_id| reachable_area(simulation.state(), unit_id, settings.horizon).ok());
    }
    preview.route =
        query_route_preview(simulation.state(), selected_unit, hovered, settings.horizon);
    preview.selected_unit = selected_unit;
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
    highlight_materials: Res<MapHighlightMaterials>,
    mut tiles: Query<(&TerrainTile, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !selection.is_changed() && !preview.is_changed() && !highlight_materials.is_changed() {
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
            MapHighlight::Reachable => highlight_materials.reachable.clone(),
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
    } else if preview
        .reachable
        .as_ref()
        .is_some_and(|area| area.arrival_at(coordinate).is_some())
    {
        MapHighlight::Reachable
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

#[cfg(test)]
mod tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{
        FactionId, GameState, MovementProfile, TravelTicks, Unit, UnitId, reachable_area,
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
    fn highlight_precedence_is_selected_unavailable_hover_route_then_reachable() {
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
            MapHighlight::Route
        );

        let unavailable = MovementPreview {
            route: RoutePreview::Unreachable,
            ..preview
        };
        assert_eq!(
            map_highlight(None, Some(destination), destination, &unavailable),
            MapHighlight::HoveredUnavailable
        );

        let reachable_only = MovementPreview {
            route: RoutePreview::AwaitingDestination,
            ..unavailable.clone()
        };
        assert_eq!(
            map_highlight(None, None, destination, &reachable_only),
            MapHighlight::Reachable
        );
        assert_eq!(
            map_highlight(None, None, MicroHexCoord::new(9, 9), &reachable_only,),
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
}
