//! Readiness hysteresis preserves the operation and its single controller.
use super::*;
use crate::offensive::OffensivePlannerInputs;
use crate::{
    CulminationReason, OffensiveExecution, OffensiveLifecycle as L, OffensiveParticipantStatus,
    OffensivePlan,
};

impl GameState {
    pub(super) fn process_reorganisation_timers(&mut self) {
        let now = self.clock.elapsed().value();
        while self
            .command
            .offensive_due
            .first_key_value()
            .is_some_and(|(t, _)| *t <= now)
        {
            if let Some((_, ids)) = self.command.offensive_due.pop_first() {
                for id in ids {
                    if let Some(plan) = self.offensive.records.get_mut(&id)
                        && plan.execution.phase == crate::OffensiveExecutionPhase::Active
                    {
                        plan.execution.last_inputs = None;
                        self.offensive
                            .pending
                            .extend(plan.execution.participants.iter().map(|p| p.unit_id));
                    }
                }
            }
        }
    }

    pub(super) fn offensive_reorganising(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        inputs: &OffensivePlannerInputs,
    ) -> bool {
        // Tiny scoped defensive counterattacks retain their explicit failure lifecycle.
        if plan.participant_scope.is_some() {
            return false;
        }
        let mut total = 0u64;
        let mut ready = 0u64;
        let mut failed = 0usize;
        let mut admitted = 0usize;
        for (p, input) in execution.participants.iter().zip(&inputs.units) {
            if p.status == OffensiveParticipantStatus::Removed
                || !input.member
                || !self
                    .unit(p.unit_id)
                    .is_some_and(unit_represents_manoeuvre_strength)
                || self.defensive_manual(p.unit_id)
            {
                continue;
            }
            admitted += 1;
            let power = u64::from(self.aggregate_unit_combat_value(&[p.unit_id], true));
            total = total.saturating_add(power);
            if p.status == OffensiveParticipantStatus::Failed {
                failed += 1;
                continue;
            }
            if self.offensive_ready(p.unit_id, execution.posture) {
                ready = ready.saturating_add(power);
            }
        }
        let rules = execution.posture.reorganisation_rules();
        let now = self.clock.elapsed().value();
        let state = &mut execution.reorganisation;
        if state.admitted_power == 0 {
            state.admitted_power = total.max(1);
        }
        let base = state.admitted_power.max(total).max(1);
        let depleted =
            ready.saturating_mul(100) < base.saturating_mul(rules.culminate_ready_percent);
        let can_resume =
            ready.saturating_mul(100) >= base.saturating_mul(rules.resume_ready_percent);
        match state.lifecycle {
            L::Executing | L::Ready if depleted => {
                state.lifecycle = L::Culminated;
                state.reason = Some(if failed == admitted && failed > 0 {
                    CulminationReason::FailedContactRequiresReactivation
                } else {
                    CulminationReason::InsufficientReadyPower
                });
                state.reconsider_at = Some(now.saturating_add(rules.minimum_ticks));
                self.command
                    .offensive_due
                    .entry(now.saturating_add(1))
                    .or_default()
                    .insert(plan.id);
                self.command
                    .offensive_due
                    .entry(now.saturating_add(rules.minimum_ticks))
                    .or_default()
                    .insert(plan.id);
            }
            L::Culminated => state.lifecycle = L::Reorganising,
            L::Reorganising if can_resume && state.reconsider_at.is_none_or(|t| now >= t) => {
                state.lifecycle = L::Ready;
                state.reason = None;
                state.reconsider_at = None;
            }
            L::Ready => state.lifecycle = L::Executing,
            _ => {}
        }
        matches!(state.lifecycle, L::Culminated | L::Reorganising)
    }
}
