//! Committed contact topology. A closed boundary says nothing about supply.
use super::contact_audit::{FrontContactAudit, FrontContactOmission};
use super::*;

pub(crate) const TOPOLOGY_POLICY_VERSION: u16 = 2;
pub(crate) const DISCOVERY_RADIUS: i32 = 4;
pub(crate) const CONTAINMENT_ROSTER_DIVISOR: usize = 4;
pub(crate) const CONTAINMENT_POSITIONS_PER_BATTALION: usize = 6;

/// Monotonic identity scoped by the authored `FrontLineOrderId`; never reused.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct FrontComponentId(u64);

impl FrontComponentId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for FrontComponentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontComponentKind {
    Open,
    Closed,
}

/// Control on the locally interior side, not an isolation or logistics claim.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontComponentInterior {
    Controlled(FactionId),
    Neutral,
    Mixed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontComponent {
    pub id: FrontComponentId,
    pub kind: FrontComponentKind,
    pub edges: Vec<FrontLineEdge>,
    /// Ordered vertices; closed cycles repeat only the first vertex at the end.
    pub vertices: Vec<BoundaryEndpoint>,
    /// Open endpoints may terminate on a proven sealing boundary. These witnesses
    /// are never contact edges and never close the component's geometry.
    pub boundary_anchors: [Option<crate::FrontBoundaryAnchor>; 2],
    pub interior: Option<FrontComponentInterior>,
    /// Birth parents survive subsequent geometry changes.
    pub parents: Vec<FrontComponentId>,
}

impl FrontComponent {
    #[must_use]
    pub fn endpoints(&self) -> Option<[BoundaryEndpoint; 2]> {
        (self.kind == FrontComponentKind::Open)
            .then(|| Some([*self.vertices.first()?, *self.vertices.last()?]))?
    }

    #[must_use]
    pub fn positions(&self) -> Vec<MicroHexCoord> {
        let mut seen = BTreeSet::new();
        self.edges
            .iter()
            .map(|e| e.friendly())
            .filter(|p| seen.insert(*p))
            .collect()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontTopologyChange {
    Created(FrontComponentId),
    Split {
        parent: FrontComponentId,
        children: Vec<FrontComponentId>,
    },
    Merged {
        survivor: FrontComponentId,
        retired: Vec<FrontComponentId>,
    },
    Disappeared(FrontComponentId),
}

/// A contiguous responsibility range on one component, ordered from its seam.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontComponentSector {
    pub component: FrontComponentId,
    pub formation: FormationId,
    pub positions: Vec<MicroHexCoord>,
    pub units: Vec<UnitId>,
}

/// All geometry, seam and lineage needed for the next reconciliation is authority.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EffectiveFrontageTopology {
    pub policy_version: u16,
    pub generation: u64,
    pub primary: Option<FrontComponentId>,
    pub components: Vec<FrontComponent>,
    pub unresolved: Option<EffectiveFrontLineUnresolvedReason>,
    /// Last material transition, retained across no-op reconciliations.
    pub changes: Vec<FrontTopologyChange>,
    pub(crate) next_id: Option<u64>,
    /// Last valid lineage survives committed unresolved results, like the elastic seed.
    pub(crate) continuation: Vec<FrontComponent>,
    pub(crate) continuation_primary: Option<FrontComponentId>,
    pub(crate) primary_contact_closed: bool,
    /// Exact contact ownership propagated through local authoritative control edits.
    /// This can advance while the published components remain a historical batch.
    pub(crate) contact_frontier: Vec<super::continuation::FrontContactLineage>,
    pub(crate) frontier_complete: bool,
    /// Stable defensive cohorts. Manual/offensive ownership is checked separately.
    pub responsibilities: BTreeMap<UnitId, FrontComponentId>,
    pub sectors: Vec<FrontComponentSector>,
    pub responsibility_revision: u64,
}

impl Default for EffectiveFrontageTopology {
    fn default() -> Self {
        Self {
            policy_version: TOPOLOGY_POLICY_VERSION,
            generation: 0,
            primary: None,
            components: Vec::new(),
            unresolved: None,
            changes: Vec::new(),
            next_id: Some(1),
            continuation: Vec::new(),
            continuation_primary: None,
            primary_contact_closed: false,
            contact_frontier: Vec::new(),
            frontier_complete: true,
            responsibilities: BTreeMap::new(),
            sectors: Vec::new(),
            responsibility_revision: 0,
        }
    }
}

