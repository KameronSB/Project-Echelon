use super::*;
use crate::{OffensivePosture, OffensiveReservePolicy, OpponentAction as A, OpponentPhase as P};
use observation::coordination;

const MIN_LIVE_COMMITMENT: u64 = 32;

impl Opponent {
    pub(super) fn prepare(&mut self, game: &mut GameState, now: u64) -> Option<A> {
        let issuing_faction = self.faction;
        let source = self.source?;
        let doctrine = game.opponent_force_posture();
        if game
            .army_frontage_audit(source)
            .is_none_or(|a| a.status != crate::ArmyFrontageStatus::Complete)
        {
            if doctrine.is_some() {
                return Some(self.postpone_offensive(now, Reason::Topology));
            }
            self.assessment = Some(Reason::Topology);
            self.next_review = now + RETRY;
            return Some(A::Contain);
        }
        if self.version >= VERSION
            && self.plan.is_some()
            && let Err(reason) = coordination::check_wings(game, self)
        {
            if doctrine.is_some() {
                return Some(self.postpone_offensive(now, reason));
            }
            self.assessment = Some(reason);
            self.next_review = now + RETRY;
            return Some(if reason == Reason::NoEligibleAttackers {
                self.threatened = true;
                A::Secure
            } else {
                A::Contain
            });
        }
        if self.phase == P::Select {
            if doctrine.is_none() && self.threatened && !self.reinforced {
                let before = self.submissions;
                let result = self.support(game);
                if self.submissions != before {
                    self.next_review = now + REVIEW;
                    return result;
                }
            }
            let proposal = if self.version >= VERSION && self.plan.is_some() {
                match coordination::next_objective(game, self) {
                    Ok(cells) => Some(cells),
                    Err(Reason::UnsupportedObjective) => None,
                    Err(reason) => {
                        self.next_review = now + RETRY;
                        self.assessment = Some(reason);
                        return Some(A::Rest);
                    }
                }
            } else {
                observation::objective(game, issuing_faction, source, self.attempts)
            };
            let Some(objective_cells) = proposal else {
                self.assessment = Some(Reason::UnsupportedObjective);
                if doctrine.is_some() {
                    return Some(self.postpone_offensive(now, Reason::UnsupportedObjective));
                }
                return None;
            };
            if let Some(posture) = doctrine {
                if let Err(reason) =
                    self.operation_doctrine(game, posture, &objective_cells, false, false)
                {
                    return Some(self.postpone_offensive(now, reason));
                }
                if now < self.recover_until {
                    self.next_review = self.recover_until;
                    return Some(A::Rest);
                }
            }
            if objective_cells == self.objective {
                return None;
            }
            let (action, command) = if let Some(plan_id) = self.plan {
                if game.offensive_plan(plan_id)?.execution.phase != Phase::Completed {
                    self.assessment = Some(Reason::Protected);
                    return None;
                }
                (
                    A::Revise,
                    GameCommand::EditOffensivePlan {
                        issuing_faction,
                        plan_id,
                        objective_cells,
                    },
                )
            } else {
                (
                    A::Author,
                    GameCommand::CreateOffensivePlan {
                        issuing_faction,
                        source,
                        objective_cells,
                    },
                )
            };
            let CommandResult::OffensivePlan(PlanResult::Created(id) | PlanResult::Edited(id)) =
                self.submit(game, action, command)?
            else {
                self.assessment = Some(Reason::UnsupportedObjective);
                return None;
            };
            self.plan = Some(id);
            self.objective
                .clone_from(&game.offensive_plan(id)?.objective_cells);
            self.phase = P::Prepare;
            self.assessment = Some(Reason::Planned);
            return Some(action);
        }
        let plan_id = self.plan?;
        let plan = game.offensive_plan(plan_id)?;
        if plan.execution.phase != Phase::Planned
            || plan.source != source
            || plan.objective_cells != self.objective
        {
            self.assessment = Some(Reason::Protected);
            return None;
        }
        match self.phase {
            P::Prepare => {
                let posture_action = if self.version >= VERSION
                    && let Some(lead) = game.opponent_lead_corps()
                {
                    if self.corps.first() == Some(&lead) {
                        A::LeadFirst
                    } else {
                        A::LeadSecond
                    }
                } else {
                    A::Posture
                };
                let CommandResult::OffensivePlan(PlanResult::PostureChanged(_)) = self.submit(
                    game,
                    posture_action,
                    GameCommand::SetOffensivePosture {
                        issuing_faction,
                        plan_id,
                        posture: doctrine.map_or(
                            OffensivePosture::Aggressive,
                            ForcePosture::execution_posture,
                        ),
                    },
                )?
                else {
                    return None;
                };
                self.phase = P::Allocate;
                Some(posture_action)
            }
            P::Allocate => {
                let CommandResult::OffensivePlan(PlanResult::PolicyChanged(_)) = self.submit(
                    game,
                    A::Allocate,
                    GameCommand::SetOffensiveReservePolicy {
                        issuing_faction,
                        plan_id,
                        policy: OffensiveReservePolicy::Percent10,
                    },
                )?
                else {
                    return None;
                };
                self.phase = P::Execute;
                Some(A::Allocate)
            }
            P::Execute => {
                if let Some(posture) = doctrine {
                    if let Err(reason) =
                        self.operation_doctrine(game, posture, &self.objective, true, false)
                    {
                        return Some(self.postpone_offensive(now, reason));
                    }
                    if now < self.recover_until {
                        self.next_review = self.recover_until;
                        return Some(A::Rest);
                    }
                }
                let army = game.operational_summary(self.army?)?;
                if army.power == 0 || army.ready_power * 2 < army.power {
                    self.next_review = now + RETRY;
                    self.assessment = Some(Reason::Recovering);
                    return Some(A::Rest);
                }
                self.execute(game, A::Launch, Execution::Execute)?;
                self.phase = P::Monitor;
                self.progress = None;
                if doctrine.is_some() {
                    self.recover_until = now.saturating_add(MIN_LIVE_COMMITMENT);
                }
                self.next_review = now + REVIEW;
                Some(A::Launch)
            }
            _ => None,
        }
    }

