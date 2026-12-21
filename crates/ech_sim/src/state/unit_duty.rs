//! Passive, indexed role and execution observations shared by every unit view.
use super::*;
use crate::{
    UnitDuty, UnitDutyExecution as Execution, UnitDutyRole as Role, UnitFrontlineParticipation,
    UnitFrontlineSlotStatus as SlotStatus,
};

impl GameState {
    /// Reads retained assignments and normal movement. Never projects, routes,
    /// wakes planners or decides whether a stationary unit is available.
    #[must_use]
    pub fn unit_duty(&self, id: UnitId) -> Option<UnitDuty> {
        self.observe_unit_duty(id, true)?.0
    }

    /// Read a single indexed frontline association and its retained physical
    /// progress. Never projects a line, derives a partition or requests a route.
    #[must_use]
    pub fn unit_frontline_participation(&self, id: UnitId) -> Option<UnitFrontlineParticipation> {
        let unit = self.unit(id)?;
        let source = *self.front_line_assignment_by_unit.get(&id)?;
        let line = self.front_line_order(source)?;
        let owner = line.commanding_formation();
        let deployment = line.deployment();
        let topology = self.committed_frontage_topology(source);
        let component = topology.and_then(|t| t.responsibilities.get(&id).copied());
        let sector = component.and_then(|component| {
            let topology = topology?;
            if topology.primary != Some(component) {
                return topology
                    .sectors
                    .iter()
                    .find(|sector| sector.component == component && sector.units.contains(&id))
                    .map(|sector| sector.formation);
            }
            // Shared primary sectors are derived from effective direct children.
            // The indexed unit ancestry identifies that sector without rebuilding
            // a partition that belongs to authoritative reconciliation.
            if self.oob.formation(owner)?.kind() != FormationKind::ArmyCorps {
                return Some(owner);
            }
            let mut formation = self.oob.battalion_formation_for_unit(id)?.id();
            while let Some(parent) = self.oob.effective_parent(formation, self.clock.elapsed()) {
                if parent.id() == owner {
                    return line
                        .participating_formations()
                        .contains(&formation)
                        .then_some(formation);
                }
                formation = parent.id();
            }
            None
        });
        let target = deployment
            .assignments()
            .binary_search_by_key(&id, |a| a.unit_id())
            .ok()
            .and_then(|index| deployment.assignments().get(index))
            .map(|a| a.target());
        let route = self.order(id).filter(|order| {
            order.status().is_active() && order.destination() == target
                && matches!(order.source(), MovementPlanSource::FrontLine { order_id, .. } if order_id == source)
        });
        let status = if topology.is_none_or(|t| t.unresolved.is_some()) {
            SlotStatus::PendingProjection
        } else if !unit.is_organised_combat_unit() {
            SlotStatus::Unavailable
        } else if target == Some(unit.position()) {
            SlotStatus::AtTarget
        } else if deployment
            .route_waiting_unit_ids()
            .binary_search(&id)
            .is_ok()
        {
            SlotStatus::NoRoute
        } else if let Some(route) = route {
            if route.status() == OrderStatus::Blocked {
                SlotStatus::Blocked
            } else {
                SlotStatus::Incoming
            }
        } else if target.is_some() {
            SlotStatus::Away
        } else {
            SlotStatus::NoSlot
        };
        Some(UnitFrontlineParticipation {
            source,
            owner,
            component,
            sector,
            target,
            status,
        })
    }

    /// Returns reserve identity and existing commitment using the same retained
    /// facts as `unit_duty`, without deriving labels or HQ diagnostics.
    #[must_use]
    pub fn unit_reserve_status(&self, id: UnitId) -> Option<(bool, bool)> {
        self.observe_unit_duty(id, false).map(|(_, status)| status)
    }

