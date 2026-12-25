//! Effective command hierarchy assembly for explicit player marches.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap, rc::Rc};

mod redeployment;

const MAX_ASSEMBLY_RADIUS: u32 = 40;
const MAX_ASSEMBLY_CELLS: usize = 4_096;
const THREAT_RADIUS: u32 = 3;

fn hostile_cell(state: &GameState, faction: FactionId, cell: MicroHexCoord) -> bool {
    matches!(
        state.control_at(cell),
        Some(TerritorialControl::Controlled(owner)) if owner != faction
    ) || state.remaining_capacity(cell, faction).is_none()
}

fn threatened(state: &GameState, faction: FactionId, anchor: MicroHexCoord) -> bool {
    anchor
        .checked_within_radius(THREAT_RADIUS)
        .is_some_and(|cells| {
            cells
                .into_iter()
                .any(|cell| hostile_cell(state, faction, cell))
        })
}

fn projection(from: MicroHexCoord, to: MicroHexCoord, direction: HexDirection) -> i64 {
    let dq = i64::from(to.q()) - i64::from(from.q());
    let dr = i64::from(to.r()) - i64::from(from.r());
    // Cube-axis dot product with the six axial neighbour directions.
    match direction {
        HexDirection::East => 2 * dq + dr,
        HexDirection::SouthEast => dq + 2 * dr,
        HexDirection::SouthWest => -dq + dr,
        HexDirection::West => -2 * dq - dr,
        HexDirection::NorthWest => -dq - 2 * dr,
        HexDirection::NorthEast => dq - dr,
    }
}

fn direction_towards(
    from: MicroHexCoord,
    to: MicroHexCoord,
    retained: Option<HexDirection>,
) -> HexDirection {
    let best = HexDirection::ALL
        .into_iter()
        .max_by_key(|&direction| (projection(from, to, direction), Reverse(direction)))
        .unwrap_or(HexDirection::East);
    if let Some(prior) = retained {
        let score = projection(from, to, best);
        if projection(from, to, prior) >= score - score.abs() / 5 {
            return prior;
        }
    }
    best
}

#[derive(Clone, Copy, Default)]
struct PositionSum {
    q: i64,
    r: i64,
    count: usize,
}

impl PositionSum {
    fn add(&mut self, cell: MicroHexCoord) {
        self.q += i64::from(cell.q());
        self.r += i64::from(cell.r());
        self.count += 1;
    }

    fn centre(self) -> Option<MicroHexCoord> {
        let count = i64::try_from(self.count).ok()?;
        Some(MicroHexCoord::new(
            i32::try_from(self.q.checked_div(count)?).ok()?,
            i32::try_from(self.r.checked_div(count)?).ok()?,
        ))
    }
}

#[derive(Default)]
struct DeploymentBranch {
    positions: PositionSum,
    local: Vec<UnitId>,
    children: BTreeMap<FormationId, DeploymentBranch>,
}

impl DeploymentBranch {
    fn insert(&mut self, path: &[FormationId], id: UnitId, origin: MicroHexCoord) {
        self.positions.add(origin);
        if let Some((&child, rest)) = path.split_first() {
            self.children
                .entry(child)
                .or_default()
                .insert(rest, id, origin);
        } else {
            self.local.push(id);
        }
    }

    fn count(&self) -> usize {
        self.positions.count
    }
}

