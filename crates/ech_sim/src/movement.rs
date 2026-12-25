use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap},
    error::Error,
    fmt,
};

use ech_core::{MicroHexCoord, MicroHexTile, TerrainClass};
use serde::{Deserialize, Serialize};

use crate::{FactionId, GameState, TerritorialControl, Unit, UnitId};

pub(crate) mod formation_routing;

/// Current 24-hour movement-planning horizon: 96 fifteen-minute ticks.
pub const DEFAULT_PLANNING_HORIZON: TravelTicks = TravelTicks::new(96);

/// Movement orders may target any reachable coordinate in the loaded map.
///
/// The finite 24-hour constant remains useful for informational reachability
/// overlays, but it is not an order-issuance limit.
pub const UNBOUNDED_ROUTE_HORIZON: TravelTicks = TravelTicks::new(u64::MAX);

/// Fixed host bounds for an explicitly local ordinary movement command.
pub(crate) const LOCAL_MOVEMENT_RADIUS: u32 = 2;
pub(crate) const LOCAL_MOVEMENT_MAX_ROUTE_NODES: usize = 19;

// Frontline deployment may detour around nearby temporary occupancy, but its
// retry dependencies must stay local to the unit and candidate frontage. A
// coordinate is inside the search region when routing through it adds at most
// twice this many hex steps to at least one direct start-to-destination route.
const FRONT_LINE_DEPLOYMENT_ROUTE_DETOUR_STEPS: u64 = 8;

/// Deterministic authoritative travel duration in fixed simulation ticks.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[repr(transparent)]
pub struct TravelTicks(u64);

impl TravelTicks {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }

    pub(crate) fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }
}

impl fmt::Display for TravelTicks {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Ground movement capability. The original variant preserves old saves.
///
/// Legacy entry costs are 6 ticks for plains, 9 for hills, and 15 for mountains.
/// Uphill movement adds one tick for each started 100 authoritative elevation
/// units; level and downhill movement add no elevation penalty.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum MovementProfile {
    ProvisionalGround,
    /// Use the shared, immutable terrain table of this Battalion type.
    Specialised(crate::BattalionType),
}

impl MovementProfile {
    pub(crate) const fn terrain_ticks(self) -> [u16; 3] {
        match self {
            Self::ProvisionalGround => crate::BattalionType::Infantry.definition().movement_ticks,
            Self::Specialised(kind) => kind.definition().movement_ticks,
        }
    }

    #[must_use]
    pub const fn terrain_entry_duration(self, terrain: TerrainClass) -> TravelTicks {
        terrain_duration(self.terrain_ticks(), terrain)
    }

    /// Returns the duration for entering an adjacent destination tile.
    #[must_use]
    pub fn adjacent_entry_duration(
        self,
        source: &MicroHexTile,
        destination: &MicroHexTile,
    ) -> TravelTicks {
        const ELEVATION_UNITS_PER_PENALTY_TICK: u64 = 100;

        let ascent =
            i64::from(destination.elevation().units()) - i64::from(source.elevation().units());
        let elevation_penalty = if ascent > 0 {
            ascent
                .unsigned_abs()
                .div_ceil(ELEVATION_UNITS_PER_PENALTY_TICK)
        } else {
            0
        };
        TravelTicks::new(
            self.terrain_entry_duration(destination.terrain()).value() + elevation_penalty,
        )
    }
}

const fn terrain_duration(
    [plains, hills, mountains]: [u16; 3],
    terrain: TerrainClass,
) -> TravelTicks {
    TravelTicks::new(match terrain {
        TerrainClass::Plains => plains,
        TerrainClass::Hills => hills,
        TerrainClass::Mountains => mountains,
    } as u64)
}

/// One terrain-specific column pace per admitted leg. No live membership
/// lookup is needed. Homogeneous columns retain the original waypoint wire form.
pub(crate) fn mixed_pace<'a>(units: impl Iterator<Item = &'a Unit>) -> Option<[u16; 3]> {
    let mut profiles = units.map(|unit| unit.movement_profile().terrain_ticks());
    let first = profiles.next()?;
    let mut slowest = first;
    let mut mixed = false;
    for ticks in profiles {
        mixed |= first != ticks;
        slowest = std::array::from_fn(|i| slowest[i].max(ticks[i]));
    }
    mixed.then_some(slowest)
}

/// Only an envelope formed from actual profile costs is a valid saved pace.
pub(crate) fn valid_pace(unit: &Unit, pace: [u16; 3]) -> bool {
    let mut slowest = unit.movement_profile().terrain_ticks();
    for kind in crate::BattalionType::ALL {
        let ticks = kind.definition().movement_ticks;
        if ticks.iter().zip(pace).all(|(&t, limit)| t <= limit) {
            slowest = std::array::from_fn(|i| slowest[i].max(ticks[i]));
        }
    }
    slowest == pace
}

/// Adjust only the terrain term. Uphill, contact and river costs stay intact.
pub(crate) fn pace_delay(unit: &Unit, terrain: TerrainClass, pace: [u16; 3]) -> u64 {
    terrain_duration(pace, terrain).value().saturating_sub(
        unit.movement_profile()
            .terrain_entry_duration(terrain)
            .value(),
    )
}

/// Error shared by authoritative movement queries.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MovementQueryError {
    UnknownUnit(UnitId),
    UnitUnavailable(UnitId),
}

impl fmt::Display for MovementQueryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownUnit(id) => write!(formatter, "unit ID {id} does not exist"),
            Self::UnitUnavailable(id) => write!(formatter, "unit ID {id} is not on the map"),
        }
    }
}

impl Error for MovementQueryError {}

/// Reason that a destination is not a valid map location for movement.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum InvalidDestinationReason {
    AbsentCoordinate,
    UntraversableTile,
}

/// One deterministic successful route, including both endpoints.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlannedRoute {
    path: Vec<MicroHexCoord>,
    total_duration: TravelTicks,
}

impl PlannedRoute {
    /// Refresh a partial column's estimate without searching or changing its path.
    pub(crate) fn reprice(&mut self, state: &GameState, unit: &Unit, pace: Option<[u16; 3]>) {
        self.total_duration = self.path.windows(2).fold(TravelTicks::ZERO, |total, edge| {
            let step = paced_edge_duration(state, unit, edge[0], edge[1], pace);
            TravelTicks::new(total.value().saturating_add(step.value()))
        });
    }

    #[must_use]
    pub fn path(&self) -> &[MicroHexCoord] {
        &self.path
    }

    #[must_use]
    pub const fn total_duration(&self) -> TravelTicks {
        self.total_duration
    }
}

/// Explicit outcome of planning toward one destination.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RoutePlan {
    InvalidDestination {
        destination: MicroHexCoord,
        reason: InvalidDestinationReason,
    },
    BlockedDestination {
        destination: MicroHexCoord,
        occupant: UnitId,
    },
    Unreachable {
        destination: MicroHexCoord,
    },
    Found(PlannedRoute),
}

/// One deterministic move-to-contact projection.
///
/// `peaceful_route` contains the executable prefix from the resolved origin up
/// to, but never including, the first currently hostile-occupied coordinate.
/// The complete projected path is deliberately transient; only its duration
/// and first contact are retained in this result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedAdvanceRoute {
    peaceful_route: PlannedRoute,
    immediate_contact: Option<MicroHexCoord>,
    projected_total_duration: TravelTicks,
}

