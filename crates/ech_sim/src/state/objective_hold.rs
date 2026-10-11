//! Point priorities inside the existing defensive allocator. Ordinary frontage
//! repair runs first; this module does not execute movement or resolve combat.
use super::*;
use crate::defensive::DefensiveOperation;
use crate::{
    FrontLineObjectivePhase as Phase, FrontLineObjectiveStatus as Status,
    FrontLineObjectiveWaitReason as Reason,
};

const HOLD_CADENCE: u64 = 8;
const RETRY_DELAY: u64 = 24;
const MAX_FAILED_ATTEMPTS: u8 = 3;
const MAX_CANDIDATES: usize = 4;
const MAX_ADMISSIONS: usize = 3;

impl GameState {
    /// Retained physical/approaching duty, distinct from factual holder counts.
    /// Ordinary automatic allocators cannot borrow a point's assigned holder.
    pub(super) fn objective_holds_unit(&self, source: FrontLineOrderId, unit: UnitId) -> bool {
        self.objective_for_source(source).is_some_and(|objective| {
            objective.execution_source == source
                && objective.phase == Phase::Holding
                && objective.assigned_holders.contains(&unit)
                && !objective.released.contains(&unit)
        })
    }

    /// Cancel exactly one still-owned route, preserving all later producers.
    pub(super) fn clear_objective_hold_movement(
        &mut self,
        source: FrontLineOrderId,
        revision: u64,
        unit: UnitId,
    ) {
        if self.orders.get(&unit).is_some_and(|order| {
            order.source() == MovementPlanSource::ObjectiveHold { source, revision }
        }) {
            self.clear_order_for_engagement(unit);
        }
    }

