//! Policy changes and reviews are commands. Execution re-enters the normal
//! national or faction command boundary, including Army transactions.
use super::*;
use crate::{
    OffensiveExecutionAction as Execution, OffensivePlanCommandResult as OffensiveResult,
    ReserveFormationResult,
};
use CommanderAction as A;
use DecisionOutcome as Outcome;
use IntelligenceReason as R;
use IntelligenceResult as ResultCode;

impl GameState {
    pub(super) fn actor_controls(
        &self,
        actor: Option<CountryId>,
        side: FactionId,
        id: FormationId,
    ) -> bool {
        self.commander_eligible(id)
            && self.oob.formation(id).is_some_and(|f| f.faction() == side)
            && match actor {
                Some(country) => {
                    self.command_formation_country(id) == Some(country)
                        && self.country(country).is_some_and(|c| c.faction == side)
                }
                None => !self.countries.explicit,
            }
    }

    pub(in crate::state) fn set_commander_policy(
        &mut self,
        actor: Option<CountryId>,
        side: FactionId,
        id: FormationId,
        policy: CommanderPolicy,
    ) -> ResultCode {
        if !self.actor_controls(actor, side, id) {
            return ResultCode::Rejected(R::Authority);
        }
        if self.commander_policy(id) == policy {
            return ResultCode::Configured;
        }
        self.intelligence.manual.remove(&id);
        if policy.mode == CommanderMode::Manual {
            self.remove_controller(id);
            if policy.permissions != CommanderPermissions::default() {
                self.intelligence.manual.insert(id, policy.permissions);
            }
        } else {
            let now = self.clock.elapsed().value();
            let country = self.command_formation_country(id);
            let controller =
                self.intelligence
                    .controllers
                    .entry(id)
                    .or_insert_with(|| Controller {
                        country,
                        faction: side,
                        policy,
                        next: now,
                        earliest: now,
                        retry: 0,
                        commitment: 0,
                        decision: None,
                        accepted: None,
                        pause: None,
                        response: None,
                        rejected: None,
                    });
            controller.policy = policy;
            controller.rejected = None;
            controller.decision = None;
            self.schedule_review(id, now.saturating_add(1));
            self.refresh_command_graph();
            self.refresh_operational_summaries();
            self.refresh_intelligence_hierarchy();
            self.refresh_intelligence_observations(&[]);
        }
        ResultCode::Configured
    }

    pub(super) fn remove_controller(&mut self, id: FormationId) {
        if let Some(c) = self.intelligence.controllers.remove(&id) {
            self.unschedule(id, c.next);
            if let Some(&n) = self.intelligence.requests.outgoing.get(&id) {
                self.review_report(n, RequestStatus::Withdrawn, R::Disabled);
            }
            if !self.intelligence.enabled() {
                self.refresh_intelligence_observations(&[]);
                self.intelligence.membership = 0;
            }
        }
    }

    pub(in crate::state) fn refresh_intelligence_hierarchy(&mut self) {
        if !self.intelligence.enabled() && self.intelligence.manual.is_empty() {
            return;
        }
        if self.intelligence.membership != self.operational_membership_revision {
            let obsolete = self
                .intelligence
                .controllers
                .iter()
                .filter_map(|(&id, c)| {
                    (!self.actor_controls(c.country, c.faction, id)).then_some(id)
                })
                .collect::<Vec<_>>();
            for id in obsolete {
                self.remove_controller(id);
            }
            let inactive = self
                .intelligence
                .manual
                .keys()
                .copied()
                .filter(|&id| !self.commander_eligible(id))
                .collect::<Vec<_>>();
            for id in inactive {
                self.intelligence.manual.remove(&id);
            }
            self.intelligence.membership = self.operational_membership_revision;
            if self.intelligence.enabled() {
                self.refresh_command_graph();
                self.refresh_operational_summaries();
                self.refresh_intelligence_observations(&[]);
                let affected = self
                    .intelligence
                    .controllers
                    .iter()
                    .filter_map(|(&id, c)| {
                        let a = &c.decision.as_ref()?.assessment;
                        (a.superior != self.command.parents.get(&id).copied()
                            || self
                                .operational_summary(id)
                                .is_some_and(|s| s.ready_power != a.ready_power))
                        .then_some(id)
                    })
                    .collect::<Vec<_>>();
                for id in affected {
                    self.wake_commander(id);
                }
            }
            self.withdraw_invalid_reports();
        }
    }

    pub(in crate::state) fn note_intelligence_command(
        &mut self,
        command: &GameCommand,
        result: &CommandResult,
    ) {
        if !self.intelligence.enabled() || matches!(result, CommandResult::Intelligence(_)) {
            return;
        }
        self.refresh_intelligence_hierarchy();
        self.observe_intelligence_command(command, result);
        if matches!(
            command,
            GameCommand::Reorganise { .. } | GameCommand::CancelHandoff { .. }
        ) {
            self.withdraw_invalid_reports();
        }
        // Only successful execution changes supersede a suspension token.
        // An intelligence Pause installs its new token after this hook.
        if let CommandResult::OffensivePlan(OffensiveResult::ExecutionChanged(plan)) = result
            && let Some(owner) = self.offensive_plan(*plan).map(|p| p.owner)
            && let Some(c) = self.intelligence.controllers.get_mut(&owner)
        {
            c.pause = None;
        }
    }