impl PlannedAdvanceRoute {
    #[must_use]
    pub const fn peaceful_route(&self) -> &PlannedRoute {
        &self.peaceful_route
    }

    #[must_use]
    pub const fn immediate_contact(&self) -> Option<MicroHexCoord> {
        self.immediate_contact
    }

    #[must_use]
    pub const fn projected_total_duration(&self) -> TravelTicks {
        self.projected_total_duration
    }
}

/// Explicit outcome of planning a geographic advance toward one destination.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AdvanceRoutePlan {
    InvalidDestination {
        destination: MicroHexCoord,
        reason: InvalidDestinationReason,
    },
    BlockedDestination {
        destination: MicroHexCoord,
        occupant: UnitId,
    },
    Unreachable {
        destination: MicroHexCoord,
    },
    Found(PlannedAdvanceRoute),
}

/// Stable arrival durations for every coordinate inside one planning horizon.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReachableArea {
    unit: UnitId,
    start: MicroHexCoord,
    horizon: TravelTicks,
    arrivals: BTreeMap<MicroHexCoord, TravelTicks>,
}

impl ReachableArea {
    #[must_use]
    pub const fn unit(&self) -> UnitId {
        self.unit
    }

    #[must_use]
    pub const fn start(&self) -> MicroHexCoord {
        self.start
    }

    #[must_use]
    pub const fn horizon(&self) -> TravelTicks {
        self.horizon
    }

    #[must_use]
    pub fn arrival_at(&self, coordinate: MicroHexCoord) -> Option<TravelTicks> {
        self.arrivals.get(&coordinate).copied()
    }

    /// Iterates coordinates in stable ascending `(q, r)` order.
    pub fn iter(
        &self,
    ) -> impl ExactSizeIterator<Item = (MicroHexCoord, TravelTicks)> + DoubleEndedIterator + '_
    {
        self.arrivals
            .iter()
            .map(|(&coordinate, &duration)| (coordinate, duration))
    }
}

#[derive(Debug)]
struct SearchResult {
    arrivals: BTreeMap<MicroHexCoord, TravelTicks>,
    predecessors: BTreeMap<MicroHexCoord, MicroHexCoord>,
    blocked_coordinates: BTreeSet<MicroHexCoord>,
    nodes_visited: usize,
    budget_exhausted: bool,
}

/// Integer-only union of local corridors from one unit to its candidate slots.
///
/// The representation is derived for one query and never enters authoritative
/// state. Sorted destinations and exact hex distances make membership stable
/// for identical inputs, including negative coordinates.
#[derive(Debug)]
struct FrontLineDeploymentRouteRegion {
    start: MicroHexCoord,
    destinations: Vec<MicroHexCoord>,
}

impl FrontLineDeploymentRouteRegion {
    fn new(start: MicroHexCoord, destinations: &BTreeSet<MicroHexCoord>) -> Self {
        Self {
            start,
            destinations: destinations.iter().copied().collect(),
        }
    }

    fn contains(&self, coordinate: MicroHexCoord) -> bool {
        let distance_from_start = self.start.distance_to(coordinate);
        self.destinations.iter().copied().any(|destination| {
            let distance_through_coordinate =
                distance_from_start.saturating_add(coordinate.distance_to(destination));
            let maximum_corridor_distance = self
                .start
                .distance_to(destination)
                .saturating_add(FRONT_LINE_DEPLOYMENT_ROUTE_DETOUR_STEPS.saturating_mul(2));
            distance_through_coordinate <= maximum_corridor_distance
        })
    }
}

#[derive(Debug, Default)]
enum SearchGoal {
    #[default]
    ReachableArea,
    Destination(MicroHexCoord),
    Remaining(BTreeSet<MicroHexCoord>),
}

impl SearchGoal {
    /// Every movement cost is positive. When a destination leaves the heap,
    /// all possible predecessors, including equal-cost ties, have been settled.
    fn settled(&mut self, coordinate: MicroHexCoord) -> bool {
        match self {
            Self::ReachableArea => false,
            Self::Destination(target) => coordinate == *target,
            Self::Remaining(targets) => {
                targets.remove(&coordinate);
                targets.is_empty()
            }
        }
    }
}

#[derive(Debug, Default)]
struct RouteSearchOptions<'a> {
    /// Shared approach and gateway fields cannot price a representative's
    /// individual support as if every member had the same engineer.
    formation_field: bool,
    pace: Option<[u16; 3]>,
    maximum_nodes: Option<usize>,
    allowed_cells: Option<&'a BTreeSet<MicroHexCoord>>,
    excluded_cells: Option<&'a BTreeSet<MicroHexCoord>>,
    required_control: Option<FactionId>,
    route_region: Option<&'a FrontLineDeploymentRouteRegion>,
    goal: SearchGoal,
    collect_blocked_coordinates: bool,
    project_through_hostile_occupancy: bool,
}

/// Routes and exact occupancy dependencies discovered by one frontline search.
#[derive(Debug)]
pub(crate) struct FrontLineDeploymentRouteSearch {
    pub(crate) routes: BTreeMap<MicroHexCoord, PlannedRoute>,
    pub(crate) occupancy_dependencies: BTreeSet<MicroHexCoord>,
}

fn movement_query_unit(state: &GameState, unit_id: UnitId) -> Result<&Unit, MovementQueryError> {
    let unit = state
        .unit(unit_id)
        .ok_or(MovementQueryError::UnknownUnit(unit_id))?;
    if !unit.may_manoeuvre() {
        return Err(MovementQueryError::UnitUnavailable(unit_id));
    }
    Ok(unit)
}

/// Finds every coordinate reachable by `unit_id` within `horizon`.
///
/// The query reads but never mutates [`GameState`].
pub fn reachable_area(
    state: &GameState,
    unit_id: UnitId,
    horizon: TravelTicks,
) -> Result<ReachableArea, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let search = dijkstra(state, unit, horizon);
    Ok(ReachableArea {
        unit: unit_id,
        start: unit.position(),
        horizon,
        arrivals: search.arrivals,
    })
}

/// Finds every coordinate reachable from a resolved queued waypoint.
pub(crate) fn reachable_area_from(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<ReachableArea, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let search = dijkstra_from(state, unit, start, horizon, None);
    Ok(ReachableArea {
        unit: unit_id,
        start,
        horizon,
        arrivals: search.arrivals,
    })
}

/// Finds coordinates reachable without an HQ entering non-friendly control.
#[cfg(test)]
pub(crate) fn reachable_friendly_area(
    state: &GameState,
    unit_id: UnitId,
    horizon: TravelTicks,
) -> Result<ReachableArea, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    reachable_friendly_area_from(state, unit_id, unit.position(), horizon)
}

/// Finds coordinates reachable from a resolved future waypoint without an HQ
/// entering non-friendly control.
pub(crate) fn reachable_friendly_area_from(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<ReachableArea, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let search = dijkstra_from(state, unit, start, horizon, Some(unit.faction()));
    Ok(ReachableArea {
        unit: unit_id,
        start,
        horizon,
        arrivals: search.arrivals,
    })
}