/// Grow one bounded, contiguous assembly footprint through friendly terrain.
/// A secure destination needs room for movement as well as allocated slots.
/// A threatened destination uses greater depth and spacing where terrain permits.
fn assembly_cells(
    state: &GameState,
    request: RelocationRequest,
    participants: usize,
    dispersed: bool,
    redeploy: bool,
) -> Result<BTreeSet<MicroHexCoord>, RelocationRejection> {
    let anchor = request.hq_destination;
    let friendly = |cell| {
        state
            .map()
            .get(cell)
            .is_some_and(|tile| tile.is_traversable())
            && state.control_at(cell)
                == Some(TerritorialControl::Controlled(request.issuing_faction))
            && state
                .remaining_capacity(cell, request.issuing_faction)
                .is_some_and(|free| !redeploy || free.value() > 0 || cell == anchor)
    };
    if !friendly(anchor) {
        return Err(RelocationRejection::InvalidHeadquartersDestination);
    }
    let desired = participants
        .saturating_mul(if dispersed { 8 } else { 4 })
        .clamp(19, MAX_ASSEMBLY_CELLS);
    let mut cells = BTreeSet::new();
    let mut visited = BTreeSet::from([anchor]);
    let mut frontier = BinaryHeap::from([Reverse((0, 0, anchor))]);
    while let Some(Reverse((_, distance, cell))) = frontier.pop() {
        cells.insert(cell);
        if cells.len() >= desired {
            break;
        }
        let Some(neighbours) = cell.checked_neighbours() else {
            continue;
        };
        for next in neighbours {
            let next_distance = anchor.distance_to(next);
            if next_distance > u64::from(MAX_ASSEMBLY_RADIUS)
                || visited.contains(&next)
                || !friendly(next)
            {
                continue;
            }
            visited.insert(next);
            let terrain = terrain_cost(state, next);
            let cost = next_distance * 8 + terrain + distance;
            frontier.push(Reverse((cost, next_distance, next)));
        }
    }
    Ok(cells)
}

fn terrain_cost(state: &GameState, cell: MicroHexCoord) -> u64 {
    state.map().get(cell).map_or(0, |tile| {
        MovementProfile::ProvisionalGround
            .terrain_entry_duration(tile.terrain())
            .value()
    })
}

struct ChildArea<'a> {
    formation: FormationId,
    branch: Option<&'a DeploymentBranch>,
    quota: usize,
    demand: usize,
    cells: BTreeSet<MicroHexCoord>,
    frontier: BinaryHeap<Reverse<(u64, MicroHexCoord)>>,
    centre: MicroHexCoord,
}

impl ChildArea<'_> {
    fn take_cell(
        &mut self,
        state: &GameState,
        unclaimed: &mut BTreeSet<MicroHexCoord>,
        region: &BTreeSet<MicroHexCoord>,
    ) -> bool {
        while let Some(Reverse((_, cell))) = self.frontier.pop() {
            if !unclaimed.remove(&cell) {
                continue;
            }
            self.cells.insert(cell);
            self.add_edges(state, cell, region);
            return true;
        }
        false
    }

    fn add_edges(
        &mut self,
        state: &GameState,
        cell: MicroHexCoord,
        region: &BTreeSet<MicroHexCoord>,
    ) {
        if let Some(neighbours) = cell.checked_neighbours() {
            for next in neighbours {
                if region.contains(&next) {
                    let score = self.centre.distance_to(next) * 8 + terrain_cost(state, next);
                    self.frontier.push(Reverse((score, next)));
                }
            }
        }
    }
}