    pub(in crate::state) fn review_commander_decision(
        &mut self,
        actor: Option<CountryId>,
        side: FactionId,
        id: FormationId,
        serial: u64,
        approve: bool,
    ) -> ResultCode {
        if !self.actor_controls(actor, side, id) {
            return ResultCode::Rejected(R::Authority);
        }
        let Some(old) = self
            .commander_decision(id)
            .filter(|d| d.id == serial && d.can_dismiss())
        else {
            return ResultCode::Rejected(R::Stale);
        };
        let now = self.clock.elapsed().value();
        if !approve {
            let request = old.request;
            if let Some(c) = self.intelligence.controllers.get_mut(&id) {
                if let Some(d) = &mut c.decision {
                    d.outcome = Outcome::Dismissed;
                }
                c.retry = now.saturating_add(utility::BACKOFF);
            }
            if let Some(n) = request {
                self.review_report(n, RequestStatus::Declined, R::Declined);
            }
            return ResultCode::Dismissed;
        }
        if !old.can_approve() {
            return ResultCode::Rejected(R::Advice);
        }
        let fresh = self.evaluate_commander(id);
        let Some(mut d) = fresh.filter(|d| d.can_approve() && d.same_proposal(old)) else {
            if let Some(c) = self.intelligence.controllers.get_mut(&id)
                && let Some(d) = &mut c.decision
            {
                d.outcome = Outcome::Stale;
            }
            self.schedule_review(id, now.saturating_add(1));
            return ResultCode::Rejected(R::Stale);
        };
        d.id = serial;
        let result = self.admit_proposal(&mut d, false, &mut Vec::new());
        if let Some(c) = self.intelligence.controllers.get_mut(&id) {
            c.decision = Some(d);
        }
        result
    }

    pub(super) fn admit_proposal(
        &mut self,
        d: &mut IntelligenceDecision,
        delegated: bool,
        changed: &mut Vec<UnitId>,
    ) -> ResultCode {
        let id = d.assessment.formation;
        let side = d.assessment.faction;
        let Some(c) = self.intelligence.controllers.get(&id) else {
            return ResultCode::Rejected(R::Authority);
        };
        let actor = c.country;
        let now = self.clock.elapsed().value();
        let report_valid = d.request.is_none_or(|n| self.report_still_needed(id, n));
        let valid = report_valid
            && self.actor_controls(actor, side, id)
            && d.can_approve()
            && (delegated == (c.policy.mode == CommanderMode::Delegated))
            && c.retry <= now
            && c.commitment <= now;
        let plan = d.assessment.offensive.as_ref();
        let accepted = valid && match d.action {
            A::Request(kind) => self.submit_report(d, kind),
            A::CommitReserve(formation) => {
                let command = GameCommand::CommitReserveFormation {
                    issuing_faction: side, owner: id, formation
                };
                let applied = matches!(
                    self.submit_operation(actor, side, &command),
                    Some(CommandResult::ReserveFormation(ReserveFormationResult::Updated(f))) if f == formation
                );
                if applied && let Some(r) = self.reserve_formation(formation) {
                    changed.extend(&r.participants);
                }
                applied
            }
            A::Suspend | A::Resume => plan.is_some_and(|p| {
                let action = if d.action == A::Suspend {Execution::Pause} else {Execution::Resume};
                let command = GameCommand::SetOffensiveExecution {
                    issuing_faction: side, plan_id: p.id, action
                };
                let applied = matches!(
                    self.submit_operation(actor, side, &command),
                    Some(CommandResult::OffensivePlan(OffensiveResult::ExecutionChanged(pid))) if pid == p.id
                );
                if applied {
                    for pid in std::iter::once(p.id).chain(p.children.iter().map(|child| child.1)) {
                        if let Some(record) = self.offensive_plan(pid) {
                            changed.extend(record.execution.participants.iter().map(|p| p.unit_id));
                        }
                    }
                }
                applied
            }),
            A::Recover(stamp) => plan.is_some_and(|p| {
                if p.id != stamp.plan || self.offensive_plan(p.id).is_none_or(|record| record.owner != id) {
                    return false;
                }
                let command = GameCommand::RecoverOffensivePlan { issuing_faction: side, stamp };
                let applied = matches!(self.submit_operation(actor, side, &command),
                    Some(CommandResult::OffensiveRecovery(crate::OffensiveRecoveryResult::Applied(pid))) if pid == p.id);
                if applied {
                    changed.extend(self.offensive_execution_affected_units(p.id));
                }
                applied
            }),
            _ => false,
        };
        self.record_intelligence_submission(accepted);
        if !accepted {
            d.outcome = Outcome::Rejected;
            d.reason = if valid { R::Refused } else { R::Stale };
            if let Some(c) = self.intelligence.controllers.get_mut(&id) {
                c.retry = now.saturating_add(utility::BACKOFF);
                c.rejected = Some(RejectedProposal::new(&d.assessment, d.action, d.request));
            }
            if let Some(n) = d.request {
                self.review_report(n, RequestStatus::Blocked, d.reason);
            }
            return ResultCode::Rejected(d.reason);
        }
        let pause = if d.action == A::Suspend {
            plan.and_then(|p| {
                Some(Pause {
                    id: p.id,
                    revision: self.offensive_plan(p.id)?.revision,
                    source: d.assessment.source,
                    membership: d.membership,
                    children: p
                        .children
                        .iter()
                        .filter_map(|&(f, child, _)| {
                            Some((f, child, self.offensive_plan(child)?.revision))
                        })
                        .collect(),
                })
            })
        } else {
            None
        };
        if matches!(d.action, A::CommitReserve(_))
            && let Some(n) = d.request
        {
            self.review_report(n, RequestStatus::Resolved, R::Committed);
        }
        d.outcome = if delegated {
            Outcome::Executed
        } else {
            Outcome::Accepted
        };
        if let Some(c) = self.intelligence.controllers.get_mut(&id) {
            if matches!(d.action, A::Suspend | A::Resume) {
                c.pause = pause;
            }
            if d.request.is_none() && matches!(d.action, A::CommitReserve(_) | A::Request(_)) {
                let a = &d.assessment;
                let mut response =
                    c.response
                        .filter(|s| s.applies(a))
                        .unwrap_or(ShortageResponse {
                            source: a.source,
                            superior: a.superior,
                            reported: false,
                            mobilised: false,
                            clear_since: None,
                        });
                response.mobilised |= matches!(d.action, A::CommitReserve(_));
                response.reported |= matches!(d.action, A::Request(_));
                response.clear_since = None;
                c.response = Some(response);
            }
            c.commitment = now.saturating_add(utility::COMMITMENT);
            c.rejected = None;
            c.accepted = Some(AcceptedAction {
                id: d.id,
                tick: now,
                action: d.action,
                reason: d.reason,
                outcome: d.outcome,
                operation: plan.map(|p| p.id),
            });
        }
        ResultCode::Approved
    }

