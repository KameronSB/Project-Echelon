//! Bounded formation execution through the existing destination/contact engine.
mod amendment;

use super::*;
use crate::{
    OffensiveExecution, OffensiveExecutionAction as Action, OffensiveExecutionPhase as Phase,
    OffensiveParticipant, OffensiveParticipantStatus as ParticipantStatus, OffensivePlan,
    OffensivePlanBlockReason, OffensivePlanCommandResult as Result, OffensivePlanId,
    OffensivePlanRejection as Rejection, OffensivePlanStatus,
};

/// An adjacent engineer's priority can move to a second adjacent stack.
/// Watch that two-step neighbourhood only around observed defenders. The
/// normal consumed-input comparison still decides whether planning is needed.
pub(super) fn preparation_changed_near(
    execution: &OffensiveExecution,
    changed: &[MicroHexCoord],
) -> bool {
    execution.last_inputs.as_ref().is_some_and(|inputs| {
        inputs.cells.iter().any(|observed| {
            observed.enemy.known_defenders > 0
                && changed.iter().any(|c| observed.cell.distance_to(*c) <= 2)
        })
    })
}

impl GameState {
    pub(crate) fn set_offensive_execution(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        action: Action,
    ) -> Result {
        let Some(plan) = self.offensive_plan(id).cloned() else {
            return Result::Rejected(Rejection::UnknownPlan);
        };
        if plan.faction != faction {
            return Result::Rejected(Rejection::WrongFaction);
        }
        let valid = matches!(
            (plan.execution.phase, action),
            (Phase::Planned, Action::Execute)
                | (Phase::Active, Action::Pause | Action::Cancel)
                | (Phase::Paused, Action::Resume | Action::Cancel)
        );
        if !valid {
            return Result::Rejected(Rejection::InvalidExecutionTransition);
        }
        let mut execution = plan.execution.clone();
        match action {
            Action::Execute | Action::Resume => {
                if self.offensive_plan_status(id) != Some(OffensivePlanStatus::Ready) {
                    return Result::Rejected(Rejection::SourceBlocked);
                }
                if action == Action::Execute {
                    execution.participants = self.allocate_offensive_participants(&plan);
                    if execution.participants.is_empty() {
                        return Result::Rejected(Rejection::NoParticipants);
                    }
                    if plan.source_component.is_none() {
                        let source_component = self
                            .committed_frontage_topology(plan.source)
                            .and_then(|t| t.primary);
                        if let Some(record) = self.offensive.records.get_mut(&id) {
                            record.source_component = source_component;
                        }
                    }
                }
                execution.last_inputs = None;
                execution.failed_contacts.clear();
                execution.breakthroughs.reactivate();
                execution.phase = Phase::Active;
                execution.suspended = None;
                for participant in &mut execution.participants {
                    if participant.status != ParticipantStatus::Removed {
                        if self
                            .offensive
                            .controllers
                            .get(&participant.unit_id)
                            .is_some_and(|owner| *owner != id)
                        {
                            participant.status = ParticipantStatus::Removed;
                            continue;
                        }
                        participant.decision = crate::OffensiveLocalDecision::default();
                        participant.status = ParticipantStatus::Waiting;
                        self.offensive.controllers.insert(participant.unit_id, id);
                        self.clear_owned_front_line_movement_plan(participant.unit_id, plan.source);
                        self.mark_assigned_front_line_pending(participant.unit_id);
                    }
                }
                let returning = execution
                    .participants
                    .iter()
                    .filter(|p| p.status != ParticipantStatus::Removed)
                    .map(|p| p.unit_id)
                    .collect::<Vec<_>>();
                for unit in returning {
                    self.prepare_offensive_rejoin(&plan, &mut execution, unit);
                }
                self.offensive.active.insert(id);
                self.offensive.pending_lifecycle.insert(id);
            }
            Action::Pause => {
                self.release_offensive_execution(id);
                execution
                    .breakthroughs
                    .release_all(crate::OffensiveExploitationHaltReason::Paused);
                execution.safety = Default::default();
                execution.local_tasks.active.clear();
                execution.local_tasks.rejoin_cells.clear();
                execution.local_tasks.revision = execution.local_tasks.revision.saturating_add(1);
                execution.phase = Phase::Paused;
                for participant in &mut execution.participants {
                    participant.decision.role = crate::OffensiveLocalRole::Hold;
                    participant.decision.reason = crate::OffensiveDecisionReason::AwaitingRevision;
                    if participant.status == ParticipantStatus::Advancing {
                        participant.status = ParticipantStatus::Waiting;
                    }
                }
            }
            Action::Cancel => {
                self.release_offensive_execution(id);
                execution = OffensiveExecution {
                    posture: execution.posture,
                    reserve_policy: execution.reserve_policy,
                    exploitation_policy: execution.exploitation_policy,
                    local_tasks: crate::OffensiveLocalTasks {
                        next_id: execution.local_tasks.next_id,
                        revision: execution.local_tasks.revision.saturating_add(1),
                        ..Default::default()
                    },
                    ..OffensiveExecution::default()
                };
            }
        }
        self.store_offensive_execution(id, execution);
        // Activation issues no orders until the next authoritative tick.
        Result::ExecutionChanged(id)
    }

