//! Integration with existing deployment, without changing primary offensive lanes.
use super::*;
use crate::frontline::topology::{CONTAINMENT_POSITIONS_PER_BATTALION, CONTAINMENT_ROSTER_DIVISOR};
use crate::{EffectiveFrontageTopology, FrontComponentId, FrontComponentKind};

impl GameState {
    /// A validated cycle is a cut of the exact hex adjacency graph. The
    /// interior tag was computed from control on every inward side. Verify
    /// the opposite rim too, so a neutral boundary cannot imply isolation.
    /// This says nothing about supply routes or units inside the boundary.
    #[must_use]
    pub fn frontage_responsibilities(
        &self,
        source: FrontLineOrderId,
    ) -> Vec<crate::FrontageResponsibility> {
        use crate::{FrontComponentInterior::Controlled, FrontageRole as Role};
        let Some(t) = self
            .committed_frontage_topology(source)
            .filter(|t| t.unresolved.is_none())
        else {
            return Vec::new();
        };
        let Some(line) = self.front_line_order(source) else {
            return Vec::new();
        };
        let faction = line.owning_faction();
        let mut counts = BTreeMap::<_, usize>::new();
        for &component in t.responsibilities.values() {
            *counts.entry(component).or_default() += 1;
        }
        let army = self.army_delegation(source);
        t.components
            .iter()
            .map(|c| {
                let mut assigned = counts.get(&c.id).copied().unwrap_or_default();
                let independent = self.frontage_missions().find(|mission| {
                    mission.request.source == source
                        && mission.request.component == c.id
                        && mission.request.generation == t.generation
                        && mission.status == crate::FrontageMissionStatus::Active
                });
                let primary = Some(c.id) == t.primary;
                let kind = if primary && c.kind == FrontComponentKind::Open {
                    if let Some(d) = army {
                        assigned = d
                            .children
                            .values()
                            .filter_map(|&child| self.committed_frontage_topology(child))
                            .map(|ct| ct.responsibilities.len())
                            .sum();
                    }
                    Role::Primary
                } else if c.kind == FrontComponentKind::Open {
                    Role::SecondaryOpen
                } else if c.edges.iter().all(|e| {
                    self.control_at(e.friendly()) == Some(TerritorialControl::Controlled(faction))
                        && self.control_at(e.opposing())
                            == Some(TerritorialControl::Controlled(faction.opposite()))
                }) {
                    match c.interior {
                        Some(Controlled(side)) if side == faction => Role::FriendlyPocket,
                        Some(Controlled(_)) => Role::HostilePocket,
                        _ => Role::Unclassified,
                    }
                } else {
                    Role::Unclassified
                };
                if let Some(mission) = independent {
                    assigned = mission.participants.len();
                }
                let reason = match kind {
                    Role::Primary
                        if army.is_some()
                            && self.mission_aware_delegable_primary(source, t).is_none() =>
                    {
                        "Open split needs separate orders"
                    }
                    Role::Primary if army.is_some() => "Corps sectors on primary only",
                    Role::Primary => "Current operational front",
                    Role::Unclassified => "Mixed or uncertain control",
                    _ if independent.is_some() => "Independent formation assigned",
                    Role::SecondaryOpen if c.boundary_anchors.iter().any(Option::is_none) => {
                        "Disconnected span needs orders"
                    }
                    _ if army.is_some() => "No separate Corps assigned",
                    _ if assigned == 0 => "No eligible defensive cohort",
                    _ => "Defensive duty only",
                };
                crate::FrontageResponsibility {
                    component: c.id,
                    kind,
                    edges: c.edges.len(),
                    assigned,
                    reason,
                }
            })
            .collect()
    }