/// Finds projected geographic destinations while treating current hostile
/// occupancy as a future contact rather than a permanent route wall.
///
/// Friendly capacity limits remain authoritative blockers. This query is
/// crate-visible for deterministic group-area allocation and never mutates
/// simulation state.
#[cfg(test)]
pub(crate) fn projected_advance_reachable_area(
    state: &GameState,
    unit_id: UnitId,
    horizon: TravelTicks,
) -> Result<ReachableArea, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    projected_advance_reachable_area_from(state, unit_id, unit.position(), horizon)
}

/// Finds projected advance destinations from a resolved queued waypoint.
///
/// This keeps group Shift allocation consistent with the same hypothetical
/// queue tail that the eventual per-unit append command validates.
pub(crate) fn projected_advance_reachable_area_from(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<ReachableArea, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let search = dijkstra_from_until(
        state,
        unit,
        start,
        horizon,
        RouteSearchOptions {
            project_through_hostile_occupancy: true,
            ..RouteSearchOptions::default()
        },
    );
    Ok(ReachableArea {
        unit: unit_id,
        start,
        horizon,
        arrivals: search.arrivals,
    })
}

/// Plans a deterministic route without moving or reserving the unit.
///
/// Frontier ties are processed by ascending coordinate. Equal-duration arrivals
/// retain the lower predecessor coordinate, making route reconstruction stable.
pub fn plan_route(
    state: &GameState,
    unit_id: UnitId,
    destination: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<RoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    plan_route_from(state, unit_id, unit.position(), destination, horizon)
}

/// Plans one authoritative waypoint leg from an explicitly resolved origin.
///
/// This is used to validate appended intent without storing a route spanning
/// every queued waypoint. Runtime execution replans each later leg when its
/// predecessor is reached, allowing intervening occupancy to block safely.
pub fn plan_route_from(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    destination: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<RoutePlan, MovementQueryError> {
    plan_route_from_with_options(
        state,
        unit_id,
        start,
        destination,
        horizon,
        RouteSearchOptions::default(),
    )
}

pub(crate) fn plan_column_route(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    destination: MicroHexCoord,
    pace: [u16; 3],
    friendly_only: bool,
) -> Result<RoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    plan_route_from_with_options(
        state,
        unit_id,
        start,
        destination,
        UNBOUNDED_ROUTE_HORIZON,
        RouteSearchOptions {
            pace: Some(pace),
            required_control: friendly_only.then_some(unit.faction()),
            ..RouteSearchOptions::default()
        },
    )
}

/// Reuses ordinary movement arithmetic and the shared Dijkstra implementation,
/// while admitting one friendly target inside the complete bounded local domain.
pub(crate) fn plan_local_route_from(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    destination: MicroHexCoord,
) -> Result<RoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let Some(local) = start.checked_within_radius(LOCAL_MOVEMENT_RADIUS) else {
        return Ok(RoutePlan::Unreachable { destination });
    };
    let allowed = local.collect::<BTreeSet<_>>();
    if !allowed.contains(&destination)
        || state.control_at(destination) != Some(TerritorialControl::Controlled(unit.faction()))
    {
        return Ok(RoutePlan::Unreachable { destination });
    }
    plan_route_from_with_options(
        state,
        unit_id,
        start,
        destination,
        UNBOUNDED_ROUTE_HORIZON,
        RouteSearchOptions {
            maximum_nodes: Some(LOCAL_MOVEMENT_MAX_ROUTE_NODES),
            allowed_cells: Some(&allowed),
            required_control: (unit.role() == crate::UnitRole::Headquarters)
                .then_some(unit.faction()),
            ..RouteSearchOptions::default()
        },
    )
}

fn plan_route_from_with_options(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    destination: MicroHexCoord,
    horizon: TravelTicks,
    options: RouteSearchOptions<'_>,
) -> Result<RoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let Some(destination_tile) = state.map().get(destination) else {
        return Ok(RoutePlan::InvalidDestination {
            destination,
            reason: InvalidDestinationReason::AbsentCoordinate,
        });
    };
    if !destination_tile.is_traversable() {
        return Ok(RoutePlan::InvalidDestination {
            destination,
            reason: InvalidDestinationReason::UntraversableTile,
        });
    }
    if destination != start
        && let Some(occupant) = state.blocking_occupant_for(unit_id, destination)
    {
        return Ok(RoutePlan::BlockedDestination {
            destination,
            occupant,
        });
    }

    let search = dijkstra_from_until(
        state,
        unit,
        start,
        horizon,
        RouteSearchOptions {
            goal: SearchGoal::Destination(destination),
            ..options
        },
    );
    if search.budget_exhausted {
        return Ok(RoutePlan::Unreachable { destination });
    }
    let Some(&total_duration) = search.arrivals.get(&destination) else {
        return Ok(RoutePlan::Unreachable { destination });
    };
    let Some(path) = reconstruct_path(start, destination, &search.predecessors) else {
        return Ok(RoutePlan::Unreachable { destination });
    };
    Ok(RoutePlan::Found(PlannedRoute {
        path,
        total_duration,
    }))
}

/// Plans a deterministic move-to-contact projection from the unit's current
/// position without moving, reserving, or starting combat.
pub fn plan_advance_route(
    state: &GameState,
    unit_id: UnitId,
    destination: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<AdvanceRoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    plan_advance_route_from(state, unit_id, unit.position(), destination, horizon)
}

/// Plans one move-to-contact projection from an explicitly resolved waypoint
/// origin.
///
/// The transient search may project through known hostile occupants so it can
/// evaluate the geographic goal. The returned executable route stops before
/// the first such contact. Friendly full stacks and invalid map coordinates
/// retain ordinary route-planning semantics.
pub fn plan_advance_route_from(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    destination: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<AdvanceRoutePlan, MovementQueryError> {
    plan_advance_route_in_cells(state, unit_id, start, destination, horizon, None)
}

/// The same contact planner, optionally restricted to an authoritative lane.
pub(crate) fn plan_advance_route_in_cells(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    destination: MicroHexCoord,
    horizon: TravelTicks,
    allowed_cells: Option<&BTreeSet<MicroHexCoord>>,
) -> Result<AdvanceRoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    if allowed_cells.is_some_and(|cells| !cells.contains(&start) || !cells.contains(&destination)) {
        return Ok(AdvanceRoutePlan::Unreachable { destination });
    }
    let Some(destination_tile) = state.map().get(destination) else {
        return Ok(AdvanceRoutePlan::InvalidDestination {
            destination,
            reason: InvalidDestinationReason::AbsentCoordinate,
        });
    };
    if !destination_tile.is_traversable() {
        return Ok(AdvanceRoutePlan::InvalidDestination {
            destination,
            reason: InvalidDestinationReason::UntraversableTile,
        });
    }
    if destination != start
        && let Some(occupant) = state.blocking_occupant_for(unit_id, destination)
        && !is_known_hostile_occupant(state, unit.faction(), occupant)
    {
        return Ok(AdvanceRoutePlan::BlockedDestination {
            destination,
            occupant,
        });
    }

    let search = dijkstra_from_until(
        state,
        unit,
        start,
        horizon,
        RouteSearchOptions {
            project_through_hostile_occupancy: true,
            allowed_cells,
            goal: SearchGoal::Destination(destination),
            ..RouteSearchOptions::default()
        },
    );
    let Some(&projected_total_duration) = search.arrivals.get(&destination) else {
        return Ok(AdvanceRoutePlan::Unreachable { destination });
    };
    let Some(projected_path) = reconstruct_path(start, destination, &search.predecessors) else {
        return Ok(AdvanceRoutePlan::Unreachable { destination });
    };

    let contact_index =
        projected_path
            .iter()
            .copied()
            .enumerate()
            .skip(1)
            .find_map(|(index, coordinate)| {
                coordinate_has_hostile_occupant(state, unit.faction(), coordinate).then_some(index)
            });
    let immediate_contact = contact_index.map(|index| projected_path[index]);
    let peaceful_path = contact_index.map_or_else(
        || projected_path.clone(),
        |index| projected_path[..index].to_vec(),
    );
    let Some(&peaceful_total_duration) = peaceful_path
        .last()
        .and_then(|coordinate| search.arrivals.get(coordinate))
    else {
        return Ok(AdvanceRoutePlan::Unreachable { destination });
    };

    Ok(AdvanceRoutePlan::Found(PlannedAdvanceRoute {
        peaceful_route: PlannedRoute {
            path: peaceful_path,
            total_duration: peaceful_total_duration,
        },
        immediate_contact,
        projected_total_duration,
    }))
}

