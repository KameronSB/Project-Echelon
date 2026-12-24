//! Bounded terrain-aware assembly for a formation march.

use super::*;
use crate::movement::formation_routing::{
    FormationLocalRoutes, SharedFormationApproach, join_formation_routes,
};

mod player;

const ASSEMBLY_RADIUS: u32 = RELOCATION_CANDIDATE_RADIUS + 1;
const MAX_SHARED_NODES: usize = 8_192;
const MAX_FALLBACK_SEARCHES: usize = 4;
const MAX_SHARED_DETOUR: u64 = 16;

struct AssemblyLayout {
    centres: BTreeMap<FormationId, MicroHexCoord>,
    candidates: BTreeMap<FormationId, Vec<MicroHexCoord>>,
    cells: BTreeSet<MicroHexCoord>,
}

impl AssemblyLayout {
    fn new(
        state: &GameState,
        request: RelocationRequest,
        groups: BTreeSet<FormationId>,
        physical_anchor: bool,
    ) -> Result<Self, RelocationRejection> {
        if groups.len() > LEGACY_GROUPS {
            return Err(RelocationRejection::GroupLimit);
        }
        let count = groups.len();
        let mut centres = BTreeMap::new();
        for (index, group) in groups.into_iter().enumerate() {
            let row = index / 3;
            let column = index % 3;
            let in_row = (count - row * 3).min(3);
            let lateral = match (in_row, column) {
                (1, _) | (3, 1) => 0,
                (_, 0) => 1,
                _ => -1,
            };
            let forward = if physical_anchor { 3 } else { 0 } + i32::try_from(row).unwrap_or(0) * 3;
            centres.insert(
                group,
                relocation_offset(request.hq_destination, request.facing, forward, lateral)?,
            );
        }
        let friendly = |cell| {
            state
                .map()
                .get(cell)
                .is_some_and(|tile| tile.is_traversable())
                && state.control_at(cell)
                    == Some(TerritorialControl::Controlled(request.issuing_faction))
        };
        let mut candidates = BTreeMap::new();
        for (&group, &centre) in &centres {
            let cells = centre
                .checked_within_radius(RELOCATION_CANDIDATE_RADIUS)
                .ok_or(RelocationRejection::CoordinateOverflow)?
                .filter(|&cell| {
                    friendly(cell)
                        && centres.iter().all(|(&other, &other_centre)| {
                            (cell.distance_to(centre), group)
                                <= (cell.distance_to(other_centre), other)
                        })
                })
                .collect();
            candidates.insert(group, cells);
        }
        let mut cells = BTreeSet::new();
        for centre in centres.values().copied().chain([request.hq_destination]) {
            let area = centre
                .checked_within_radius(ASSEMBLY_RADIUS)
                .ok_or(RelocationRejection::CoordinateOverflow)?;
            cells.extend(area.filter(|&cell| friendly(cell)));
        }
        Ok(Self {
            centres,
            candidates,
            cells,
        })
    }
}

struct ApproachClass<'a> {
    representative: &'a Unit,
    origins: BTreeSet<MicroHexCoord>,
    approach: Option<SharedFormationApproach>,
}

impl ApproachClass<'_> {
    fn matches(&self, unit: &Unit) -> bool {
        unit.faction() == self.representative.faction()
            && unit.stack_cost() == self.representative.stack_cost()
    }
}

#[derive(Clone, Copy)]
struct AssemblyRoutingLimits {
    shared_nodes: usize,
    route_nodes: usize,
    fallback_searches: usize,
    shared_detour: u64,
}

impl AssemblyRoutingLimits {
    const LEGACY: Self = Self {
        shared_nodes: MAX_SHARED_NODES,
        route_nodes: RELOCATION_MAX_ROUTE_NODES,
        fallback_searches: MAX_FALLBACK_SEARCHES,
        shared_detour: MAX_SHARED_DETOUR,
    };

    fn for_player(participants: usize) -> Self {
        Self {
            shared_nodes: MAX_SHARED_NODES.max(participants.saturating_mul(64)),
            route_nodes: RELOCATION_MAX_ROUTE_NODES.max(participants.saturating_mul(1_024)),
            fallback_searches: MAX_FALLBACK_SEARCHES.max(participants.div_ceil(8)),
            shared_detour: MAX_SHARED_DETOUR.max((participants.div_ceil(16)) as u64),
        }
    }