/// Subdivide the parent's footprint into connected areas, ordered by stable
/// effective formation ID. Each group grows proportionally to its own demand.
fn partition_children<'a>(
    state: &GameState,
    request: RelocationRequest,
    formation: FormationId,
    branch: &'a DeploymentBranch,
    region: &BTreeSet<MicroHexCoord>,
    centre: MicroHexCoord,
    dispersed: bool,
) -> Result<Vec<ChildArea<'a>>, RelocationRejection> {
    let mut allocations = Vec::new();
    let parent_origin = branch.positions.centre().unwrap_or(centre);
    let group_count = branch.children.len() + usize::from(!branch.local.is_empty());
    let radius = region
        .iter()
        .map(|cell| cell.distance_to(centre))
        .max()
        .unwrap_or(0);
    let spread = (radius / 2).clamp(1, if dispersed { 8 } else { 5 }) as i32;
    if !branch.local.is_empty() {
        let local_centre = if dispersed
            && branch.local.iter().any(|&id| {
                state
                    .unit(id)
                    .is_some_and(|unit| unit.role() == UnitRole::Headquarters)
            }) {
            relocation_offset(centre, request.facing, -spread, 0)?
        } else {
            centre
        };
        allocations.push((formation, None, local_centre, branch.local.len()));
    }
    for (&child_id, child) in &branch.children {
        let child_origin = child.positions.centre().unwrap_or(parent_origin);
        let direction = if child_origin == parent_origin {
            // Equal centres are commonplace when units start stacked. Spread
            // seeds by stable ID while allowing terrain to shape their areas.
            HexDirection::ALL[allocations.len() % HexDirection::ALL.len()]
        } else {
            direction_towards(parent_origin, child_origin, Some(request.facing))
        };
        let desired = relocation_offset(centre, direction, spread, 0)?;
        allocations.push((child_id, Some(child), desired, child.count()));
    }
    let mut unclaimed = region.clone();
    let mut areas = Vec::new();
    for (id, child, desired, count) in allocations {
        let seed = unclaimed.iter().copied().min_by_key(|cell| {
            (
                cell.distance_to(desired) * 8 + terrain_cost(state, *cell),
                *cell,
            )
        });
        let Some(seed) = seed else {
            // A clipped or blocked destination cannot promise room for this
            // group. Its members are still accounted for as excluded.
            areas.push(ChildArea {
                formation: id,
                branch: child,
                quota: 0,
                demand: count,
                cells: BTreeSet::new(),
                frontier: BinaryHeap::new(),
                centre: desired,
            });
            continue;
        };
        unclaimed.remove(&seed);
        let quota = if group_count == 1 {
            region.len()
        } else {
            region
                .len()
                .saturating_mul(count)
                .div_ceil(branch.count().max(1))
        };
        let mut area = ChildArea {
            formation: id,
            branch: child,
            quota: quota.max(1),
            demand: count,
            cells: BTreeSet::from([seed]),
            frontier: BinaryHeap::new(),
            centre: seed,
        };
        area.add_edges(state, seed, region);
        areas.push(area);
    }
    // One round grows each eligible area by one edge. Groups unable to grow
    // retain their legal connected cells. A second pass redistributes cells
    // left over when a group's quota cannot be reached in clipped terrain.
    for respect_quota in [true, false] {
        loop {
            let mut progress = false;
            for area in &mut areas {
                if (!respect_quota || area.cells.len() < area.quota)
                    && area.take_cell(state, &mut unclaimed, region)
                {
                    progress = true;
                }
            }
            if !progress || unclaimed.is_empty() {
                break;
            }
        }
    }
    // A clipped parent footprint or tightly spaced seeds may strand one
    // child even while another has spare territory. Widen only the small
    // candidates through adjacent parent cells. Actual assigned slots remain
    // exclusive and the child never expands outside its parent's footprint.
    for area in &mut areas {
        let minimum = area.demand.saturating_mul(2).min(region.len());
        if area.cells.len() >= minimum {
            continue;
        }
        if area.cells.is_empty()
            && let Some(seed) = region
                .iter()
                .copied()
                .min_by_key(|cell| (cell.distance_to(area.centre), *cell))
        {
            area.centre = seed;
            area.cells.insert(seed);
        }
        area.frontier.clear();
        for cell in area.cells.clone() {
            area.add_edges(state, cell, region);
        }
        let mut available = region
            .difference(&area.cells)
            .copied()
            .collect::<BTreeSet<_>>();
        while area.cells.len() < minimum && area.take_cell(state, &mut available, region) {}
    }
    Ok(areas)
}

struct PlayerLayout {
    assembly: AssemblyLayout,
    groups: BTreeMap<UnitId, FormationId>,
    fallback: BTreeMap<FormationId, Vec<Rc<[MicroHexCoord]>>>,
    dispersed: bool,
    redeploy: bool,
}

fn assembly_group(state: &GameState, unit: &Unit) -> Option<FormationId> {
    match unit.role() {
        UnitRole::Headquarters => state.oob.hq_formation_for_unit(unit.id()),
        UnitRole::Battalion => {
            state
                .oob
                .battalion_formation_for_unit(unit.id())
                .and_then(|record| {
                    state
                        .oob
                        .effective_parent(record.id(), state.clock.elapsed())
                })
        }
    }
    .map(FormationRecord::id)
}

