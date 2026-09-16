//! Minimum coverage is allocated by the existing offensive controller.
use super::*;
use crate::{
    CoverageAssignment, FrontageCoverageCondition as C, OffensiveDecisionReason as Reason,
    OffensiveExecution, OffensiveLocalDecision, OffensiveParticipantStatus as Status,
    OffensivePlan,
};

impl GameState {
    pub(super) fn offensive_safety_cells(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
    ) -> BTreeSet<MicroHexCoord> {
        if plan.participant_scope.is_some() {
            return BTreeSet::new();
        }
        self.safety_coverage(plan, execution, &BTreeSet::new())
            .into_iter()
            .flat_map(|o| o.windows)
            .filter(|w| w.condition == C::CriticalGap)
            .flat_map(|w| {
                super::defensive::local_cells(
                    w.anchor,
                    crate::DefensivePosture::default().rules().response_radius,
                )
            })
            .chain(execution.safety.holds.keys().flat_map(|id| {
                self.orders
                    .get(id)
                    .into_iter()
                    .flat_map(|o| o.remaining_path().iter().copied())
            }))
            .filter(|c| self.map.get(*c).is_some())
            .collect()
    }
    /// Active work cannot be borrowed. Failed contact remains latched separately.
    pub(super) fn offensive_hard_commitment(&self, plan: &OffensivePlan, unit: UnitId) -> bool {
        self.defensive_manual(unit)
            || self.has_offensive_manual_override(plan.id, unit)
            || self.engagement_for_unit(unit).is_some()
            || self.has_active_destination_intent(unit)
            || self.orders.get(&unit).is_some_and(|o| {
                o.status().is_active()
                    && !matches!(o.source(), MovementPlanSource::OperationalReserve { .. })
            })
    }

    fn safety_coverage(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        excluded: &BTreeSet<UnitId>,
    ) -> Option<crate::FrontageCoverageObservation> {
        self.derive_coverage_with_offensive_holds(
            plan.source,
            self.defensive.records.get(&plan.source),
            excluded,
            Some(&execution.safety.holds),
        )
    }

    fn safety_donor(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        unit: UnitId,
    ) -> bool {
        let Some(before) = self.safety_coverage(plan, execution, &BTreeSet::new()) else {
            return false;
        };
        let Some(after) = self.safety_coverage(plan, execution, &BTreeSet::from([unit])) else {
            return false;
        };
        before.resolved
            && after.resolved
            && before.windows.iter().zip(&after.windows).all(|(a, b)| {
                b.present_power + b.incoming_power
                    >= (a.present_power + a.incoming_power).min(a.required_power)
                    && b.present_power >= a.present_power.min(a.required_power)
            })
    }

    fn critical_safety_donor(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        unit: UnitId,
    ) -> bool {
        let Some(before) = self.safety_coverage(plan, execution, &BTreeSet::new()) else {
            return false;
        };
        let Some(after) = self.safety_coverage(plan, execution, &BTreeSet::from([unit])) else {
            return false;
        };
        super::cohesion::preserves_critical_coverage(&before, &after)
    }