    /// Assign only surplus authorised participants through ordinary friendly
    /// routing. A failed local search is not proof of global unreachability.
    pub(super) fn reinforce_frontline_objective(
        &mut self,
        defence: &mut DefensiveOperation,
        _topology: &crate::EffectiveFrontageTopology,
        now: u64,
    ) {
        let Some(mut objective) = self.objective_for_source(defence.source).cloned() else {
            return;
        };
        if objective.execution_source != defence.source
            || objective.phase != Phase::Holding
            || objective.status == Status::Suspended
        {
            return;
        }
        let target = objective.objective.target;
        let provenance = MovementPlanSource::ObjectiveHold {
            source: objective.source,
            revision: objective.revision,
        };
        for unit in objective.assigned_holders.clone() {
            let retained = objective.participants.contains(&unit)
                && !objective.released.contains(&unit)
                && defence.participants.contains(&unit)
                && self.front_line_assignment_by_unit.get(&unit) == Some(&defence.source)
                && !self.defensive_manual(unit)
                && self.unit(unit).is_some_and(Unit::can_capture_territory)
                && (self.unit(unit).is_some_and(|u| u.position() == target)
                    || self.order(unit).is_some_and(|order| {
                        order.source() == provenance
                            && order.status().is_active()
                            && order.destination() == Some(target)
                    }));
            if !retained {
                self.clear_objective_hold_movement(objective.source, objective.revision, unit);
                objective.assigned_holders.remove(&unit);
            } else if self.unit(unit).is_some_and(|u| u.position() == target) {
                // Arrival keeps the same duty. Clear only this source's older
                // deployment/staging work, never a subsequent manual producer.
                self.clear_defensive_movement(defence.source, unit);
                self.clear_owned_front_line_movement_plan(unit, defence.source);
                self.commit_reserve_unit(defence.owner, unit);
                defence.reserves.remove(&unit);
                defence.surplus.remove(&unit);
            }
        }
        if now < objective.next_hold_decision {
            self.frontline_objectives
                .records
                .insert(objective.source, objective);
            return;
        }
        objective.next_hold_decision = now.saturating_add(HOLD_CADENCE);
        objective.hold_blocked = None;
        self.record_work(crate::WorkMetric::ObjectiveHoldReconsiderations, 1);

        let friendly =
            self.control_at(target) == Some(TerritorialControl::Controlled(objective.faction));
        let contested = self.active_combat_at(target).is_some()
            || self.occupants_at(target).iter().any(|id| {
                self.unit(*id)
                    .is_some_and(|unit| unit.faction() != objective.faction)
            });
        if !friendly || contested {
            objective.hold_blocked = Some(if contested {
                Reason::Contested
            } else {
                Reason::HostileObjective
            });
            // No hostile relocation or automatic restart of the capture phase.
            // Physically present defenders keep their duty during ordinary combat.
            for unit in objective.assigned_holders.clone() {
                if self.unit(unit).is_none_or(|u| u.position() != target) {
                    self.clear_objective_hold_movement(objective.source, objective.revision, unit);
                    objective.assigned_holders.remove(&unit);
                }
            }
            self.frontline_objectives
                .records
                .insert(objective.source, objective);
            return;
        }

        self.record_work(
            crate::WorkMetric::ObjectiveHoldRetained,
            objective.assigned_holders.len() as u64,
        );
        let required = usize::from(objective.objective.minimum_holders);
        let mut candidates = objective
            .participants
            .iter()
            .copied()
            .filter(|unit| {
                !objective.released.contains(unit)
                    && !objective.assigned_holders.contains(unit)
                    && defence.participants.contains(unit)
                    && self.unit(*unit).is_some_and(|u| {
                        u.position().distance_to(target)
                            <= crate::FrontLineObjectiveRules::LOCAL_RADIUS
                    })
            })
            .collect::<Vec<_>>();
        let frontage_assigned = self
            .front_line_order(defence.source)
            .into_iter()
            .flat_map(|line| {
                line.deployment()
                    .assignments()
                    .iter()
                    .map(|assignment| assignment.unit_id())
            })
            .collect::<BTreeSet<_>>();
        candidates.sort_by_key(|unit| {
            let distance = self
                .unit(*unit)
                .map_or(u64::MAX, |u| u.position().distance_to(target));
            (
                distance != 0,
                frontage_assigned.contains(unit),
                objective.hold_attempts.get(unit).copied().unwrap_or(0),
                objective
                    .hold_retry_after
                    .get(unit)
                    .is_some_and(|tick| *tick > now),
                !defence.reserves.contains_key(unit),
                distance,
                *unit,
            )
        });
        let mut admissions = 0;
        for unit in candidates.into_iter().take(MAX_CANDIDATES) {
            if objective.assigned_holders.len() >= required || admissions >= MAX_ADMISSIONS {
                break;
            }
            self.record_work(crate::WorkMetric::ObjectiveHoldCandidates, 1);
            if !self.defensive_available_for_objective(defence, unit) {
                objective.hold_blocked = Some(if self.defensive_manual(unit) {
                    Reason::ManualOverride
                } else {
                    Reason::NoEligibleUnit
                });
                continue;
            }
            let Some(position) = self.unit(unit).map(Unit::position) else {
                continue;
            };
            if position != target
                && !self.coverage_removal_safe(
                    defence.source,
                    Some(defence),
                    &BTreeSet::from([unit]),
                )
            {
                objective.hold_blocked = Some(Reason::DonorWouldOpenGap);
                continue;
            }
            if objective.hold_attempts.get(&unit).copied().unwrap_or(0) >= MAX_FAILED_ATTEMPTS {
                objective.hold_blocked = Some(Reason::RetryLimit);
                continue;
            }
            if objective
                .hold_retry_after
                .get(&unit)
                .is_some_and(|tick| *tick > now)
            {
                objective.hold_blocked = Some(Reason::RetryBackoff);
                continue;
            }
            if self.blocking_occupant_for(unit, target).is_some() {
                objective.hold_blocked = Some(Reason::CapacityRestriction);
                continue;
            }
            if !self.defensive_move_with_source(
                defence,
                unit,
                target,
                defence.intent.posture.rules().route_horizon_ticks,
                provenance,
            ) {
                let attempts = objective.hold_attempts.entry(unit).or_default();
                *attempts = attempts.saturating_add(1);
                objective
                    .hold_retry_after
                    .insert(unit, now.saturating_add(RETRY_DELAY));
                objective.hold_blocked = Some(Reason::RouteUnavailableWithinBudget);
                continue;
            }
            objective.assigned_holders.insert(unit);
            self.commit_reserve_unit(defence.owner, unit);
            defence.reserves.remove(&unit);
            defence.surplus.remove(&unit);
            defence.coverage_assignments.remove(&unit);
            admissions += 1;
            self.record_work(crate::WorkMetric::ObjectiveHoldCommands, 1);
        }
        if objective.assigned_holders.len() < required && objective.hold_blocked.is_none() {
            objective.hold_blocked = Some(Reason::InsufficientHolders);
        }
        // Publish leases before optional staging/response selection in this same
        // defensive pass, so one physical unit cannot be allocated twice.
        self.frontline_objectives
            .records
            .insert(objective.source, objective);
    }
}