    fn allocate_offensive_participants(&self, plan: &OffensivePlan) -> Vec<OffensiveParticipant> {
        self.allocate_offensive_roster(plan, None)
    }

    fn allocate_offensive_roster(
        &self,
        plan: &OffensivePlan,
        amendment: Option<&BTreeSet<UnitId>>,
    ) -> Vec<OffensiveParticipant> {
        let Some(line) = self.front_line_order(plan.source) else {
            return Vec::new();
        };
        let Some(preview) = self.offensive_plan_preview(plan.id) else {
            return Vec::new();
        };
        let scoped = self.tactical_advance_owner(plan.id).is_some();
        let scope = self.tactical_advance_positions(plan.id);
        if scoped && scope.is_none() {
            return Vec::new();
        }
        let in_scope = |cell: MicroHexCoord| {
            scope
                .as_ref()
                .is_none_or(|positions| positions.contains(&cell))
        };
        // Snapshot the whole eligible source roster, including rear surplus. A
        // physical primary assignment is not a prerequisite for an explicit mission.
        let mut assignments = line
            .deployment()
            .unit_ids()
            .iter()
            .filter(|id| amendment.is_none_or(|members| members.contains(id)))
            .filter(|id| {
                !scoped
                    || self
                        .point_objective_for_plan(plan.id)
                        .is_some_and(|objective| {
                            objective.participants.contains(id) && !objective.released.contains(id)
                        })
            })
            .filter_map(|id| {
                let unit = self.unit(*id)?;
                let assigned = line
                    .deployment()
                    .assignments()
                    .iter()
                    .find(|a| a.unit_id() == *id);
                let anchor = preview
                    .source_cells
                    .contains(&unit.position())
                    .then_some(unit.position())
                    .filter(|&cell| in_scope(cell))
                    .or_else(|| assigned.map(|a| a.target()).filter(|&cell| in_scope(cell)))
                    .or_else(|| {
                        let topology = self.committed_frontage_topology(plan.source)?;
                        let component =
                            topology.responsibilities.get(id).copied().or_else(|| {
                                (scoped
                                    && self.command.army_by_child_source.contains_key(&plan.source))
                                .then_some(topology.primary)
                                .flatten()
                            })?;
                        let component = topology.component(component)?;
                        preview
                            .source_cells
                            .iter()
                            .copied()
                            .filter(|&cell| {
                                in_scope(cell)
                                    && component.edges.iter().any(|e| e.friendly() == cell)
                            })
                            .min_by_key(|cell| (unit.position().distance_to(*cell), *cell))
                    })?;
                let index = preview
                    .source_cells
                    .iter()
                    .position(|cell| *cell == anchor)?;
                (unit.is_organised_combat_unit() && !self.offensive.controllers.contains_key(id))
                    .then_some((
                        index,
                        self.occupants_at(unit.position())
                            .iter()
                            .position(|other| other == id)
                            .unwrap_or(0) as u16,
                        *id,
                        anchor,
                        unit.position(),
                    ))
            })
            .collect::<Vec<_>>();
        if let Some(scope) = &plan.participant_scope {
            assignments = scope
                .iter()
                .filter_map(|(&id, &anchor)| {
                    let unit = self.unit(id)?;
                    let index = preview
                        .source_cells
                        .iter()
                        .position(|cell| *cell == anchor)?;
                    (unit.is_organised_combat_unit()
                        && self.front_line_assignment_by_unit.get(&id) == Some(&plan.source)
                        && !self.offensive.controllers.contains_key(&id))
                    .then_some((index, 0, id, anchor, unit.position()))
                })
                .collect();
        }
        assignments.sort_unstable();
        let mut objective = plan.objective_cells.clone();
        // Stroke direction is not a tactical left/right choice. Pair endpoints
        // by minimum integer displacement, retaining authored order on a tie.
        if let (Some(first), Some(last), Some(a), Some(b)) = (
            assignments.first(),
            assignments.last(),
            objective.first(),
            objective.last(),
        ) && first.3.distance_to(*b) + last.3.distance_to(*a)
            < first.3.distance_to(*a) + last.3.distance_to(*b)
        {
            objective.reverse();
        }
        let count = assignments.len();
        let mut participants = assignments
            .into_iter()
            .enumerate()
            .map(|(index, (_, _, unit_id, anchor, position))| {
                let start = index * objective.len() / count;
                let end = ((index + 1) * objective.len() / count)
                    .max(start + 1)
                    .min(objective.len());
                let objectives = if plan.participant_scope.is_some() {
                    objective.last().copied().into_iter().collect()
                } else {
                    objective[start..end].to_vec()
                };
                // Exact integer centre lines: no lateral detour or map-wide search.
                // The initial friendly deployment leg joins the source anchor.
                let mut lane = BTreeSet::new();
                if position.distance_to(anchor) < self.map.len() as u64 {
                    lane.extend(position.line_to(anchor));
                }
                for destination in &objectives {
                    // A complete centre line longer than the entire finite map
                    // cannot be traversable. Avoid enumerating huge sparse gaps.
                    if anchor.distance_to(*destination) < self.map.len() as u64 {
                        lane.extend(anchor.line_to(*destination));
                    }
                }
                OffensiveParticipant {
                    unit_id,
                    responsibility: line
                        .participating_formations()
                        .iter()
                        .copied()
                        .find(|formation| {
                            self.effective_operational_manoeuvre_battalion_ids(*formation)
                                .contains(&unit_id)
                        })
                        .unwrap_or(plan.owner),
                    source_anchor: anchor,
                    objectives,
                    lane,
                    status: ParticipantStatus::Waiting,
                    decision: crate::OffensiveLocalDecision::default(),
                }
            })
            .collect::<Vec<_>>();
        self.stage_tactical_point(plan, &mut participants);
        participants
    }