    fn observe_unit_duty(
        &self,
        id: UnitId,
        detailed: bool,
    ) -> Option<(Option<UnitDuty>, (bool, bool))> {
        let unit = self.unit(id)?;
        if let Some(relocation) = self
            .relocation_owner(id)
            .and_then(|plan| self.relocation_plan(plan))
            && let Some(participant) = relocation.participants.iter().find(|p| p.unit_id == id)
        {
            if !detailed {
                return Some((None, (false, false)));
            }
            use crate::RelocationParticipantStatus as Status;
            let (execution, reason) = match participant.status {
                Status::Moving => (Execution::Moving, "Formation relocation: ordinary protected travel".to_owned()),
                Status::Arrived => (Execution::AtAssignedPosition, "Formation relocation: destination reached; player hold retained until cancel or manual override".to_owned()),
                Status::Stalled(reason) => (Execution::Blocked, format!("Formation relocation stalled: {reason:?}; cancel or issue a new order")),
                Status::Released(reason) => (Execution::Holding, format!("Formation relocation released: {reason:?}")),
                Status::Excluded(reason) => (Execution::Holding, reason.to_string()),
            };
            return Some((
                Some(UnitDuty {
                    role: if unit.role() == UnitRole::Headquarters {
                        Role::Headquarters
                    } else {
                        Role::Other
                    },
                    controller: Some(relocation.preview.request.formation),
                    reserve_owner: None,
                    reserve_formation: None,
                    headquarters_formations: self
                        .oob
                        .headquarters_supported_formations(id)
                        .map(FormationRecord::id)
                        .collect(),
                    source: None,
                    frontage: self.unit_frontline_participation(id),
                    offensive: None,
                    manual_protected: true,
                    committed: true,
                    destination: Some(participant.destination),
                    execution,
                    reason,
                }),
                (false, false),
            ));
        }
        let mission = self.mission_for_unit(id);
        let source = self.front_line_assignment_by_unit.get(&id).copied();
        let line = source.and_then(|source| self.front_line_order(source));
        let defence = source.and_then(|source| self.defensive_operation(source));
        let reserve = self
            .command
            .reserve_by_unit
            .get(&id)
            .and_then(|formation| self.command.reserves.get(formation));
        let local_reserve = defence.and_then(|record| record.reserves.get(&id));
        let surplus = defence.and_then(|record| record.surplus.get(&id));
        let plan = self
            .offensive
            .controllers
            .get(&id)
            .and_then(|plan| self.offensive_plan(*plan));
        let participant =
            plan.and_then(|plan| plan.execution.participants.iter().find(|p| p.unit_id == id));
        let offensive_reserve =
            plan.is_some_and(|plan| plan.execution.reserves.selected.contains(&id));
        let is_reserve = unit.role() != UnitRole::Headquarters
            && (reserve.is_some() || local_reserve.is_some() || offensive_reserve);
        if !detailed && !is_reserve {
            return Some((None, (false, false)));
        }
        let coverage = plan
            .and_then(|plan| plan.execution.safety.holds.get(&id))
            .or_else(|| defence.and_then(|record| record.coverage_assignments.get(&id)));
        let response = defence.and_then(|record| {
            record
                .missions
                .get(&id)
                .and_then(|mission| record.responses.get(mission))
        });
        let fallback = source
            .filter(|source| self.fallback_holds_unit(*source, id))
            .and_then(|source| self.fallback_for_source(source));
        let assignment = line.and_then(|line| {
            let assignments = line.deployment().assignments();
            assignments
                .binary_search_by_key(&id, |assignment| assignment.unit_id())
                .ok()
                .and_then(|index| assignments.get(index))
        });
        let active_order = self.order(id).filter(|order| order.status().is_active());
        let active_intent = self
            .destination_intent(id)
            .filter(|intent| intent.status().is_active());
        let engaged = self.engagement_for_unit(id).is_some();
        let manual_protected = self.defensive_manual(id)
            && mission.is_none_or(|m| {
                m.engagements
                    .get(&id)
                    .is_none_or(|&combat| self.engagement_for_unit(id) != Some(combat))
            });
        let role = if unit.role() == UnitRole::Headquarters {
            Role::Headquarters
        } else if is_reserve {
            Role::Reserve
        } else if surplus.is_some() {
            Role::RearSupport
        } else if fallback.is_some() {
            Role::Other
        } else if coverage.is_some() || (assignment.is_some() && plan.is_none()) {
            Role::Frontline
        } else if source.is_some()
            || mission.is_some()
            || plan.is_some()
            || active_order.is_some()
            || active_intent.is_some()
        {
            Role::Other
        } else {
            Role::Unassigned
        };
        let committed = engaged
            || mission.is_some()
            || manual_protected
            || response.is_some()
            || coverage.is_some()
            || fallback.is_some()
            || reserve.is_some_and(|r| r.committed.contains(&id))
            || reserve.is_some_and(|r| r.withdrawing.contains_key(&id))
            || plan.is_some_and(|p| {
                p.execution.breakthroughs.is_committed(id)
                    || p.execution.breakthroughs.is_halted(id)
            })
            || (role == Role::Frontline && assignment.is_some());
        let reserve_status = (is_reserve, is_reserve && committed);
        if !detailed {
            return Some((None, reserve_status));
        }
        let headquarters_formations = self
            .oob
            .headquarters_supported_formations(id)
            .map(FormationRecord::id)
            .collect::<Vec<_>>();
        let hq = self
            .oob
            .hq_formation_for_unit(id)
            .and_then(|record| self.headquarters_positioning_diagnostic(record.id()));
        let headquarters_source = hq.as_ref().and_then(|hq| match &hq.responsibility {
            crate::HeadquartersResponsibility::ProjectionPending(source)
            | crate::HeadquartersResponsibility::NoSector(source) => Some(*source),
            crate::HeadquartersResponsibility::Resolved { order_id, .. }
            | crate::HeadquartersResponsibility::Unresolved { order_id, .. } => Some(*order_id),
            crate::HeadquartersResponsibility::NoSource => None,
        });
        let reserve_owner = (role == Role::Reserve)
            .then(|| {
                reserve
                    .map(|reserve| reserve.owner)
                    .or_else(|| plan.map(|plan| plan.owner))
                    .or_else(|| defence.map(|record| record.owner))
            })
            .flatten();
        let movement_controller = active_order.and_then(|order| match order.source() {
            MovementPlanSource::HeadquartersPositioning { formation_id, .. } => Some(formation_id),
            MovementPlanSource::OperationalReserve { formation } => {
                self.command.reserves.get(&formation).map(|r| {
                    if self.is_army(r.owner) {
                        r.formation
                    } else {
                        r.owner
                    }
                })
            }
            _ => None,
        });
        let controller = movement_controller
            .or_else(|| mission.map(|m| m.request.owner))
            .or_else(|| plan.map(|plan| plan.owner))
            .or_else(|| fallback.map(|plan| plan.owner))
            .or_else(|| {
                reserve.filter(|r| !r.committed.contains(&id)).map(|r| {
                    if self.is_army(r.owner) {
                        r.formation
                    } else {
                        r.owner
                    }
                })
            })
            .or_else(|| line.map(FrontLineOrder::commanding_formation))
            .or_else(|| {
                reserve
                    .filter(|r| self.is_army(r.owner))
                    .map(|r| r.formation)
            })
            .or(reserve_owner)
            .or_else(|| self.oob.hq_formation_for_unit(id).map(FormationRecord::id));

        // An anchor is a staging region, not necessarily a unit's exact assigned
        // destination. Never substitute an anchor or current location for a goal.
        let destination = active_order
            .and_then(MovementOrder::destination)
            .or_else(|| active_intent.and_then(DestinationIntent::current_destination))
            .or_else(|| response.map(|response| response.target))
            .or_else(|| {
                fallback.and_then(|plan| {
                    plan.segments
                        .iter()
                        .find_map(|segment| segment.targets.get(&id).copied())
                })
            })
            .or_else(|| coverage.map(|coverage| coverage.target))
            .or_else(|| local_reserve.and_then(|reserve| reserve.destination))
            .or_else(|| surplus.and_then(|rear| rear.destination))
            .or_else(|| reserve.and_then(|reserve| reserve.destinations.get(&id).copied()))
            .or_else(|| plan.and_then(|plan| plan.execution.reserves.staging.get(&id).copied()))
            .or_else(|| {
                (role == Role::Frontline)
                    .then(|| assignment.map(|a| a.target()))
                    .flatten()
            })
            .or_else(|| {
                hq.as_ref()
                    .filter(|hq| hq.current_position_acceptable)
                    .map(|hq| hq.current_position)
            });
        let route_waiting = line.is_some_and(|line| {
            line.deployment()
                .route_waiting_unit_ids()
                .binary_search(&id)
                .is_ok()
        });
        let (execution, reason) = if engaged {
            (
                Execution::Engaged,
                "Committed to an active battle".to_owned(),
            )
        } else if !unit.is_on_map()
            || (unit.role() != UnitRole::Headquarters && !unit.is_organised_combat_unit())
        {
            (
                Execution::Recovering,
                if role == Role::Headquarters {
                    "Physical HQ is off map"
                } else {
                    "Not an organised on-map combat battalion; deployment cannot borrow it"
                }
                .to_owned(),
            )
        } else if reserve.is_some_and(|r| r.withdrawing.contains_key(&id)) && !manual_protected {
            (
                Execution::Holding,
                "Awaiting physical replacement before reserve withdrawal".to_owned(),
            )
        } else if let Some(order) = active_order {
            if order.status() == OrderStatus::Blocked {
                (
                    Execution::Blocked,
                    match order.block_reason() {
                        Some(crate::MovementBlockReason::OccupiedEdge { coordinate, .. }) => {
                            format!(
                                "Route blocked by occupancy at ({}, {})",
                                coordinate.q(),
                                coordinate.r()
                            )
                        }
                        Some(crate::MovementBlockReason::InvalidLaterWaypoint { coordinate }) => {
                            format!(
                                "Queued waypoint ({}, {}) is no longer legal",
                                coordinate.q(),
                                coordinate.r()
                            )
                        }
                        None => "Movement blocked; awaiting route clearance".to_owned(),
                    },
                )
            } else {
                (
                    Execution::Moving,
                    if manual_protected {
                        "Executing protected player order"
                    } else {
                        "Executing admitted movement order"
                    }
                    .to_owned(),
                )
            }
        } else if destination == Some(unit.position()) {
            (
                Execution::AtAssignedPosition,
                match role {
                    Role::Reserve => {
                        "At assigned reserve staging position; retained for commitment"
                    }
                    Role::RearSupport => {
                        "At assigned rear support position; surplus beyond the reserve target"
                    }
                    Role::Headquarters => "At a suitable rear command position",
                    Role::Frontline => "At assigned frontage position; retained coverage duty",
                    _ => "At assigned task position",
                }
                .to_owned(),
            )
        } else if let Some(intent) = active_intent {
            (
                Execution::AwaitingDeployment,
                match intent.status() {
                    DestinationIntentStatus::WaitingForCombat { .. } => {
                        "Destination retained; waiting for battle resolution"
                    }
                    _ => "Destination retained; awaiting movement admission",
                }
                .to_owned(),
            )
        } else if let Some(hq) = hq {
            (
                Execution::AwaitingDeployment,
                match hq.decision {
                    crate::HeadquartersPositioningDecision::NoResponsibility => {
                        "No resolved supporting responsibility assigned"
                    }
                    crate::HeadquartersPositioningDecision::NoLegalFriendlyDestination => {
                        "No legal friendly rear command position"
                    }
                    crate::HeadquartersPositioningDecision::NoReachableFriendlyDestination => {
                        "No reachable friendly rear command position"
                    }
                    crate::HeadquartersPositioningDecision::UnsupportedPolicy => {
                        "No positioning policy for this command formation"
                    }
                    crate::HeadquartersPositioningDecision::OffMap => "Physical HQ is off map",
                    _ => "Rear command positioning pending",
                }
                .to_owned(),
            )
        } else if route_waiting {
            (
                Execution::Blocked,
                "Frontline route unavailable within planning budget".to_owned(),
            )
        } else if defence.is_some_and(|record| record.suspended)
            && plan.is_none()
            && fallback.is_none()
        {
            (
                Execution::Holding,
                "Defensive operation suspended; retained assignment is not executing".to_owned(),
            )
        } else if let Some(fallback) = fallback {
            (
                Execution::Holding,
                if fallback.phase == crate::FallbackPhase::Suspended {
                    "Fallback suspended; review its order before resuming"
                } else {
                    "Retaining fallback duty while the rear line is established"
                }
                .to_owned(),
            )
        } else if let Some(participant) = participant {
            (
                Execution::Holding,
                offensive_hold_reason(participant.decision.reason).to_owned(),
            )
        } else if let Some(reserve) = reserve {
            (
                if reserve.committed.contains(&id) {
                    Execution::Holding
                } else {
                    Execution::AwaitingDeployment
                },
                if reserve.committed.contains(&id)
                    && self.clock.elapsed().value() < reserve.retain_until
                {
                    "Reserve reintegration delay after commitment or player orders".to_owned()
                } else if reserve.committed.contains(&id) {
                    "Retained reserve commitment; awaiting duty reconciliation".to_owned()
                } else if self.is_army(reserve.owner) {
                    "Corps staging pending under Army reserve ownership; combat commitment requires an explicit command"
                        .to_owned()
                } else {
                    "Reserve staging pending; no exact destination assigned".to_owned()
                },
            )
        } else if let Some(reason) = defence.and_then(|d| d.rear_holds.get(&id)) {
            use crate::defensive::RearStagingHold as Hold;
            (
                Execution::Holding,
                match reason {
                    Hold::ProtectedOrder => "Protected player order owns execution",
                    Hold::Recovery => "Recovery prevents rear deployment",
                    Hold::Commitment => "Retained battle, fallback or coverage commitment",
                    Hold::Authority => "Reserve belongs to another command authority",
                    Hold::Replacement => {
                        "Retaining coverage until a safe physical replacement is available"
                    }
                    Hold::Reintegration => "Protected reintegration delay after player orders",
                }
                .to_owned(),
            )
        } else if let Some(mission) = mission {
            if mission.status == crate::FrontageMissionStatus::Active
                && mission
                    .edges
                    .iter()
                    .any(|edge| edge.friendly() == unit.position())
            {
                (
                    Execution::AtAssignedPosition,
                    "Holding the assigned independent front".to_owned(),
                )
            } else {
                (
                    Execution::AwaitingDeployment,
                    "Awaiting a legal approach to the independent front".to_owned(),
                )
            }
        } else if role == Role::RearSupport {
            (
                Execution::AwaitingDeployment,
                "Surplus rear support assigned; awaiting a legal reachable staging position"
                    .to_owned(),
            )
        } else if role == Role::Reserve {
            (Execution::AwaitingDeployment, "Reserve staging pending or no suitable reachable destination; no position assigned".to_owned())
        } else if destination.is_some() {
            (
                Execution::AwaitingDeployment,
                "Assigned destination retained; movement has not been admitted".to_owned(),
            )
        } else if source.is_some() {
            (
                Execution::AwaitingDeployment,
                if defence
                    .is_some_and(|r| r.intent.reserve_policy == crate::OffensiveReservePolicy::None)
                {
                    "Explicit all-forward policy; no rear allocation, awaiting a frontage slot"
                } else if defence.is_some_and(|r| r.retained_until.contains_key(&id)) {
                    "Protected reintegration delay after player orders"
                } else {
                    "No frontage slot; rear allocation awaits authority and coverage validation"
                }
                .to_owned(),
            )
        } else {
            (
                Execution::AwaitingOrders,
                "No operational destination assigned".to_owned(),
            )
        };
        // The destination and rationale refer to the retained allocation. A
        // regional anchor is reported separately from the Battalion's cell.
        let reason = if !manual_protected
            && !engaged
            && destination.is_some()
            && matches!(role, Role::Reserve | Role::RearSupport)
        {
            if let Some(group) = reserve.filter(|group| !group.committed.contains(&id))
                && let Some(anchor) = group.staging
                && group.destinations.get(&id).copied() == destination
            {
                let owner = self
                    .oob
                    .formation(group.owner)
                    .map_or("Command", FormationRecord::technical_label);
                format!(
                    "{reason}; {owner} reserve group, rear region ({}, {})",
                    anchor.q(),
                    anchor.r()
                )
            } else if let Some(local) = local_reserve
                .or(surplus)
                .filter(|local| local.destination == destination)
            {
                let owner = defence
                    .and_then(|record| self.oob.formation(record.owner))
                    .map_or("Command", FormationRecord::technical_label);
                format!(
                    "{reason}; {owner} rear duty supports frontage near ({}, {})",
                    local.anchor.q(),
                    local.anchor.r()
                )
            } else {
                reason
            }
        } else {
            reason
        };
        Some((
            Some(UnitDuty {
                role,
                controller,
                reserve_owner,
                reserve_formation: reserve.map(|r| r.formation),
                headquarters_formations,
                source: source.or(headquarters_source),
                frontage: self.unit_frontline_participation(id),
                offensive: plan.map(|p| p.id),
                manual_protected,
                committed,
                destination,
                execution,
                reason,
            }),
            reserve_status,
        ))
    }
}