    fn for_redeployment(participants: usize, map_cells: usize) -> Self {
        // One reverse field covers the finite loaded map. A valid journey
        // around a mountain range need not resemble the straight-line distance.
        // Only gateway-local trees may follow it, never individual long searches.
        Self {
            shared_nodes: map_cells,
            route_nodes: map_cells.saturating_add(Self::for_player(participants).route_nodes),
            fallback_searches: 0,
            shared_detour: u64::MAX,
        }
    }
}

struct AssemblyPlanner<'a> {
    state: &'a GameState,
    layout: AssemblyLayout,
    classes: Vec<ApproachClass<'a>>,
    local_routes: BTreeMap<(usize, MicroHexCoord), FormationLocalRoutes>,
    used: BTreeSet<MicroHexCoord>,
    transit: BTreeSet<MicroHexCoord>,
    closed: BTreeSet<MicroHexCoord>,
    inbound: BTreeMap<MicroHexCoord, u16>,
    candidates: usize,
    append: bool,
    routing_work: FormationMarchRoutingWork,
    limits: AssemblyRoutingLimits,
    pace: Option<[u16; 3]>,
}

impl<'a> AssemblyPlanner<'a> {
    fn new(
        state: &'a GameState,
        layout: AssemblyLayout,
        units: impl Iterator<Item = &'a Unit> + Clone,
        anchor: MicroHexCoord,
        append: bool,
    ) -> Self {
        Self::with_limits(
            state,
            layout,
            units,
            anchor,
            append,
            AssemblyRoutingLimits::LEGACY,
        )
    }

    fn with_limits(
        state: &'a GameState,
        layout: AssemblyLayout,
        units: impl Iterator<Item = &'a Unit> + Clone,
        anchor: MicroHexCoord,
        append: bool,
        limits: AssemblyRoutingLimits,
    ) -> Self {
        // Members march at one pace, so sharing an approach field still
        // needs only faction and stack-cost compatibility.
        let pace = crate::movement::mixed_pace(units.clone());
        let mut classes: Vec<ApproachClass<'a>> = Vec::new();
        for unit in units {
            let position = unit.position();
            let class = if let Some(index) = classes.iter().position(|class| class.matches(unit)) {
                &mut classes[index]
            } else {
                classes.push(ApproachClass {
                    representative: unit,
                    origins: BTreeSet::new(),
                    approach: None,
                });
                let index = classes.len() - 1;
                &mut classes[index]
            };
            if !layout.cells.contains(&position) && can_leave(state, unit) {
                class.origins.insert(position);
            }
        }
        let mut routing_work = FormationMarchRoutingWork::default();
        for class in &mut classes {
            if class.origins.is_empty() {
                continue;
            }
            let approach = SharedFormationApproach::search_column(
                state,
                class.representative,
                std::mem::take(&mut class.origins),
                &layout.cells,
                limits
                    .shared_nodes
                    .saturating_sub(routing_work.shared_nodes),
                pace,
            );
            routing_work.shared_searches += 1;
            routing_work.shared_nodes += approach.nodes_visited();
            class.approach = Some(approach);
        }
        let mut inbound = BTreeMap::<MicroHexCoord, u16>::new();
        // Only destinations in the local assembly can consume its slots.
        let reservation_cells = layout
            .cells
            .iter()
            .copied()
            .chain([anchor])
            .collect::<BTreeSet<_>>();
        for cell in reservation_cells {
            for id in state.inbound_movement_order_ids_at(cell) {
                routing_work.inbound_orders_examined += 1;
                if let Some(unit) = state.unit(id)
                    && cell != unit.position()
                {
                    let load = inbound.entry(cell).or_default();
                    *load = load.saturating_add(unit.stack_cost().value());
                }
            }
        }
        Self {
            state,
            layout,
            classes,
            local_routes: BTreeMap::new(),
            used: BTreeSet::new(),
            transit: BTreeSet::new(),
            closed: BTreeSet::new(),
            inbound,
            candidates: 0,
            append,
            routing_work,
            limits,
            pace,
        }
    }