impl PlayerLayout {
    fn new(
        state: &GameState,
        request: RelocationRequest,
        eligible: &BTreeMap<UnitId, FormationId>,
        units: &BTreeMap<UnitId, Unit>,
    ) -> Result<Self, RelocationRejection> {
        let mut tree = DeploymentBranch::default();
        for (&id, &fallback) in eligible {
            let unit = units
                .get(&id)
                .ok_or(RelocationRejection::IneligibleParticipant(id))?;
            let mut cursor = assembly_group(state, unit).unwrap_or(fallback);
            let mut path = Vec::new();
            while cursor != request.formation {
                path.push(cursor);
                let Some(parent) = state.oob.effective_parent(cursor, state.clock.elapsed()) else {
                    // The low-level deployment fixture may have no OOB. Its
                    // explicit cohort still defines one assembly branch.
                    break;
                };
                cursor = parent.id();
            }
            path.reverse();
            tree.insert(&path, id, unit.position());
        }
        Self::from_tree(state, request, &tree, false)
    }

    fn from_tree(
        state: &GameState,
        request: RelocationRequest,
        tree: &DeploymentBranch,
        redeploy: bool,
    ) -> Result<Self, RelocationRejection> {
        let single = redeploy && tree.count() == 1;
        let dispersed =
            !single && threatened(state, request.issuing_faction, request.hq_destination);
        let cells = if single {
            BTreeSet::from([request.hq_destination])
        } else {
            assembly_cells(state, request, tree.count(), dispersed, redeploy)?
        };
        let mut layout = Self {
            assembly: AssemblyLayout {
                centres: BTreeMap::new(),
                candidates: BTreeMap::new(),
                cells,
            },
            groups: BTreeMap::new(),
            fallback: BTreeMap::new(),
            dispersed,
            redeploy,
        };
        layout.subdivide(
            state,
            request,
            request.formation,
            tree,
            (&layout.assembly.cells.clone(), &[]),
            request.hq_destination,
        )?;
        Ok(layout)
    }

    fn subdivide(
        &mut self,
        state: &GameState,
        request: RelocationRequest,
        formation: FormationId,
        branch: &DeploymentBranch,
        regions: (&BTreeSet<MicroHexCoord>, &[Rc<[MicroHexCoord]>]),
        centre: MicroHexCoord,
    ) -> Result<(), RelocationRejection> {
        let (region, ancestors) = regions;
        let footprint: Rc<[MicroHexCoord]> = region.iter().copied().collect::<Vec<_>>().into();
        let mut fallback_chain = Vec::new();
        if ancestors
            .first()
            .is_none_or(|parent| parent.as_ref() != footprint.as_ref())
        {
            fallback_chain.push(footprint);
        }
        fallback_chain.extend(ancestors.iter().cloned());
        for area in partition_children(
            state,
            request,
            formation,
            branch,
            region,
            centre,
            self.dispersed,
        )? {
            if let Some(child) = area.branch {
                self.subdivide(
                    state,
                    request,
                    area.formation,
                    child,
                    (&area.cells, &fallback_chain),
                    area.centre,
                )?;
            } else {
                if !self.redeploy && self.assembly.centres.len() >= RELOCATION_MAX_GROUPS {
                    return Err(RelocationRejection::GroupLimit);
                }
                self.assembly.centres.insert(area.formation, area.centre);
                self.assembly
                    .candidates
                    .insert(area.formation, area.cells.into_iter().collect());
                // Retain the effective ancestor footprints as bounded overflow areas.
                // The shared slot allocator still guarantees exclusive
                // destinations if sibling areas overlap in clipped terrain.
                self.fallback.insert(area.formation, fallback_chain.clone());
                for &unit in &branch.local {
                    self.groups.insert(unit, area.formation);
                }
            }
        }
        Ok(())
    }
}