impl EffectiveFrontageTopology {
    #[must_use]
    pub fn component(&self, id: FrontComponentId) -> Option<&FrontComponent> {
        self.components.iter().find(|c| c.id == id)
    }

    #[must_use]
    pub fn primary_component(&self) -> Option<&FrontComponent> {
        self.component(self.primary?)
    }

    /// Corps inherit one ordered span of the validated open lineage. Other
    /// components stay with the source. No choice by length or component order.
    pub(crate) fn delegable_primary(&self) -> Option<&FrontComponent> {
        let main = self.open_primary()?;
        (self.components.iter().all(|c| {
            c.id == main.id
                || c.kind == FrontComponentKind::Closed
                || c.boundary_anchors.iter().all(Option::is_some)
        }))
        .then_some(main)
    }

    pub(crate) fn open_primary(&self) -> Option<&FrontComponent> {
        let main = self.primary_component()?;
        (self.unresolved.is_none()
            && !self.primary_contact_closed
            && main.kind == FrontComponentKind::Open
            && !main.edges.is_empty())
        .then_some(main)
    }
}

/// Enumerate a fixed-radius neighbourhood of frontage cells, including i32 borders.
pub(crate) fn local_coordinates(edges: &[FrontLineEdge], radius: i32) -> BTreeSet<MicroHexCoord> {
    let mut coordinates = BTreeSet::new();
    for edge in edges {
        for centre in [edge.friendly(), edge.opposing()] {
            for dq in -radius..=radius {
                for dr in (-radius).max(-dq - radius)..=radius.min(-dq + radius) {
                    if let (Some(q), Some(r)) =
                        (centre.q().checked_add(dq), centre.r().checked_add(dr))
                    {
                        coordinates.insert(MicroHexCoord::new(q, r));
                    }
                }
            }
        }
    }
    coordinates
}

impl GameState {
    pub(crate) fn local_contact_boundary(
        &self,
        faction: FactionId,
        coordinates: &BTreeSet<MicroHexCoord>,
    ) -> TerritorialBoundary {
        let mut canonical = BTreeMap::new();
        for &friendly in coordinates {
            if self.control_at(friendly) != Some(TerritorialControl::Controlled(faction)) {
                continue;
            }
            for direction in HexDirection::ALL {
                self.record_work(crate::WorkMetric::FrontTopologyBoundaryEdges, 1);
                let Some(opposing) = offset_coordinate(friendly, direction) else {
                    continue;
                };
                if self
                    .control_at(opposing)
                    .is_some_and(|control| control != TerritorialControl::Controlled(faction))
                {
                    let edge = FrontLineEdge::new(friendly, opposing, direction);
                    canonical.insert(physical_edge_for(friendly, direction), edge);
                }
            }
        }
        TerritorialBoundary {
            owning_faction: faction,
            edges: canonical.into_values().collect(),
        }
    }

    /// A delegated child inherits only its exact ordinary parent contact span.
    /// Complete admission and stable primary lineage are identical to ordinary topology;
    /// no local discovery may extend ownership across a sibling boundary.
    pub(crate) fn rebuild_delegated_frontage_topology(
        &self,
        order_id: FrontLineOrderId,
        projection: &EffectiveFrontLineResult,
        previous: &EffectiveFrontageTopology,
        audit: &mut FrontContactAudit,
    ) -> EffectiveFrontageTopology {
        self.record_work(crate::WorkMetric::FrontTopologyRebuilds, 1);
        let mut next = previous.clone();
        if previous.policy_version != TOPOLOGY_POLICY_VERSION {
            next.unresolved = Some(
                EffectiveFrontLineUnresolvedReason::UnsupportedTopologyPolicy(
                    previous.policy_version,
                ),
            );
            next.primary = None;
            next.components.clear();
            next.responsibilities.clear();
            next.sectors.clear();
            next.generation = next.generation.saturating_add(1);
            return next;
        }
        next.unresolved = projection.unresolved_reason();
        let Some(edges) = projection.edges() else {
            next.primary = None;
            next.components.clear();
            next.responsibilities.clear();
            next.sectors.clear();
            if next != *previous {
                next.generation = next.generation.saturating_add(1);
            }
            return next;
        };
        let mut component = component_from_chain(edges);
        anchor_component(self, &mut component);
        let Some(candidates) = admit_generation(self, order_id, &mut next, vec![component], audit)
        else {
            return next;
        };
        let mut history = previous.clone();
        if history.components.is_empty() {
            history.components = history.continuation.clone();
            history.primary = history.continuation_primary;
        }
        assign_lineage_with_source(self, &history, &mut next, candidates, true);
        if next.unresolved.is_none() {
            next.continuation = next.components.clone();
            next.continuation_primary = next.primary;
            next.commit_contact_frontier();
        }
        next
    }

