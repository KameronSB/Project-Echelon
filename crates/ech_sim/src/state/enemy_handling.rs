//! Bounded geometric local tasks under an existing offensive controller.
//! No topology, logistical state or authored objective is changed here.
use super::defensive::local_cells;
use super::*;
use crate::{
    EnemyHandlingRules, OffensiveEnemyHandling as Policy, OffensiveEnemyHandlingSummary,
    OffensiveExecution, OffensiveLocalDecision, OffensiveLocalRole, OffensiveLocalTask,
    OffensiveLocalTaskId, OffensiveLocalTaskKind as Kind, OffensiveParticipantStatus,
    OffensivePlan, OffensivePlanCommandResult, OffensivePlanId, OffensivePlanRejection,
};

impl GameState {
    pub(crate) fn set_offensive_enemy_handling(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        policy: Policy,
    ) -> OffensivePlanCommandResult {
        let Some(plan) = self.offensive_plan(id) else {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::UnknownPlan);
        };
        if plan.faction != faction {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::WrongFaction);
        }
        if plan.enemy_handling != policy {
            let source = plan.source;
            if let Some(plan) = self.offensive.records.get_mut(&id) {
                plan.enemy_handling = policy;
                plan.execution.last_inputs = None;
                plan.revision = plan.revision.saturating_add(1);
                self.offensive.revision = self.offensive.revision.saturating_add(1);
            }
            self.wake_offensive_source(source);
        }
        OffensivePlanCommandResult::PolicyChanged(id)
    }

    /// Passive retained-state presentation. No discovery, estimates or routes.
    pub fn offensive_enemy_handling_summary(
        &self,
        id: OffensivePlanId,
    ) -> Option<OffensiveEnemyHandlingSummary> {
        let plan = self.offensive_plan(id)?;
        let tasks = &plan.execution.local_tasks.active;
        let units = tasks
            .values()
            .flat_map(|task| task.participants.iter().copied())
            .collect::<BTreeSet<_>>();
        Some(OffensiveEnemyHandlingSummary {
            containment_tasks: tasks
                .values()
                .filter(|task| task.kind == Kind::Contain)
                .count(),
            reduction_tasks: tasks
                .values()
                .filter(|task| task.kind == Kind::Reduce)
                .count(),
            task_participants: units.len(),
            main_participants: plan
                .execution
                .participants
                .iter()
                .filter(|p| {
                    plan.execution.phase == crate::OffensiveExecutionPhase::Active
                        && self.offensive.controllers.get(&p.unit_id) == Some(&id)
                        && !self.has_offensive_manual_override(id, p.unit_id)
                        && !plan.execution.reserves.selected.contains(&p.unit_id)
                        && !units.contains(&p.unit_id)
                        && !matches!(
                            p.status,
                            OffensiveParticipantStatus::Removed
                                | OffensiveParticipantStatus::ManualOverride
                                | OffensiveParticipantStatus::Failed
                                | OffensiveParticipantStatus::Satisfied
                        )
                })
                .count(),
        })
    }

    /// Exact notification predicate for the same bounded observation domain.
    /// Avoid constructing a radius-three set for every individual unit movement.
    pub(super) fn enemy_handling_wakes_at(
        &self,
        execution: &OffensiveExecution,
        coordinates: &[MicroHexCoord],
    ) -> bool {
        let radius = u64::from(EnemyHandlingRules::default().discovery_radius + 1);
        coordinates.iter().any(|cell| {
            self.map.get(*cell).is_some()
                && (execution
                    .participants
                    .iter()
                    .filter(|p| p.status != OffensiveParticipantStatus::Removed)
                    .filter_map(|p| self.unit(p.unit_id))
                    .any(|unit| unit.position().distance_to(*cell) <= radius)
                    || execution.local_tasks.active.values().any(|task| {
                        task.cells
                            .iter()
                            .any(|target| target.distance_to(*cell) <= 1)
                    })
                    || execution
                        .local_tasks
                        .rejoin_cells
                        .values()
                        .any(|bridge| bridge.iter().any(|target| target.distance_to(*cell) <= 1)))
        })
    }

    pub(super) fn enemy_handling_watched_cells(
        &self,
        execution: &OffensiveExecution,
    ) -> BTreeSet<MicroHexCoord> {
        let radius = EnemyHandlingRules::default().discovery_radius + 1;
        execution
            .participants
            .iter()
            .filter(|p| p.status != OffensiveParticipantStatus::Removed)
            .filter_map(|p| self.unit(p.unit_id))
            .flat_map(|unit| local_cells(unit.position(), radius))
            .chain(execution.local_tasks.active.values().flat_map(|task| {
                task.cells
                    .iter()
                    .copied()
                    .flat_map(|cell| local_cells(cell, 1))
            }))
            .chain(
                execution
                    .local_tasks
                    .rejoin_cells
                    .values()
                    .flat_map(|cells| cells.iter().copied().flat_map(|cell| local_cells(cell, 1))),
            )
            .filter(|cell| self.map.get(*cell).is_some())
            .collect()
    }

    pub(super) fn separated_enemy_groups(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
    ) -> Vec<BTreeSet<MicroHexCoord>> {
        let rules = EnemyHandlingRules::default();
        let locality = execution
            .participants
            .iter()
            .filter(|p| p.status != OffensiveParticipantStatus::Removed)
            .filter_map(|p| self.unit(p.unit_id))
            .flat_map(|unit| local_cells(unit.position(), rules.discovery_radius))
            .filter(|cell| self.map.get(*cell).is_some())
            .collect::<BTreeSet<_>>();
        let hostile = |cell| {
            self.control_at(cell).is_some_and(|control| {
                matches!(control,
                TerritorialControl::Controlled(faction) if faction != plan.faction)
            }) || self.occupants_at(cell).iter().any(|id| {
                self.unit(*id)
                    .is_some_and(|unit| unit.faction() != plan.faction)
            })
        };
        let mut visited = BTreeSet::new();
        let mut groups = Vec::new();
        for seed in &locality {
            if visited.contains(seed) || !hostile(*seed) {
                continue;
            }
            let mut group = BTreeSet::new();
            let mut pending = BTreeSet::from([*seed]);
            let mut complete = true;
            while let Some(cell) = pending.pop_first() {
                if !group.insert(cell) {
                    continue;
                }
                visited.insert(cell);
                if group.len() > rules.maximum_group_cells {
                    complete = false;
                    break;
                }
                let Some(neighbours) = cell.checked_neighbours() else {
                    complete = false;
                    break;
                };
                for next in neighbours {
                    if self.map.get(next).is_none() {
                        continue; // Exact finite-domain absence, never a supply claim.
                    }
                    if hostile(next) {
                        if !locality.contains(&next) {
                            complete = false;
                        } else if !group.contains(&next) {
                            pending.insert(next);
                        }
                    } else if self.control_at(next)
                        != Some(TerritorialControl::Controlled(plan.faction))
                    {
                        complete = false;
                    }
                }
            }
            if complete
                && !group.iter().any(|cell| plan.objective_cells.contains(cell))
                && group.iter().any(|cell| {
                    self.occupants_at(*cell).iter().any(|id| {
                        self.unit(*id).is_some_and(|unit| {
                            unit.faction() != plan.faction
                                && unit.may_initiate_combat()
                                && unit.disposition() != UnitDisposition::Defeated
                        })
                    })
                })
            {
                groups.push(group);
            }
        }
        groups.sort_by_key(|group| {
            let distance = execution
                .participants
                .iter()
                .filter_map(|p| self.unit(p.unit_id))
                .flat_map(|unit| {
                    group
                        .iter()
                        .map(move |cell| unit.position().distance_to(*cell))
                })
                .min()
                .unwrap_or(u64::MAX);
            (distance, group.len(), group.first().copied())
        });
        groups.truncate(rules.maximum_tasks);
        groups
    }

    /// A temporary task may return through a small friendly bridge to its fixed
    /// objective lane. The immutable lane/objective and exploitation depth survive.
    pub(super) fn prepare_offensive_rejoin(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        unit: UnitId,
    ) {
        self.request_operational_reintegration(unit);
        if execution.safety.holds.contains_key(&unit) {
            return;
        }
        let Some(p) = execution
            .participants
            .iter_mut()
            .find(|p| p.unit_id == unit)
        else {
            return;
        };
        if self.has_offensive_manual_override(plan.id, unit) {
            return;
        }
        if p.status == OffensiveParticipantStatus::Advancing
            && self.destination_intent(unit).is_some_and(|intent| {
                intent.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                    && matches!(
                        intent.status(),
                        DestinationIntentStatus::Failed { .. }
                            | DestinationIntentStatus::Cancelled { .. }
                    )
            })
        {
            p.status = OffensiveParticipantStatus::Failed;
            p.decision.role = OffensiveLocalRole::Hold;
            p.decision.reason = crate::OffensiveDecisionReason::FailedContact;
            return;
        }
        if let Some(position) = self.unit(unit).map(Unit::position)
            && !p.lane.contains(&position)
        {
            let allowed = local_cells(
                position,
                EnemyHandlingRules::default().maximum_rejoin_radius,
            )
            .into_iter()
            .filter(|cell| self.map.get(*cell).is_some())
            .collect::<BTreeSet<_>>();
            // Retain the bounded retry domain even if it has no friendly join
            // yet. Execution filters every entered cell by current friendly control.
            execution.local_tasks.rejoin_cells.insert(unit, allowed);
        }
        if !matches!(
            p.status,
            OffensiveParticipantStatus::Removed | OffensiveParticipantStatus::Failed
        ) {
            p.status = OffensiveParticipantStatus::Waiting;
            p.decision = OffensiveLocalDecision::default();
        }
        execution.last_inputs = None;
    }

    fn release_enemy_task(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        task: &OffensiveLocalTask,
    ) {
        for unit in &task.participants {
            execution.local_tasks.last_completed.insert(*unit, task.id);
            execution.local_tasks.rejoin_cells.remove(unit);
            execution.reserves.selected.remove(unit);
            execution.reserves.last_inputs = None;
            // Only an intent still aimed into this task belongs to its release.
            let owned = self.destination_intent(*unit).is_some_and(|intent| {
                intent.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                    && intent.status().is_active()
                    && intent
                        .current_destination()
                        .is_some_and(|cell| task.cells.contains(&cell))
            });
            if owned && !self.has_offensive_manual_override(plan.id, *unit) {
                if let Some(DestinationIntentStatus::WaitingForCombat { combat_id, .. }) = self
                    .destination_intent(*unit)
                    .map(DestinationIntent::status)
                {
                    self.withdraw_offensive_attacker(combat_id, *unit);
                }
                self.complete_offensive_step(*unit);
            }
            self.prepare_offensive_rejoin(plan, execution, *unit);
        }
    }

    pub(super) fn reconcile_enemy_task_endings(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        groups: &[BTreeSet<MicroHexCoord>],
    ) {
        let old = std::mem::take(&mut execution.local_tasks.active);
        let previous_count = old.len();
        let mut retained = BTreeMap::new();
        for (id, task) in old {
            if groups.iter().any(|group| !task.cells.is_disjoint(group)) {
                retained.insert(id, task);
            } else {
                self.release_enemy_task(plan, execution, &task);
            }
        }
        if retained.len() != previous_count {
            execution.local_tasks.revision = execution.local_tasks.revision.saturating_add(1);
        }
        execution.local_tasks.active = retained;
    }

    /// Retained task authority is the only exception to primary-lane protection.
    pub(super) fn explicit_reduction_target(
        &self,
        plan: &OffensivePlan,
        unit: UnitId,
        target: MicroHexCoord,
    ) -> bool {
        plan.execution.local_tasks.active.values().any(|task| {
            task.kind == Kind::Reduce
                && task.participants.contains(&unit)
                && task.cells.contains(&target)
                && task.component.is_some_and(|id| {
                    self.committed_frontage_topology(plan.source)
                        .is_some_and(|topology| {
                            Some(id) != topology.primary
                                && topology.components.iter().any(|component| {
                                    component.id == id
                                        && component
                                            .edges
                                            .iter()
                                            .any(|edge| edge.opposing() == target)
                                })
                        })
                })
        })
    }

    pub(super) fn coordinate_enemy_handling(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        operational: &BTreeSet<UnitId>,
        groups: Vec<BTreeSet<MicroHexCoord>>,
    ) -> BTreeSet<UnitId> {
        if plan.participant_scope.is_some() {
            return BTreeSet::new(); // A defensive counter has its own narrow task.
        }
        let rules = EnemyHandlingRules::default();
        let before = execution.local_tasks.clone();
        let reserves_before = execution.reserves.selected.clone();
        // A friendly bridge is permission to rejoin, never a new attack corridor.
        // Relevant local control/occupancy changes revoke the next automatic leg.
        for participant in &mut execution.participants {
            let Some(bridge) = execution.local_tasks.rejoin_cells.get(&participant.unit_id) else {
                continue;
            };
            if self.has_offensive_manual_override(plan.id, participant.unit_id) {
                continue;
            }
            let compromised = self
                .destination_intent(participant.unit_id)
                .filter(|intent| {
                    intent.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                        && intent.status().is_active()
                })
                .and_then(DestinationIntent::current_destination)
                .is_some_and(|target| {
                    bridge.contains(&target)
                        && !participant.lane.contains(&target)
                        && (self.control_at(target)
                            != Some(TerritorialControl::Controlled(plan.faction))
                            || self
                                .coordinate_has_hostile_occupant_for(participant.unit_id, target))
                });
            if compromised {
                self.complete_offensive_step(participant.unit_id);
                participant.status = OffensiveParticipantStatus::Waiting;
                participant.decision = OffensiveLocalDecision::default();
                execution.last_inputs = None;
            }
        }

        execution.local_tasks.rejoin_cells.retain(|id, _| {
            execution
                .participants
                .iter()
                .find(|p| p.unit_id == *id)
                .is_some_and(|p| {
                    self.unit(*id)
                        .is_some_and(|unit| !p.lane.contains(&unit.position()))
                })
        });
        let mut retained = std::mem::take(&mut execution.local_tasks.active);
        let previous_owner = retained
            .values()
            .flat_map(|task| task.participants.iter().map(|unit| (*unit, task.id)))
            .collect::<BTreeMap<_, _>>();
        let mut claimed = operational.clone();
        let members = self
            .oob
            .effective_descendant_unit_ids(plan.owner, self.clock.elapsed())
            .into_iter()
            .collect::<BTreeSet<_>>();
        let count = execution
            .participants
            .iter()
            .filter(|p| {
                !matches!(
                    p.status,
                    OffensiveParticipantStatus::Removed | OffensiveParticipantStatus::Failed
                ) && members.contains(&p.unit_id)
                    && self.front_line_assignment_by_unit.get(&p.unit_id) == Some(&plan.source)
                    && !(p.status == OffensiveParticipantStatus::Advancing
                        && self.destination_intent(p.unit_id).is_some_and(|intent| {
                            intent.source()
                                == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                                && matches!(
                                    intent.status(),
                                    DestinationIntentStatus::Failed { .. }
                                        | DestinationIntentStatus::Cancelled { .. }
                                )
                        }))
                    && !self.has_offensive_manual_override(plan.id, p.unit_id)
                    && self.offensive_ready(p.unit_id, execution.posture)
                    && self.offensive.controllers.get(&p.unit_id) == Some(&plan.id)
            })
            .count();
        for cells in groups {
            let prior = retained
                .iter()
                .find(|(_, task)| !task.cells.is_disjoint(&cells))
                .map(|(id, _)| *id)
                .and_then(|id| retained.remove(&id));
            let component = self
                .committed_frontage_topology(plan.source)
                .and_then(|topology| {
                    topology
                        .components
                        .iter()
                        .find(|component| {
                            Some(component.id) != topology.primary
                                && component
                                    .edges
                                    .iter()
                                    .any(|edge| cells.contains(&edge.opposing()))
                        })
                        .map(|component| component.id)
                });
            let Some(task_id) = prior.as_ref().map(|task| task.id).or_else(|| {
                let id = execution.local_tasks.next_id?;
                execution.local_tasks.next_id = id.checked_add(1);
                Some(OffensiveLocalTaskId(id))
            }) else {
                continue;
            };
            let previous_units = prior
                .as_ref()
                .map(|task| task.participants.clone())
                .unwrap_or_default();
            let mut task = OffensiveLocalTask {
                id: task_id,
                kind: Kind::Contain,
                component,
                cells,
                participants: BTreeSet::new(),
                required_containment_power: 0,
                assigned_containment_power: 0,
            };
            task.required_containment_power = task
                .cells
                .iter()
                .map(|cell| {
                    self.estimate_enemy_strength(plan.faction, *cell)
                        .defence_power
                })
                .sum();
            // Do not cancel a running approved combat when policy changes.
            for id in &previous_units {
                if !claimed.contains(id)
                    && members.contains(id)
                    && self.front_line_assignment_by_unit.get(id) == Some(&plan.source)
                    && !self.has_offensive_manual_override(plan.id, *id)
                    && self.destination_intent(*id).is_some_and(|intent| {
                        intent.source()
                            == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                            && intent.status().is_active()
                            && intent
                                .current_destination()
                                .is_some_and(|cell| task.cells.contains(&cell))
                    })
                {
                    task.kind = Kind::Reduce;
                    task.participants.insert(*id);
                }
            }
            if task.participants.is_empty() {
                let mut candidates = execution
                    .participants
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        !claimed.contains(&p.unit_id)
                            // Finish the parent's return disposition before
                            // assigning a fresh optional local diversion.
                            && !execution.local_tasks.rejoin_cells.contains_key(&p.unit_id)
                            && previous_owner
                                .get(&p.unit_id)
                                .is_none_or(|owner| *owner == task_id)
                            && members.contains(&p.unit_id)
                            && !matches!(
                                p.status,
                                OffensiveParticipantStatus::Removed
                                    | OffensiveParticipantStatus::Failed
                            )
                            && !(p.status == OffensiveParticipantStatus::Advancing
                                && self.destination_intent(p.unit_id).is_some_and(|intent| {
                                    intent.source()
                                        == (DestinationIntentSource::OffensivePlan {
                                            plan_id: plan.id,
                                        })
                                        && matches!(
                                            intent.status(),
                                            DestinationIntentStatus::Failed { .. }
                                                | DestinationIntentStatus::Cancelled { .. }
                                        )
                                }))
                            && self.offensive.controllers.get(&p.unit_id) == Some(&plan.id)
                            && self.front_line_assignment_by_unit.get(&p.unit_id)
                                == Some(&plan.source)
                            && !self.has_offensive_manual_override(plan.id, p.unit_id)
                            && self.offensive_ready(p.unit_id, execution.posture)
                            && self.engagement_for_unit(p.unit_id).is_none()
                            && !self.has_active_destination_intent(p.unit_id)
                            && self.unit(p.unit_id).is_some_and(|unit| {
                                task.cells
                                    .iter()
                                    .any(|cell| unit.position().distance_to(*cell) == 1)
                            })
                    })
                    .map(|(index, p)| (index, p.unit_id))
                    .collect::<Vec<_>>();
                candidates.sort_by_key(|(index, id)| (!previous_units.contains(id), *index, *id));
                // Every policy keeps at least one participant for the objective.
                let maximum = match plan.enemy_handling {
                    Policy::ObjectivePriority => {
                        (count / rules.objective_diversion_divisor.max(1)).max(1)
                    }
                    Policy::Balanced => rules.balanced_maximum_participants.min(count / 2),
                    Policy::ReductionPriority => execution
                        .posture
                        .rules()
                        .maximum_local_attackers
                        .min(count.saturating_sub(1)),
                }
                .min(count.saturating_sub(1))
                .saturating_sub(claimed.len().saturating_sub(operational.len()));
                let mut safe = BTreeSet::new();
                for (_, unit) in &candidates {
                    if safe.len() >= maximum {
                        break;
                    }
                    let mut proposed = safe.clone();
                    proposed.insert(*unit);
                    let mut jointly_removed = proposed.clone();
                    jointly_removed.extend(claimed.difference(operational).copied());
                    if self.coverage_donors_are_safe(plan.source, &jointly_removed) {
                        safe = proposed;
                    }
                }
                let mut attacks = task
                    .cells
                    .iter()
                    .copied()
                    .filter_map(|target| {
                        if execution.failed_contacts.contains(&target) {
                            return None;
                        }
                        let mut ids = safe
                            .iter()
                            .copied()
                            .filter(|id| self.attack_eligibility(*id, target).is_ok())
                            .collect::<Vec<_>>();
                        ids.sort_unstable();
                        let budget = (count
                            * usize::from(execution.posture.rules().commitment_percent))
                        .div_ceil(100)
                        .saturating_sub(
                            execution
                                .participants
                                .iter()
                                .filter(|p| p.status == OffensiveParticipantStatus::Advancing)
                                .count(),
                        );
                        ids.truncate(budget);
                        if plan.enemy_handling == Policy::ObjectivePriority {
                            ids.truncate(1);
                        }
                        let enemy = self.estimate_enemy_strength(plan.faction, target);
                        if enemy.known_defenders == 0 {
                            return None;
                        }
                        let friendly = self.estimate_friendly_attack(&ids, target);
                        let ratio = u64::from(friendly.attack_power) * 100
                            / u64::from(enemy.defence_power.max(1));
                        let required = match plan.enemy_handling {
                            Policy::ObjectivePriority => rules.negligible_reduction_ratio_percent,
                            Policy::Balanced => rules
                                .balanced_reduction_ratio_percent
                                .max(execution.posture.rules().required_ratio_percent),
                            Policy::ReductionPriority => {
                                execution.posture.rules().required_ratio_percent
                            }
                        };
                        (ratio >= u64::from(required) && !ids.is_empty()).then_some((
                            std::cmp::Reverse(ratio),
                            target,
                            ids,
                            friendly,
                            enemy,
                        ))
                    })
                    .collect::<Vec<_>>();
                attacks.sort_by_key(|a| (a.0, a.1));
                if let Some((_, target, ids, friendly, enemy)) = attacks.into_iter().next() {
                    let primary = ids[0]; // Nonempty was checked when constructing candidate.
                    let result = self.issue_attack_order(
                        &ids,
                        target,
                        AttackOrderProvenance::CoordinatedOffensive { primary },
                    );
                    for unit in result.accepted_attackers() {
                        let Some(combat) = result.combat_id else {
                            continue;
                        };
                        self.install_offensive_intent(plan, unit, target);
                        if let Some(intent) = self.destination_intents.get_mut(&unit) {
                            intent.wait_for_combat(combat, target);
                        }
                        if let Some(p) = execution
                            .participants
                            .iter_mut()
                            .find(|p| p.unit_id == unit)
                        {
                            p.status = OffensiveParticipantStatus::Advancing;
                            p.decision = OffensiveLocalDecision {
                                role: if unit == primary {
                                    OffensiveLocalRole::Attack
                                } else {
                                    OffensiveLocalRole::Support
                                },
                                reason: crate::OffensiveDecisionReason::Favourable,
                                target: Some(target),
                                friendly,
                                enemy,
                                required_ratio_percent: execution
                                    .posture
                                    .rules()
                                    .required_ratio_percent,
                                ..Default::default()
                            };
                        }
                        task.participants.insert(unit);
                        execution.reserves.selected.remove(&unit);
                    }
                    if !task.participants.is_empty() {
                        task.kind = Kind::Reduce;
                    }
                }
                if task.participants.is_empty() {
                    for unit in candidates
                        .iter()
                        .map(|(_, unit)| *unit)
                        .filter(|unit| safe.contains(unit))
                    {
                        if !task.participants.is_empty()
                            && task.assigned_containment_power >= task.required_containment_power
                        {
                            break;
                        }
                        task.participants.insert(unit);
                        task.assigned_containment_power = task
                            .assigned_containment_power
                            .saturating_add(aggregate_combat_value(&self.units, &[unit], false));
                        execution.reserves.selected.remove(&unit);
                        if let Some(p) = execution
                            .participants
                            .iter_mut()
                            .find(|p| p.unit_id == unit)
                        {
                            p.status = OffensiveParticipantStatus::Waiting;
                            p.decision = OffensiveLocalDecision {
                                reason: crate::OffensiveDecisionReason::FrontageHold,
                                target: task.cells.first().copied(),
                                ..Default::default()
                            };
                        }
                    }
                }
            }
            task.assigned_containment_power = aggregate_combat_value(
                &self.units,
                &task.participants.iter().copied().collect::<Vec<_>>(),
                false,
            );

            if let Some(prior) = prior {
                let released = OffensiveLocalTask {
                    participants: prior
                        .participants
                        .difference(&task.participants)
                        .copied()
                        .collect(),
                    ..prior
                };
                self.release_enemy_task(plan, execution, &released);
            }
            claimed.extend(task.participants.iter().copied());
            execution.local_tasks.active.insert(task.id, task);
        }
        for task in retained.values() {
            self.release_enemy_task(plan, execution, task);
        }
        if reserves_before != execution.reserves.selected {
            execution.reserves.revision = execution.reserves.revision.saturating_add(1);
            execution.reserves.last_inputs = None;
        }
        if before != execution.local_tasks {
            execution.local_tasks.revision = before.revision.saturating_add(1);
        }
        claimed.difference(operational).copied().collect()
    }
}