    /// Last reconciliation's local contact observations. Passive and disposable;
    /// callers must label pending/historical generations instead of treating them
    /// as current territorial truth.
    #[must_use]
    pub fn front_line_contact_audit(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<&crate::FrontContactAudit> {
        let topology = self.last_committed_frontage_presentation(order_id)?;
        self.front_line_contact_audits
            .get(&order_id)
            .filter(|audit| audit.generation == topology.generation)
    }

    pub(super) fn secondary_frontage_contact_cells(
        &self,
        order_id: FrontLineOrderId,
    ) -> BTreeSet<MicroHexCoord> {
        // A delegated Corps has a one-component topology by design. Its
        // movement and exploitation must also exclude the parent's pockets.
        let source = self.delegating_army_source(order_id).unwrap_or(order_id);
        self.committed_frontage_topology(source)
            .into_iter()
            .flat_map(|topology| {
                topology
                    .components
                    .iter()
                    .filter(|c| Some(c.id) != topology.primary)
            })
            .flat_map(|c| c.edges.iter().map(|e| e.opposing()))
            .collect()
    }

    /// Withdraw only automatic actions newly facing containment, preserving
    /// participant/controller identity, manual queues, breach history and latches.
    pub(super) fn release_secondary_frontage_offensive_actions(
        &mut self,
        order_id: FrontLineOrderId,
    ) {
        let excluded = self.secondary_frontage_contact_cells(order_id);
        if excluded.is_empty() {
            return;
        }
        let Some(plan) = self.offensive_plan_for_source(order_id).cloned() else {
            return;
        };
        let mut execution = plan.execution.clone();
        for participant in &mut execution.participants {
            let unit = participant.unit_id;
            let affected = self
                .destination_intent(unit)
                .filter(|i| {
                    i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                        && i.status().is_active()
                })
                .and_then(DestinationIntent::current_destination)
                .is_some_and(|p| {
                    excluded.contains(&p) && !self.explicit_reduction_target(&plan, unit, p)
                });
            if !affected {
                continue;
            }
            if let Some(DestinationIntentStatus::WaitingForCombat { combat_id, .. }) =
                self.destination_intent(unit).map(DestinationIntent::status)
            {
                self.withdraw_offensive_attacker(combat_id, unit);
            }
            self.cancel_destination_intent_only(
                unit,
                DestinationIntentCancellationReason::ExplicitStop,
            );
            if self.order(unit).is_some_and(|o| {
                o.source() == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
            }) {
                self.clear_order_for_engagement(unit);
            }
            participant.status = crate::OffensiveParticipantStatus::Waiting;
            participant.decision = crate::OffensiveLocalDecision {
                reason: crate::OffensiveDecisionReason::OutsideLocalResponsibility,
                ..Default::default()
            };
            if let Some(commitment) = execution.breakthroughs.commitments.get_mut(&unit) {
                commitment.state = crate::OffensiveExploitationState::Halted;
                commitment.halt_reason =
                    Some(crate::OffensiveExploitationHaltReason::NoLegalApproach);
                commitment.last_inputs = None;
                execution.breakthroughs.revision =
                    execution.breakthroughs.revision.saturating_add(1);
            }
        }
        self.store_offensive_execution(plan.id, execution);
    }

    /// Only current committed authority. Pending geometry must not drive decisions.
    #[must_use]
    pub fn committed_frontage_topology(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<&EffectiveFrontageTopology> {
        self.committed_effective_front_line_result(order_id)?;
        self.front_line_topologies.get(&order_id)
    }

    /// Complete historical display generation; never a planner input.
    #[must_use]
    pub fn last_committed_frontage_presentation(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<&EffectiveFrontageTopology> {
        self.last_committed_front_line_presentation(order_id)?;
        self.front_line_topologies.get(&order_id)
    }

    /// Passive component responsibility lookup, using stable runtime unit IDs.
    #[must_use]
    pub fn front_line_unit_component(
        &self,
        order_id: FrontLineOrderId,
        unit: UnitId,
    ) -> Option<FrontComponentId> {
        self.committed_frontage_topology(order_id)?
            .responsibilities
            .get(&unit)
            .copied()
    }

    pub(super) fn extend_component_deployment(
        &mut self,
        order_id: FrontLineOrderId,
        roster: &[UnitId],
        positions: &mut Vec<MicroHexCoord>,
        ranges: &mut BTreeMap<UnitId, (usize, usize)>,
    ) {
        let Some(mut topology) = self.front_line_topologies.get(&order_id).cloned() else {
            return;
        };
        let Some(primary) = topology.primary else {
            return;
        };
        let old = topology.responsibilities.clone();
        let old_sectors = topology.sectors.clone();
        topology.sectors.clear();
        let Some(owner) = self
            .front_line_order(order_id)
            .map(FrontLineOrder::commanding_formation)
        else {
            return;
        };
        let subordinates = self
            .front_line_subordinate_roster_signature(order_id)
            .unwrap_or_else(|| vec![(owner, roster.to_vec())]);
        topology.responsibilities.retain(|unit, component| {
            roster.contains(unit) && topology.components.iter().any(|c| c.id == *component)
        });
        for unit in roster {
            topology.responsibilities.entry(*unit).or_insert(primary);
        }
        // A quarter of the roster, with one unit for small multi-unit formations.
        // Existing offensive cohorts and manual orders keep their explicit ownership.
        let budget = if roster.len() >= 2 {
            (roster.len() / CONTAINMENT_ROSTER_DIVISOR).max(1)
        } else {
            0
        };
        let mut remaining = budget;
        let old_assignments: BTreeMap<_, _> = self
            .front_line_order(order_id)
            .into_iter()
            .flat_map(|order| order.deployment().assignments())
            .map(|a| (a.unit_id(), a.target()))
            .collect();
        for component in topology.components.iter().filter(|c| c.id != primary) {
            let cells: Vec<_> = component
                .positions()
                .into_iter()
                .filter(|p| {
                    self.map.get(*p).is_some_and(|t| t.is_traversable()) && !positions.contains(p)
                })
                .collect();
            if cells.is_empty() {
                continue;
            }
            let target = cells
                .len()
                .div_ceil(CONTAINMENT_POSITIONS_PER_BATTALION)
                .max(1)
                .min(remaining);
            let mut cohort: Vec<_> = roster
                .iter()
                .copied()
                .filter(|unit| topology.responsibilities.get(unit) == Some(&component.id))
                .collect();
            for unit in cohort.iter().skip(remaining) {
                topology.responsibilities.insert(*unit, primary);
            }
            cohort.truncate(remaining);
            // Retain established cohorts within the current membership budget.
            remaining = remaining.saturating_sub(cohort.len());
            if cohort.len() < target {
                let mut candidates: Vec<_> = roster
                    .iter()
                    .copied()
                    .filter(|unit| {
                        self.relocation_owner(*unit).is_none()
                            && !self.coherent_reserve_holds(*unit)
                            && !self.fallback_holds_unit(order_id, *unit)
                            && !self.defensive_manual(*unit)
                            && topology.responsibilities.get(unit) == Some(&primary)
                            && !self.offensive.controllers.contains_key(unit)
                            && !self.has_active_destination_intent(*unit)
                            && self.engagement_for_unit(*unit).is_none()
                            && self.unit(*unit).is_some_and(Unit::is_organised_combat_unit)
                            && !self.order(*unit).is_some_and(|p| {
                                p.status().is_active()
                                    && matches!(
                                        p.source(),
                                        MovementPlanSource::Direct | MovementPlanSource::GroupArea
                                    )
                            })
                    })
                    .collect();
                candidates.sort_by_key(|unit| {
                    let position = old_assignments
                        .get(unit)
                        .copied()
                        .or_else(|| self.unit(*unit).map(Unit::position));
                    let distance = position.map_or(u64::MAX, |p| {
                        cells
                            .iter()
                            .map(|c| p.distance_to(*c))
                            .min()
                            .unwrap_or(u64::MAX)
                    });
                    (distance, *unit)
                });
                for unit in candidates.into_iter().take(target - cohort.len()) {
                    topology.responsibilities.insert(unit, component.id);
                    cohort.push(unit);
                    remaining = remaining.saturating_sub(1);
                }
            }
            let start = positions.len();
            positions.extend(cells.iter().copied());
            let groups: Vec<_> = subordinates
                .iter()
                .map(|(formation, units)| {
                    (
                        *formation,
                        units
                            .iter()
                            .copied()
                            .filter(|u| cohort.contains(u))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            if let Ok(partition) = Self::partition_front_line_subordinate_rosters(&cells, &groups) {
                for sector in partition.sectors() {
                    let units = groups
                        .iter()
                        .find(|(f, _)| *f == sector.direct_subordinate())
                        .map(|(_, u)| u.clone())
                        .unwrap_or_default();
                    for unit in &units {
                        ranges.insert(
                            *unit,
                            (
                                start + sector.frontage_start(),
                                start + sector.frontage_end(),
                            ),
                        );
                    }
                    if units.is_empty() {
                        continue;
                    }
                    topology.sectors.push(crate::FrontComponentSector {
                        component: component.id,
                        formation: sector.direct_subordinate(),
                        positions: partition
                            .positions_for_sector(*sector)
                            .unwrap_or_default()
                            .to_vec(),
                        units,
                    });
                }
            }
        }
        let changed = topology
            .responsibilities
            .iter()
            .filter(|(unit, id)| old.get(unit) != Some(id))
            .count()
            + old
                .keys()
                .filter(|unit| !topology.responsibilities.contains_key(unit))
                .count();
        self.record_work(
            crate::WorkMetric::FrontTopologySectorReassignments,
            changed as u64,
        );
        let responsibility_changed = topology.sectors != old_sectors;
        if responsibility_changed || changed != 0 {
            topology.responsibility_revision = topology.responsibility_revision.saturating_add(1);
        }
        self.front_line_topologies.insert(order_id, topology);
        if responsibility_changed {
            self.schedule_headquarters_affected_by_projection(order_id);
        }
    }

    pub(crate) fn topology_control_dependency(
        &self,
        order_id: FrontLineOrderId,
        coordinate: MicroHexCoord,
    ) -> bool {
        self.front_line_topologies
            .get(&order_id)
            .is_some_and(|topology| {
                topology.components.iter().any(|component| {
                    component.edges.iter().any(|e| {
                        e.friendly().distance_to(coordinate) <= 5
                            || e.opposing().distance_to(coordinate) <= 5
                    })
                })
            })
    }

    /// Exact structural checks without invoking discovery or other solvers.
    pub fn validate_frontage_topology(
        &self,
        order_id: FrontLineOrderId,
    ) -> Result<(), &'static str> {
        let topology = self
            .committed_frontage_topology(order_id)
            .ok_or("topology pending")?;
        let mut ids = BTreeSet::new();
        let mut physical = BTreeSet::new();
        for component in &topology.components {
            crate::frontline::component_validation::validate_component(
                self,
                self.front_line_order(order_id)
                    .ok_or("missing owner")?
                    .owning_faction(),
                component,
            )
            .map_err(|_| "invalid complete component")?;
            if !ids.insert(component.id)
                || component.edges.is_empty()
                || component.vertices.len() != component.edges.len() + 1
            {
                return Err("invalid component identity or size");
            }
            let closed = component.vertices.first() == component.vertices.last();
            if closed != (component.kind == FrontComponentKind::Closed) {
                return Err("invalid endpoints");
            }
            let vertex_count = component.edges.len() + usize::from(!closed);
            let unique: BTreeSet<_> = component.vertices.iter().take(vertex_count).collect();
            if unique.len() != vertex_count {
                return Err("repeated vertex");
            }
            for (edge, pair) in component.edges.iter().zip(component.vertices.windows(2)) {
                let identity = edge.physical_edge().ok_or("invalid edge")?;
                if !physical.insert(identity)
                    || !identity.endpoints().contains(&pair[0])
                    || !identity.endpoints().contains(&pair[1])
                {
                    return Err("disconnected or repeated edge");
                }
                let faction = self
                    .front_line_order(order_id)
                    .ok_or("missing owner")?
                    .owning_faction();
                if self.control_at(edge.friendly()) != Some(TerritorialControl::Controlled(faction))
                    || self
                        .control_at(edge.opposing())
                        .is_none_or(|c| c == TerritorialControl::Controlled(faction))
                {
                    return Err("invalid current contact");
                }
            }
        }
        if topology.primary.is_some_and(|id| !ids.contains(&id))
            || topology
                .responsibilities
                .values()
                .any(|id| !ids.contains(id))
        {
            return Err("retired component reference");
        }
        Ok(())
    }
}
