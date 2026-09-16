//! Reads retained authority and physical indexes; never runs a planner.
use super::*;

impl GameState {
    pub fn operational_unit_diagnostic(
        &self,
        unit: UnitId,
    ) -> Option<crate::OperationalUnitDiagnostic> {
        let record = self.unit(unit)?;
        let source = self.front_line_assignment_by_unit.get(&unit).copied();
        let plan = self
            .offensive
            .controllers
            .get(&unit)
            .and_then(|id| self.offensive_plan(*id));
        let participant =
            plan.and_then(|p| p.execution.participants.iter().find(|p| p.unit_id == unit));
        let task = plan.and_then(|p| {
            p.execution
                .local_tasks
                .active
                .values()
                .find(|t| t.participants.contains(&unit))
        });
        let defence = source
            .and_then(|s| self.defensive_operation(s))
            .filter(|r| !r.suspended);
        let fallback = source
            .filter(|s| self.fallback_holds_unit(*s, unit))
            .and_then(|s| self.fallback_for_source(s));
        let movement = self.order(unit).filter(|o| o.status().is_active());
        let engaged = self.engagement_for_unit(unit).is_some();
        let manual = self.defensive_manual(unit);
        let hard =
            manual || engaged || movement.is_some() || self.has_active_destination_intent(unit);
        let role = if manual {
            "Manual"
        } else if plan.is_some_and(|p| p.execution.safety.holds.contains_key(&unit)) {
            "Hold/coverage"
        } else if let Some(t) = task {
            match t.kind {
                crate::OffensiveLocalTaskKind::Contain => "Contain",
                crate::OffensiveLocalTaskKind::Reduce => "Reduce",
            }
        } else if plan.is_some_and(|p| p.execution.reserves.selected.contains(&unit)) {
            "Reserve"
        } else if fallback.is_some() {
            "Fallback"
        } else if let Some(p) = participant {
            match p.decision.role {
                crate::OffensiveLocalRole::Attack => "Attack",
                crate::OffensiveLocalRole::Support => "Support",
                crate::OffensiveLocalRole::Hold => "Hold",
                crate::OffensiveLocalRole::Reserve => "Reserve",
            }
        } else if defence.is_some_and(|r| {
            r.coverage_assignments.contains_key(&unit) || r.missions.contains_key(&unit)
        }) {
            "Hold/coverage"
        } else if defence.is_some_and(|r| r.reserves.contains_key(&unit)) {
            "Reserve"
        } else {
            "Standby"
        };
        let next = if manual {
            "Finish player orders"
        } else if role == "Hold/coverage" {
            "Secure assigned frontage; release only when coverage survives"
        } else if plan.is_some_and(|p| p.execution.safety.critical_deficit > 0) {
            "Hold; offensive constrained by frontage safety"
        } else if plan.is_some_and(|p| p.execution.local_tasks.rejoin_cells.contains_key(&unit)) {
            "Rejoin existing objective lane"
        } else if task.is_some() {
            "Complete local task, then reconcile with parent objective"
        } else if role == "Reserve" {
            "Wait for validated commitment or Critical repair"
        } else if plan.is_some() {
            "Continue authored objective on relevant change"
        } else if fallback.is_some() {
            "Establish assigned rear position"
        } else {
            "Retain frontage or await command"
        };
        let reason = if manual {
            "Explicit manual commitment".to_owned()
        } else if engaged {
            "Active combat".to_owned()
        } else if let Some(order) = movement {
            format!(
                "Movement {:?}; block {:?}",
                order.status(),
                order.block_reason()
            )
        } else if self.has_active_destination_intent(unit) {
            format!(
                "Active destination {:?}",
                self.destination_intent(unit).map(DestinationIntent::status)
            )
        } else if role == "Hold/coverage" {
            "Arrived; retained minimum coverage duty".to_owned()
        } else if let Some(p) = participant {
            format!("{:?}: {:?}", p.status, p.decision.reason)
        } else {
            format!(
                "No immediate task; last arbitration {:?}",
                self.operational_reintegration_decision(unit)
            )
        };
        Some(crate::OperationalUnitDiagnostic {
            owner: source
                .and_then(|s| self.front_line_order(s))
                .map(FrontLineOrder::commanding_formation),
            physical: if engaged {
                "Engaged"
            } else if let Some(o) = movement {
                if o.status() == OrderStatus::Blocked {
                    "Blocked"
                } else {
                    "Moving"
                }
            } else {
                "Idle"
            },
            source,
            offensive: plan.map(|p| p.id),
            defensive_response: defence
                .and_then(|r| r.missions.get(&unit).copied())
                .filter(|_| plan.is_none() && fallback.is_none()),
            fallback: fallback.map(|p| p.id).filter(|_| plan.is_none()),
            temporary_task: task.map(|t| t.id),
            last_completed_task: plan
                .and_then(|p| p.execution.local_tasks.last_completed.get(&unit).copied()),
            role,
            hard,
            available: !hard
                && record.is_organised_combat_unit()
                && participant.is_none_or(|p| {
                    !matches!(
                        p.status,
                        crate::OffensiveParticipantStatus::Failed
                            | crate::OffensiveParticipantStatus::Removed
                    )
                })
                && role != "Hold/coverage"
                && fallback.is_none(),
            next,
            reason,
        })
    }
}