    fn execute(&mut self, game: &mut GameState, action: A, execution: Execution) -> Option<()> {
        let command = GameCommand::SetOffensiveExecution {
            issuing_faction: self.faction,
            plan_id: self.plan?,
            action: execution,
        };
        matches!(
            self.submit(game, action, command)?,
            CommandResult::OffensivePlan(PlanResult::ExecutionChanged(_))
        )
        .then_some(())
    }

    fn observe(&mut self, facts: &OperationalProgress, now: u64) {
        let progress = (facts.held, facts.distance, facts.generation);
        if self.progress != Some(progress)
            || facts.engaged > 0
            || facts.moving > 0
            || facts.recovering > 0
            || facts.pending > 0
        {
            self.quiet_since = now;
        }
        self.progress = Some(progress);
        self.assessment = Some(
            if facts.reason == Reason::Waiting && now.saturating_sub(self.quiet_since) >= 48 {
                Reason::Stalled
            } else {
                facts.reason
            },
        );
    }

    pub(super) fn monitor(&mut self, game: &mut GameState, now: u64) -> Option<A> {
        self.next_review = now + REVIEW;
        let doctrine = game.opponent_force_posture();
        let id = self.plan?;
        let plan = game.offensive_plan(id)?;
        // A secured wing retains its own completed snapshot. Its stocks
        // and ready units cannot mask exhaustion of the sole live Corps.
        let mut facts = if self.version >= VERSION
            && let Some(lead) = game.opponent_lead_corps()
        {
            game.operational_facts(
                *game
                    .army_delegation(plan.source)?
                    .child_objectives
                    .get(&lead)?,
            )?
        } else {
            game.operational_facts(id)?
        };
        // Wakeups compare this marker to the Army generation, never to a
        // Corps' independently numbered generation.
        facts.generation = game
            .committed_frontage_topology(plan.source)
            .map(|t| t.generation);
        self.observe(&facts, now);
        if plan.owner != self.army?
            || plan.source != self.source?
            || plan.objective_cells != self.objective
            || game
                .army_delegation(plan.source)
                .is_none_or(|d| d.offensive != Some(id) || !d.overrides.is_empty())
        {
            self.assessment = Some(Reason::Protected);
            return None;
        }
        let live_review =
            self.suspended.is_none() && plan.execution.phase == Phase::Active && facts.engaged == 0;
        let retention_blocker = doctrine.filter(|_| live_review).and_then(|posture| {
            self.operation_doctrine(game, posture, &self.objective, true, true)
                .err()
        });
        if self.version >= ADAPTIVE_VERSION
            && self.suspended.is_none()
            && (doctrine.is_none() || (live_review && retention_blocker.is_none()))
            && let Some(attempt) = self.adapt_operation(game, now, id, &facts)
        {
            return attempt;
        }
        if self.version >= VERSION
            && doctrine.is_none()
            && self.suspended.is_none()
            && !self.reinforced
            && coordination::breakthrough(game, self)
        {
            self.threatened = true;
            let previous = self.submissions;
            let result = self.support(game);
            if self.submissions != previous {
                return result;
            }
        }
        let plan = game.offensive_plan(id)?;
        if self.version >= VERSION
            && plan.execution.phase == Phase::Completed
            && (facts.failed_contacts > 0 || facts.failed > 0)
        {
            self.assessment = Some(Reason::FailedContacts);
            self.phase = P::Contain;
            self.next_review = now + RETRY;
            return Some(A::Contain);
        }
        if self.version >= VERSION
            && plan.execution.phase == Phase::Completed
            && facts.held < facts.objectives
        {
            self.threatened = true;
            self.phase = P::Contain;
            self.next_review = now + RETRY;
            return Some(A::Secure);
        }
        if plan.execution.phase == Phase::Completed
            && facts.held == facts.objectives
            && facts.failed_contacts == 0
            && facts.failed == 0
            && facts.engaged == 0
        {
            // Give local defence a full recovery window before considering a
            // new objective. Recheck actual control at the end of the window.
            if self.phase != P::Recover {
                self.phase = P::Recover;
                self.recover_until = now + RETRY;
                self.next_review = self.recover_until;
                return Some(A::Rest);
            }
            if now >= self.recover_until
                && facts.ready * 2 >= facts.participants
                && facts.stock * 2 >= facts.capacity
            {
                self.phase = P::Select;
                return self.prepare(game, now);
            }
            return Some(A::Rest);
        }
        if facts.engaged > 0 {
            self.phase = P::Monitor;
            return Some(A::Assess);
        }
        let moving = facts.moving > 0 || facts.pending > 0;
        let actionable_shortage = retention_blocker.filter(|reason| {
            now >= self.recover_until
                && match reason {
                    Reason::Topology | Reason::SplitFront => false,
                    Reason::Recovering | Reason::Supply => true,
                    Reason::Protected if moving => self.corps.iter().any(|&corps| {
                        game.operational_summary(corps)
                            .is_some_and(|s| s.critical_gaps > 0)
                    }),
                    _ => !moving,
                }
        });
        let depleted = facts.participants > 0
            && (facts.ready * 3 < facts.participants
                || (facts.capacity > 0 && facts.stock * 100 < facts.capacity * 30)
                || actionable_shortage.is_some());
        if self.suspended.is_some() {
            let check = game.command_offensive(plan.owner, plan);
            self.phase = P::Recover;
            if plan.execution.phase != Phase::Paused
                || !check.safe
                || self.suspended.as_ref() != Some(&(check.revision, check.children))
            {
                self.assessment = Some(Reason::Protected);
                return Some(A::Rest);
            }
            if now < self.recover_until
                || facts.ready * 3 < facts.participants * 2
                || facts.stock * 2 < facts.capacity
            {
                return Some(A::Rest);
            }
            if let Some(posture) = doctrine
                && let Err(reason) =
                    self.operation_doctrine(game, posture, &self.objective, true, false)
            {
                return Some(self.postpone_offensive(now, reason));
            }
            self.execute(game, A::Resume, Execution::Resume)?;
            self.suspended = None;
            self.phase = P::Monitor;
            if doctrine.is_some() {
                self.recover_until = now.saturating_add(MIN_LIVE_COMMITMENT);
            }
            return Some(A::Resume);
        }
        if depleted || facts.reason == Reason::Recovering {
            self.phase = P::Recover;
            if let Some(reason) = actionable_shortage {
                self.assessment = Some(reason);
            }
            // Local reorganisation has its own retained hysteresis. Only
            // suspend a wholly safe active operation with no breach to reset.
            if depleted
                && facts.breaches == 0
                && plan.execution.phase == Phase::Active
                && game.command_offensive(plan.owner, plan).safe
            {
                self.execute(game, A::Suspend, Execution::Pause)?;
                let paused = game.offensive_plan(id)?;
                let check = game.command_offensive(paused.owner, paused);
                self.suspended = Some((check.revision, check.children));
                self.recover_until = now + 48;
                return Some(A::Suspend);
            }
            return Some(A::Rest);
        }
        let blocked = matches!(
            self.assessment,
            Some(
                Reason::FailedContacts
                    | Reason::SplitFront
                    | Reason::ExploitationLimit
                    | Reason::Stalled
                    | Reason::UnsupportedObjective
                    | Reason::NoEligibleAttackers
                    | Reason::StrongerDefence
                    | Reason::Paused
                    | Reason::Topology
            )
        );
        if (blocked || self.threatened)
            && doctrine.is_none()
            && !self.reinforced
            && !matches!(facts.reason, Reason::Topology | Reason::SplitFront)
        {
            let submissions = self.submissions;
            let result = self.support(game);
            if self.submissions != submissions {
                return result;
            }
        }
        if blocked {
            self.phase = P::Contain;
            self.next_review = now + RETRY;
            return Some(A::Contain);
        }
        self.phase = P::Monitor;
        Some(A::Assess)
    }

