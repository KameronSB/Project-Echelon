//! Stable reserve selection; no rear-area or hostile staging planner.
use super::*;
use crate::offensive::{OffensivePlan, OffensivePlannerInputs};
use crate::offensive_reserves::{ReserveCandidateInput, ReserveSelectionInputs};
use crate::{
    OffensiveExecution, OffensiveExploitationPolicy, OffensivePlanCommandResult, OffensivePlanId,
    OffensivePlanRejection, OffensiveReservePolicy,
};

impl GameState {
    pub(crate) fn set_offensive_reserve_policy(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        policy: OffensiveReservePolicy,
    ) -> OffensivePlanCommandResult {
        let Some(plan) = self.offensive_plan(id) else {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::UnknownPlan);
        };
        if plan.faction != faction {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::WrongFaction);
        }
        if plan.execution.reserve_policy != policy {
            let source = plan.source;
            let mut execution = plan.execution.clone();
            execution.reserve_policy = policy;
            execution.last_inputs = None;
            self.store_offensive_execution(id, execution);
            self.wake_offensive_source(source);
        }
        OffensivePlanCommandResult::PolicyChanged(id)
    }

    pub(crate) fn set_offensive_exploitation_policy(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        policy: OffensiveExploitationPolicy,
    ) -> OffensivePlanCommandResult {
        let Some(plan) = self.offensive_plan(id) else {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::UnknownPlan);
        };
        if plan.faction != faction {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::WrongFaction);
        }
        if plan.execution.exploitation_policy != policy {
            let source = plan.source;
            let mut execution = plan.execution.clone();
            execution.exploitation_policy = policy;
            execution.last_inputs = None;
            self.store_offensive_execution(id, execution);
            self.wake_offensive_source(source);
        }
        OffensivePlanCommandResult::PolicyChanged(id)
    }

    pub(super) fn has_offensive_manual_override(
        &self,
        plan: OffensivePlanId,
        unit: UnitId,
    ) -> bool {
        self.destination_intents.get(&unit).is_some_and(|intent| {
            intent.status().is_active()
                && intent.source() != (DestinationIntentSource::OffensivePlan { plan_id: plan })
        }) || self.orders.get(&unit).is_some_and(|order| {
            order.status().is_active()
                && matches!(
                    order.source(),
                    MovementPlanSource::Direct | MovementPlanSource::GroupArea
                )
        })
    }

    pub(super) fn operational_reserve_inputs(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        planner: &OffensivePlannerInputs,
    ) -> ReserveSelectionInputs {
        let edges = self
            .committed_effective_front_line_result(plan.source)
            .and_then(crate::EffectiveFrontLineResult::edges)
            .unwrap_or_default();
        let candidates = execution
            .participants
            .iter()
            .zip(&planner.units)
            .map(|(p, input)| {
                let eligible = !self.coherent_reserve_holds(p.unit_id)
                    && self.reserve_authority_permits(plan.owner, p.unit_id)
                    && input.member
                    && input.organised
                    && !matches!(
                        p.status,
                        crate::OffensiveParticipantStatus::Removed
                            | crate::OffensiveParticipantStatus::Failed
                    )
                    && !self.has_offensive_manual_override(plan.id, p.unit_id);
                let near_responsibility = input.position.is_some_and(|position| {
                    p.lane.contains(&position)
                        && self.control_at(position)
                            == Some(TerritorialControl::Controlled(plan.faction))
                        && edges
                            .iter()
                            .filter(|edge| p.lane.contains(&edge.friendly()))
                            .any(|edge| {
                                position.distance_to(edge.friendly())
                                    <= execution
                                        .posture
                                        .operational_rules()
                                        .maximum_reserve_front_distance
                            })
                });
                ReserveCandidateInput {
                    unit: p.unit_id,
                    eligible,
                    committed: execution.breakthroughs.is_committed(p.unit_id)
                        || execution.breakthroughs.is_halted(p.unit_id),
                    selectable: eligible
                        && !execution.safety.holds.contains_key(&p.unit_id)
                        && !execution
                            .local_tasks
                            .active
                            .values()
                            .any(|task| task.participants.contains(&p.unit_id))
                        && !execution.local_tasks.rejoin_cells.contains_key(&p.unit_id)
                        && !execution
                            .breakthroughs
                            .commitments
                            .get(&p.unit_id)
                            .is_some_and(|commitment| {
                                commitment.state == crate::OffensiveExploitationState::Released
                            })
                        && near_responsibility
                        && input.engagement.is_none()
                        && !input.intent.is_some_and(|(_, status)| status.is_active())
                        && !input.movement.is_some_and(|(_, status)| status.is_active()),
                    position: input.position,
                }
            })
            .collect::<Vec<_>>();
        ReserveSelectionInputs {
            policy: execution.reserve_policy,
            posture: execution.posture,
            generation: planner.source_generation,
            candidates,
        }
    }

    pub(super) fn refresh_operational_reserves(
        &self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        planner: &OffensivePlannerInputs,
    ) {
        // Keep the explicit V2 baseline free of reserve selection work.
        if execution.reserve_policy == OffensiveReservePolicy::None
            && execution.reserves.selected.is_empty()
        {
            if execution.reserves.target != 0 {
                execution.reserves.target = 0;
                execution.reserves.revision = execution.reserves.revision.saturating_add(1);
            }
            execution.reserves.last_inputs = None;
            return;
        }
        let inputs = self.operational_reserve_inputs(plan, execution, planner);
        if execution.reserves.last_inputs.as_ref() == Some(&inputs) {
            return;
        }
        self.record_work(crate::WorkMetric::OffensiveReserveSelections, 1);
        let target = execution.reserve_policy.target_count(
            execution.posture,
            inputs.candidates.iter().filter(|c| c.eligible).count(),
        );
        let previous = execution.reserves.selected.clone();
        let mut selected = inputs
            .candidates
            .iter()
            .filter(|c| c.eligible && c.committed && previous.contains(&c.unit))
            .map(|c| c.unit)
            .collect::<BTreeSet<_>>();
        for c in inputs
            .candidates
            .iter()
            .filter(|c| c.selectable && previous.contains(&c.unit))
        {
            if selected.len() >= target {
                break;
            }
            selected.insert(c.unit);
        }
        // Readiness is considered only when a material vacancy is filled. Tiny
        // numerical differences never displace a retained valid reserve.
        let mut additions = inputs
            .candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.selectable && !selected.contains(&c.unit))
            .map(|(index, c)| {
                let readiness = self.unit(c.unit).map_or(0, |unit| {
                    u32::from(unit.organisation().value()) * 100
                        / u32::from(unit.maximum_organisation().value()).max(1)
                });
                (std::cmp::Reverse(readiness), index, c.unit)
            })
            .collect::<Vec<_>>();
        additions.sort_unstable();
        for (_, _, unit) in additions
            .into_iter()
            .take(target.saturating_sub(selected.len()))
        {
            selected.insert(unit);
        }
        if execution.reserves.selected != selected || execution.reserves.target != target {
            execution.reserves.selected = selected;
            execution.reserves.target = target;
            execution.reserves.revision = execution.reserves.revision.saturating_add(1);
        }
        execution.reserves.last_inputs = Some(inputs);
    }
}