    pub(crate) fn rebuild_frontage_topology(
        &self,
        order_id: FrontLineOrderId,
        primary: &EffectiveFrontLineResult,
        previous: &EffectiveFrontageTopology,
        audit: &mut FrontContactAudit,
    ) -> EffectiveFrontageTopology {
        self.record_work(crate::WorkMetric::FrontTopologyRebuilds, 1);
        let mut next = previous.clone();
        if previous.policy_version != TOPOLOGY_POLICY_VERSION {
            next.unresolved = Some(
                EffectiveFrontLineUnresolvedReason::UnsupportedTopologyPolicy(
                    previous.policy_version,
                ),
            );
            next.primary = None;
            next.components.clear();
            next.responsibilities.clear();
            next.sectors.clear();
            next.generation = next.generation.saturating_add(1);
            return next;
        }
        audit.primary_projection_rejection = primary.unresolved_reason();
        let continuation_permitted = matches!(
            primary.unresolved_reason(),
            None | Some(
                EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath
                    | EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedStart
                    | EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedEnd
                    | EffectiveFrontLineUnresolvedReason::SeedStartDisplacementExceeded { .. }
                    | EffectiveFrontLineUnresolvedReason::SeedEndDisplacementExceeded { .. }
                    | EffectiveFrontLineUnresolvedReason::SeedContinuityExceeded { .. }
                    | EffectiveFrontLineUnresolvedReason::AuthoredSectorDriftExceeded
                    | EffectiveFrontLineUnresolvedReason::ImplausibleEffectiveLength { .. }
            )
        );
        if let Some(candidates) = continuation_permitted
            .then(|| self.inherited_frontage_components(order_id, previous, primary, audit))
            .flatten()
        {
            let mut history = previous.clone();
            if history.components.is_empty() {
                history.components = history.continuation.clone();
                history.primary = history.continuation_primary;
            }
            next.unresolved = None;
            next.primary_contact_closed = false;
            let Some(candidates) = admit_generation(self, order_id, &mut next, candidates, audit)
            else {
                return next;
            };
            assign_lineage_with_source(self, &history, &mut next, candidates, true);
            if next.unresolved.is_none() {
                next.continuation = next.components.clone();
                next.continuation_primary = next.primary;
                next.commit_contact_frontier();
            }
            return next;
        }
        next.unresolved = primary.unresolved_reason();
        let Some(main) = primary.edges() else {
            next.primary = None;
            next.components.clear();
            next.responsibilities.clear();
            next.sectors.clear();
            if next != *previous {
                next.generation = next.generation.saturating_add(1);
            }
            return next;
        };
        let Some(order) = self.front_line_order(order_id) else {
            return next;
        };
        let mut history = previous.clone();
        if history.components.is_empty() {
            history.components = history.continuation.clone();
            history.primary = history.continuation_primary;
        }
        let previous = &history;
        let mut seed = main.to_vec();
        seed.extend(
            previous
                .components
                .iter()
                .flat_map(|c| c.edges.iter().copied()),
        );
        let boundary = self.local_contact_boundary(
            order.owning_faction(),
            &local_coordinates(&seed, DISCOVERY_RADIUS),
        );
        audit.examine(&boundary);
        audit.classify(main, None);
        let mut candidates = vec![component_from_chain(main)];
        let prior_edges: BTreeSet<_> = if previous.components.is_empty() {
            order
                .reference_edges()
                .iter()
                .filter_map(|e| e.physical_edge())
                .collect()
        } else {
            previous
                .components
                .iter()
                .flat_map(|c| c.edges.iter().filter_map(|e| e.physical_edge()))
                .collect()
        };
        if let Ok(graph) = BoundaryGraph::new(boundary) {
            for mut candidate in connected_components(&graph) {
                self.record_work(crate::WorkMetric::FrontTopologyDiscoveries, 1);
                if candidate.edges.iter().any(|e| main.contains(e)) {
                    audit.classify(
                        &candidate.edges,
                        Some(FrontContactOmission::OutsidePrimarySpan),
                    );
                    audit.classify(main, None);
                    next.primary_contact_closed = candidate.kind == FrontComponentKind::Closed;
                    if next.primary_contact_closed
                        && !previous.primary_contact_closed
                        && !previous.components.is_empty()
                    {
                        next.primary = None;
                        next.components.clear();
                        next.responsibilities.clear();
                        next.sectors.clear();
                        next.unresolved =
                            Some(EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath);
                        next.primary_contact_closed = previous.primary_contact_closed;
                        next.generation = next.generation.saturating_add(1);
                        return next;
                    }
                    continue;
                }
                // A new child must share real prior boundary, not just be nearby.
                // Existing components may change every edge within one local step.
                let overlaps = candidate
                    .edges
                    .iter()
                    .filter_map(|e| e.physical_edge())
                    .any(|e| prior_edges.contains(&e));
                let continues = previous
                    .components
                    .iter()
                    .filter(|c| Some(c.id) != previous.primary)
                    .any(|old| {
                        old.kind == candidate.kind
                            && candidate.edges.iter().all(|e| {
                                old.edges
                                    .iter()
                                    .any(|p| e.friendly().distance_to(p.friendly()) <= 1)
                            })
                    });
                if !overlaps && !continues {
                    audit.classify(&candidate.edges, Some(FrontContactOmission::NoLocalLineage));
                    continue;
                }
                if candidate.kind == FrontComponentKind::Open {
                    audit.classify(
                        &candidate.edges,
                        Some(FrontContactOmission::OutsideRetainedSpan),
                    );
                    // A corridor cut is not permission to acquire the entire
                    // adjacent boundary. Retain only the span of prior responsibility.
                    let indices: Vec<_> = candidate
                        .edges
                        .iter()
                        .enumerate()
                        .filter_map(|(i, e)| {
                            e.physical_edge()
                                .filter(|p| prior_edges.contains(p))
                                .map(|_| i)
                        })
                        .collect();
                    if let (Some(&start), Some(&end)) = (indices.first(), indices.last()) {
                        candidate.edges = candidate.edges[start..=end].to_vec();
                        candidate.vertices = candidate.vertices[start..=end + 1].to_vec();
                    } else {
                        continue;
                    }
                }
                if candidate.kind == FrontComponentKind::Closed {
                    candidate.interior = classify_interior(self, &candidate);
                }
                audit.classify(&candidate.edges, None);
                candidates.push(candidate);
            }
        }
        for component in &mut candidates {
            anchor_component(self, component);
        }
        let Some(candidates) = admit_generation(self, order_id, &mut next, candidates, audit)
        else {
            return next;
        };
        assign_lineage(self, previous, &mut next, candidates);
        next.continuation = next.components.clone();
        next.continuation_primary = next.primary;
        next.commit_contact_frontier();
        next
    }
}