/// Plans a route from an explicit waypoint origin through friendly control.
/// The start may be a queued waypoint; every entered coordinate must remain
/// controlled by the moving unit's faction.
pub(crate) fn plan_friendly_route_from(
    state: &GameState,
    unit_id: UnitId,
    start: MicroHexCoord,
    destination: MicroHexCoord,
    horizon: TravelTicks,
) -> Result<RoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let Some(destination_tile) = state.map().get(destination) else {
        return Ok(RoutePlan::InvalidDestination {
            destination,
            reason: InvalidDestinationReason::AbsentCoordinate,
        });
    };
    if !destination_tile.is_traversable() {
        return Ok(RoutePlan::InvalidDestination {
            destination,
            reason: InvalidDestinationReason::UntraversableTile,
        });
    }
    if state.control_at(destination) != Some(TerritorialControl::Controlled(unit.faction())) {
        return Ok(RoutePlan::Unreachable { destination });
    }
    if destination != start
        && let Some(occupant) = state.blocking_occupant_for(unit_id, destination)
    {
        return Ok(RoutePlan::BlockedDestination {
            destination,
            occupant,
        });
    }
    let search = dijkstra_from_until(
        state,
        unit,
        start,
        horizon,
        RouteSearchOptions {
            required_control: Some(unit.faction()),
            goal: SearchGoal::Destination(destination),
            ..RouteSearchOptions::default()
        },
    );
    let Some(&total_duration) = search.arrivals.get(&destination) else {
        return Ok(RoutePlan::Unreachable { destination });
    };
    let Some(path) = reconstruct_path(start, destination, &search.predecessors) else {
        return Ok(RoutePlan::Unreachable { destination });
    };
    Ok(RoutePlan::Found(PlannedRoute {
        path,
        total_duration,
    }))
}

/// Plans one frontline-deployment route entirely through friendly-controlled
/// coordinates. The unit's current coordinate is accepted as the starting
/// point, but every entered coordinate, including the destination, must remain
/// controlled by its faction.
pub(crate) fn plan_front_line_deployment_route(
    state: &GameState,
    unit_id: UnitId,
    destination: MicroHexCoord,
) -> Result<RoutePlan, MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    plan_friendly_route_from(
        state,
        unit_id,
        unit.position(),
        destination,
        UNBOUNDED_ROUTE_HORIZON,
    )
}

/// Plans a bounded set of frontline destinations with one shared, spatially
/// local friendly-control search. Missing map keys represent invalid,
/// occupied, or unreachable destinations; successful routes are keyed
/// canonically.
pub(crate) fn plan_front_line_deployment_routes(
    state: &GameState,
    unit_id: UnitId,
    destinations: &[MicroHexCoord],
) -> Result<FrontLineDeploymentRouteSearch, MovementQueryError> {
    plan_deployment_routes_with_budget(state, unit_id, destinations, None, None)
        .map(|(result, _, _)| result)
}

/// Uses the ordinary friendly-control local route solver with an explicit work budget.
pub(crate) fn plan_deployment_routes_with_budget(
    state: &GameState,
    unit_id: UnitId,
    destinations: &[MicroHexCoord],
    maximum_nodes: Option<usize>,
    pace: Option<[u16; 3]>,
) -> Result<(FrontLineDeploymentRouteSearch, usize, bool), MovementQueryError> {
    let unit = movement_query_unit(state, unit_id)?;
    let mut occupancy_dependencies = BTreeSet::new();
    let mut destinations_to_search = BTreeSet::new();
    for destination in destinations.iter().copied() {
        if !state
            .map()
            .get(destination)
            .is_some_and(|tile| tile.is_traversable())
        {
            continue;
        }
        if state.control_at(destination) != Some(TerritorialControl::Controlled(unit.faction())) {
            continue;
        }
        if destination != unit.position()
            && state.blocking_occupant_for(unit_id, destination).is_some()
        {
            occupancy_dependencies.insert(destination);
            continue;
        }
        destinations_to_search.insert(destination);
    }
    if destinations_to_search.is_empty() {
        return Ok((
            FrontLineDeploymentRouteSearch {
                routes: BTreeMap::new(),
                occupancy_dependencies,
            },
            0,
            false,
        ));
    }
    let route_region =
        FrontLineDeploymentRouteRegion::new(unit.position(), &destinations_to_search);
    let search = dijkstra_from_until(
        state,
        unit,
        unit.position(),
        UNBOUNDED_ROUTE_HORIZON,
        RouteSearchOptions {
            maximum_nodes,
            pace,
            formation_field: false,
            required_control: Some(unit.faction()),
            route_region: Some(&route_region),
            goal: SearchGoal::Remaining(destinations_to_search.clone()),
            collect_blocked_coordinates: true,
            project_through_hostile_occupancy: false,
            allowed_cells: None,
            excluded_cells: None,
        },
    );
    occupancy_dependencies.extend(search.blocked_coordinates.iter().copied());
    let mut routes = BTreeMap::new();
    for destination in destinations_to_search {
        let Some(&total_duration) = search.arrivals.get(&destination) else {
            continue;
        };
        let Some(path) = reconstruct_path(unit.position(), destination, &search.predecessors)
        else {
            continue;
        };
        routes.insert(
            destination,
            PlannedRoute {
                path,
                total_duration,
            },
        );
    }
    Ok((
        FrontLineDeploymentRouteSearch {
            routes,
            occupancy_dependencies,
        },
        search.nodes_visited,
        search.budget_exhausted,
    ))
}