    pub(super) fn store_offensive_execution(
        &mut self,
        id: OffensivePlanId,
        execution: OffensiveExecution,
    ) {
        if let Some(source) = self
            .offensive_plan(id)
            .filter(|p| p.execution != execution)
            .map(|p| p.source)
        {
            self.dirty_command_source(source);
        }
        if let Some(plan) = self.offensive.records.get_mut(&id)
            && plan.execution != execution
        {
            plan.execution = execution;
            plan.revision = plan.revision.saturating_add(1);
            self.offensive.revision = self.offensive.revision.saturating_add(1);
        }
    }

    /// Release exactly this controller's orders and attacking combat participation.
    pub(crate) fn release_offensive_execution(&mut self, id: OffensivePlanId) {
        self.offensive_recovery.end_execution(id);
        self.progress.forget(id);
        self.offensive.active.remove(&id);
        self.offensive.pending_lifecycle.remove(&id);
        let units = self
            .offensive
            .controllers
            .iter()
            .filter_map(|(&unit, &owner)| (owner == id).then_some(unit))
            .collect::<Vec<_>>();
        for unit in units {
            self.release_offensive_participant(id, unit);
        }
    }

    pub(super) fn release_offensive_participant(&mut self, id: OffensivePlanId, unit_id: UnitId) {
        self.offensive_recovery.end_avoidance(id, unit_id);
        self.progress.forget(id);
        if self.offensive.controllers.get(&unit_id) == Some(&id) {
            self.offensive.controllers.remove(&unit_id);
        }
        self.offensive.pending.remove(&unit_id);
        let owned_intent = self
            .destination_intents
            .get(&unit_id)
            .is_some_and(|intent| {
                intent.source() == (DestinationIntentSource::OffensivePlan { plan_id: id })
            });
        if owned_intent {
            if let Some(DestinationIntentStatus::WaitingForCombat { combat_id, .. }) = self
                .destination_intents
                .get(&unit_id)
                .map(DestinationIntent::status)
            {
                self.withdraw_offensive_attacker(combat_id, unit_id);
            }
            self.cancel_destination_intent_only(
                unit_id,
                DestinationIntentCancellationReason::ExplicitStop,
            );
        }
        if self.orders.get(&unit_id).is_some_and(|order| {
            order.source() == (MovementPlanSource::OffensivePlan { plan_id: id })
        }) {
            self.clear_order_for_engagement(unit_id);
        }
        self.refresh_recovery_candidate(unit_id);
        self.mark_assigned_front_line_pending(unit_id);
        self.request_operational_reintegration(unit_id);
    }

