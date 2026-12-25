//! Directed microhex routing for one formation assembly proposal.

use super::*;

/// A lower bound on the distance to any of a small set of origins. The box
/// covers all three cube axes, so its lower bound changes by at most one per edge.
struct OriginBounds {
    min: [i64; 3],
    max: [i64; 3],
}

impl OriginBounds {
    fn new(origins: &BTreeSet<MicroHexCoord>) -> Self {
        let mut min = [i64::MAX; 3];
        let mut max = [i64::MIN; 3];
        for origin in origins.iter().copied() {
            for (index, axis) in Self::axes(origin).into_iter().enumerate() {
                min[index] = min[index].min(axis);
                max[index] = max[index].max(axis);
            }
        }
        Self { min, max }
    }

    fn axes(cell: MicroHexCoord) -> [i64; 3] {
        let q = i64::from(cell.q());
        let r = i64::from(cell.r());
        [q, r, -q - r]
    }

    fn distance(&self, cell: MicroHexCoord) -> u64 {
        Self::axes(cell)
            .into_iter()
            .enumerate()
            .map(|(i, axis)| (self.min[i] - axis).max(axis - self.max[i]).max(0) as u64)
            .max()
            .unwrap_or(0)
    }
}

/// Approaches from multiple origins to the first reachable assembly cell. The
/// representative supplies only faction, movement profile, and stack cost.
/// Callers group compatible units before sharing a field.
pub(crate) struct SharedFormationApproach {
    durations: BTreeMap<MicroHexCoord, TravelTicks>,
    next: BTreeMap<MicroHexCoord, MicroHexCoord>,
    settled_origins: BTreeSet<MicroHexCoord>,
    nodes_visited: usize,
    exhausted: bool,
}

impl SharedFormationApproach {
    #[cfg(test)]
    pub(crate) fn search(
        state: &GameState,
        representative: &Unit,
        remaining: BTreeSet<MicroHexCoord>,
        assembly: &BTreeSet<MicroHexCoord>,
        maximum_nodes: usize,
    ) -> Self {
        Self::search_column(
            state,
            representative,
            remaining,
            assembly,
            maximum_nodes,
            None,
        )
    }

    pub(crate) fn search_column(
        state: &GameState,
        representative: &Unit,
        mut remaining: BTreeSet<MicroHexCoord>,
        assembly: &BTreeSet<MicroHexCoord>,
        maximum_nodes: usize,
        pace: Option<[u16; 3]>,
    ) -> Self {
        let mut field = Self {
            durations: BTreeMap::new(),
            next: BTreeMap::new(),
            settled_origins: BTreeSet::new(),
            nodes_visited: 0,
            exhausted: false,
        };
        if remaining.is_empty() {
            return field;
        }
        state.record_work(crate::WorkMetric::MovementSearches, 1);
        let bounds = OriginBounds::new(&remaining);
        let [plain, hill, mountain] =
            pace.unwrap_or_else(|| representative.movement_profile().terrain_ticks());
        let min_step = u64::from(plain.min(hill).min(mountain));
        let heuristic = |cell| bounds.distance(cell).saturating_mul(min_step);
        let may_transit = |cell| {
            let faction = representative.faction();
            state.control_at(cell) == Some(TerritorialControl::Controlled(faction))
                && state
                    .remaining_capacity(cell, faction)
                    .is_some_and(|free| free.value() >= representative.stack_cost().value())
        };
        let mut frontier = BinaryHeap::new();
        for cell in assembly
            .iter()
            .copied()
            .filter(|&cell| may_transit(cell) || remaining.contains(&cell))
        {
            field.durations.insert(cell, TravelTicks::ZERO);
            frontier.push(Reverse((heuristic(cell), TravelTicks::ZERO, cell)));
        }

        while let Some(Reverse((_, duration, cell))) = frontier.pop() {
            if field.durations.get(&cell) != Some(&duration) {
                continue;
            }
            if field.nodes_visited >= maximum_nodes {
                field.exhausted = true;
                break;
            }
            field.nodes_visited += 1;
            if remaining.remove(&cell) {
                field.settled_origins.insert(cell);
                if remaining.is_empty() {
                    break;
                }
                // Every other cell already passed this immutable query on
                // insertion. Only a full origin may leave but not be entered.
                if !may_transit(cell) {
                    continue;
                }
            }
            let Some(predecessors) = cell.checked_neighbours() else {
                continue;
            };
            let cheapest = duration.value().saturating_add(min_step);
            for previous in predecessors {
                let current = field.durations.get(&previous).copied();
                // Existing arrivals have already passed terrain and capacity
                // checks. Only price a directed edge that could improve the
                // duration or win the stable immediate-successor tie.
                if let Some(known) = current {
                    if known.value() < cheapest
                        || (known.value() == cheapest
                            && field.next.get(&previous).is_none_or(|&next| next <= cell))
                        || (field.settled_origins.contains(&previous) && !may_transit(previous))
                    {
                        continue;
                    }
                } else if (!remaining.contains(&previous) && !may_transit(previous))
                    || !state
                        .map()
                        .get(previous)
                        .is_some_and(|tile| tile.is_traversable())
                {
                    continue;
                }
                // The reverse search still prices the original forward edge.
                let Some(cost) = duration.checked_add(route_edge_duration(
                    state,
                    representative,
                    previous,
                    cell,
                    pace,
                    true,
                )) else {
                    continue;
                };
                if current.is_none_or(|current| cost < current) {
                    field.durations.insert(previous, cost);
                    field.next.insert(previous, cell);
                    frontier.push(Reverse((
                        cost.value().saturating_add(heuristic(previous)),
                        cost,
                        previous,
                    )));
                } else if current == Some(cost)
                    && field.next.get(&previous).is_some_and(|&next| cell < next)
                {
                    field.next.insert(previous, cell);
                }
            }
        }
        state.record_work(
            crate::WorkMetric::MovementNodesVisited,
            field.nodes_visited as u64,
        );
        field
    }

