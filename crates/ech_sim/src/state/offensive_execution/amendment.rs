//! Explicit amendments to a single Corps sector on an unpublished handoff candidate.
use super::*;
use crate::{OffensiveDecisionReason as Reason, OffensiveLocalDecision};

#[cfg(test)]
mod tests;

type Amendment = std::result::Result<(), &'static str>;

impl GameState {
    /// Measure this whole formation as a single donor, including inbound coverage.
    pub(in crate::state) fn withdrawal_needs_coverage(
        &self,
        source: FrontLineOrderId,
        formation: FormationId,
    ) -> bool {
        let members = self
            .effective_operational_manoeuvre_battalion_ids(formation)
            .into_iter()
            .collect();
        !self.coverage_donors_are_safe(source, &members)
    }

    /// Caller owns the transaction. Discard the candidate on any error, including
    /// failure to allocate the requested participants after sector reconciliation.
    pub(in crate::state) fn amend_operation_participation(
        &mut self,
        source: FrontLineOrderId,
        formation: FormationId,
        join: bool,
    ) -> Amendment {
        let line = self
            .front_line_order(source)
            .ok_or("Select an existing Corps sector.")?;
        let faction = line.owning_faction();
        self.check_front_line_participation(faction, source, formation, join)
            .map_err(|_| "Select an eligible direct subordinate of the Corps with no conflicting duties.")?;
        if line.deployment().is_unresolved() {
            return Err("Resolve this Corps frontage before amending participation.");
        }
        let listed = line.participating_formations().contains(&formation);
        if !join {
            if !listed {
                return Err("This formation is not on the selected frontage.");
            }
            if line.participating_formations().len() == 1 {
                return Err(
                    "Join a replacement formation before withdrawing the last participant.",
                );
            }
            if self.withdrawal_needs_coverage(source, formation) {
                return Err("Provide replacement coverage before withdrawing this formation.");
            }
        }
        let members: BTreeSet<_> = self
            .effective_operational_manoeuvre_battalion_ids(formation)
            .into_iter()
            .collect();
        if members
            .iter()
            .any(|id| self.engagement_for_unit(*id).is_some())
        {
            return Err("Wait until this formation leaves combat.");
        }
        let plan = self
            .offensive_plan_for_source(source)
            .filter(|p| matches!(p.execution.phase, Phase::Active | Phase::Paused))
            .cloned();
        if members.iter().any(|id| {
            self.offensive
                .controllers
                .get(id)
                .is_some_and(|owner| Some(*owner) != plan.as_ref().map(|p| p.id))
        }) {
            return Err("Release this formation from its other offensive first.");
        }
        if members.iter().any(|id| {
            self.order(*id).is_some_and(|order| {
                order.status().is_active()
                    && matches!(order.source(), MovementPlanSource::ObjectiveHold { .. })
            })
        }) {
            return Err("Release the objective hold before changing participation.");
        }
        if !matches!(
            self.set_front_line_participation(faction, source, formation, join),
            FrontLineCommandResult::ParticipationSet { .. }
        ) || self
            .front_line_order(source)
            .is_none_or(|l| l.deployment().is_unresolved() || l.deployment().unit_ids().is_empty())
            || members
                .iter()
                .any(|id| (self.front_line_assignment_by_unit.get(id) == Some(&source)) != join)
        {
            return Err("Resolve the Corps deployment and any competing frontage assignments.");
        }
        // V3 frontage-only admission may already own the line without either
        // operational snapshot. In that case only the missing admissions change.
        let defence = self.defensive_operation(source).is_some_and(|record| {
            members
                .iter()
                .any(|id| record.participants.contains(id) != join)
        });
        let offence = plan.as_ref().is_some_and(|p| {
            members.iter().any(|id| {
                p.execution.participants.iter().any(|participant| {
                    participant.unit_id == *id && participant.status != ParticipantStatus::Removed
                }) != join
            })
        });
        if listed == join && !defence && !offence {
            return Err("This formation already participates in this operation.");
        }
        if defence {
            self.amend_defensive_roster(source, &members, join)?;
        }
        if offence && let Some(plan) = plan {
            self.amend_offensive_roster(&plan, &members, join)?;
        }
        self.dirty_command_source(source);
        self.wake_defensive_source(source);
        self.wake_offensive_source(source);
        Ok(())
    }

    fn amend_defensive_roster(
        &mut self,
        source: FrontLineOrderId,
        members: &BTreeSet<UnitId>,
        join: bool,
    ) -> Amendment {
        let Some(record) = self.defensive.records.get_mut(&source) else {
            return Ok(());
        };
        if join {
            record.participants.extend(members);
        } else {
            if record
                .active_responses
                .iter()
                .filter_map(|id| record.responses.get(id))
                .any(|r| {
                    !r.units.is_disjoint(members)
                        || r.relieved_unit.is_some_and(|u| members.contains(&u))
                })
                || members.iter().any(|u| record.missions.contains_key(u))
            {
                return Err("Wait for the defensive response or relief to finish.");
            }
            for unit in members {
                record.participants.remove(unit);
                record.reserves.remove(unit);
                record.surplus.remove(unit);
                record.rear_holds.remove(unit);
                record.coverage_assignments.remove(unit);
                record.gap_reserve_units.remove(unit);
                record.manual_units.remove(unit);
                record.retained_until.remove(unit);
            }
            if record.participants.is_empty() {
                return Err("Admit a replacement to the defence before withdrawing.");
            }
        }
        record.last_inputs = None;
        record.revision = record.revision.saturating_add(1);
        if !join {
            for &unit in members {
                self.clear_defensive_movement(source, unit);
                self.request_operational_reintegration(unit);
            }
        }
        Ok(())
    }