    pub(super) fn withdraw_offensive_attacker(&mut self, combat_id: CombatId, unit_id: UnitId) {
        let Some(combat) = self
            .combats
            .get_mut(&combat_id)
            .filter(|combat| combat.status() == CombatStatus::Active)
        else {
            return;
        };
        let target = combat.target();
        let Some(participant) = combat.attackers_mut().iter_mut().find(|p| {
            p.unit_id() == unit_id
                && matches!(
                    p.state(),
                    ParticipantState::Active | ParticipantState::Reserve
                )
        }) else {
            return;
        };
        let origin = participant.origin();
        participant.set_state(ParticipantState::Withdrawn);
        combat.mark_changed();
        let empty = combat.active_attackers().next().is_none()
            && combat.reserve_attackers().next().is_none();
        self.engagements.remove(&unit_id);
        // Restore rebuilds recovery eligibility from the live engagements.
        // Keep a partial withdrawal equivalent even before the next tick.
        self.refresh_recovery_candidate(unit_id);
        self.combat_revision = self.combat_revision.saturating_add(1);
        if empty {
            self.finish_combat(combat_id, CombatCompletionReason::AttackersCancelled);
        } else {
            self.refresh_fire_support_for_combat(combat_id);
        }
        self.wake_offensives_at(&[origin, target]);
        debug_assert!(
            self.validate_combat_indexes().is_ok(),
            "{:?}",
            self.validate_combat_indexes()
        );
    }

    fn offensive_complete(&self, plan: &OffensivePlan) -> bool {
        if let Some(objective) = self.point_objective_for_plan(plan.id) {
            if self.cohesive_tactical_advance(plan) {
                return self.tactical_advance_complete(plan);
            }
            let observation = self.observe_objective_cell(plan.faction, objective.objective.target);
            return observation.is_held()
                && observation.eligible_holders.iter().any(|id| {
                    objective.participants.contains(id) && !objective.released.contains(id)
                });
        }
        plan.objective_cells.iter().all(|cell| {
            self.control_at(*cell) == Some(TerritorialControl::Controlled(plan.faction))
        })
    }

    /// Conservative stable set for command/tick presentation invalidation.
    /// Shared combat defenders may be released when the final attacker leaves.
    pub fn offensive_execution_affected_units(&self, id: OffensivePlanId) -> Vec<UnitId> {
        let Some(plan) = self.offensive_plan(id) else {
            return Vec::new();
        };
        let mut units = BTreeSet::new();
        for lane in self.execution_plans(plan) {
            units.extend(lane.execution.participants.iter().map(|p| p.unit_id));
            if lane.execution.phase == Phase::Planned
                && let Some(source) = self.front_line_order(lane.source)
            {
                units.extend(source.deployment().unit_ids().iter().copied());
            }
        }
        let combats = units
            .iter()
            .filter_map(|unit| self.engagement_for_unit(*unit))
            .collect::<BTreeSet<_>>();
        for id in combats {
            if let Some(combat) = self.combat(id) {
                units.extend(combat.participants().map(CombatParticipant::unit_id));
            }
        }
        units.into_iter().collect()
    }