    pub(crate) fn route_from(&self, start: MicroHexCoord) -> Option<PlannedRoute> {
        if !self.settled_origins.contains(&start) {
            return None;
        }
        let total_duration = *self.durations.get(&start)?;
        let mut path = vec![start];
        let mut current = start;
        while let Some(&next) = self.next.get(&current) {
            path.push(next);
            current = next;
        }
        Some(PlannedRoute {
            path,
            total_duration,
        })
    }

    pub(crate) const fn nodes_visited(&self) -> usize {
        self.nodes_visited
    }

    pub(crate) const fn is_exhausted(&self) -> bool {
        self.exhausted
    }
}

/// Disposable search tree used by all compatible units using the same gateway.
pub(crate) struct FormationLocalRoutes {
    start: MicroHexCoord,
    search: SearchResult,
}

impl FormationLocalRoutes {
    pub(crate) fn search(
        state: &GameState,
        unit: &Unit,
        start: MicroHexCoord,
        assembly: &BTreeSet<MicroHexCoord>,
        closed: &BTreeSet<MicroHexCoord>,
        maximum_nodes: usize,
        pace: Option<[u16; 3]>,
    ) -> Self {
        let search = dijkstra_from_until(
            state,
            unit,
            start,
            UNBOUNDED_ROUTE_HORIZON,
            RouteSearchOptions {
                formation_field: true,
                maximum_nodes: Some(maximum_nodes),
                allowed_cells: Some(assembly),
                pace,
                excluded_cells: Some(closed),
                required_control: Some(unit.faction()),
                ..RouteSearchOptions::default()
            },
        );
        Self { start, search }
    }

    /// Capped individual exact search through the ordinary deployment corridor.
    pub(crate) fn fallback(
        state: &GameState,
        unit: &Unit,
        destinations: &BTreeSet<MicroHexCoord>,
        closed: &BTreeSet<MicroHexCoord>,
        maximum_nodes: usize,
        pace: Option<[u16; 3]>,
    ) -> Self {
        let start = unit.position();
        let region = FrontLineDeploymentRouteRegion::new(start, destinations);
        let search = dijkstra_from_until(
            state,
            unit,
            start,
            UNBOUNDED_ROUTE_HORIZON,
            RouteSearchOptions {
                formation_field: true,
                maximum_nodes: Some(maximum_nodes),
                excluded_cells: Some(closed),
                required_control: Some(unit.faction()),
                route_region: Some(&region),
                pace,
                goal: SearchGoal::Remaining(destinations.clone()),
                ..RouteSearchOptions::default()
            },
        );
        Self { start, search }
    }

    pub(crate) fn duration_to(&self, destination: MicroHexCoord) -> Option<TravelTicks> {
        self.search.arrivals.get(&destination).copied()
    }

    pub(crate) fn route_to(&self, destination: MicroHexCoord) -> Option<PlannedRoute> {
        let total_duration = self.duration_to(destination)?;
        let path = reconstruct_path(self.start, destination, &self.search.predecessors)?;
        Some(PlannedRoute {
            path,
            total_duration,
        })
    }

    pub(crate) const fn nodes_visited(&self) -> usize {
        self.search.nodes_visited
    }

    pub(crate) const fn is_exhausted(&self) -> bool {
        self.search.budget_exhausted
    }
}

pub(crate) fn join_formation_routes(
    mut approach: PlannedRoute,
    local: PlannedRoute,
) -> Option<PlannedRoute> {
    if approach.path.last() != local.path.first() {
        return None;
    }
    approach.total_duration = approach.total_duration.checked_add(local.total_duration)?;
    approach.path.extend(local.path.into_iter().skip(1));
    Some(approach)
}

#[cfg(test)]
mod tests;
