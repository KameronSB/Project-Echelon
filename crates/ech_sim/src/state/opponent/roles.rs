//! Read the admitted Army and Corps orders. A lead is the only remaining
//! active or planned lane alongside a secured, completed wing. No UI request
//! re-evaluates an objective, runs the local planner or alters the schedule.
use super::*;
use crate::{OffensiveLifecycle, OffensivePlanStatus};

impl GameState {
    /// The single outstanding delegated lane when its sibling holds its goal.
    #[must_use]
    pub fn opponent_lead_corps(&self) -> Option<FormationId> {
        let ai = self.opponent()?;
        let army = self.offensive_plan(ai.plan?)?;
        if !matches!(army.execution.phase, Phase::Planned | Phase::Active) || ai.corps.len() != 2 {
            return None;
        }
        let mut lead = None;
        let lanes = self.execution_plans(army);
        if lanes.len() != ai.corps.len() {
            return None;
        }
        for lane in lanes {
            if self.offensive_plan_status(lane.id) != Some(OffensivePlanStatus::Ready) {
                return None;
            }
            match lane.execution.phase {
                Phase::Completed
                    if lane
                        .objective_cells
                        .iter()
                        .all(|&cell| observation::controlled(self, ai.faction, cell)) => {}
                Phase::Planned | Phase::Active if lead.is_none() => lead = Some(lane.owner),
                _ => return None,
            }
        }
        lead
    }

    /// The current role comes from admitted delegation and execution status,
    /// independently of the last national decision or its next deadline.
    #[must_use]
    pub fn opponent_corps_role(&self, corps: FormationId) -> Option<OpponentCorpsRole> {
        use OpponentCorpsRole as Role;
        let ai = self.opponent().filter(|a| a.corps.contains(&corps))?;
        let Some(army) = ai.plan.and_then(|id| self.offensive_plan(id)) else {
            return Some(if ai.source.is_some() {
                Role::Defend
            } else {
                Role::Prepare
            });
        };
        let lane = self
            .execution_plans(army)
            .into_iter()
            .find(|p| p.owner == corps)?;
        let e = &lane.execution;
        Some(
            if self.offensive_plan_status(lane.id) != Some(OffensivePlanStatus::Ready)
                || e.suspended.is_some()
            {
                Role::Blocked
            } else if e.phase == Phase::Completed {
                if lane
                    .objective_cells
                    .iter()
                    .all(|&cell| observation::controlled(self, ai.faction, cell))
                {
                    Role::Hold
                } else {
                    Role::Defend
                }
            } else if e.phase == Phase::Paused
                || matches!(
                    e.reorganisation.lifecycle,
                    OffensiveLifecycle::Culminated | OffensiveLifecycle::Reorganising
                )
            {
                Role::Recover
            } else if e.phase == Phase::Planned {
                Role::Prepare
            } else if self.operational_facts(lane.id).is_some_and(|facts| {
                matches!(
                    facts.reason,
                    Reason::FailedContacts
                        | Reason::UnsupportedObjective
                        | Reason::ExploitationLimit
                        | Reason::StrongerDefence
                        | Reason::NoEligibleAttackers
                )
            }) {
                Role::Blocked
            } else if self.opponent_lead_corps() == Some(corps) {
                Role::Lead
            } else {
                Role::Attack
            },
        )
    }
}