    /// A due V3 review can submit one local amendment or independent mission.
    /// The outer option records whether its submission slot was used.
    fn adapt_operation(
        &mut self,
        game: &mut GameState,
        now: u64,
        plan: OffensivePlanId,
        facts: &OperationalProgress,
    ) -> Option<Option<A>> {
        if self.version < DOCTRINE_VERSION
            && self.last_command.as_ref().is_some_and(|last| {
                matches!(last.action, A::AssignContainment | A::RecoverApproach)
                    && now.saturating_sub(last.tick) < RETRY
            })
        {
            return None;
        }
        if self.version < DOCTRINE_VERSION
            && let Some(preview) = self.independent_containment(game)
        {
            return Some(self.assign_containment(game, now, preview));
        }
        if facts.engaged > 0
            || facts.moving > 0
            || facts.pending > 0
            || facts.held == facts.objectives
            || matches!(
                facts.reason,
                Reason::Supply | Reason::Protected | Reason::Topology | Reason::SplitFront
            )
            || (facts.failed_contacts == 0 && facts.capacity_blocks == 0)
        {
            return None;
        }
        let stamp = game.offensive_recovery_preview(plan)?.recommended?;
        let result = self.submit(
            game,
            A::RecoverApproach,
            GameCommand::RecoverOffensivePlan {
                issuing_faction: self.faction,
                stamp,
            },
        );
        self.next_review = now.saturating_add(RETRY);
        Some(
            matches!(
                result,
                Some(CommandResult::OffensiveRecovery(
                    crate::OffensiveRecoveryResult::Applied(_)
                ))
            )
            .then_some(A::RecoverApproach),
        )
    }

