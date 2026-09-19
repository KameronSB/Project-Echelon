//! Minimum physical line duty, separate from topology and combat-power coverage.
use super::*;
use crate::{
    PhysicalFrontageObservation, PhysicalFrontagePosition, PhysicalFrontageReason as Reason,
};

impl GameState {
    pub(super) fn physical_component_contains(
        &self,
        source: FrontLineOrderId,
        unit: UnitId,
        cell: MicroHexCoord,
    ) -> bool {
        self.committed_frontage_topology(source)
            .and_then(|t| {
                t.responsibilities
                    .get(&unit)
                    .and_then(|id| t.component(*id))
            })
            .is_some_and(|c| c.edges.iter().any(|e| e.friendly() == cell))
    }

    pub(super) fn physical_reserve_candidate(
        &self,
        source: FrontLineOrderId,
        unit: UnitId,
    ) -> bool {
        self.command
            .reserve_by_unit
            .get(&unit)
            .and_then(|id| self.command.reserves.get(id))
            .is_some_and(|r| !r.committed.contains(&unit))
            || self
                .defensive
                .records
                .get(&source)
                .is_some_and(|r| r.reserves.contains_key(&unit))
    }

    /// Ordinary reserves may supply a missing primary; explicit missions may not.
    pub(super) fn physical_deployment_available(
        &self,
        source: FrontLineOrderId,
        unit: UnitId,
    ) -> bool {
        !self.fallback_holds_unit(source, unit)
            && !self.defensive_manual(unit)
            && self.front_line_order(source).is_some_and(|line| {
                self.reserve_authority_permits(line.commanding_formation(), unit)
            })
            && self.defensive.records.get(&source).is_none_or(|r| {
                r.suspended
                    || (!r.missions.contains_key(&unit)
                        && !r.coverage_assignments.contains_key(&unit)
                        && !r.retained_until.contains_key(&unit))
            })
    }

    pub(super) fn release_reserve_for_physical_line(
        &mut self,
        source: FrontLineOrderId,
        unit: UnitId,
    ) {
        if !self.physical_reserve_candidate(source, unit) {
            return;
        }
        if let Some(owner) = self
            .front_line_order(source)
            .map(FrontLineOrder::commanding_formation)
        {
            self.commit_reserve_unit(owner, unit);
        }
        if let Some(r) = self.defensive.records.get_mut(&source) {
            r.reserves.remove(&unit);
        }
        if self.orders.get(&unit).is_some_and(|o| {
            matches!(
                o.source(),
                MovementPlanSource::OperationalReserve { .. }
                    | MovementPlanSource::DefensiveResponse { .. }
            )
        }) {
            self.clear_order_for_engagement(unit);
        }
    }