    pub(super) fn suspend_blocked_offensives(&mut self) -> Vec<UnitId> {
        let ids = std::mem::take(&mut self.offensive.pending_lifecycle);
        let mut changed = Vec::new();
        for id in ids {
            let Some(plan) = self.offensive_plan(id).cloned() else {
                continue;
            };
            let complete = self.offensive_complete(&plan);
            let status = self.offensive_plan_status(id);
            // Pending projection suppresses new contact in the intent processor;
            // reconciliation at the next tick determines whether to suspend.
            let reason = match status {
                Some(OffensivePlanStatus::Blocked(
                    OffensivePlanBlockReason::SourcePendingProjection,
                )) => None,
                Some(OffensivePlanStatus::Blocked(reason)) => Some(reason),
                _ => None,
            };
            if complete || reason.is_some() {
                if complete {
                    self.finish_point_objective_capture(id);
                }
                changed.extend(self.offensive_execution_affected_units(id));
                self.release_offensive_execution(id);
                let mut execution = plan.execution;
                execution.safety = Default::default();
                execution.local_tasks.active.clear();
                execution.local_tasks.rejoin_cells.clear();
                execution.local_tasks.revision = execution.local_tasks.revision.saturating_add(1);
                execution.phase = if complete {
                    Phase::Completed
                } else {
                    Phase::Paused
                };
                execution.suspended = if complete { None } else { reason };
                execution.breakthroughs.release_all(if complete {
                    crate::OffensiveExploitationHaltReason::Completed
                } else {
                    crate::OffensiveExploitationHaltReason::SourceUnresolved
                });
                if complete {
                    execution.reserves.selected.clear();
                    execution.reserves.staging.clear();
                    execution.reserves.target = 0;
                    execution.reserves.last_inputs = None;
                }
                for participant in &mut execution.participants {
                    participant.decision.role = crate::OffensiveLocalRole::Hold;
                    participant.decision.reason = if complete {
                        crate::OffensiveDecisionReason::ObjectiveSatisfied
                    } else {
                        crate::OffensiveDecisionReason::SourceUnresolved
                    };
                    if complete && participant.status != ParticipantStatus::Removed {
                        participant.status = ParticipantStatus::Satisfied;
                    } else if participant.status == ParticipantStatus::Advancing {
                        participant.status = ParticipantStatus::Waiting;
                    }
                }
                self.store_offensive_execution(id, execution);
            }
        }
        changed
    }

    pub(super) fn process_offensive_executions(&mut self) -> Vec<UnitId> {
        let mut changed = self.suspend_blocked_offensives();
        let pending = std::mem::take(&mut self.offensive.pending);
        let ids = pending
            .iter()
            .filter_map(|unit| self.offensive.controllers.get(unit).copied())
            .collect::<BTreeSet<_>>();
        for id in ids {
            let Some(plan) = self.offensive_plan(id) else {
                continue;
            };
            if self.offensive_plan_status(id) != Some(OffensivePlanStatus::Ready) {
                continue;
            }
            self.record_work(crate::WorkMetric::OffensivePlansReconsidered, 1);
            let lanes = Self::offensive_lane_cells(&plan.execution);
            let inputs = self.observe_offensive_inputs(plan, &plan.execution, &lanes);
            if plan.execution.last_inputs.as_ref() == Some(&inputs) {
                self.record_work(crate::WorkMetric::OffensiveInputsUnchanged, 1);
                continue;
            }
            if let Some(previous) = &plan.execution.last_inputs {
                if previous
                    .cells
                    .iter()
                    .zip(&inputs.cells)
                    .any(|(before, after)| {
                        before.combat != after.combat || before.enemy != after.enemy
                    })
                {
                    self.record_work(crate::WorkMetric::OffensiveCombatRevisions, 1);
                }
                if previous
                    .units
                    .iter()
                    .zip(&inputs.units)
                    .any(|(before, after)| {
                        before.ready != after.ready || before.organised != after.organised
                    })
                    || previous
                        .cells
                        .iter()
                        .zip(&inputs.cells)
                        .any(|(before, after)| before.organised_friends != after.organised_friends)
                {
                    self.record_work(crate::WorkMetric::OffensiveReadinessRevisions, 1);
                }
            }
            let affected = self.offensive_execution_affected_units(id);
            let plan = plan.clone();
            let mut execution = plan.execution.clone();
            self.coordinate_offensive(&plan, &mut execution, &inputs);
            // Remember post-commit inputs so self-generated wakeups do not churn.
            debug_assert_eq!(lanes, Self::offensive_lane_cells(&execution));
            let committed_inputs = self.observe_offensive_inputs(&plan, &execution, &lanes);
            let mut reserve_selection_invalidated = false;
            if execution.reserve_policy != crate::OffensiveReservePolicy::None
                || !execution.reserves.selected.is_empty()
            {
                let reserve_inputs =
                    self.operational_reserve_inputs(&plan, &execution, &committed_inputs);
                reserve_selection_invalidated = execution
                    .reserves
                    .last_inputs
                    .as_ref()
                    .is_some_and(|before| {
                        before
                            .candidates
                            .iter()
                            .zip(&reserve_inputs.candidates)
                            .any(|(a, b)| a.eligible != b.eligible)
                    });
                reserve_selection_invalidated |=
                    reserve_inputs.candidates.iter().any(|candidate| {
                        execution.reserves.selected.contains(&candidate.unit)
                            && (!candidate.eligible
                                || (!candidate.committed && !candidate.selectable))
                    });
                if reserve_selection_invalidated {
                    // A new failure or released commitment can invalidate the pool
                    // during coordination. Selection has not consumed that change.
                    self.offensive
                        .pending
                        .extend(execution.participants.iter().map(|p| p.unit_id));
                } else {
                    execution.reserves.last_inputs = Some(reserve_inputs);
                }
            }
            // Safety consumed the pre-command physical coverage. A movement or
            // release can alter a minimum window during this pass; do not label
            // that unconsumed threshold as already planned.
            let coverage_changed = inputs.coverage != committed_inputs.coverage;
            if coverage_changed {
                self.offensive
                    .pending
                    .extend(execution.participants.iter().map(|p| p.unit_id));
            }
            execution.last_inputs =
                (!reserve_selection_invalidated && !coverage_changed).then_some(committed_inputs);
            changed.extend(affected);
            changed.extend(execution.participants.iter().map(|p| p.unit_id));
            self.store_offensive_execution(id, execution);
            changed.extend(self.offensive_execution_affected_units(id));
        }
        changed
    }