    /// This spends the ordinary submission slot before considering an attack.
    /// A critical gap can use the existing eligible Corps reserve even while
    /// national offensive admission is blocked or no objective exists yet.
    pub(super) fn critical_relief(&mut self, game: &mut GameState, now: u64) -> Option<Option<A>> {
        self.source?;
        if let Some(pause) = &self.suspended {
            let plan = game.offensive_plan(self.plan?)?;
            let current = game.command_offensive(plan.owner, plan);
            if plan.execution.phase != Phase::Paused
                || pause != &(current.revision, current.children)
            {
                return None;
            }
        }
        if !self.reinforced && coordination::critical_relief(game, self) {
            let before = self.submissions;
            let result = self.support(game);
            if self.submissions != before {
                self.threatened = true;
                self.next_review = now.saturating_add(RETRY);
                return Some(result);
            }
        }
        let preview = self.independent_containment(game)?;
        Some(self.assign_containment(game, now, preview))
    }

    fn assign_containment(
        &mut self,
        game: &mut GameState,
        now: u64,
        preview: crate::FrontageMissionPreview,
    ) -> Option<A> {
        let result = self.submit(
            game,
            A::AssignContainment,
            GameCommand::AssignFrontageMission {
                issuing_faction: self.faction,
                preview: Box::new(preview),
            },
        );
        self.next_review = now.saturating_add(RETRY);
        matches!(
            result,
            Some(CommandResult::FrontageMission(
                crate::FrontageMissionResult::Assigned(_)
            ))
        )
        .then_some(A::AssignContainment)
    }

    fn independent_containment(&self, game: &GameState) -> Option<crate::FrontageMissionPreview> {
        use crate::FrontageMissionStatus as Status;
        use crate::{FrontageMissionKind as Kind, FrontageMissionRequest};
        let source = self.source?;
        let topology = game.committed_frontage_topology(source)?;
        if topology.unresolved.is_some() {
            return None;
        }
        for component in topology
            .components
            .iter()
            .filter(|c| Some(c.id) != topology.primary)
            .take(4)
        {
            if game.frontage_missions().any(|m| {
                m.request.source == source
                    && m.request.component == component.id
                    && matches!(m.status, Status::Active | Status::Suspended)
            }) {
                continue;
            }
            for owner in game
                .independent_commands(self.country)
                .iter()
                .filter(|row| {
                    row.battalions > 0
                        && Some(row.formation) != self.army
                        && Some(row.formation) != self.reserve
                })
                .map(|row| row.formation)
                .take(4)
            {
                let request = FrontageMissionRequest {
                    source,
                    component: component.id,
                    generation: topology.generation,
                    owner,
                    kind: Kind::Contain,
                };
                if let Ok(preview) = game.preview_frontage_mission(request) {
                    return Some(preview);
                }
            }
        }
        None
    }
}