pub(super) fn anchor_component(state: &GameState, component: &mut FrontComponent) {
    component.boundary_anchors = component.endpoints().map_or([None; 2], |ends| {
        ends.map(|endpoint| crate::FrontBoundaryAnchor::at(state.map(), endpoint))
    });
}

/// Only whole valid components reach identity assignment/publication. Secondary
/// rejection retires that candidate locally; a primary failure blocks the order.
fn admit_generation(
    state: &GameState,
    order_id: FrontLineOrderId,
    next: &mut EffectiveFrontageTopology,
    candidates: Vec<FrontComponent>,
    audit: &mut FrontContactAudit,
) -> Option<Vec<FrontComponent>> {
    let faction = state.front_line_order(order_id)?.owning_faction();
    match super::component_validation::admit_components(state, faction, candidates) {
        Ok(admission) => {
            for (component, reason) in admission.rejected {
                audit.classify(
                    &component.edges,
                    Some(FrontContactOmission::ComponentRejected(reason)),
                );
            }
            Some(admission.accepted)
        }
        Err(reason) => {
            next.primary = None;
            next.components.clear();
            next.responsibilities.clear();
            next.sectors.clear();
            next.unresolved = Some(EffectiveFrontLineUnresolvedReason::InvalidPrimaryComponent(
                reason,
            ));
            next.generation = next.generation.saturating_add(1);
            None
        }
    }
}