fn offensive_hold_reason(reason: crate::OffensiveDecisionReason) -> &'static str {
    use crate::OffensiveDecisionReason as Reason;
    match reason {
        Reason::AwaitingRevision => "Waiting for relevant operational conditions to change",
        Reason::Favourable => "Attack conditions accepted; waiting for coordinated execution",
        Reason::FrontageHold | Reason::FrontageSafety => {
            "Holding to protect required frontage coverage"
        }
        Reason::InsufficientEstimatedStrength => {
            "Holding because estimated attack strength is insufficient"
        }
        Reason::InsufficientOrganisation => "Holding to recover organisation",
        Reason::NoLegalTarget => "No legal target within current responsibility",
        Reason::NoLegalApproach => "No legal approach to the assigned target",
        Reason::ManualOverride => {
            "Player orders protect this battalion from automatic reassignment"
        }
        Reason::AlreadyEngaged => "Committed to battle support or contact",
        Reason::ExposedAdvance => "Holding because the proposed advance would be exposed",
        Reason::OutsideLocalResponsibility => "Holding within assigned responsibility",
        Reason::SourceUnresolved => "Waiting for a resolved effective frontline",
        Reason::FailedContact => "Contact failed; explicit reactivation is required",
        Reason::ObjectiveSatisfied => "Assigned objective satisfied",
        Reason::Removed => "Removed from this operation's participant snapshot",
        Reason::OperationalReserve => {
            "Retained as operational reserve; awaiting suitable staging or validated commitment"
        }
        Reason::RejoiningObjective => "Rejoining the existing objective lane",
    }
}