/// Computes the authoritative duration of one movement edge, including
/// contact-friction delay and the resolved canonical river crossing proxy.
///
/// The base cost is the moving unit's terrain/elevation entry cost. When either
/// `source` or `destination` is adjacent to a unit hostile to the moving unit's
/// faction, the configured [`ContactFrictionRule`] delay is added **once**
/// (even when both endpoints are contacted). The delay never makes the edge
/// cost zero or negative; it only increases the duration.
///
/// This is the single shared edge-cost function used by both Dijkstra planning
/// and per-tick movement execution, so route previews and executed travel
/// times agree under the contact conditions present at planning time.
#[must_use]
pub(crate) fn edge_duration(
    state: &GameState,
    unit: &Unit,
    source: MicroHexCoord,
    destination: MicroHexCoord,
) -> TravelTicks {
    priced_edge_duration(state, unit, source, destination, true)
}

fn priced_edge_duration(
    state: &GameState,
    unit: &Unit,
    source: MicroHexCoord,
    destination: MicroHexCoord,
    individual: bool,
) -> TravelTicks {
    if state.river_crossings().enabled()
        && let Some(cost) =
            state.adjacent_travel_cost_for(unit.id(), source, destination, individual)
    {
        return cost.total;
    }
    let source_tile = state.map().get(source);
    let dest_tile = state.map().get(destination);
    let base = match (source_tile, dest_tile) {
        (Some(src), Some(dst)) => unit.movement_profile().adjacent_entry_duration(src, dst),
        // Execution calls this only for valid edges; planning guards absence
        // earlier. If called with an absent tile, return the terrain cost of
        // the destination alone as a conservative non-zero fallback.
        (Some(_), None) | (None, _) => {
            return TravelTicks::new(
                unit.movement_profile()
                    .terrain_entry_duration(TerrainClass::Plains)
                    .value(),
            );
        }
    };
    let faction = unit.faction();
    let contacted = state.has_hostile_adjacent(faction, source)
        || state.has_hostile_adjacent(faction, destination);
    if contacted {
        base.checked_add(state.contact_friction().delay())
            .unwrap_or(base)
    } else {
        base
    }
}

pub(crate) fn paced_edge_duration(
    state: &GameState,
    unit: &Unit,
    source: MicroHexCoord,
    destination: MicroHexCoord,
    pace: Option<[u16; 3]>,
) -> TravelTicks {
    route_edge_duration(state, unit, source, destination, pace, false)
}

fn route_edge_duration(
    state: &GameState,
    unit: &Unit,
    source: MicroHexCoord,
    destination: MicroHexCoord,
    pace: Option<[u16; 3]>,
    formation_field: bool,
) -> TravelTicks {
    let duration = priced_edge_duration(
        state,
        unit,
        source,
        destination,
        pace.is_none() && !formation_field,
    );
    if let Some(pace) = pace
        && let Some(tile) = state.map().get(destination)
    {
        return TravelTicks::new(duration.value().saturating_add(pace_delay(
            unit,
            tile.terrain(),
            pace,
        )));
    }
    duration
}

fn dijkstra(state: &GameState, unit: &Unit, horizon: TravelTicks) -> SearchResult {
    dijkstra_from(state, unit, unit.position(), horizon, None)
}

fn is_known_hostile_occupant(
    state: &GameState,
    moving_faction: FactionId,
    occupant: UnitId,
) -> bool {
    state
        .unit(occupant)
        .is_some_and(|unit| unit.faction() != moving_faction)
}

fn coordinate_has_hostile_occupant(
    state: &GameState,
    moving_faction: FactionId,
    coordinate: MicroHexCoord,
) -> bool {
    state
        .occupants_at(coordinate)
        .iter()
        .copied()
        .any(|occupant| is_known_hostile_occupant(state, moving_faction, occupant))
}

fn dijkstra_from(
    state: &GameState,
    unit: &Unit,
    start: MicroHexCoord,
    horizon: TravelTicks,
    required_control: Option<FactionId>,
) -> SearchResult {
    dijkstra_from_until(
        state,
        unit,
        start,
        horizon,
        RouteSearchOptions {
            required_control,
            ..RouteSearchOptions::default()
        },
    )
}

/// Runs the same deterministic route search as [`dijkstra_from`], but may
/// stop once every requested destination has been settled at minimum cost.
fn dijkstra_from_until(
    state: &GameState,
    unit: &Unit,
    start: MicroHexCoord,
    horizon: TravelTicks,
    options: RouteSearchOptions<'_>,
) -> SearchResult {
    let mut arrivals = BTreeMap::from([(start, TravelTicks::ZERO)]);
    state.record_work(crate::WorkMetric::MovementSearches, 1);
    let mut predecessors = BTreeMap::new();
    let mut blocked_coordinates = BTreeSet::new();
    let mut frontier = BinaryHeap::from([Reverse((TravelTicks::ZERO, start))]);
    let mut goal = options.goal;
    let mut nodes_visited = 0;
    let mut budget_exhausted = false;

    while let Some(Reverse((duration, coordinate))) = frontier.pop() {
        if arrivals.get(&coordinate).copied() != Some(duration) {
            continue;
        }
        if options
            .maximum_nodes
            .is_some_and(|limit| nodes_visited >= limit)
        {
            budget_exhausted = true;
            break;
        }
        nodes_visited += 1;
        state.record_work(crate::WorkMetric::MovementNodesVisited, 1);
        if goal.settled(coordinate) {
            break;
        }
        let Some(mut neighbours) = coordinate.checked_neighbours() else {
            continue;
        };
        neighbours.sort();

        for neighbour in neighbours {
            if options
                .allowed_cells
                .is_some_and(|cells| !cells.contains(&neighbour))
                || options
                    .excluded_cells
                    .is_some_and(|cells| cells.contains(&neighbour))
            {
                continue;
            }
            if options
                .route_region
                .is_some_and(|region| !region.contains(neighbour))
            {
                continue;
            }
            let Some(destination_tile) = state.map().get(neighbour) else {
                continue;
            };
            if !destination_tile.is_traversable() {
                continue;
            }
            if options.required_control.is_some_and(|faction| {
                state.control_at(neighbour) != Some(TerritorialControl::Controlled(faction))
            }) {
                continue;
            }
            if let Some(occupant) = state.blocking_occupant_for(unit.id(), neighbour) {
                let projects_through_hostile = options.project_through_hostile_occupancy
                    && is_known_hostile_occupant(state, unit.faction(), occupant);
                if !projects_through_hostile {
                    if options.collect_blocked_coordinates {
                        blocked_coordinates.insert(neighbour);
                    }
                    continue;
                }
            }
            let edge_duration = route_edge_duration(
                state,
                unit,
                coordinate,
                neighbour,
                options.pace,
                options.formation_field,
            );
            let Some(candidate_duration) = duration.checked_add(edge_duration) else {
                continue;
            };
            if candidate_duration > horizon {
                continue;
            }

            match arrivals.get(&neighbour).copied() {
                None => {
                    arrivals.insert(neighbour, candidate_duration);
                    predecessors.insert(neighbour, coordinate);
                    frontier.push(Reverse((candidate_duration, neighbour)));
                }
                Some(current_duration) if candidate_duration < current_duration => {
                    arrivals.insert(neighbour, candidate_duration);
                    predecessors.insert(neighbour, coordinate);
                    frontier.push(Reverse((candidate_duration, neighbour)));
                }
                Some(current_duration) if candidate_duration == current_duration => {
                    if predecessors
                        .get(&neighbour)
                        .is_none_or(|&current| coordinate < current)
                    {
                        predecessors.insert(neighbour, coordinate);
                    }
                }
                Some(_) => {}
            }
        }
    }

    SearchResult {
        arrivals,
        predecessors,
        blocked_coordinates,
        nodes_visited,
        budget_exhausted,
    }
}