pub(crate) fn component_from_chain(edges: &[FrontLineEdge]) -> FrontComponent {
    let mut vertices = Vec::new();
    if let Ok((start, _)) = exact_chain_anchors(edges) {
        vertices.push(start);
        let mut at = start;
        for edge in edges {
            if let Some(next) = edge.physical_edge().and_then(|e| e.other_endpoint(at)) {
                vertices.push(next);
                at = next;
            }
        }
    }
    FrontComponent {
        id: FrontComponentId(0),
        kind: FrontComponentKind::Open,
        edges: edges.to_vec(),
        vertices,
        boundary_anchors: [None; 2],
        interior: None,
        parents: Vec::new(),
    }
}

pub(super) fn connected_components(graph: &BoundaryGraph) -> Vec<FrontComponent> {
    let mut remaining: BTreeSet<_> = graph.edges.keys().copied().collect();
    let mut result = Vec::new();
    while let Some(&first) = remaining.first() {
        let mut group = BTreeSet::new();
        let mut pending = vec![first];
        while let Some(edge) = pending.pop() {
            if !group.insert(edge) {
                continue;
            }
            for endpoint in edge.endpoints() {
                if let Some(adjacent) = graph.adjacency.get(&endpoint) {
                    pending.extend(adjacent.iter().filter(|e| !group.contains(e)).copied());
                }
            }
        }
        for edge in &group {
            remaining.remove(edge);
        }
        let endpoints: BTreeSet<_> = group.iter().flat_map(|e| e.endpoints()).collect();
        let start = endpoints
            .iter()
            .find(|p| graph.adjacency.get(p).is_some_and(|e| e.len() == 1))
            .or_else(|| endpoints.first())
            .copied();
        let Some(start) = start else {
            continue;
        };
        let mut at = start;
        let mut visited = BTreeSet::new();
        let mut edges = Vec::new();
        let mut vertices = vec![start];
        while let Some(edge) = graph
            .adjacency
            .get(&at)
            .and_then(|es| es.iter().find(|e| !visited.contains(*e)))
            .copied()
        {
            visited.insert(edge);
            let Some(next) = edge.other_endpoint(at) else {
                break;
            };
            let Some(directed) = graph.edges.get(&edge) else {
                break;
            };
            edges.push(*directed);
            vertices.push(next);
            at = next;
            if at == start {
                break;
            }
        }
        if visited.len() != group.len() {
            continue;
        }
        result.push(FrontComponent {
            id: FrontComponentId(0),
            kind: if at == start {
                FrontComponentKind::Closed
            } else {
                FrontComponentKind::Open
            },
            boundary_anchors: [None; 2],
            edges,
            vertices,
            interior: None,
            parents: Vec::new(),
        });
    }
    result
}

pub(super) fn classify_interior(
    state: &GameState,
    component: &FrontComponent,
) -> Option<FrontComponentInterior> {
    let area: i128 = component
        .vertices
        .windows(2)
        .map(|p| {
            i128::from(p[0].u()) * i128::from(p[1].v())
                - i128::from(p[1].u()) * i128::from(p[0].v())
        })
        .sum();
    if area == 0 {
        return None;
    }
    let mut interior = None;
    for (edge, vertices) in component.edges.iter().zip(component.vertices.windows(2)) {
        let a = vertices[0];
        let b = vertices[1];
        let cell = edge.friendly();
        let cross = i128::from(b.u() - a.u())
            * (i128::from(cell.q()) + 2 * i128::from(cell.r()) - i128::from(a.v()))
            - i128::from(b.v() - a.v()) * (3 * i128::from(cell.q()) - i128::from(a.u()));
        let inside = if cross.signum() == area.signum() {
            cell
        } else {
            edge.opposing()
        };
        let current = match state.control_at(inside)? {
            TerritorialControl::Neutral => FrontComponentInterior::Neutral,
            TerritorialControl::Controlled(f) => FrontComponentInterior::Controlled(f),
        };
        if interior.is_some_and(|old| old != current) {
            return Some(FrontComponentInterior::Mixed);
        }
        interior = Some(current);
    }
    interior
}

