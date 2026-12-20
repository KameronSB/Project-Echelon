//! Local contact replacement, retained as authority rather than inferred from a
//! search radius. Only contact removed by one control edit can be inherited.
use super::contact_audit::FrontContinuationRejection;
use super::topology::{EffectiveFrontageTopology, FrontComponent, FrontComponentId};
use super::*;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FrontContactLineage {
    pub edge: FrontLineEdge,
    pub parents: Vec<FrontComponentId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FrontContactContinuation {
    pub entries: Vec<FrontContactLineage>,
    pub complete: bool,
}

impl EffectiveFrontageTopology {
    pub(super) fn commit_contact_frontier(&mut self) {
        self.contact_frontier = self
            .components
            .iter()
            .flat_map(|component| {
                component.edges.iter().map(|&edge| FrontContactLineage {
                    edge,
                    parents: vec![component.id],
                })
            })
            .collect();
        self.contact_frontier.sort_by_key(|entry| entry.edge);
        self.frontier_complete = true;
    }
}

impl GameState {
    fn incident_contacts(
        &self,
        coordinate: MicroHexCoord,
        control: TerritorialControl,
        faction: FactionId,
    ) -> BTreeSet<FrontLineEdge> {
        HexDirection::ALL
            .into_iter()
            .filter_map(|direction| {
                let adjacent = offset_coordinate(coordinate, direction)?;
                let adjacent_control = self.control_at(adjacent)?;
                if control == TerritorialControl::Controlled(faction)
                    && adjacent_control != TerritorialControl::Controlled(faction)
                {
                    Some(FrontLineEdge::new(coordinate, adjacent, direction))
                } else if control != TerritorialControl::Controlled(faction)
                    && adjacent_control == TerritorialControl::Controlled(faction)
                {
                    Some(FrontLineEdge::new(
                        adjacent,
                        coordinate,
                        direction_between(adjacent, coordinate)?,
                    ))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Called before publishing a control change through either authoritative
    /// control-entry path. At most the six incident contacts change. A replacement
    /// crossing an unowned responsibility endpoint is not an ownership grant.
    pub(crate) fn propagate_frontage_control_change(
        &mut self,
        coordinate: MicroHexCoord,
        before: TerritorialControl,
        after: TerritorialControl,
    ) {
        let orders: Vec<_> = self
            .front_line_topologies
            .keys()
            .filter_map(|&id| self.front_line_order(id).map(|o| (id, o.owning_faction())))
            .collect();
        for (id, faction) in orders {
            self.record_work(crate::WorkMetric::FrontTopologyControlEdgeChecks, 12);
            let old = self.incident_contacts(coordinate, before, faction);
            let new = self.incident_contacts(coordinate, after, faction);
            let removed: BTreeSet<_> = old.difference(&new).copied().collect();
            if removed.is_empty() {
                continue;
            }
            let Some(topology) = self.front_line_topologies.get(&id) else {
                continue;
            };
            let current = self
                .front_line_contact_continuations
                .get(&id)
                .map_or(topology.contact_frontier.as_slice(), |frontier| {
                    frontier.entries.as_slice()
                });
            if !removed.iter().any(|edge| {
                current
                    .binary_search_by_key(edge, |entry| entry.edge)
                    .is_ok()
            }) {
                continue;
            }
            let frontier = self
                .front_line_contact_continuations
                .entry(id)
                .or_insert_with(|| FrontContactContinuation {
                    entries: topology.contact_frontier.clone(),
                    complete: topology.frontier_complete,
                });
            let inherited: Vec<_> = frontier
                .entries
                .iter()
                .filter(|entry| removed.contains(&entry.edge))
                .collect();
            let complete = inherited.len() == removed.len();
            let removed_count = inherited.len();
            if !inherited.is_empty() && !complete {
                frontier.complete = false;
            }
            let parents: Vec<_> = inherited
                .iter()
                .flat_map(|entry| entry.parents.iter().copied())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            frontier
                .entries
                .retain(|entry| !removed.contains(&entry.edge));
            if complete && !parents.is_empty() {
                for &edge in new.difference(&old) {
                    frontier.entries.push(FrontContactLineage {
                        edge,
                        parents: parents.clone(),
                    });
                }
                frontier.entries.sort_by_key(|entry| entry.edge);
            }
            let writes = removed_count
                + if complete {
                    new.difference(&old).count()
                } else {
                    0
                };
            self.record_work(
                crate::WorkMetric::FrontTopologyFrontierWrites,
                writes as u64,
            );
        }
    }

    /// Build only the already-owned, currently valid contact frontier. The wider
    /// local graph is an audit/closed-component witness, never a grant of contact.
    pub(super) fn inherited_frontage_components(
        &self,
        order_id: FrontLineOrderId,
        previous: &EffectiveFrontageTopology,
        projected: &EffectiveFrontLineResult,
        audit: &mut contact_audit::FrontContactAudit,
    ) -> Option<Vec<FrontComponent>> {
        audit.continuation_edges = previous.contact_frontier.len();
        let old_primary = previous.primary_component().or_else(|| {
            previous
                .continuation
                .iter()
                .find(|c| Some(c.id) == previous.continuation_primary)
        })?;
        let old_ends = old_primary.endpoints()?;
        if !previous.frontier_complete {
            audit.continuation_rejection =
                Some(FrontContinuationRejection::IncompleteResponsibilityReplacement);
            return None;
        }
        if previous.contact_frontier.is_empty() {
            return None;
        }
        let faction = self.front_line_order(order_id)?.owning_faction();
        let owned: Vec<_> = previous.contact_frontier.iter().map(|e| e.edge).collect();
        // A safe projection can legitimately migrate a responsibility endpoint.
        // A partial frontier cannot overrule new contact admitted by that policy.
        if projected
            .edges()
            .is_some_and(|edges| edges.iter().any(|e| !owned.contains(e)))
        {
            audit.continuation_rejection =
                Some(FrontContinuationRejection::ProjectionAdmitsNewSpan);
            return None;
        }
        // Coalesced external edits are still one bounded topology transition.
        // Compare the old source with ALL of its descendants, not just the open
        // child after a split. Ordinary successive movement rebases each commit.
        let inherited_source_edges: BTreeSet<_> = previous
            .contact_frontier
            .iter()
            .filter(|e| e.parents.contains(&old_primary.id))
            .map(|e| e.edge)
            .collect();
        let inherited_source: Vec<_> = inherited_source_edges
            .iter()
            .filter_map(|e| e.physical_edge())
            .collect();
        let old_source: Vec<_> = old_primary
            .edges
            .iter()
            .filter_map(|e| e.physical_edge())
            .collect();
        let candidate_set = inherited_source.iter().copied().collect();
        self.record_work(
            crate::WorkMetric::FrontTopologyContinuationComparisons,
            inherited_source.len() as u64 * old_source.len() as u64,
        );
        let (_, maximum) = ProjectionDeviationTable::new(&candidate_set, &old_source)
            .evaluate(&inherited_source, &mut Vec::new())?;
        if maximum > FrontLineProjectionPolicy::PROVISIONAL.maximum_local_deviation() {
            audit.continuation_rejection = Some(FrontContinuationRejection::ExcessiveLocalChange);
            return None;
        }
        if owned.iter().any(|edge| {
            self.control_at(edge.friendly()) != Some(TerritorialControl::Controlled(faction))
                || self
                    .control_at(edge.opposing())
                    .is_none_or(|c| c == TerritorialControl::Controlled(faction))
        }) {
            audit.continuation_rejection = Some(FrontContinuationRejection::InvalidCurrentContact);
            return None;
        }
        let local = self.local_contact_boundary(
            faction,
            &topology::local_coordinates(&owned, topology::DISCOVERY_RADIUS),
        );
        audit.examine(&local);
        audit.continuation_edges = owned.len();
        let local_graph = BoundaryGraph::new(local).ok()?;
        let local_components = topology::connected_components(&local_graph);
        let closed_edges: BTreeSet<_> = local_components
            .iter()
            .filter(|c| c.kind == topology::FrontComponentKind::Closed)
            .flat_map(|c| c.edges.iter().copied())
            .collect();
        for component in &local_components {
            audit.classify(
                &component.edges,
                Some(contact_audit::FrontContactOmission::NoLocalLineage),
            );
        }
        let graph = BoundaryGraph::new(TerritorialBoundary {
            owning_faction: faction,
            edges: owned,
        })
        .ok()?;
        let mut candidates = topology::connected_components(&graph);
        let mut ranked = Vec::new();
        for (index, candidate) in candidates.iter_mut().enumerate() {
            self.record_work(crate::WorkMetric::FrontTopologyDiscoveries, 1);
            topology::anchor_component(self, candidate);
            if candidate.kind == topology::FrontComponentKind::Closed {
                candidate.interior = topology::classify_interior(self, candidate);
                continue;
            }
            if candidate.edges.iter().any(|e| closed_edges.contains(e)) {
                continue; // A responsibility slice of a pocket is not a main front.
            }
            let inherited_primary = candidate
                .edges
                .iter()
                .filter(|edge| inherited_source_edges.contains(edge))
                .count();
            if inherited_primary == 0 {
                continue;
            }
            let ends = candidate.endpoints()?;
            let paired = old_ends[0]
                .distance_squared(ends[0])
                .saturating_add(old_ends[1].distance_squared(ends[1]));
            let reversed = old_ends[0]
                .distance_squared(ends[1])
                .saturating_add(old_ends[1].distance_squared(ends[0]));
            if reversed < paired {
                candidate.edges.reverse();
                candidate.vertices.reverse();
                candidate.boundary_anchors.reverse();
            }
            let ends = candidate.endpoints()?;
            let endpoints_retained = ends.iter().filter(|p| old_ends.contains(p)).count();
            let responsibility_ends_retained = old_ends
                .iter()
                .enumerate()
                .filter(|(i, endpoint)| {
                    old_primary.boundary_anchors[*i].is_none() && ends.contains(endpoint)
                })
                .count();
            let follows_projection = projected
                .edges()
                .is_some_and(|edges| edges.iter().all(|e| candidate.edges.contains(e)));
            // Retained endpoint identity precedes overlap: a large closed child
            // must not take the source simply because it owns most old edges.
            ranked.push((
                !follows_projection,
                std::cmp::Reverse(responsibility_ends_retained),
                std::cmp::Reverse(endpoints_retained),
                paired.min(reversed),
                std::cmp::Reverse(inherited_primary),
                index,
            ));
        }
        ranked.sort_unstable();
        let Some(&(projection, responsibility, retained, distance, overlap, primary_index)) =
            ranked.first()
        else {
            audit.continuation_rejection = Some(FrontContinuationRejection::NoOpenPrimary);
            return None;
        };
        if ranked.get(1).is_some_and(|other| {
            (other.0, other.1, other.2, other.3, other.4)
                == (projection, responsibility, retained, distance, overlap)
        }) {
            audit.continuation_rejection = Some(FrontContinuationRejection::AmbiguousPrimary);
            return None;
        }
        let primary = candidates.remove(primary_index);
        candidates.insert(0, primary);
        for local_component in &local_components {
            let primary_contact = candidates.first().is_some_and(|main| {
                main.edges
                    .iter()
                    .any(|edge| local_component.edges.contains(edge))
            });
            let retained_contact = candidates.iter().skip(1).any(|component| {
                component
                    .edges
                    .iter()
                    .any(|edge| local_component.edges.contains(edge))
            });
            if primary_contact || retained_contact {
                audit.classify(
                    &local_component.edges,
                    Some(if primary_contact {
                        contact_audit::FrontContactOmission::OutsidePrimarySpan
                    } else {
                        contact_audit::FrontContactOmission::OutsideRetainedSpan
                    }),
                );
            }
        }
        for candidate in &candidates {
            audit.classify(&candidate.edges, None);
        }
        audit.used_contact_continuation = true;
        Some(candidates)
    }
}