    fn amend_offensive_roster(
        &mut self,
        plan: &OffensivePlan,
        members: &BTreeSet<UnitId>,
        join: bool,
    ) -> Amendment {
        if plan.participant_scope.is_some() {
            return Err("Finish the scoped counterattack before amending participation.");
        }
        if self.tactical_advance_owner(plan.id).is_some() {
            return Err("Finish the scoped objective before amending its offensive participants.");
        }
        let mut execution = plan.execution.clone();
        if join {
            let mut additions = members.clone();
            for p in &execution.participants {
                if p.status != ParticipantStatus::Removed {
                    additions.remove(&p.unit_id);
                }
            }
            let participants = self.allocate_offensive_roster(plan, Some(&additions));
            if participants.len() != additions.len() {
                return Err("Restore readiness and resolve the offensive source before joining.");
            }
            for mut participant in participants {
                let unit = participant.unit_id;
                if self.has_offensive_manual_override(plan.id, unit) {
                    participant.status = ParticipantStatus::ManualOverride;
                    participant.decision.reason = Reason::ManualOverride;
                }
                if let Some(old) = execution
                    .participants
                    .iter_mut()
                    .find(|p| p.unit_id == unit)
                {
                    // Keep the original lane and failure history for a returning member.
                    old.status = participant.status;
                    if old.decision.reason == Reason::FailedContact {
                        old.status = ParticipantStatus::Failed;
                    } else {
                        old.decision = participant.decision;
                    }
                } else {
                    execution.participants.push(participant);
                }
                if execution.phase == Phase::Active {
                    self.offensive.controllers.insert(unit, plan.id);
                    self.clear_owned_front_line_movement_plan(unit, plan.source);
                    self.clear_defensive_movement(plan.source, unit);
                    self.mark_assigned_front_line_pending(unit);
                    self.prepare_offensive_rejoin(plan, &mut execution, unit);
                }
            }
        } else {
            if execution
                .local_tasks
                .active
                .values()
                .any(|task| !task.participants.is_disjoint(members))
            {
                return Err("Finish the local containment or reduction task before withdrawing.");
            }
            if members
                .iter()
                .any(|id| execution.breakthroughs.is_committed(*id))
            {
                return Err("Halt the active exploitation before withdrawing.");
            }
            for p in
                plan.execution.participants.iter().filter(|p| {
                    members.contains(&p.unit_id) && p.status != ParticipantStatus::Removed
                })
            {
                let unit = p.unit_id;
                // A failed intent can precede the planner wakeup that consumes it.
                let failed = p.status == ParticipantStatus::Failed
                    || (p.status == ParticipantStatus::Advancing
                        && self.destination_intent(unit).is_some_and(|i| {
                            i.source()
                                == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                                && matches!(i.status(), DestinationIntentStatus::Failed { .. })
                        }));
                if failed {
                    execution.failed_contacts.extend(p.decision.target);
                }
                // Resume must not reclaim a departed reserve. The release path
                // preserves the pinned breach, depth and envelope in history.
                if execution
                    .breakthroughs
                    .commitments
                    .get(&unit)
                    .is_some_and(|c| c.state == crate::OffensiveExploitationState::Halted)
                {
                    self.halt_exploitation_unit(
                        plan,
                        &mut execution,
                        unit,
                        crate::OffensiveExploitationHaltReason::MembershipRemoved,
                    );
                } else {
                    self.release_offensive_participant(plan.id, unit);
                }
                let p = execution
                    .participants
                    .iter_mut()
                    .find(|p| p.unit_id == unit)
                    .ok_or("The offensive roster changed during withdrawal.")?;
                p.status = ParticipantStatus::Removed;
                p.decision = OffensiveLocalDecision {
                    reason: if failed {
                        Reason::FailedContact
                    } else {
                        Reason::Removed
                    },
                    ..Default::default()
                };
                execution.safety.holds.remove(&unit);
                execution.safety.reserve_donors.remove(&unit);
                execution.reserves.staging.remove(&unit);
                if execution.reserves.selected.remove(&unit) {
                    execution.reserves.revision = execution.reserves.revision.saturating_add(1);
                }
                if execution.local_tasks.rejoin_cells.remove(&unit).is_some() {
                    execution.local_tasks.revision =
                        execution.local_tasks.revision.saturating_add(1);
                }
            }
            if execution
                .participants
                .iter()
                .all(|p| p.status == ParticipantStatus::Removed)
            {
                return Err("Admit a replacement to the offensive before withdrawing.");
            }
        }
        execution.last_inputs = None;
        execution.reserves.last_inputs = None;
        self.store_offensive_execution(plan.id, execution);
        Ok(())
    }
}