    /// Excluded members cannot set the speed of the remaining column.
    fn reprice_partial(&self, participants: &mut [RelocationAssignment]) {
        if self.pace.is_none() {
            return;
        }
        let pace = crate::movement::mixed_pace(
            participants
                .iter()
                .filter_map(|p| self.state.unit(p.unit_id)),
        );
        if pace != self.pace {
            for p in participants {
                if let Some(unit) = self.state.unit(p.unit_id) {
                    p.route.reprice(self.state, unit, pace);
                }
            }
        }
    }

    fn work(&self) -> RelocationPlanningWork {
        let routing = self.routing_work;
        RelocationPlanningWork {
            candidates: self.candidates,
            route_searches: routing.shared_searches
                + routing.local_searches
                + routing.fallback_searches,
            route_nodes: routing.shared_nodes + routing.local_nodes + routing.fallback_nodes,
        }
    }

    fn order_destination(&self, unit: &Unit) -> Option<MicroHexCoord> {
        self.state
            .order(unit.id())
            .filter(|order| order.status().is_active())
            .and_then(MovementOrder::destination)
            .filter(|&cell| {
                self.state
                    .unit(unit.id())
                    .is_some_and(|actual| cell != actual.position())
            })
    }

    fn projected_load(&self, unit: &Unit, cell: MicroHexCoord) -> u16 {
        let cost = unit.stack_cost().value();
        let inbound = self.inbound.get(&cell).copied().unwrap_or(0);
        let unrelated = if self.order_destination(unit) == Some(cell) {
            inbound.saturating_sub(cost)
        } else {
            inbound
        };
        let added = if self
            .state
            .unit(unit.id())
            .is_some_and(|actual| cell == actual.position())
        {
            0
        } else {
            cost
        };
        self.state
            .stack_load(cell)
            .value()
            .saturating_add(unrelated)
            .saturating_add(added)
    }

    fn legal_destination(&self, unit: &Unit, cell: MicroHexCoord) -> bool {
        if self.used.contains(&cell) || self.state.blocking_occupant_for(unit.id(), cell).is_some()
        {
            return false;
        }
        let capacity = self.state.stack_capacity(cell).value();
        let load = self.projected_load(unit, cell);
        load <= capacity
            && (cell == unit.position() || load < capacity || !self.transit.contains(&cell))
    }

    fn assign(&mut self, unit: &Unit, destination: MicroHexCoord, route: &PlannedRoute) {
        self.used.insert(destination);
        self.transit.extend(
            route
                .path()
                .iter()
                .copied()
                .skip(1)
                .take(route.path().len().saturating_sub(2)),
        );
        if self.projected_load(unit, destination) >= self.state.stack_capacity(destination).value()
            && self.closed.insert(destination)
        {
            self.local_routes.clear();
        }
        if !self.append
            && let Some(previous) = self.order_destination(unit)
            && let Some(load) = self.inbound.get_mut(&previous)
        {
            *load = load.saturating_sub(unit.stack_cost().value());
        }
    }

    fn score_at(
        state: &GameState,
        unit: &Unit,
        preferred: MicroHexCoord,
        cell: MicroHexCoord,
        duration: TravelTicks,
    ) -> (u64, u64, MicroHexCoord) {
        let distance = preferred.distance_to(cell);
        let terrain = state.map().get(cell).map_or(0, |tile| {
            unit.movement_profile()
                .terrain_entry_duration(tile.terrain())
                .value()
        });
        // Penalise dispersal in ordinary travel ticks. Faster approaches or
        // lower-cost terrain can beat the nominal centre.
        (
            duration
                .value()
                .saturating_add(distance.saturating_mul(12))
                .saturating_add(terrain),
            distance,
            cell,
        )
    }