fn retain_cycle_seam(component: &mut FrontComponent, old: &FrontComponent) {
    if component.kind != FrontComponentKind::Closed || old.kind != FrontComponentKind::Closed {
        return;
    }
    let Some((old_index, index)) = old
        .edges
        .iter()
        .enumerate()
        .find_map(|(oi, e)| component.edges.iter().position(|n| n == e).map(|i| (oi, i)))
    else {
        return;
    };
    if component.vertices.get(index) != old.vertices.get(old_index) {
        component.edges.reverse();
        component.vertices.reverse();
    }
    let Some(index) = component
        .edges
        .iter()
        .position(|e| Some(e) == old.edges.get(old_index))
    else {
        return;
    };
    component.edges.rotate_left(index);
    component.vertices.pop();
    component.vertices.rotate_left(index);
    if let Some(first) = component.vertices.first().copied() {
        component.vertices.push(first);
    }
}

fn assign_lineage(
    state: &GameState,
    previous: &EffectiveFrontageTopology,
    next: &mut EffectiveFrontageTopology,
    candidates: Vec<FrontComponent>,
) {
    assign_lineage_with_source(state, previous, next, candidates, false);
}

fn assign_lineage_with_source(
    state: &GameState,
    previous: &EffectiveFrontageTopology,
    next: &mut EffectiveFrontageTopology,
    mut candidates: Vec<FrontComponent>,
    preserve_primary: bool,
) {
    let mut scores = Vec::new();
    let mut overlaps = BTreeMap::<FrontComponentId, Vec<usize>>::new();
    let inherited_edges: BTreeMap<_, _> = previous
        .contact_frontier
        .iter()
        .map(|entry| (entry.edge, &entry.parents))
        .collect();
    for old in &previous.components {
        let identities: BTreeSet<_> = old.edges.iter().filter_map(|e| e.physical_edge()).collect();
        for (index, candidate) in candidates.iter().enumerate() {
            state.record_work(crate::WorkMetric::FrontTopologyLineageComparisons, 1);
            let physical_overlap = candidate
                .edges
                .iter()
                .filter_map(|e| e.physical_edge())
                .filter(|e| identities.contains(e))
                .count();
            let inherited = candidate
                .edges
                .iter()
                .filter(|edge| {
                    inherited_edges
                        .get(edge)
                        .is_some_and(|parents| parents.contains(&old.id))
                })
                .count();
            let overlap = physical_overlap.max(inherited);
            let distance = candidate
                .edges
                .iter()
                .flat_map(|e| {
                    old.edges
                        .iter()
                        .map(move |p| e.friendly().distance_to(p.friendly()))
                })
                .min()
                .unwrap_or(u64::MAX);
            if overlap > 0 {
                overlaps.entry(old.id).or_default().push(index);
            }
            let main_continuation = index == 0 && Some(old.id) == previous.primary;
            if overlap > 0 || main_continuation || (old.kind == candidate.kind && distance <= 1) {
                scores.push((
                    std::cmp::Reverse(overlap),
                    old.kind != candidate.kind,
                    distance,
                    old.id,
                    index,
                ));
            }
        }
    }
    // Proven open-source continuation retains primary identity across a split.
    // Without that proof, the existing strongest-overlap rule decides identity.
    let primary_continues = preserve_primary
        || scores
            .iter()
            .filter(|score| Some(score.3) == previous.primary)
            .min()
            .is_some_and(|score| score.4 == 0);
    scores.sort_unstable_by_key(|score| {
        (
            !(primary_continues && Some(score.3) == previous.primary && score.4 == 0),
            *score,
        )
    });
    let mut used = BTreeSet::new();
    let mut assigned = BTreeSet::new();
    for (_, _, _, old_id, index) in scores {
        if used.contains(&old_id) || assigned.contains(&index) {
            continue;
        }
        let Some(old) = previous.component(old_id) else {
            continue;
        };
        let Some(candidate) = candidates.get_mut(index) else {
            continue;
        };
        used.insert(old_id);
        assigned.insert(index);
        candidate.id = old_id;
        candidate.parents = old.parents.clone();
        retain_cycle_seam(candidate, old);
    }
    let mut changes = Vec::new();
    for (index, candidate) in candidates.iter_mut().enumerate() {
        if !assigned.contains(&index) {
            let Some(id) = next.next_id else {
                next.primary = None;
                next.components.clear();
                next.responsibilities.clear();
                next.sectors.clear();
                next.unresolved =
                    Some(EffectiveFrontLineUnresolvedReason::ComponentIdentityExhausted);
                next.generation = next.generation.saturating_add(1);
                return;
            };
            candidate.id = FrontComponentId(id);
            next.next_id = id.checked_add(1);
            candidate.parents = overlaps
                .iter()
                .filter_map(|(id, children)| children.contains(&index).then_some(*id))
                .collect();
            changes.push(FrontTopologyChange::Created(candidate.id));
        }
    }
    for (parent, children) in &overlaps {
        if children.len() > 1 {
            state.record_work(crate::WorkMetric::FrontTopologySplits, 1);
            changes.push(FrontTopologyChange::Split {
                parent: *parent,
                children: children
                    .iter()
                    .filter_map(|i| candidates.get(*i).map(|c| c.id))
                    .collect(),
            });
        }
    }
    for old in &previous.components {
        if used.contains(&old.id) {
            continue;
        }
        if let Some(child) = overlaps
            .get(&old.id)
            .and_then(|children| children.first())
            .and_then(|i| candidates.get(*i))
        {
            state.record_work(crate::WorkMetric::FrontTopologyMerges, 1);
            changes.push(FrontTopologyChange::Merged {
                survivor: child.id,
                retired: vec![old.id],
            });
        } else {
            changes.push(FrontTopologyChange::Disappeared(old.id));
        }
    }
    next.primary = candidates.first().map(|c| c.id);
    candidates.sort_by_key(|c| c.id);
    next.components = candidates;
    next.responsibilities
        .retain(|_, id| next.components.iter().any(|c| c.id == *id));
    next.sectors
        .retain(|sector| next.components.iter().any(|c| c.id == sector.component));
    if next.components != previous.components
        || next.primary != previous.primary
        || next.unresolved != previous.unresolved
    {
        next.generation = previous.generation.saturating_add(1);
        next.changes = changes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};

    fn chain() -> Vec<FrontLineEdge> {
        (-3..=3)
            .flat_map(|r| {
                [
                    FrontLineEdge::new(
                        MicroHexCoord::new(0, r),
                        MicroHexCoord::new(1, r - 1),
                        HexDirection::NorthEast,
                    ),
                    FrontLineEdge::new(
                        MicroHexCoord::new(0, r),
                        MicroHexCoord::new(1, r),
                        HexDirection::East,
                    ),
                ]
            })
            .collect()
    }

    #[test]
    fn topology_strongest_child_keeps_identity_even_when_it_is_not_primary() {
        let state = GameState::new(MicroHexMap::new());
        let mut old = EffectiveFrontageTopology::default();
        assign_lineage(
            &state,
            &EffectiveFrontageTopology::default(),
            &mut old,
            vec![component_from_chain(&chain())],
        );
        let primary = old.primary.unwrap();
        let children = vec![
            component_from_chain(&chain()[..4]),
            component_from_chain(&chain()[6..]),
        ];
        let mut next = old.clone();
        assign_lineage(&state, &old, &mut next, children.clone());
        assert_ne!(next.primary, Some(primary));
        assert_eq!(next.component(primary).unwrap().edges, chain()[6..]);
        let mut twin = old.clone();
        assign_lineage(&state.clone(), &old, &mut twin, children);
        assert_eq!(next, twin);
        assert_eq!(next.primary_component().unwrap().parents, vec![primary]);
    }

    #[test]
    fn topology_equal_merge_uses_stable_id_and_never_reuses_retired_ids() {
        let state = GameState::new(MicroHexMap::new());
        let mut old = EffectiveFrontageTopology::default();
        assign_lineage(
            &state,
            &EffectiveFrontageTopology::default(),
            &mut old,
            vec![
                component_from_chain(&chain()[..6]),
                component_from_chain(&chain()[8..]),
            ],
        );
        let first = old.primary.unwrap();
        let allocator = old.next_id;
        let mut next = old.clone();
        assign_lineage(
            &state,
            &old,
            &mut next,
            vec![component_from_chain(&chain())],
        );
        assert_eq!(next.primary, Some(first));
        assert_eq!(next.next_id, allocator);
        let encoded = serde_json::to_string(&next).unwrap();
        assert_eq!(
            serde_json::from_str::<EffectiveFrontageTopology>(&encoded).unwrap(),
            next
        );
    }

    #[test]
    fn topology_unambiguous_main_merge_preserves_source_even_with_larger_secondary_overlap() {
        let state = GameState::new(MicroHexMap::new());
        let mut previous = EffectiveFrontageTopology::default();
        assign_lineage(
            &state,
            &EffectiveFrontageTopology::default(),
            &mut previous,
            vec![
                component_from_chain(&chain()[..4]),
                component_from_chain(&chain()[6..]),
            ],
        );
        let mut merged = previous.clone();
        assign_lineage(
            &state,
            &previous,
            &mut merged,
            vec![component_from_chain(&chain())],
        );
        assert_eq!(merged.primary, previous.primary);
        assert_eq!(merged.components.len(), 1);
        assert!(
            merged
                .changes
                .iter()
                .any(|change| matches!(change, FrontTopologyChange::Merged { .. }))
        );
    }

    #[test]
    fn topology_friendly_interior_and_canonical_cycle_are_exact_at_negative_coordinates() {
        let centre = MicroHexCoord::new(-5, -4);
        let mut map = MicroHexMap::new();
        for p in centre.checked_within_radius(2).unwrap() {
            map.insert(MicroHexTile::new(
                p,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for p in centre.checked_within_radius(2).unwrap() {
            state
                .set_control(
                    p,
                    TerritorialControl::Controlled(if p == centre {
                        FactionId::SideA
                    } else {
                        FactionId::SideB
                    }),
                )
                .unwrap();
        }
        let graph = BoundaryGraph::new(state.territorial_boundary(FactionId::SideA))
            .unwrap_or_else(|()| panic!("manifold boundary"));
        let components = connected_components(&graph);
        assert_eq!(components.len(), 1);
        let cycle = &components[0];
        assert_eq!(cycle.kind, FrontComponentKind::Closed);
        assert_eq!(cycle.edges.len(), 6);
        assert_eq!(cycle.endpoints(), None);
        assert_eq!(
            classify_interior(&state, cycle),
            Some(FrontComponentInterior::Controlled(FactionId::SideA))
        );
        assert_eq!(connected_components(&graph), components);
        let mut rotated = cycle.clone();
        rotated.edges.reverse();
        rotated.vertices.reverse();
        retain_cycle_seam(&mut rotated, cycle);
        assert_eq!(rotated, *cycle);
    }

    #[test]
    fn topology_identity_exhaustion_fails_without_duplicate_ids() {
        let state = GameState::new(MicroHexMap::new());
        let old = EffectiveFrontageTopology {
            next_id: Some(u64::MAX),
            ..Default::default()
        };
        let mut next = old.clone();
        assign_lineage(
            &state,
            &old,
            &mut next,
            vec![
                component_from_chain(&chain()[..4]),
                component_from_chain(&chain()[6..]),
            ],
        );
        assert_eq!(
            next.unresolved,
            Some(EffectiveFrontLineUnresolvedReason::ComponentIdentityExhausted)
        );
        assert!(next.components.is_empty());
    }

    #[test]
    fn topology_local_neighbourhood_clips_safely_at_coordinate_limits() {
        for q in [i32::MIN, i32::MAX - 1] {
            let edge = FrontLineEdge::new(
                MicroHexCoord::new(q, 0),
                MicroHexCoord::new(q + 1, 0),
                HexDirection::East,
            );
            let coordinates = local_coordinates(&[edge], DISCOVERY_RADIUS);
            assert!(coordinates.contains(&edge.friendly()));
            assert!(coordinates.contains(&edge.opposing()));
            assert!(coordinates.iter().all(|c| {
                c.distance_to(edge.friendly())
                    .min(c.distance_to(edge.opposing()))
                    <= DISCOVERY_RADIUS as u64
            }));
        }
    }
}