fn reconstruct_path(
    start: MicroHexCoord,
    destination: MicroHexCoord,
    predecessors: &BTreeMap<MicroHexCoord, MicroHexCoord>,
) -> Option<Vec<MicroHexCoord>> {
    let mut path = vec![destination];
    let mut current = destination;
    while current != start {
        current = *predecessors.get(&current)?;
        path.push(current);
    }
    path.reverse();
    Some(path)
}

#[cfg(test)]
mod tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::{
        AdvanceRoutePlan, DEFAULT_PLANNING_HORIZON, InvalidDestinationReason, MovementProfile,
        MovementQueryError, PlannedAdvanceRoute, RoutePlan, TravelTicks, plan_advance_route,
        plan_front_line_deployment_route, plan_route, projected_advance_reachable_area,
        reachable_area,
    };
    use crate::{FactionId, GameState, TerritorialControl, Unit, UnitId};

    fn tile(
        coordinate: MicroHexCoord,
        terrain: TerrainClass,
        elevation: i32,
        traversable: bool,
    ) -> MicroHexTile {
        MicroHexTile::new(coordinate, terrain, Elevation::new(elevation), traversable)
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn unit(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            faction,
            format!("T-{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn state_with_unit(
        tiles: impl IntoIterator<Item = MicroHexTile>,
        start: MicroHexCoord,
    ) -> GameState {
        let mut state = GameState::new(map(tiles));
        state.insert_unit(unit(1, FactionId::SideA, start)).unwrap();
        state
    }

    fn found_route(plan: RoutePlan) -> super::PlannedRoute {
        match plan {
            RoutePlan::Found(route) => route,
            other => panic!("expected a route, got {other:?}"),
        }
    }

    fn found_advance_route(plan: AdvanceRoutePlan) -> PlannedAdvanceRoute {
        match plan {
            AdvanceRoutePlan::Found(route) => route,
            other => panic!("expected an advance route, got {other:?}"),
        }
    }

    #[test]
    fn all_six_neighbouring_coordinates_are_considered() {
        let start = MicroHexCoord::new(0, 0);
        let neighbours = start.checked_neighbours().unwrap();
        let tiles = std::iter::once(tile(start, TerrainClass::Plains, 0, true))
            .chain(neighbours.map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)));
        let state = state_with_unit(tiles, start);

        let area = reachable_area(&state, UnitId::new(1), TravelTicks::new(6)).unwrap();

        assert_eq!(area.iter().count(), 7);
        for neighbour in neighbours {
            assert_eq!(area.arrival_at(neighbour), Some(TravelTicks::new(6)));
        }
    }

    #[test]
    fn negative_coordinate_routes_work() {
        let coordinates = [
            MicroHexCoord::new(-3, -2),
            MicroHexCoord::new(-2, -2),
            MicroHexCoord::new(-1, -2),
        ];
        let state = state_with_unit(
            coordinates.map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            coordinates[0],
        );

        let route = found_route(
            plan_route(&state, UnitId::new(1), coordinates[2], TravelTicks::new(12)).unwrap(),
        );

        assert_eq!(route.path(), coordinates);
        assert_eq!(route.total_duration(), TravelTicks::new(12));
    }

    #[test]
    fn absent_coordinates_cannot_be_entered() {
        let start = MicroHexCoord::new(0, 0);
        let absent = MicroHexCoord::new(1, 0);
        let state = state_with_unit([tile(start, TerrainClass::Plains, 0, true)], start);

        assert_eq!(
            plan_route(&state, UnitId::new(1), absent, DEFAULT_PLANNING_HORIZON),
            Ok(RoutePlan::InvalidDestination {
                destination: absent,
                reason: InvalidDestinationReason::AbsentCoordinate,
            })
        );
        assert_eq!(
            reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON)
                .unwrap()
                .arrival_at(absent),
            None
        );
    }

    #[test]
    fn untraversable_coordinates_cannot_be_entered() {
        let start = MicroHexCoord::new(0, 0);
        let blocked = MicroHexCoord::new(1, 0);
        let state = state_with_unit(
            [
                tile(start, TerrainClass::Plains, 0, true),
                tile(blocked, TerrainClass::Plains, 0, false),
            ],
            start,
        );

        assert_eq!(
            plan_route(&state, UnitId::new(1), blocked, DEFAULT_PLANNING_HORIZON),
            Ok(RoutePlan::InvalidDestination {
                destination: blocked,
                reason: InvalidDestinationReason::UntraversableTile,
            })
        );
    }

    #[test]
    fn friendly_occupied_coordinates_are_enterable_below_capacity() {
        let start = MicroHexCoord::new(0, 0);
        let destination = MicroHexCoord::new(1, 0);
        let mut state = state_with_unit(
            [
                tile(start, TerrainClass::Plains, 0, true),
                tile(destination, TerrainClass::Plains, 0, true),
            ],
            start,
        );
        state
            .insert_unit(unit(2, FactionId::SideA, destination))
            .unwrap();

        assert!(matches!(
            plan_route(
                &state,
                UnitId::new(1),
                destination,
                DEFAULT_PLANNING_HORIZON
            ),
            Ok(RoutePlan::Found(_))
        ));
    }

    #[test]
    fn enemy_occupied_coordinates_are_blocked() {
        occupied_destination_is_blocked(FactionId::SideB);
    }

    #[test]
    fn advance_route_without_contact_returns_the_complete_peaceful_path() {
        let coordinates = [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
        ];
        let state = state_with_unit(
            coordinates.map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            coordinates[0],
        );

        let route = found_advance_route(
            plan_advance_route(
                &state,
                UnitId::new(1),
                coordinates[2],
                DEFAULT_PLANNING_HORIZON,
            )
            .unwrap(),
        );

        assert_eq!(route.peaceful_route().path(), coordinates);
        assert_eq!(route.immediate_contact(), None);
        assert_eq!(
            route.projected_total_duration(),
            route.peaceful_route().total_duration()
        );
    }

    #[test]
    fn advance_route_excludes_first_hostile_contact_and_discards_later_path() {
        let coordinates = [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
            MicroHexCoord::new(3, 0),
        ];
        let mut state = state_with_unit(
            coordinates.map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            coordinates[0],
        );
        state
            .insert_unit(unit(2, FactionId::SideB, coordinates[2]))
            .unwrap();

        let route = found_advance_route(
            plan_advance_route(
                &state,
                UnitId::new(1),
                coordinates[3],
                DEFAULT_PLANNING_HORIZON,
            )
            .unwrap(),
        );

        assert_eq!(route.peaceful_route().path(), &coordinates[..2]);
        assert_eq!(route.immediate_contact(), Some(coordinates[2]));
        assert!(route.projected_total_duration() > route.peaceful_route().total_duration());
        assert!(!route.peaceful_route().path().contains(&coordinates[3]));
    }

    #[test]
    fn immediately_adjacent_contact_returns_a_zero_duration_origin_prefix() {
        let start = MicroHexCoord::new(0, 0);
        let contact = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(2, 0);
        let mut state = state_with_unit(
            [start, contact, destination]
                .map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );
        state
            .insert_unit(unit(2, FactionId::SideB, contact))
            .unwrap();

        let route = found_advance_route(
            plan_advance_route(
                &state,
                UnitId::new(1),
                destination,
                DEFAULT_PLANNING_HORIZON,
            )
            .unwrap(),
        );

        assert_eq!(route.peaceful_route().path(), [start]);
        assert_eq!(route.peaceful_route().total_duration(), TravelTicks::ZERO);
        assert_eq!(route.immediate_contact(), Some(contact));
    }

    #[test]
    fn projected_advance_area_reaches_past_hostile_occupancy_only() {
        let start = MicroHexCoord::new(0, 0);
        let contact = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(2, 0);
        let mut state = state_with_unit(
            [start, contact, destination]
                .map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );
        state
            .insert_unit(unit(2, FactionId::SideB, contact))
            .unwrap();

        let ordinary = reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON).unwrap();
        let projected =
            projected_advance_reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON)
                .unwrap();

        assert_eq!(ordinary.arrival_at(contact), None);
        assert_eq!(ordinary.arrival_at(destination), None);
        assert!(projected.arrival_at(contact).is_some());
        assert!(projected.arrival_at(destination).is_some());
    }

    #[test]
    fn advance_projection_still_blocks_a_friendly_full_destination() {
        let start = MicroHexCoord::new(0, 0);
        let destination = MicroHexCoord::new(1, 0);
        let mut state = state_with_unit(
            [start, destination].map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );
        for id in 2..=5 {
            state
                .insert_unit(unit(id, FactionId::SideA, destination))
                .unwrap();
        }

        assert_eq!(
            plan_advance_route(
                &state,
                UnitId::new(1),
                destination,
                DEFAULT_PLANNING_HORIZON,
            ),
            Ok(AdvanceRoutePlan::BlockedDestination {
                destination,
                occupant: UnitId::new(2),
            })
        );
        assert_eq!(
            projected_advance_reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON,)
                .unwrap()
                .arrival_at(destination),
            None
        );
    }

    #[test]
    fn frontline_deployment_routes_never_cross_non_friendly_control() {
        let start = MicroHexCoord::new(0, 0);
        let middle = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(2, 0);
        let mut state = state_with_unit(
            [start, middle, destination]
                .map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );
        for coordinate in [start, destination] {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .set_control(middle, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();

        assert!(matches!(
            plan_route(
                &state,
                UnitId::new(1),
                destination,
                DEFAULT_PLANNING_HORIZON
            ),
            Ok(RoutePlan::Found(_))
        ));
        assert_eq!(
            plan_front_line_deployment_route(&state, UnitId::new(1), destination),
            Ok(RoutePlan::Unreachable { destination })
        );

        state
            .set_control(middle, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        assert!(matches!(
            plan_front_line_deployment_route(&state, UnitId::new(1), destination),
            Ok(RoutePlan::Found(_))
        ));
    }

    fn occupied_destination_is_blocked(occupant_faction: FactionId) {
        let start = MicroHexCoord::new(0, 0);
        let destination = MicroHexCoord::new(1, 0);
        let mut state = state_with_unit(
            [
                tile(start, TerrainClass::Plains, 0, true),
                tile(destination, TerrainClass::Plains, 0, true),
            ],
            start,
        );
        state
            .insert_unit(unit(2, occupant_faction, destination))
            .unwrap();

        assert_eq!(
            plan_route(
                &state,
                UnitId::new(1),
                destination,
                DEFAULT_PLANNING_HORIZON
            ),
            Ok(RoutePlan::BlockedDestination {
                destination,
                occupant: UnitId::new(2),
            })
        );
        assert_eq!(
            reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON)
                .unwrap()
                .arrival_at(destination),
            None
        );
    }

    #[test]
    fn terrain_types_have_documented_integer_durations() {
        let profile = MovementProfile::ProvisionalGround;

        assert_eq!(
            profile.terrain_entry_duration(TerrainClass::Plains),
            TravelTicks::new(6)
        );
        assert_eq!(
            profile.terrain_entry_duration(TerrainClass::Hills),
            TravelTicks::new(9)
        );
        assert_eq!(
            profile.terrain_entry_duration(TerrainClass::Mountains),
            TravelTicks::new(15)
        );
    }

    #[test]
    fn integer_elevation_ascent_penalties_round_up_and_descent_is_free() {
        let coordinate = MicroHexCoord::new(0, 0);
        let profile = MovementProfile::ProvisionalGround;
        let low = tile(coordinate, TerrainClass::Plains, 0, true);
        let one_hundred = tile(coordinate, TerrainClass::Plains, 100, true);
        let one_hundred_one = tile(coordinate, TerrainClass::Plains, 101, true);

        assert_eq!(
            profile.adjacent_entry_duration(&low, &one_hundred),
            TravelTicks::new(7)
        );
        assert_eq!(
            profile.adjacent_entry_duration(&low, &one_hundred_one),
            TravelTicks::new(8)
        );
        assert_eq!(
            profile.adjacent_entry_duration(&one_hundred_one, &low),
            TravelTicks::new(6)
        );
    }

    #[test]
    fn identical_inputs_produce_identical_reachable_results_and_routes() {
        let coordinates = [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
        ];
        let state = state_with_unit(
            coordinates.map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            coordinates[0],
        );

        assert_eq!(
            reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON),
            reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON)
        );
        assert_eq!(
            plan_route(
                &state,
                UnitId::new(1),
                coordinates[2],
                DEFAULT_PLANNING_HORIZON,
            ),
            plan_route(
                &state,
                UnitId::new(1),
                coordinates[2],
                DEFAULT_PLANNING_HORIZON,
            )
        );
    }

    #[test]
    fn single_destination_matches_full_search_and_settles_only_needed_nodes() {
        let start = MicroHexCoord::new(-4, -2);
        let cells: Vec<_> = start.checked_within_radius(5).unwrap().collect();
        let mut state = state_with_unit(
            cells
                .iter()
                .map(|&c| tile(c, TerrainClass::Plains, 0, true)),
            start,
        );
        let id = UnitId::new(1);
        let horizon = super::UNBOUNDED_ROUTE_HORIZON;
        for &cell in &cells {
            state
                .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        let full = super::dijkstra(&state, state.unit(id).unwrap(), horizon);
        assert_eq!(full.nodes_visited, cells.len());
        for target in cells {
            let path = super::reconstruct_path(start, target, &full.predecessors).unwrap();
            let before = state.work_diagnostics();
            let normal = found_route(plan_route(&state, id, target, horizon).unwrap());
            let advance =
                found_advance_route(plan_advance_route(&state, id, target, horizon).unwrap());
            let friendly = found_route(
                super::plan_friendly_route_from(&state, id, start, target, horizon).unwrap(),
            );
            assert_eq!(normal.path(), path);
            assert_eq!(normal.total_duration(), full.arrivals[&target]);
            assert_eq!(advance.peaceful_route(), &normal);
            assert_eq!(friendly, normal);
            let work = state.work_diagnostics().since(before);
            assert_eq!(work.movement_searches, 3);
            if start.distance_to(target) <= 1 {
                assert!(work.movement_nodes_visited <= 3 * 7);
            }
        }
    }

    #[test]
    fn equal_duration_routes_choose_the_lower_predecessor_coordinate() {
        let start = MicroHexCoord::new(0, 0);
        let lower_predecessor = MicroHexCoord::new(0, 1);
        let higher_predecessor = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(1, 1);
        let state = state_with_unit(
            [start, lower_predecessor, higher_predecessor, destination]
                .map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );

        let route = found_route(
            plan_route(
                &state,
                UnitId::new(1),
                destination,
                DEFAULT_PLANNING_HORIZON,
            )
            .unwrap(),
        );

        assert_eq!(route.path(), [start, lower_predecessor, destination]);
    }

    #[test]
    fn lowest_duration_route_wins_over_geometrically_shorter_route() {
        let start = MicroHexCoord::new(0, 0);
        let slow_short_step = MicroHexCoord::new(1, 0);
        let detour_first = MicroHexCoord::new(0, 1);
        let detour_second = MicroHexCoord::new(1, 1);
        let destination = MicroHexCoord::new(2, 0);
        let state = state_with_unit(
            [
                tile(start, TerrainClass::Plains, 0, true),
                tile(slow_short_step, TerrainClass::Mountains, 0, true),
                tile(detour_first, TerrainClass::Plains, 0, true),
                tile(detour_second, TerrainClass::Plains, 0, true),
                tile(destination, TerrainClass::Plains, 0, true),
            ],
            start,
        );

        let route = found_route(
            plan_route(
                &state,
                UnitId::new(1),
                destination,
                DEFAULT_PLANNING_HORIZON,
            )
            .unwrap(),
        );

        assert_eq!(
            route.path(),
            [start, detour_first, detour_second, destination]
        );
        assert_eq!(route.total_duration(), TravelTicks::new(18));
    }

    #[test]
    fn start_has_zero_arrival_duration_and_reconstructs_as_single_coordinate() {
        let start = MicroHexCoord::new(-2, 3);
        let state = state_with_unit([tile(start, TerrainClass::Plains, 0, true)], start);

        let area = reachable_area(&state, UnitId::new(1), TravelTicks::ZERO).unwrap();
        let route =
            found_route(plan_route(&state, UnitId::new(1), start, TravelTicks::ZERO).unwrap());

        assert_eq!(area.arrival_at(start), Some(TravelTicks::ZERO));
        assert_eq!(route.path(), [start]);
        assert_eq!(route.total_duration(), TravelTicks::ZERO);
    }

    #[test]
    fn horizon_is_inclusive_and_excludes_later_destinations() {
        let start = MicroHexCoord::new(0, 0);
        let first = MicroHexCoord::new(1, 0);
        let exact = MicroHexCoord::new(2, 0);
        let state = state_with_unit(
            [start, first, exact].map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );

        let exact_area = reachable_area(&state, UnitId::new(1), TravelTicks::new(12)).unwrap();
        let short_area = reachable_area(&state, UnitId::new(1), TravelTicks::new(11)).unwrap();
        let exact_route =
            found_route(plan_route(&state, UnitId::new(1), exact, TravelTicks::new(12)).unwrap());

        assert_eq!(exact_area.arrival_at(exact), Some(TravelTicks::new(12)));
        assert_eq!(exact_route.total_duration(), TravelTicks::new(12));
        assert_eq!(short_area.arrival_at(exact), None);
        assert_eq!(
            plan_route(&state, UnitId::new(1), exact, TravelTicks::new(11)),
            Ok(RoutePlan::Unreachable { destination: exact })
        );
    }

    #[test]
    fn path_reconstruction_includes_start_and_destination() {
        let coordinates = [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
        ];
        let state = state_with_unit(
            coordinates.map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            coordinates[0],
        );

        let route = found_route(
            plan_route(
                &state,
                UnitId::new(1),
                coordinates[2],
                DEFAULT_PLANNING_HORIZON,
            )
            .unwrap(),
        );

        assert_eq!(route.path().first(), Some(&coordinates[0]));
        assert_eq!(route.path().last(), Some(&coordinates[2]));
    }

    #[test]
    fn unknown_unit_is_reported_explicitly() {
        let state = GameState::new(MicroHexMap::new());
        let unknown = UnitId::new(404);

        assert_eq!(
            reachable_area(&state, unknown, DEFAULT_PLANNING_HORIZON),
            Err(MovementQueryError::UnknownUnit(unknown))
        );
        assert_eq!(
            plan_route(
                &state,
                unknown,
                MicroHexCoord::new(0, 0),
                DEFAULT_PLANNING_HORIZON,
            ),
            Err(MovementQueryError::UnknownUnit(unknown))
        );
    }

    #[test]
    fn retained_defeated_unit_is_unavailable_to_every_public_movement_query() {
        let start = MicroHexCoord::new(0, 0);
        let destination = MicroHexCoord::new(1, 0);
        let mut state = state_with_unit(
            [start, destination].map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );
        let unit_id = UnitId::new(1);
        state
            .unit_mut_for_test(unit_id)
            .expect("the fixture unit exists")
            .mark_defeated();

        assert_eq!(
            reachable_area(&state, unit_id, DEFAULT_PLANNING_HORIZON),
            Err(MovementQueryError::UnitUnavailable(unit_id))
        );
        assert_eq!(
            plan_route(&state, unit_id, destination, DEFAULT_PLANNING_HORIZON,),
            Err(MovementQueryError::UnitUnavailable(unit_id))
        );
        assert_eq!(
            plan_advance_route(&state, unit_id, destination, DEFAULT_PLANNING_HORIZON,),
            Err(MovementQueryError::UnitUnavailable(unit_id))
        );
    }

    #[test]
    fn movement_queries_do_not_mutate_authoritative_state() {
        let start = MicroHexCoord::new(0, 0);
        let destination = MicroHexCoord::new(1, 0);
        let state = state_with_unit(
            [start, destination].map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );
        let original = state.clone();

        let _ = reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON).unwrap();
        let _ = plan_route(
            &state,
            UnitId::new(1),
            destination,
            DEFAULT_PLANNING_HORIZON,
        )
        .unwrap();

        assert_eq!(state, original);
    }

    #[test]
    fn advancing_time_does_not_alter_planned_routes() {
        let start = MicroHexCoord::new(0, 0);
        let first = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(2, 0);
        let mut state = state_with_unit(
            [start, first, destination]
                .map(|coordinate| tile(coordinate, TerrainClass::Plains, 0, true)),
            start,
        );

        let route_before = plan_route(
            &state,
            UnitId::new(1),
            destination,
            DEFAULT_PLANNING_HORIZON,
        )
        .unwrap();
        let area_before = reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON).unwrap();

        state.advance_ticks(50);

        let route_after = plan_route(
            &state,
            UnitId::new(1),
            destination,
            DEFAULT_PLANNING_HORIZON,
        )
        .unwrap();
        let area_after = reachable_area(&state, UnitId::new(1), DEFAULT_PLANNING_HORIZON).unwrap();

        assert_eq!(route_after, route_before);
        assert_eq!(area_after, area_before);
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), start);
        assert_eq!(state.clock().elapsed(), crate::SimTick::new(50));
    }
}