    fn route(
        &mut self,
        unit: &Unit,
        preferred: MicroHexCoord,
        candidates: &BTreeSet<MicroHexCoord>,
    ) -> Result<PlannedRoute, RelocationExclusionReason> {
        use RelocationExclusionReason::{NoLocalDeployment, SearchBudgetExhausted};

        let origin = unit.position();
        if candidates.is_empty() || (!candidates.contains(&origin) && !can_leave(self.state, unit))
        {
            return Err(NoLocalDeployment);
        }
        let Some(class_index) = self.classes.iter().position(|class| class.matches(unit)) else {
            return Err(NoLocalDeployment);
        };
        let shared = self.classes[class_index].approach.as_ref();
        let approach = shared.and_then(|field| field.route_from(origin));
        let shared_exhausted = shared.is_some_and(SharedFormationApproach::is_exhausted);
        let gateway = approach
            .as_ref()
            .and_then(|route| route.path().last().copied())
            .or_else(|| self.layout.cells.contains(&origin).then_some(origin));
        if self.limits.fallback_searches == 0
            && gateway == Some(preferred)
            && candidates.contains(&preferred)
            && candidates.len() == 1
            && let Some(route) = approach
        {
            self.routing_work.shared_routes += 1;
            return Ok(route);
        }
        if let Some(gateway) = gateway.filter(|cell| *cell == origin || !self.closed.contains(cell))
        {
            let key = (class_index, gateway);
            let remaining = self
                .limits
                .route_nodes
                .saturating_sub(self.work().route_nodes);
            let available = remaining.min(RELOCATION_MAX_ROUTE_NODES_PER_UNIT);
            let routes = self.local_routes.entry(key).or_insert_with(|| {
                let routes = FormationLocalRoutes::search(
                    self.state,
                    unit,
                    gateway,
                    &self.layout.cells,
                    &self.closed,
                    available,
                    self.pace,
                );
                self.routing_work.local_searches += 1;
                self.routing_work.local_nodes += routes.nodes_visited();
                routes
            });
            if routes.is_exhausted() && self.limits.fallback_searches == 0 {
                return Err(SearchBudgetExhausted);
            }
            if !routes.is_exhausted()
                && let Some(route) = Self::best(self.state, unit, preferred, candidates, routes)
            {
                if let Some(approach) = approach {
                    let destination = route.path().last().copied().ok_or(NoLocalDeployment)?;
                    if let Some(joined) = join_formation_routes(approach, route)
                        && (joined.path().len().saturating_sub(1) as u64)
                            <= origin
                                .distance_to(destination)
                                .saturating_add(self.limits.shared_detour)
                    {
                        self.routing_work.shared_routes += 1;
                        return Ok(joined);
                    }
                } else {
                    return Ok(route);
                }
            }
        }

        if self.limits.fallback_searches == 0 && !shared_exhausted {
            return Err(NoLocalDeployment);
        }
        if self.routing_work.fallback_searches >= self.limits.fallback_searches {
            return Err(SearchBudgetExhausted);
        }
        let remaining = self
            .limits
            .route_nodes
            .saturating_sub(self.work().route_nodes);
        if remaining == 0 {
            return Err(SearchBudgetExhausted);
        }
        self.routing_work.fallback_searches += 1;
        let exact = FormationLocalRoutes::fallback(
            self.state,
            unit,
            candidates,
            &self.closed,
            remaining.min(RELOCATION_MAX_ROUTE_NODES_PER_UNIT),
            self.pace,
        );
        self.routing_work.fallback_nodes += exact.nodes_visited();
        if exact.is_exhausted() {
            return Err(SearchBudgetExhausted);
        }
        Self::best(self.state, unit, preferred, candidates, &exact).ok_or(if shared_exhausted {
            SearchBudgetExhausted
        } else {
            NoLocalDeployment
        })
    }

    fn best(
        state: &GameState,
        unit: &Unit,
        preferred: MicroHexCoord,
        candidates: &BTreeSet<MicroHexCoord>,
        routes: &FormationLocalRoutes,
    ) -> Option<PlannedRoute> {
        let winner = candidates
            .iter()
            .copied()
            .filter_map(|cell| {
                routes
                    .duration_to(cell)
                    .map(|duration| (Self::score_at(state, unit, preferred, cell, duration), cell))
            })
            .min()?
            .1;
        routes.route_to(winner)
    }
}

fn can_leave(state: &GameState, unit: &Unit) -> bool {
    unit.position().checked_neighbours().is_some_and(|cells| {
        cells.into_iter().any(|cell| {
            state.control_at(cell) == Some(TerritorialControl::Controlled(unit.faction()))
                && state.can_enter(unit.id(), cell)
        })
    })
}

