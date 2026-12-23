//! Only admitted player work can change a paused commitment. The existing
//! command graph and completed tick IDs cover structural edits and movement.
use super::*;

impl GameState {
    pub(crate) fn wake_command_source_observers(&mut self, owner: FormationId) {
        if self.intelligence.controllers.is_empty() {
            return;
        }
        let Some(source) = self.front_line_by_formation.get(&owner).copied() else {
            return;
        };
        self.wake_commander(owner);
        if let Some(parent) = self.command.parents.get(&owner).copied() {
            self.wake_commander(parent);
        }
        let Some(line) = self.front_line_order(source) else {
            return;
        };
        let mut observers = line.participating_formations().to_vec();
        if let Some(d) = self.army_delegation(source) {
            observers.extend(d.children.keys().copied());
        }
        for id in observers {
            self.wake_commander(id);
        }
    }

    pub(crate) fn observe_intelligence_command(
        &mut self,
        command: &GameCommand,
        result: &CommandResult,
    ) {
        if self.intelligence.controllers.is_empty() {
            return;
        }
        use crate::{
            DefensiveCommandResult as Defence, FallbackCommandResult as Fallback,
            FrontLineCommandResult as Line, OffensivePlanCommandResult as Plan,
            RelocationCommandResult as Relocation, ReserveFormationResult as Reserve,
        };
        let mut changed = Vec::new();
        let source = match result {
            CommandResult::DestinationIntentSet { unit_id, .. }
            | CommandResult::DestinationIntentAppended { unit_id, .. }
            | CommandResult::MovementPlanReplaced { unit_id, .. }
            | CommandResult::MovementWaypointAppended { unit_id, .. }
            | CommandResult::MovementPlanCleared { unit_id, .. }
            | CommandResult::NoMovementPlan(unit_id) => {
                changed.push(*unit_id);
                None
            }
            CommandResult::GroupAreaAdvance(group) | CommandResult::GroupAreaMove(group) => {
                changed.extend(group.assigned.iter().map(|a| a.unit_id));
                None
            }
            CommandResult::PlanResumed { unit_ids } => {
                // A stationary hold changes availability without producing a movement tick.
                changed.extend(unit_ids);
                None
            }
            CommandResult::AttackOrder(attack) => {
                changed.extend(attack.accepted_attackers());
                if !changed.is_empty() {
                    changed.extend(&attack.defenders);
                }
                None
            }
            CommandResult::CombatCancelled { combat_id } => {
                if let Some(combat) = self.combat(*combat_id) {
                    changed.extend(combat.participants().map(CombatParticipant::unit_id));
                }
                None
            }
            CommandResult::FormationRelocation(
                Relocation::Accepted { plan_id } | Relocation::Cancelled { plan_id },
            ) => {
                if let Some(plan) = self.relocation_plan(*plan_id) {
                    changed.extend(plan.preview.participants.iter().map(|p| p.unit_id));
                }
                None
            }
            CommandResult::ReserveFormation(Reserve::Updated(id) | Reserve::Removed(id)) => {
                if let Some(r) = self.reserve_formation(*id) {
                    changed.extend(&r.participants);
                } else {
                    changed.extend(self.effective_operational_manoeuvre_battalion_ids(*id));
                }
                if let GameCommand::SetReserveFormation { owner, .. }
                | GameCommand::CommitReserveFormation { owner, .. } = command
                {
                    self.wake_commander(*owner);
                }
                self.wake_commander(*id);
                None
            }
            CommandResult::ArmyResponsibility {
                source,
                changed: true,
            }
            | CommandResult::Defensive(Defence::Updated(source) | Defence::Disabled(source))
            | CommandResult::FrontLineOrder(
                Line::Created {
                    order_id: source, ..
                }
                | Line::Replaced {
                    order_id: source, ..
                }
                | Line::ParticipationSet {
                    order_id: source, ..
                },
            ) => Some(*source),
            CommandResult::Fallback(Fallback::Created(id) | Fallback::Updated(id)) => {
                self.fallback_plan(*id).map(|p| p.source)
            }
            CommandResult::OffensivePlan(
                Plan::Created(id)
                | Plan::Edited(id)
                | Plan::ExecutionChanged(id)
                | Plan::PostureChanged(id)
                | Plan::PolicyChanged(id),
            ) => self.offensive_plan(*id).map(|p| p.source),
            _ => None,
        };
        if let Some(line) = source.and_then(|id| self.front_line_order(id)) {
            self.wake_command_source_observers(line.commanding_formation());
        }
        // Immediate contact can enlist other participants before the next tick.
        let mut engaged = BTreeSet::new();
        for id in &changed {
            if let Some(combat) = self.engagement_for_unit(*id) {
                engaged.insert(combat);
            }
        }
        for id in engaged {
            if let Some(combat) = self.combat(id) {
                changed.extend(combat.participants().map(CombatParticipant::unit_id));
            }
        }
        self.refresh_intelligence_observations(&changed);
    }
}