    pub(super) fn wake_offensives_at(&mut self, coordinates: &[MicroHexCoord]) {
        self.note_strength_cells(coordinates);
        self.wake_reserves_at(coordinates);
        self.wake_defensive_at(coordinates);
        for id in &self.offensive.active {
            if let Some(plan) = self.offensive.records.get(id) {
                let operational_cells = plan.execution.breakthroughs.watched_cells();
                if coordinates
                    .iter()
                    .any(|cell| operational_cells.contains(cell))
                    || (self.has_specialists()
                        && preparation_changed_near(&plan.execution, coordinates))
                    || self.reserve_staging_wakes_at(plan, coordinates)
                    || self.enemy_handling_wakes_at(&plan.execution, coordinates)
                    || plan.execution.safety.holds.keys().any(|unit| {
                        self.orders.get(unit).is_some_and(|o| {
                            coordinates
                                .iter()
                                .any(|cell| o.remaining_path().contains(cell))
                        })
                    })
                    || coordinates.iter().any(|cell| {
                        self.committed_frontage_topology(plan.source)
                            .is_some_and(|t| {
                                t.components.iter().any(|c| {
                                    c.edges.iter().any(|edge| {
                                        edge.friendly().distance_to(*cell)
                                            <= u64::from(
                                                crate::DefensivePosture::default()
                                                    .rules()
                                                    .response_radius,
                                            )
                                    })
                                })
                            })
                    })
                {
                    self.offensive
                        .pending
                        .extend(plan.execution.participants.iter().map(|p| p.unit_id));
                }
                if coordinates
                    .iter()
                    .any(|cell| plan.objective_cells.contains(cell))
                {
                    self.offensive.pending_lifecycle.insert(*id);
                }
                for participant in &plan.execution.participants {
                    if participant.status != ParticipantStatus::Removed
                        && coordinates.iter().any(|cell| {
                            participant
                                .lane
                                .iter()
                                .any(|lane| lane.distance_to(*cell) <= 1)
                        })
                    {
                        self.offensive.pending.insert(participant.unit_id);
                    }
                }
            }
        }
    }

    pub(super) fn wake_offensive_source(&mut self, source: FrontLineOrderId) {
        if let Some(plan) = self
            .offensive_plan_for_source(source)
            .filter(|plan| plan.execution.phase == Phase::Active)
        {
            let ids = plan
                .execution
                .participants
                .iter()
                .filter(|p| p.status != ParticipantStatus::Removed)
                .map(|p| p.unit_id)
                .collect::<Vec<_>>();
            let id = plan.id;
            self.offensive.pending.extend(ids);
            self.offensive.pending_lifecycle.insert(id);
        }
    }
}