    /// Passive source-local read. Uses committed responsibility, indexed occupants
    /// and retained destinations; never projects, routes, or changes planner state.
    pub fn physical_frontage_observation(
        &self,
        source: FrontLineOrderId,
    ) -> Option<PhysicalFrontageObservation> {
        let line = self.front_line_order(source)?;
        let topology = self.committed_frontage_topology(source)?;
        let resolved = topology.unresolved.is_none()
            && !self
                .pending_front_line_reconciliation
                .get(&source)
                .is_some_and(|r| r.projection);
        let mut result = PhysicalFrontageObservation {
            source,
            resolved,
            positions: Vec::new(),
            ordinary_stacked_surplus: 0,
            reserve_available: 0,
            reserve_committed: 0,
        };
        let mut incoming = BTreeMap::new();
        for assignment in line.deployment().assignments() {
            let id = assignment.unit_id();
            if !self.defensive_manual(id) && self.unit(id).is_some_and(Unit::is_organised_combat_unit)
                && self.order(id).is_some_and(|o| o.status().is_active()
                    && o.destination() == Some(assignment.target())
                    && matches!(o.source(), MovementPlanSource::FrontLine { order_id, .. } if order_id == source)) {
                incoming.entry(assignment.target()).or_insert(id);
            }
        }
        if let Some(record) = self.defensive.records.get(&source) {
            for (&id, duty) in &record.coverage_assignments {
                if !self.defensive_manual(id)
                    && self.order(id).is_some_and(|o| {
                        o.status().is_active() && o.destination() == Some(duty.target)
                    })
                {
                    incoming.entry(duty.target).or_insert(id);
                }
            }
        }
        let mut unavailable = Reason::NoEligibleUnit;
        for &id in line.deployment().unit_ids() {
            if self.physical_reserve_candidate(source, id) {
                result.reserve_available += 1;
            }
            if self
                .command
                .reserve_by_unit
                .get(&id)
                .and_then(|f| self.command.reserves.get(f))
                .is_some_and(|r| r.committed.contains(&id))
                || self
                    .defensive
                    .records
                    .get(&source)
                    .is_some_and(|r| r.missions.contains_key(&id))
            {
                result.reserve_committed += 1;
            }
            if self.defensive_manual(id) {
                unavailable = Reason::ManualOrder;
            } else if self.offensive.controllers.contains_key(&id)
                || self.engagement_for_unit(id).is_some()
            {
                unavailable = Reason::HardCommitment;
            }
        }
        let mut seen = BTreeSet::new();
        for component in &topology.components {
            for coordinate in self.defensive_positions(source, component) {
                if !seen.insert(coordinate) {
                    continue;
                }
                // Only an executing withdrawal of this component relinquishes it.
                let released = self.fallback_for_source(source).is_some_and(|p| {
                    p.phase.holds_responsibility()
                        && p.phase != crate::FallbackPhase::Complete
                        && p.segments.iter().any(|s| s.component == component.id)
                });
                let holders = self
                    .occupants_at(coordinate)
                    .iter()
                    .copied()
                    .filter(|id| {
                        self.front_line_assignment_by_unit.get(id) == Some(&source)
                            && !self.defensive_manual(*id)
                            && !self.physical_reserve_candidate(source, *id)
                            && !self.has_active_destination_intent(*id)
                            && self.unit(*id).is_some_and(Unit::is_organised_combat_unit)
                            && self.order(*id).is_none_or(|o| {
                                !o.status().is_active() || o.destination() == Some(coordinate)
                            })
                    })
                    .collect::<Vec<_>>();
                let primary = (!released && resolved)
                    .then(|| holders.first().copied())
                    .flatten();
                let inbound = (!released && resolved)
                    .then(|| incoming.get(&coordinate).copied())
                    .flatten();
                result.ordinary_stacked_surplus += holders.len().saturating_sub(1);
                let reason = if !resolved {
                    Some(Reason::UnresolvedTopology)
                } else if released {
                    Some(Reason::IntentionalFallbackRelease)
                } else if primary.is_some() || inbound.is_some() {
                    None
                } else if !self.coverage_friendly_cell(line.owning_faction(), coordinate) {
                    Some(Reason::OutsideAuthority)
                } else if self
                    .remaining_capacity(coordinate, line.owning_faction())
                    .is_none_or(|c| c.value() == 0)
                {
                    Some(Reason::CapacityRestriction)
                } else if !line.deployment().route_waiting_unit_ids().is_empty() {
                    Some(Reason::RouteUnavailableWithinBudget)
                } else {
                    Some(unavailable)
                };
                result.positions.push(PhysicalFrontagePosition {
                    coordinate,
                    primary,
                    incoming: inbound,
                    reason,
                });
            }
        }
        Some(result)
    }

    /// Ordinary reserves and optional responses cannot withdraw a retained primary.
    /// This is independent of the power that neighbouring units can project.
    pub(super) fn physical_donors_safe(
        &self,
        source: FrontLineOrderId,
        units: &BTreeSet<UnitId>,
    ) -> bool {
        let Some(line) = self.front_line_order(source) else {
            return false;
        };
        let assignments = line.deployment().assignments();
        assignments
            .iter()
            .filter(|a| units.contains(&a.unit_id()))
            .all(|a| {
                if !self.coverage_friendly_cell(line.owning_faction(), a.target())
                    || !self.unit(a.unit_id()).is_some_and(|u| {
                        u.position() == a.target()
                            || self.order(a.unit_id()).is_some_and(|o| {
                                o.status().is_active() && o.destination() == Some(a.target())
                            })
                    })
                {
                    return true;
                }
                self.occupants_at(a.target()).iter().any(|other| {
                    !units.contains(other)
                        && self.front_line_assignment_by_unit.get(other) == Some(&source)
                        && self
                            .unit(*other)
                            .is_some_and(Unit::is_organised_combat_unit)
                        && !self.defensive_manual(*other)
                        && !self.physical_reserve_candidate(source, *other)
                        && !self.has_active_destination_intent(*other)
                        && self.order(*other).is_none_or(|o| {
                            !o.status().is_active() || o.destination() == Some(a.target())
                        })
                })
            })
    }
}