fn player_candidates(
    planner: &AssemblyPlanner<'_>,
    request: RelocationRequest,
    unit: &Unit,
    centre: MicroHexCoord,
    source_cells: &[MicroHexCoord],
    dispersed: bool,
) -> BTreeSet<MicroHexCoord> {
    let state = planner.state;
    let is_hq = unit.role() == UnitRole::Headquarters;
    let mut candidates = source_cells
        .iter()
        .copied()
        .filter(|&cell| planner.legal_destination(unit, cell))
        .collect::<BTreeSet<_>>();
    if dispersed && is_hq {
        candidates.retain(|&cell| {
            projection(centre, cell, request.facing) <= 0
                && !state.has_hostile_adjacent(request.issuing_faction, cell)
                && cell.checked_neighbours().is_some_and(|neighbors| {
                    neighbors
                        .into_iter()
                        .all(|neighbor| !hostile_cell(state, request.issuing_faction, neighbor))
                })
        });
    } else if dispersed {
        let spread = candidates
            .iter()
            .copied()
            .filter(|cell| {
                cell.checked_neighbours().is_some_and(|neighbors| {
                    neighbors
                        .into_iter()
                        .all(|neighbor| !planner.used.contains(&neighbor))
                })
            })
            .collect::<BTreeSet<_>>();
        if !spread.is_empty() {
            candidates = spread;
        }
    }
    candidates
}
impl GameState {
    /// Resolve an automatic march direction once at command preparation. A
    /// retained direction wins small angular changes and exact repeated orders.
    /// Hostile control or contact close to the destination takes precedence.
    pub fn automatic_march_facing(
        &self,
        formation: FormationId,
        faction: FactionId,
        destination: MicroHexCoord,
        append: bool,
    ) -> Result<HexDirection, RelocationRejection> {
        let headquarters = self.formation_march_headquarters(formation, faction)?;
        let prior = self.formation_relocation(formation);
        let retained = prior.map(|plan| plan.preview.request.facing);
        let origin = if append {
            prior.map(|plan| plan.preview.request.hq_destination)
        } else {
            None
        }
        .or_else(|| {
            headquarters.and_then(|id| self.unit(id).filter(|u| u.is_on_map()).map(Unit::position))
        })
        .or_else(|| {
            let mut positions = PositionSum::default();
            for id in self
                .oob
                .effective_descendant_unit_ids(formation, self.clock.elapsed())
            {
                if let Some(unit) = self
                    .unit(id)
                    .filter(|u| u.is_on_map() && u.faction() == faction)
                {
                    positions.add(unit.position());
                }
            }
            positions.centre()
        })
        .unwrap_or(destination);
        let travel = direction_towards(origin, destination, retained);
        let closest_hostile = destination
            .checked_within_radius(THREAT_RADIUS)
            .and_then(|cells| {
                cells
                    .filter(|&cell| cell != destination && hostile_cell(self, faction, cell))
                    .min_by_key(|&cell| {
                        (
                            destination.distance_to(cell),
                            Reverse(projection(destination, cell, travel)),
                            cell,
                        )
                    })
            });
        Ok(closest_hostile.map_or(travel, |contact| {
            direction_towards(destination, contact, retained.or(Some(travel)))
        }))
    }

    pub(in crate::state::relocation) fn plan_player_march_deployment(
        &self,
        request: RelocationRequest,
        headquarters: Option<UnitId>,
        eligible: &BTreeMap<UnitId, FormationId>,
        projected: &BTreeMap<UnitId, MicroHexCoord>,
    ) -> Result<MarchDeployment, RelocationRejection> {
        let units = eligible
            .keys()
            .filter_map(|&id| {
                let mut unit = self.unit(id)?.clone();
                if let Some(&origin) = projected.get(&id) {
                    unit.set_position(origin);
                }
                Some((id, unit))
            })
            .collect::<BTreeMap<_, _>>();
        let layout = PlayerLayout::new(self, request, eligible, &units)?;
        self.allocate_player_layout(request, headquarters, &units, layout, !projected.is_empty())
    }

