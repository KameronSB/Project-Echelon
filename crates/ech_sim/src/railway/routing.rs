use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

const LOCAL_RADIUS: u64 = 12;
const MAX_STATIONS: usize = 8;
const MAX_SETTLED: usize = 512;
const MAX_EDGES: usize = 128;
const MAX_CACHED: usize = 256;

/// Disposable cumulative work counts. Reads and cache hits do not run a search.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct RailWork {
    pub searches: u64,
    pub cache_hits: u64,
    pub settled: u64,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Request {
    faction: FactionId,
    origin: MicroHexCoord,
    destination: MicroHexCoord,
    via: Option<RailNodeId>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Cache {
    revisions: [u64; 4],
    routes: BTreeMap<Request, Result<RailRoute, RailError>>,
    work: RailWork,
}

impl Railway {
    /// Validate a persisted route against topology, including direction, joined
    /// path and all derived fields. An interrupted route can contain closed edges.
    pub fn validate_route(&self, route: &RailRoute) -> bool {
        let Some(&start) = route.nodes.first() else {
            return false;
        };
        self.route_from(start, &route.edges)
            .is_some_and(|r| &r == route)
    }

    fn route_from(&self, start: RailNodeId, edges: &[RailEdgeId]) -> Option<RailRoute> {
        if edges.is_empty() || edges.len() > MAX_EDGES {
            return None;
        }
        let first = self.node(start)?;
        let mut at = start;
        let mut nodes = vec![start];
        let mut path = vec![first.coord];
        let mut capacity = if first.station {
            first.capacity
        } else {
            u16::MAX
        };
        let mut ticks = 0;
        for &id in edges {
            let edge = self.edge(id)?;
            if edge.from == at {
                path.extend(edge.path.iter().skip(1));
                at = edge.to;
            } else if edge.to == at {
                path.extend(edge.path.iter().rev().skip(1));
                at = edge.from;
            } else {
                return None;
            }
            if nodes.contains(&at) {
                return None;
            }
            nodes.push(at);
            ticks += edge.ticks;
            capacity = capacity.min(edge.capacity);
        }
        let last = self.node(at).filter(|n| n.station)?;
        Some(RailRoute {
            embark: first.coord,
            disembark: last.coord,
            nodes,
            edges: edges.to_vec(),
            path,
            ticks,
            capacity: capacity.min(last.capacity),
        })
    }
}

impl GameState {
    pub fn rail_work(&self) -> RailWork {
        self.railway.index.cache.work
    }

    /// Authoritative order-time query, never needed by inspection or camera movement.
    pub fn rail_route(
        &mut self,
        faction: FactionId,
        origin: MicroHexCoord,
        destination: MicroHexCoord,
    ) -> Result<RailRoute, RailError> {
        self.rail_route_avoiding(faction, origin, destination, &BTreeSet::new())
    }

    /// Exclusions affect loading and unloading. A busy platform still permits through traffic.
    pub fn rail_route_avoiding(
        &mut self,
        faction: FactionId,
        origin: MicroHexCoord,
        destination: MicroHexCoord,
        avoid: &BTreeSet<RailNodeId>,
    ) -> Result<RailRoute, RailError> {
        self.query_rail(
            Request {
                faction,
                origin,
                destination,
                via: None,
            },
            avoid,
        )
    }

    /// Resume from the exact reached node, including a junction. No new assembly leg.
    pub fn rail_route_via(
        &mut self,
        faction: FactionId,
        via: RailNodeId,
        destination: MicroHexCoord,
    ) -> Result<RailRoute, RailError> {
        let origin = self
            .railway
            .node(via)
            .ok_or(RailError::InvalidOrigin)?
            .coord;
        self.query_rail(
            Request {
                faction,
                origin,
                destination,
                via: Some(via),
            },
            &BTreeSet::new(),
        )
    }

    fn query_rail(
        &mut self,
        request: Request,
        avoid: &BTreeSet<RailNodeId>,
    ) -> Result<RailRoute, RailError> {
        let revisions = [
            self.railway.revision(),
            self.control_revision(),
            self.occupancy_revision(),
            self.combat_revision(),
        ];
        let cache = &mut self.railway.index.cache;
        if revisions != cache.revisions {
            cache.routes.clear();
            cache.revisions = revisions;
        }
        // Capacity exclusions are call-local, never a cache invalidation dependency.
        if avoid.is_empty()
            && let Some(route) = cache.routes.get(&request)
        {
            cache.work.cache_hits = cache.work.cache_hits.saturating_add(1);
            return route.clone();
        }
        // Dispersed members usually share terminals. Reuse the exact station
        // pair before trying alternative approaches to a disconnected line.
        if avoid.is_empty()
            && let Some(pair) = self.nearest_pair(request)
            && pair != request
            && let Ok(route) = self.query_rail(pair, avoid)
        {
            return Ok(route);
        }
        let mut work = self.railway.index.cache.work;
        work.searches = work.searches.saturating_add(1);
        let result = self.find_rail_route(request, avoid, &mut work);
        let cache = &mut self.railway.index.cache;
        cache.work = work;
        if avoid.is_empty() {
            if cache.routes.len() >= MAX_CACHED {
                cache.routes.pop_first();
            }
            cache.routes.insert(request, result.clone());
        }
        result
    }

    fn nearest_pair(&self, request: Request) -> Option<Request> {
        let Request {
            faction,
            origin,
            destination,
            via,
        } = request;
        if self.railway.is_empty()
            || !self.rail_cell_open(faction, origin)
            || !self.rail_cell_open(faction, destination)
        {
            return None;
        }
        // Prefer a station aligned with the trip when several approaches
        // have the same length. Stable IDs alone can split two nearby
        // terminals between disconnected parallel lines.
        let dq = i64::from(destination.q()) - i64::from(origin.q());
        let dr = i64::from(destination.r()) - i64::from(origin.r());
        let nearest = |point: MicroHexCoord| {
            if self.railway.station_at(point).is_some() {
                return Some(point);
            }
            // A straight clear approach proves the hex-distance lower bound.
            // A blocked approach falls through to the bounded flood below.
            let (_, _, station) =
                self.nearby_stations(point)
                    .min_by_key(|&(distance, id, station)| {
                        // These offsets are bounded by LOCAL_RADIUS even at i32 limits.
                        let q = i64::from(station.q()) - i64::from(point.q());
                        let r = i64::from(station.r()) - i64::from(point.r());
                        (distance, (dq * r - dr * q).unsigned_abs(), id)
                    })?;
            point
                .line_to(station)
                .all(|c| self.rail_cell_open(faction, c))
                .then_some(station)
        };
        let start = if via.is_some() {
            origin
        } else {
            nearest(origin)?
        };
        let end = nearest(destination)?;
        (start != end).then_some(Request {
            origin: start,
            destination: end,
            ..request
        })
    }

    fn nearby_stations(
        &self,
        point: MicroHexCoord,
    ) -> impl Iterator<Item = (u64, RailNodeId, MicroHexCoord)> {
        let index = &self.railway.index;
        let reach = (LOCAL_RADIUS + index.macro_radius) as i32;
        let min = point.q().saturating_sub(reach);
        let max = point.q().saturating_add(reach);
        index
            .stations
            .range(min..=max)
            .flat_map(move |(&q, column)| {
                let offset = q - point.q();
                let lo = point.r().saturating_sub(reach + offset.min(0));
                let hi = point.r().saturating_add(reach - offset.max(0));
                column.range(lo..=hi)
            })
            .flat_map(|(_, entries)| entries)
            .filter_map(move |&(id, cell)| {
                let distance = point.distance_to(cell);
                (distance <= LOCAL_RADIUS).then_some((distance, id, cell))
            })
    }

    /// First filter station buckets by actual parent centre, then flood only
    /// friendly ground. This rejects a station across an impassable local gap.
    fn station_approaches(
        &self,
        faction: FactionId,
        point: MicroHexCoord,
        avoid: &BTreeSet<RailNodeId>,
    ) -> BTreeMap<RailNodeId, u64> {
        if let Some(node) = self.railway.station_at(point)
            && !avoid.contains(&node.id)
        {
            return BTreeMap::from([(node.id, 0)]);
        }
        let mut candidates: BTreeMap<_, _> = self
            .nearby_stations(point)
            .filter(|(_, id, _)| !avoid.contains(id))
            .map(|(_, id, cell)| (cell, id))
            .collect();
        let mut reachable = BTreeMap::new();
        let mut seen = BTreeSet::from([point]);
        let mut queue = VecDeque::from([(point, 0)]);
        while let Some((at, steps)) = queue.pop_front() {
            if let Some(id) = candidates.remove(&at) {
                reachable.insert(id, steps);
            }
            if candidates.is_empty() || reachable.len() == MAX_STATIONS {
                break;
            }
            if steps >= LOCAL_RADIUS {
                continue;
            }
            if let Some(neighbours) = at.checked_neighbours() {
                for next in neighbours {
                    if seen.insert(next) && self.rail_cell_open(faction, next) {
                        queue.push_back((next, steps + 1));
                    }
                }
            }
        }
        reachable
    }

    /// Multi-source Dijkstra minimises rail ticks plus a fixed approach weight.
    /// A station is settled at most once, independent of the number of passengers.
    fn find_rail_route(
        &self,
        request: Request,
        avoid: &BTreeSet<RailNodeId>,
        work: &mut RailWork,
    ) -> Result<RailRoute, RailError> {
        const WALK_COST: u64 = 8;
        let Request {
            faction,
            origin,
            destination,
            via,
        } = request;
        if self.railway.is_empty() {
            return Err(RailError::NoRailway);
        }
        if !self.rail_cell_open(faction, origin) {
            return Err(RailError::InvalidOrigin);
        }
        if !self.rail_cell_open(faction, destination) {
            return Err(RailError::InvalidDestination);
        }
        let starts = match via {
            Some(id) => BTreeMap::from([(id, 0)]),
            None => self.station_approaches(faction, origin, avoid),
        };
        if starts.is_empty() {
            return Err(RailError::NoEmbarkation);
        }
        let ends = self.station_approaches(faction, destination, avoid);
        if ends.is_empty() {
            return Err(RailError::NoDisembarkation);
        }
        let mut queue = BinaryHeap::new();
        for (id, steps) in starts {
            queue.push(Reverse((steps * WALK_COST, id, id, None)));
        }
        let mut reached = BTreeMap::new();
        let mut best: Option<(u64, RailNodeId, RailNodeId)> = None;
        while let Some(Reverse((cost, start, at, parent))) = queue.pop() {
            if best.is_some_and(|(score, _, _)| cost > score) {
                break;
            }
            if reached.contains_key(&at) {
                continue;
            }
            if reached.len() >= MAX_SETTLED {
                return Err(RailError::SearchLimit);
            }
            work.settled = work.settled.saturating_add(1);
            reached.insert(at, parent);
            if start != at
                && let Some(walk) = ends.get(&at)
                && self
                    .railway
                    .node(start)
                    .is_some_and(|n| n.coord.distance_to(destination) > *walk)
            {
                let choice = (cost + walk * WALK_COST, start, at);
                if best.is_none_or(|current| choice < current) {
                    best = Some(choice)
                }
            }
            if let Some(links) = self.railway.index.links.get(&at) {
                for &(id, next) in links {
                    if !reached.contains_key(&next)
                        && self.rail_edge_open(faction, id)
                        && let Some(edge) = self.railway.edge(id)
                    {
                        queue.push(Reverse((cost + edge.ticks, start, next, Some((at, id)))));
                    }
                }
            }
        }
        let (_, start, mut at) = best.ok_or(RailError::NoRoute)?;
        let mut edges = Vec::new();
        while at != start {
            if edges.len() >= MAX_EDGES {
                return Err(RailError::SearchLimit);
            }
            let &(prev, id) = reached
                .get(&at)
                .and_then(Option::as_ref)
                .ok_or(RailError::NoRoute)?;
            edges.push(id);
            at = prev;
        }
        edges.reverse();
        self.railway
            .route_from(start, &edges)
            .ok_or(RailError::NoRoute)
    }
}