    pub(super) fn coordinate_offensive_safety(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
    ) -> BTreeSet<UnitId> {
        if plan.participant_scope.is_some() {
            return BTreeSet::new();
        }
        // Normalize failed execution before safety can mask its status/target.
        for p in &mut execution.participants {
            if p.status == Status::Advancing
                && self.destination_intent(p.unit_id).is_some_and(|i| {
                    i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                        && matches!(
                            i.status(),
                            DestinationIntentStatus::Failed { .. }
                                | DestinationIntentStatus::Cancelled { .. }
                        )
                })
            {
                p.status = Status::Failed;
            }
        }
        let rules = crate::DefensivePosture::default().rules();
        let members = self
            .oob
            .effective_descendant_unit_ids(plan.owner, self.clock.elapsed())
            .into_iter()
            .collect::<BTreeSet<_>>();
        let topology = self.committed_frontage_topology(plan.source).cloned();
        // Stable duties survive arrival. Release only when removal preserves all
        // supported windows, or actual responsibility/manual authority invalidates them.
        for (unit, duty) in execution.safety.holds.clone() {
            let component = topology
                .as_ref()
                .and_then(|t| super::defensive::migrated_component(t, duty.component, duty.target));
            let valid = members.contains(&unit)
                && self.front_line_assignment_by_unit.get(&unit) == Some(&plan.source)
                && self.offensive.controllers.get(&unit) == Some(&plan.id)
                && !self.defensive_manual(unit)
                && self.unit(unit).is_some_and(Unit::is_organised_combat_unit)
                && self.coverage_friendly_cell(plan.faction, duty.target)
                && component
                    .and_then(|c| topology.as_ref()?.component(c))
                    .is_some_and(|c| c.positions().contains(&duty.target));
            let arrived = self.unit(unit).is_some_and(|u| u.position() == duty.target);
            let moving = self.orders.get(&unit).is_some_and(|o| {
                o.status().is_active()
                    && matches!(o.status(), OrderStatus::Moving | OrderStatus::Waiting)
                    && o.source() == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
                    && o.destination() == Some(duty.target)
                    && o.remaining_path()
                        .iter()
                        .all(|c| self.coverage_friendly_cell(plan.faction, *c))
            });
            if valid
                && (arrived || moving)
                && (!arrived || !self.safety_donor(plan, execution, unit))
            {
                if let Some(component) = component {
                    execution
                        .safety
                        .holds
                        .insert(unit, CoverageAssignment { component, ..duty });
                }
                continue;
            }
            execution.safety.holds.remove(&unit);
            execution.safety.reserve_donors.remove(&unit);
            if self.orders.get(&unit).is_some_and(|o| {
                o.source() == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
                    && o.destination() == Some(duty.target)
            }) {
                self.clear_order_for_engagement(unit);
            }
            self.prepare_offensive_rejoin(plan, execution, unit);
        }
        self.gap_diagnostics.remove(&plan.source);
        self.record_work(crate::WorkMetric::CoverageEvaluations, 1);
        let Some(observation) = self.safety_coverage(plan, execution, &BTreeSet::new()) else {
            return execution.safety.holds.keys().copied().collect();
        };
        for deficit in observation
            .windows
            .iter()
            .filter(|w| w.condition == C::CriticalGap)
        {
            let current = self.safety_coverage(plan, execution, &BTreeSet::new());
            if current
                .as_ref()
                .and_then(|o| {
                    o.windows
                        .iter()
                        .find(|w| w.component == deficit.component && w.anchor == deficit.anchor)
                })
                .is_none_or(|w| w.present_power + w.incoming_power >= w.required_power)
            {
                continue;
            }
            let mut reasons = BTreeSet::new();
            let mut candidates =
                super::defensive::local_cells(deficit.anchor, rules.response_radius)
                    .into_iter()
                    .flat_map(|c| self.occupants_at(c).iter().copied())
                    .filter(|unit| {
                        use crate::GapRepairReason as R;
                        let reason = if !self.reserve_authority_permits(plan.owner, *unit)
                            || !members.contains(unit)
                            || self.front_line_assignment_by_unit.get(unit) != Some(&plan.source)
                            || self.offensive.controllers.get(unit) != Some(&plan.id)
                        {
                            Some(R::OutsideAuthority)
                        } else if self.defensive_manual(*unit)
                            || self.has_offensive_manual_override(plan.id, *unit)
                        {
                            Some(R::ManualOrder)
                        } else if self.offensive_hard_commitment(plan, *unit) {
                            Some(R::HardCommitment)
                        } else if execution.safety.holds.contains_key(unit) {
                            Some(R::RetainedDuty)
                        } else if !execution.participants.iter().any(|p| {
                            p.unit_id == *unit
                                && !matches!(p.status, Status::Removed | Status::Failed)
                        }) || !self
                            .unit(*unit)
                            .is_some_and(Unit::is_organised_combat_unit)
                        {
                            Some(R::NoEligibleUnit)
                        } else if !self.critical_safety_donor(plan, execution, *unit) {
                            Some(R::DonorWouldOpenGap)
                        } else {
                            None
                        };
                        if let Some(reason) = reason {
                            reasons.insert(reason);
                            false
                        } else {
                            true
                        }
                    })
                    .collect::<Vec<_>>();
            candidates.sort_by_key(|id| {
                (
                    self.unit(*id)
                        .map_or(u64::MAX, |u| u.position().distance_to(deficit.anchor)),
                    *id,
                )
            });
            candidates.dedup();
            if candidates.len() > rules.candidate_limit {
                reasons.insert(crate::GapRepairReason::CandidateBudget);
            }
            for unit in candidates.into_iter().take(rules.candidate_limit) {
                if !self.critical_safety_donor(plan, execution, unit) {
                    reasons.insert(crate::GapRepairReason::DonorWouldOpenGap);
                    continue;
                }
                let Some(position) = self.unit(unit).map(Unit::position) else {
                    continue;
                };
                self.record_work(crate::WorkMetric::OffensivePathRequests, 1);
                let Ok(RoutePlan::Found(route)) = crate::movement::plan_friendly_route_from(
                    self,
                    unit,
                    position,
                    deficit.anchor,
                    TravelTicks::new(u64::from(rules.route_horizon_ticks)),
                ) else {
                    reasons.insert(
                        if self.blocking_occupant_for(unit, deficit.anchor).is_some() {
                            crate::GapRepairReason::CapacityRestriction
                        } else {
                            crate::GapRepairReason::RouteUnavailableWithinBudget
                        },
                    );
                    continue;
                };
                self.commit_reserve_unit(plan.owner, unit);
                let revision = self
                    .orders
                    .get(&unit)
                    .map_or(1, |o| o.revision().saturating_add(1));
                if position != deficit.anchor {
                    self.orders.insert(
                        unit,
                        MovementOrder::new(
                            unit,
                            deficit.anchor,
                            route,
                            self.clock.elapsed(),
                            revision,
                            UnitEntryCause::FrontlineDeployment,
                            MovementPlanSource::OffensivePlan { plan_id: plan.id },
                        ),
                    );
                    self.active_movement_order_ids.insert(unit);
                    self.recovery_candidates.remove(&unit);
                }
                execution.safety.holds.insert(
                    unit,
                    CoverageAssignment {
                        component: deficit.component,
                        target: deficit.anchor,
                    },
                );
                // End a waiting shallow mission only after coverage admission.
                // Keep its original breach, envelope and consumed depth forever;
                // coverage travel must never be counted as exploitation depth.
                if let Some(commitment) = execution.breakthroughs.commitments.get_mut(&unit)
                    && commitment.state != crate::OffensiveExploitationState::Released
                {
                    commitment.state = crate::OffensiveExploitationState::Released;
                    commitment.halt_reason =
                        Some(crate::OffensiveExploitationHaltReason::FrontageSafety);
                    commitment.last_inputs = None;
                    execution.breakthroughs.revision =
                        execution.breakthroughs.revision.saturating_add(1);
                }
                if execution.reserves.selected.remove(&unit) {
                    execution.safety.reserve_donors.insert(unit);
                    execution.reserves.revision = execution.reserves.revision.saturating_add(1);
                    execution.reserves.last_inputs = None;
                }
                self.record_work(crate::WorkMetric::CoverageRepairs, 1);
                if self
                    .safety_coverage(plan, execution, &BTreeSet::new())
                    .is_some_and(|o| {
                        o.windows
                            .iter()
                            .find(|w| {
                                w.component == deficit.component && w.anchor == deficit.anchor
                            })
                            .is_none_or(|w| w.present_power + w.incoming_power >= w.required_power)
                    })
                {
                    break;
                }
            }
            if self
                .safety_coverage(plan, execution, &BTreeSet::new())
                .is_some_and(|o| {
                    o.windows.iter().any(|w| {
                        w.anchor == deficit.anchor
                            && w.component == deficit.component
                            && w.condition == C::CriticalGap
                    })
                })
            {
                if reasons.is_empty() {
                    reasons.insert(crate::GapRepairReason::NoEligibleUnit);
                }
                self.gap_diagnostics.entry(plan.source).or_default().push(
                    crate::GapRepairDiagnostic {
                        anchor: Some(deficit.anchor),
                        reasons,
                    },
                );
            }
        }
        let final_coverage = self.safety_coverage(plan, execution, &BTreeSet::new());
        execution.safety.critical_deficit = final_coverage
            .as_ref()
            .map_or(0, |o| o.count(C::CriticalGap));
        execution.safety.missing_power = final_coverage.as_ref().map_or(0, |o| {
            o.windows
                .iter()
                .filter(|w| w.condition == C::CriticalGap)
                .map(|w| {
                    w.required_power
                        .saturating_sub(w.present_power + w.incoming_power)
                })
                .sum()
        });
        let mut held = execution
            .safety
            .holds
            .keys()
            .copied()
            .collect::<BTreeSet<_>>();
        for p in &mut execution.participants {
            if execution.safety.holds.contains_key(&p.unit_id)
                || (execution.safety.critical_deficit > 0
                    && members.contains(&p.unit_id)
                    && self.front_line_assignment_by_unit.get(&p.unit_id) == Some(&plan.source)
                    && self.offensive.controllers.get(&p.unit_id) == Some(&plan.id)
                    && !self.offensive_hard_commitment(plan, p.unit_id)
                    && !matches!(p.status, Status::Removed | Status::Failed))
            {
                held.insert(p.unit_id);
                p.status = Status::Waiting;
                p.decision = OffensiveLocalDecision {
                    reason: Reason::FrontageSafety,
                    target: execution.safety.holds.get(&p.unit_id).map(|d| d.target),
                    ..Default::default()
                };
            }
        }
        held
    }
}