    fn allocate_player_layout(
        &self,
        request: RelocationRequest,
        headquarters: Option<UnitId>,
        units: &BTreeMap<UnitId, Unit>,
        layout: PlayerLayout,
        append: bool,
    ) -> Result<MarchDeployment, RelocationRejection> {
        let dispersed = layout.dispersed;
        let redeploy = layout.redeploy;
        let groups = layout.groups;
        let fallback = layout.fallback;
        let mut planner = AssemblyPlanner::with_limits(
            self,
            layout.assembly,
            units.values(),
            request.hq_destination,
            append,
            if redeploy {
                AssemblyRoutingLimits::for_redeployment(units.len(), self.map().len())
            } else {
                AssemblyRoutingLimits::for_player(units.len())
            },
        );
        let mut roster = units.values().collect::<Vec<_>>();
        roster.sort_by_key(|unit| {
            (
                Some(unit.id()) != headquarters,
                unit.role() != UnitRole::Headquarters,
                groups
                    .get(&unit.id())
                    .and_then(|group| planner.layout.candidates.get(group))
                    .map_or(0, Vec::len),
                groups.get(&unit.id()).copied(),
                unit.id(),
            )
        });
        let mut participants = Vec::new();
        let mut excluded = Vec::new();
        for unit in roster {
            let id = unit.id();
            let group = *groups
                .get(&id)
                .ok_or(RelocationRejection::IneligibleParticipant(id))?;
            let centre = *planner
                .layout
                .centres
                .get(&group)
                .ok_or(RelocationRejection::GroupLimit)?;
            let is_hq = unit.role() == UnitRole::Headquarters;
            let exact = (Some(id) == headquarters && !dispersed) || (redeploy && units.len() == 1);
            let preferred = if exact {
                request.hq_destination
            } else if is_hq && dispersed {
                relocation_offset(centre, request.facing, -2, 0)?
            } else {
                centre
            };
            let source_cells = if exact {
                std::slice::from_ref(&request.hq_destination)
            } else {
                planner
                    .layout
                    .candidates
                    .get(&group)
                    .ok_or(RelocationRejection::GroupLimit)?
            };
            planner.candidates += source_cells.len();
            let mut candidates =
                player_candidates(&planner, request, unit, centre, source_cells, dispersed);
            if redeploy {
                candidates.remove(&unit.position());
            }
            let mut route = planner.route(unit, preferred, &candidates);
            if !exact && let Some(overflow_chain) = fallback.get(&group) {
                let mut tried = candidates.clone();
                for overflow in overflow_chain {
                    if !matches!(route, Err(RelocationExclusionReason::NoLocalDeployment)) {
                        break;
                    }
                    planner.candidates += overflow.len();
                    let mut additional =
                        player_candidates(&planner, request, unit, centre, overflow, dispersed);
                    additional.retain(|cell| !tried.contains(cell));
                    if redeploy {
                        additional.remove(&unit.position());
                    }
                    if !additional.is_empty() {
                        tried.extend(additional.iter().copied());
                        route = planner.route(unit, preferred, &additional);
                    }
                }
            }
            if exact && candidates.is_empty() && (!redeploy || units.len() == 1) {
                return Err(RelocationRejection::InvalidHeadquartersDestination);
            }
            let route = match route {
                Ok(route) => route,
                Err(reason) if !redeploy && Some(id) == headquarters => {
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
        participants.sort_by_key(|p| p.unit_id);
        if !excluded.is_empty() {
            planner.reprice_partial(&mut participants);
        }
        let mut by_group = BTreeMap::<_, Vec<_>>::new();
        for assignment in &participants {
            if Some(assignment.unit_id) != headquarters {
                by_group
                    .entry(assignment.formation)
                    .or_default()
                    .push(assignment.destination);
            }
        }
        let areas = planner
            .layout
            .centres
            .iter()
            .filter_map(|(&formation, &centre)| {
                let destinations = by_group.remove(&formation)?;
                Some(RelocationArea {
                    formation,
                    centre,
                    destinations,
                })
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