impl GameState {
    pub(super) fn plan_formation_march_deployment(
        &self,
        request: RelocationRequest,
        headquarters: Option<UnitId>,
        eligible: &BTreeMap<UnitId, FormationId>,
        projected: &BTreeMap<UnitId, MicroHexCoord>,
    ) -> Result<MarchDeployment, RelocationRejection> {
        let groups = eligible
            .iter()
            .filter_map(|(&id, &group)| (Some(id) != headquarters).then_some(group))
            .collect();
        let layout = AssemblyLayout::new(self, request, groups, headquarters.is_some())?;
        if !layout.cells.contains(&request.hq_destination)
            || headquarters.is_some_and(|id| {
                self.blocking_occupant_for(id, request.hq_destination)
                    .is_some()
            })
            || self
                .remaining_capacity(request.hq_destination, request.issuing_faction)
                .is_none()
        {
            return Err(RelocationRejection::InvalidHeadquartersDestination);
        }
        let units = eligible
            .keys()
            .filter_map(|&id| self.unit(id))
            .map(|unit| {
                let mut unit = unit.clone();
                if let Some(&origin) = projected.get(&unit.id()) {
                    unit.set_position(origin);
                }
                unit
            })
            .collect::<Vec<_>>();
        let mut planner = AssemblyPlanner::new(
            self,
            layout,
            units.iter(),
            request.hq_destination,
            !projected.is_empty(),
        );
        let roster = headquarters
            .into_iter()
            .map(|id| (id, request.formation))
            .chain(
                eligible
                    .iter()
                    .filter_map(|(&id, &group)| (Some(id) != headquarters).then_some((id, group))),
            );
        let mut participants = Vec::new();
        let mut excluded = Vec::new();
        for (id, group) in roster {
            let unit = units
                .iter()
                .find(|unit| unit.id() == id)
                .ok_or(RelocationRejection::IneligibleParticipant(id))?;
            let (preferred, source_cells): (_, &[_]) = if Some(id) == headquarters {
                (
                    request.hq_destination,
                    std::slice::from_ref(&request.hq_destination),
                )
            } else {
                let centre = *planner
                    .layout
                    .centres
                    .get(&group)
                    .ok_or(RelocationRejection::GroupLimit)?;
                let preferred = if unit.role() == UnitRole::Headquarters {
                    relocation_offset(centre, request.facing, -1, 0)?
                } else {
                    centre
                };
                let candidates = planner
                    .layout
                    .candidates
                    .get(&group)
                    .ok_or(RelocationRejection::GroupLimit)?;
                (preferred, candidates)
            };
            planner.candidates += source_cells.len();
            let candidates: BTreeSet<_> = source_cells
                .iter()
                .copied()
                .filter(|&cell| {
                    planner.layout.cells.contains(&cell) && planner.legal_destination(unit, cell)
                })
                .collect();
            if Some(id) == headquarters && candidates.is_empty() {
                return Err(RelocationRejection::InvalidHeadquartersDestination);
            }
            let route = match planner.route(unit, preferred, &candidates) {
                Ok(route) => route,
                Err(reason) if Some(id) == headquarters => {
                    let work = planner.work();
                    return Err(match reason {
                        RelocationExclusionReason::SearchBudgetExhausted => {
                            RelocationRejection::SearchBudgetExhausted { unit_id: id, work }
                        }
                        _ => RelocationRejection::NoLocalDeployment { unit_id: id, work },
                    });
                }
                Err(reason) => {
                    excluded.push(RelocationExclusion {
                        unit_id: id,
                        origin: Some(unit.position()),
                        reason,
                    });
                    continue;
                }
            };
            let destination = route
                .path()
                .last()
                .copied()
                .ok_or(RelocationRejection::IneligibleParticipant(id))?;
            planner.assign(unit, destination, &route);
            participants.push(RelocationAssignment {
                unit_id: id,
                formation: group,
                role: unit.role(),
                origin: unit.position(),
                destination,
                route,
            });
        }
        participants.sort_by_key(|assignment| assignment.unit_id);
        if !excluded.is_empty() {
            planner.reprice_partial(&mut participants);
        }
        let areas = planner
            .layout
            .centres
            .iter()
            .map(|(&formation, &centre)| RelocationArea {
                formation,
                centre,
                destinations: participants
                    .iter()
                    .filter(|p| p.formation == formation && Some(p.unit_id) != headquarters)
                    .map(|p| p.destination)
                    .collect(),
            })
            .collect();
        Ok(MarchDeployment {
            participants,
            areas,
            excluded,
            work: planner.work(),
            routing_work: planner.routing_work,
        })
    }
}

#[cfg(test)]
mod tests;