    fn submit_operation(
        &mut self,
        actor: Option<CountryId>,
        side: FactionId,
        command: &GameCommand,
    ) -> Option<CommandResult> {
        if let Some(country) = actor {
            self.apply_country_command(country, command).ok()
        } else {
            self.apply_faction_command(side, command).ok()
        }
    }

    pub(crate) fn validate_intelligence(&self) -> Result<(), String> {
        let i = &self.intelligence;
        let now = self.clock.elapsed().value();
        if i.version != utility::VERSION
            || i.serial == u64::MAX
            || i.due.len() != i.controllers.len()
            || i.controllers.len() > 65_536
            || i.manual
                .keys()
                .any(|&id| !self.commander_eligible(id) || i.controllers.contains_key(&id))
            || (i.enabled() && i.membership != self.operational_membership_revision)
            || !self.validate_requests()
        {
            return Err("invalid commander policy, reporting chain or schedule".into());
        }
        for (&id, c) in &i.controllers {
            if c.policy.mode == CommanderMode::Manual
                || !i.due.contains(&(c.next, id))
                || !self.actor_controls(c.country, c.faction, id)
                || c.country != self.command_formation_country(id)
                || c.next > now.saturating_add(65_536)
                || c.earliest > now.saturating_add(utility::MIN_REVIEW)
                || c.retry > now.saturating_add(utility::BACKOFF)
                || c.commitment > now.saturating_add(utility::COMMITMENT)
                || c.response
                    .is_some_and(|s| s.clear_since.is_some_and(|tick| tick > now))
                || c.decision.as_ref().is_some_and(|d| {
                    d.assessment.formation != id
                        || d.assessment.faction != c.faction
                        || d.id == 0
                        || d.id > i.serial
                        || d.tick > now
                        || d.candidates.is_empty()
                        || d.candidates.len() > 8
                        || d.membership > self.operational_membership_revision
                })
                || c.accepted.is_some_and(|a| {
                    a.tick > now
                        || a.id == 0
                        || a.id > i.serial
                        || !matches!(a.outcome, Outcome::Executed | Outcome::Accepted)
                })
                || c.pause.as_ref().is_some_and(|stamp| {
                    stamp.membership > self.operational_membership_revision
                        || stamp.children.len() > 65_536
                        || c.accepted.is_none()
                })
            {
                return Err(format!("invalid controller for formation {id}"));
            }
        }
        self.validate_intelligence_observations()
    }
}
