//! Bounded capture recognition and pinned, shallow reserve commitments.
use super::*;
use crate::breakthrough::{OffensiveBreachInputs, OffensiveExploitationInputs};
use crate::offensive::OffensivePlannerInputs;
use crate::{
    OffensiveBreach, OffensiveBreachId, OffensiveBreachPhase as BreachPhase,
    OffensiveBreachReason as BreachReason, OffensiveDecisionReason as Reason, OffensiveExecution,
    OffensiveExploitationCommitment, OffensiveExploitationHaltReason as Halt,
    OffensiveExploitationPolicy, OffensiveExploitationState as ExploitState,
    OffensiveLocalDecision as Decision, OffensiveLocalRole as Role,
    OffensiveParticipantStatus as Status, OffensivePlan, OffensivePosture, OffensiveReservePolicy,
};

struct BreakthroughStep {
    primary: UnitId,
    target: MicroHexCoord,
    responsibility: FormationId,
    exploitation: bool,
}

impl GameState {
    /// Called only after an actual territorial-control publication. Provenance
    /// excludes manual moves, HQs, reserve captures and recentering exploitation.
    pub(super) fn record_offensive_capture(
        &mut self,
        unit: UnitId,
        origin: MicroHexCoord,
        captured: MicroHexCoord,
        cause: UnitEntryCause,
    ) {
        let Some(DestinationIntentSource::OffensivePlan { plan_id }) = self
            .destination_intents
            .get(&unit)
            .filter(|i| i.status().is_active())
            .map(DestinationIntent::source)
        else {
            return;
        };
        let Some(plan) = self.offensive_plan(plan_id).cloned() else {
            return;
        };
        let mut execution = plan.execution.clone();
        if execution.phase != crate::OffensiveExecutionPhase::Active
            || (execution.reserve_policy == OffensiveReservePolicy::None
                && execution.exploitation_policy == OffensiveExploitationPolicy::None)
            || execution.reserves.selected.contains(&unit)
            || execution.breakthroughs.commitments.contains_key(&unit)
        {
            return;
        }
        let Some(participant) = execution.participants.iter().find(|p| p.unit_id == unit) else {
            return;
        };
        let Some(objective) = participant
            .objectives
            .iter()
            .copied()
            .min_by_key(|cell| (captured.distance_to(*cell), *cell))
        else {
            return;
        };
        if captured.distance_to(objective) >= origin.distance_to(objective)
            || !participant.lane.contains(&captured)
        {
            return;
        }
        let rules = execution.posture.operational_rules();
        if execution
            .breakthroughs
            .breaches
            .iter()
            .any(|b| b.captured == captured)
        {
            return;
        }
        if execution.breakthroughs.breaches.len() >= rules.maximum_active_breaches {
            let Some(index) = execution.breakthroughs.breaches.iter().position(|b| {
                !execution
                    .breakthroughs
                    .commitments
                    .values()
                    .any(|c| c.breach_id == b.id && c.state != ExploitState::Released)
            }) else {
                return;
            };
            execution.breakthroughs.breaches.remove(index);
        }
        let ribbon = execution
            .participants
            .iter()
            .filter(|p| p.responsibility == participant.responsibility)
            .flat_map(|p| p.lane.iter().copied())
            .filter(|cell| cell.distance_to(captured) <= rules.maximum_local_breach_radius)
            .collect();
        let Some(next_id) = execution.breakthroughs.next_id.checked_add(1) else {
            return;
        };
        execution.breakthroughs.next_id = next_id;
        execution.breakthroughs.breaches.push(OffensiveBreach {
            id: OffensiveBreachId(next_id),
            unit_id: unit,
            responsibility: participant.responsibility,
            origin,
            captured,
            objective,
            phase: BreachPhase::LocalSuccess,
            reason: BreachReason::OrdinaryCapture,
            shoulders: 0,
            support: 0,
            revision: 1,
            commitment_observation: Default::default(),
            ribbon,
            last_inputs: None,
            last_widening_inputs: None,
            combat_success: cause == UnitEntryCause::CombatAdvance,
        });
        execution.breakthroughs.revision = execution.breakthroughs.revision.saturating_add(1);
        self.record_work(crate::WorkMetric::OffensiveBreachRevisions, 1);
        self.store_offensive_execution(plan_id, execution);
        self.offensive.pending.insert(unit);
    }

    /// Reserves and widening units handled here must not be rewritten by the
    /// following ordinary V2 pass. Snapshot equality is local to each record.
    pub(super) fn coordinate_offensive_breakthroughs(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        inputs: &OffensivePlannerInputs,
    ) -> BTreeSet<UnitId> {
        let mut handled = BTreeSet::new();
        if execution.breakthroughs.breaches.is_empty() {
            return handled;
        }
        let members = inputs
            .units
            .iter()
            .filter(|u| u.member)
            .map(|u| u.id)
            .collect::<BTreeSet<_>>();
        for index in 0..execution.breakthroughs.breaches.len() {
            let mut breach = execution.breakthroughs.breaches[index].clone();
            let local = self.breach_inputs(execution, inputs, &breach);
            if breach.last_inputs.as_ref() != Some(&local) {
                self.record_work(crate::WorkMetric::OffensiveBreachEvaluations, 1);
                let before = (
                    breach.phase,
                    breach.reason,
                    breach.shoulders,
                    breach.support,
                );
                self.classify_offensive_breach(
                    plan,
                    execution,
                    &mut breach,
                    &members,
                    local.reserve_available,
                );
                if before
                    != (
                        breach.phase,
                        breach.reason,
                        breach.shoulders,
                        breach.support,
                    )
                {
                    breach.revision = breach.revision.saturating_add(1);
                    execution.breakthroughs.revision =
                        execution.breakthroughs.revision.saturating_add(1);
                    self.record_work(crate::WorkMetric::OffensiveBreachRevisions, 1);
                }
                breach.last_inputs = Some(local);
                execution.breakthroughs.breaches[index] = breach;
            }
        }
        for breach in &mut execution.breakthroughs.breaches {
            if execution.exploitation_policy == OffensiveExploitationPolicy::None {
                breach.commitment_observation = crate::OffensiveCommitmentObservation {
                    reason: crate::OffensiveCommitmentReason::ExploitationDisabled,
                    ..Default::default()
                };
            } else if !matches!(
                breach.phase,
                BreachPhase::Secured | BreachPhase::Exploitable
            ) {
                breach.commitment_observation = crate::OffensiveCommitmentObservation {
                    reason: crate::OffensiveCommitmentReason::BreachNotSecured,
                    ..Default::default()
                };
            }
        }
        if execution.exploitation_policy == OffensiveExploitationPolicy::None {
            let units = execution
                .breakthroughs
                .commitments
                .iter()
                .filter(|(_, c)| c.state != ExploitState::Released)
                .map(|(unit, _)| *unit)
                .collect::<Vec<_>>();
            for unit in units {
                if execution.safety.holds.contains_key(&unit) {
                    continue;
                }
                self.halt_exploitation_unit(plan, execution, unit, Halt::PolicyDisabled);
            }
            return handled;
        }
        // Securing a narrow breach takes precedence over further ordinary
        // advance by its captor. Reserves remain withheld until it is secured.
        let unsecured = execution
            .breakthroughs
            .breaches
            .iter()
            .filter(|b| {
                b.phase == BreachPhase::Candidate && b.reason == BreachReason::UnsecuredShoulders
            })
            .cloned()
            .collect::<Vec<_>>();
        for breach in unsecured {
            let unit = breach.unit_id;
            if handled.contains(&unit)
                || execution.safety.holds.contains_key(&unit)
                || execution.safety.critical_deficit > 0
                || !members.contains(&unit)
                || self.has_offensive_manual_override(plan.id, unit)
                || !self.offensive_ready(unit, execution.posture)
                || execution
                    .participants
                    .iter()
                    .find(|p| p.unit_id == unit)
                    .is_some_and(|p| matches!(p.status, Status::Failed | Status::Removed))
                || self.destination_intents.get(&unit).is_some_and(|i| {
                    i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                        && matches!(
                            i.status(),
                            DestinationIntentStatus::Failed { .. }
                                | DestinationIntentStatus::Cancelled { .. }
                        )
                })
            {
                continue;
            }
            handled.insert(unit);
            if self.has_active_offensive_action(plan.id, unit) {
                continue;
            }
            if let Some(p) = execution
                .participants
                .iter_mut()
                .find(|p| p.unit_id == unit)
            {
                p.status = Status::Stalled;
                p.decision = Decision {
                    reason: Reason::ExposedAdvance,
                    ..Decision::default()
                };
            }
            let local = OffensiveExploitationInputs {
                posture: execution.posture,
                generation: inputs.source_generation,
                breach_revision: breach.revision,
                movement_rule_revision: inputs.movement_rule_revision,
                remaining_budget: self.offensive_operational_budget(plan, execution),
                unit: inputs.units.iter().find(|i| i.id == unit).cloned(),
                supporters: self.exploitation_supporter_inputs(
                    execution,
                    inputs,
                    unit,
                    breach.responsibility,
                ),
                cells: inputs
                    .cells
                    .iter()
                    .filter(|i| breach.ribbon.iter().any(|c| c.distance_to(i.cell) <= 1))
                    .cloned()
                    .collect(),
                failed: execution
                    .failed_contacts
                    .intersection(&breach.ribbon)
                    .copied()
                    .collect(),
            };
            if breach.last_widening_inputs.as_ref() == Some(&local) {
                continue;
            }
            if local.remaining_budget == 0 {
                continue;
            }
            if let Some(record) = execution
                .breakthroughs
                .breaches
                .iter_mut()
                .find(|b| b.id == breach.id)
            {
                record.last_widening_inputs = Some(local);
            }
            if let Some(target) = self.breach_widening_target(plan, execution, &breach)
                && let Ok(issued) = self.issue_breakthrough_step(
                    plan,
                    execution,
                    BreakthroughStep {
                        primary: unit,
                        target,
                        responsibility: breach.responsibility,
                        exploitation: false,
                    },
                    &members,
                )
            {
                handled.extend(issued);
            }
        }
        // Continuity wins: existing commitments retain their original breach.
        // New commitments rank at most four records, never formation subsets.
        let mut ranked = execution
            .breakthroughs
            .breaches
            .iter()
            .filter(|b| matches!(b.phase, BreachPhase::Secured | BreachPhase::Exploitable))
            .map(|b| {
                let defence = b
                    .captured
                    .checked_neighbours()
                    .into_iter()
                    .flatten()
                    .filter(|c| {
                        b.ribbon.contains(c)
                            && c.distance_to(b.objective) < b.captured.distance_to(b.objective)
                    })
                    .filter_map(|c| inputs.cells.iter().find(|i| i.cell == c))
                    .map(|i| i.enemy.defence_power)
                    .min()
                    .unwrap_or(u32::MAX);
                (
                    b.captured.distance_to(b.objective),
                    defence,
                    std::cmp::Reverse(b.shoulders),
                    std::cmp::Reverse(b.support),
                    b.id,
                )
            })
            .collect::<Vec<_>>();
        ranked.sort_unstable();
        for (_, _, _, _, id) in ranked {
            let Some(breach) = execution
                .breakthroughs
                .breaches
                .iter()
                .find(|b| b.id == id)
                .cloned()
            else {
                continue;
            };
            let existing = execution
                .breakthroughs
                .commitments
                .values()
                .filter(|c| c.breach_id == id && c.state != ExploitState::Released)
                .count();
            let limit = execution
                .posture
                .operational_rules()
                .maximum_reserves_per_breach;
            let mut candidates = execution
                .participants
                .iter()
                .filter(|p| {
                    p.responsibility == breach.responsibility
                        && execution.safety.critical_deficit == 0
                        && execution.reserves.selected.contains(&p.unit_id)
                        && !execution.breakthroughs.commitments.contains_key(&p.unit_id)
                        && members.contains(&p.unit_id)
                        && self.offensive_ready(p.unit_id, execution.posture)
                        && !self.has_offensive_manual_override(plan.id, p.unit_id)
                        && !self.has_active_offensive_action(plan.id, p.unit_id)
                        && self.engagement_for_unit(p.unit_id).is_none()
                })
                .filter_map(|p| {
                    self.unit(p.unit_id)
                        .map(|u| (u.position().distance_to(breach.captured), p.unit_id))
                })
                .filter(|(distance, _)| {
                    *distance
                        <= execution
                            .posture
                            .operational_rules()
                            .maximum_reserve_front_distance
                })
                .collect::<Vec<_>>();
            candidates.sort_unstable();
            let mut observation = crate::OffensiveCommitmentObservation {
                eligible_reserves: candidates.len(),
                attempted_reserves: 0,
                reason: if existing >= limit {
                    crate::OffensiveCommitmentReason::PerBreachLimit
                } else if candidates.is_empty() {
                    crate::OffensiveCommitmentReason::NoEligibleReserve
                } else {
                    crate::OffensiveCommitmentReason::NoFriendlyApproach
                },
            };
            for (_, unit) in candidates.into_iter().take(limit.saturating_sub(existing)) {
                observation.attempted_reserves += 1;
                let Some(position) = self.unit(unit).map(Unit::position) else {
                    continue;
                };
                let maximum_depth = execution
                    .posture
                    .operational_rules()
                    .maximum_exploitation_depth;
                let envelope = breach
                    .ribbon
                    .iter()
                    .copied()
                    .filter(|cell| {
                        self.control_at(*cell) == Some(TerritorialControl::Controlled(plan.faction))
                            || (cell.distance_to(breach.captured) <= maximum_depth
                                && cell.distance_to(breach.objective)
                                    < breach.captured.distance_to(breach.objective))
                    })
                    .collect::<BTreeSet<_>>();
                if !envelope.contains(&position)
                    || !self.friendly_breach_connected(
                        plan.faction,
                        position,
                        breach.captured,
                        &envelope,
                    )
                {
                    continue;
                }
                execution.breakthroughs.commitments.insert(
                    unit,
                    OffensiveExploitationCommitment {
                        breach_id: id,
                        state: ExploitState::Committed,
                        halt_reason: None,
                        depth: 0,
                        maximum_depth,
                        envelope,
                        reached_breach: position == breach.captured,
                        acknowledged_failure_revision: None,
                        last_inputs: None,
                    },
                );
                execution.breakthroughs.revision =
                    execution.breakthroughs.revision.saturating_add(1);
                self.record_work(crate::WorkMetric::OffensiveExploitationCommits, 1);
                observation.reason = crate::OffensiveCommitmentReason::Committed;
            }
            if let Some(record) = execution
                .breakthroughs
                .breaches
                .iter_mut()
                .find(|record| record.id == id)
            {
                record.commitment_observation = observation;
            }
        }
        let committed = execution
            .breakthroughs
            .commitments
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for unit in committed {
            if execution.safety.holds.contains_key(&unit) {
                handled.insert(unit);
                continue;
            }
            if execution.breakthroughs.commitments[&unit].state == ExploitState::Released {
                continue;
            }
            handled.insert(unit);
            self.coordinate_exploitation_unit(
                plan,
                execution,
                inputs,
                unit,
                &members,
                &mut handled,
            );
        }
        handled
    }

    fn breach_inputs(
        &self,
        execution: &OffensiveExecution,
        inputs: &OffensivePlannerInputs,
        breach: &OffensiveBreach,
    ) -> OffensiveBreachInputs {
        OffensiveBreachInputs {
            posture: execution.posture,
            generation: inputs.source_generation,
            cells: inputs
                .cells
                .iter()
                .filter(|i| breach.ribbon.iter().any(|c| c.distance_to(i.cell) <= 1))
                .cloned()
                .collect(),
            survivors: execution
                .participants
                .iter()
                .filter(|p| p.responsibility == breach.responsibility)
                .filter_map(|p| {
                    inputs
                        .units
                        .iter()
                        .find(|i| i.id == p.unit_id)
                        .map(|i| (p, i))
                })
                .filter(|(_, i)| {
                    i.id == breach.unit_id
                        || i.position
                            .is_some_and(|c| c.distance_to(breach.captured) <= 1)
                })
                .map(|(p, i)| {
                    (
                        i.id,
                        i.member,
                        i.ready,
                        i.organised,
                        p.status != Status::Removed,
                        i.position,
                    )
                })
                .collect(),
            reserve_available: execution.participants.iter().any(|p| {
                p.responsibility == breach.responsibility
                    && execution.reserves.selected.contains(&p.unit_id)
                    && !execution.breakthroughs.commitments.contains_key(&p.unit_id)
                    && inputs.units.iter().any(|i| {
                        i.id == p.unit_id
                            && i.ready
                            && i.member
                            && i.position.is_some_and(|c| {
                                c.distance_to(breach.captured)
                                    <= execution
                                        .posture
                                        .operational_rules()
                                        .maximum_reserve_front_distance
                            })
                    })
            }),
            failed: execution
                .failed_contacts
                .intersection(&breach.ribbon)
                .copied()
                .collect(),
        }
    }

    fn classify_offensive_breach(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        breach: &mut OffensiveBreach,
        members: &BTreeSet<UnitId>,
        reserve: bool,
    ) {
        breach.phase = BreachPhase::LocalSuccess;
        let (connected, shoulders, support) =
            self.breach_security(plan, execution, breach, breach.captured, breach.unit_id);
        breach.shoulders = shoulders;
        breach.support = support;
        breach.reason = if !breach.combat_success {
            BreachReason::OrdinaryCapture
        } else if !connected {
            BreachReason::Disconnected
        } else if !members.contains(&breach.unit_id)
            || !self.offensive_ready(breach.unit_id, execution.posture)
        {
            BreachReason::InsufficientOrganisation
        } else if !breach
            .captured
            .checked_neighbours()
            .into_iter()
            .flatten()
            .any(|cell| {
                breach.ribbon.contains(&cell)
                    && self.map.get(cell).is_some_and(|t| t.is_traversable())
                    && cell.distance_to(breach.objective)
                        < breach.captured.distance_to(breach.objective)
                    && !execution.failed_contacts.contains(&cell)
            })
        {
            BreachReason::NoContinuation
        } else {
            breach.phase = BreachPhase::Candidate;
            if !Self::breach_shoulders_secure(execution.posture, shoulders, support, 0) {
                BreachReason::UnsecuredShoulders
            } else {
                breach.phase = if reserve {
                    BreachPhase::Exploitable
                } else {
                    BreachPhase::Secured
                };
                if reserve {
                    BreachReason::Ready
                } else {
                    BreachReason::NoReserve
                }
            }
        };
    }

    fn breach_shoulders_secure(
        posture: OffensivePosture,
        shoulders: u8,
        support: u8,
        depth: u64,
    ) -> bool {
        let rules = posture.operational_rules();
        if shoulders >= rules.minimum_friendly_shoulders {
            return true;
        }
        if rules.organised_support_secures_breach && support > 0 {
            return true;
        }
        // Aggressive alone may tolerate one narrow unsupported forward cell;
        // it still needs the independently checked friendly rear connection.
        posture == OffensivePosture::Aggressive && depth <= 1
    }

    fn breach_security(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        breach: &OffensiveBreach,
        target: MicroHexCoord,
        unit: UnitId,
    ) -> (bool, u8, u8) {
        let friendly =
            |cell| self.control_at(cell) == Some(TerritorialControl::Controlled(plan.faction));
        let Some(neighbours) = target.checked_neighbours() else {
            return (false, 0, 0);
        };
        let rear = if target == breach.captured {
            breach.origin
        } else {
            self.unit(unit).map_or(breach.captured, Unit::position)
        };
        let frontier = self
            .committed_effective_front_line_result(plan.source)
            .and_then(crate::EffectiveFrontLineResult::edges)
            .unwrap_or_default();
        let connected = friendly(breach.captured)
            && friendly(rear)
            && rear.distance_to(target) <= 1
            && self.friendly_breach_connected(plan.faction, rear, breach.origin, &breach.ribbon)
            && frontier
                .iter()
                .filter(|e| breach.ribbon.contains(&e.friendly()))
                .any(|e| {
                    self.friendly_breach_connected(
                        plan.faction,
                        breach.origin,
                        e.friendly(),
                        &breach.ribbon,
                    )
                })
            && breach
                .origin
                .checked_neighbours()
                .into_iter()
                .flatten()
                .any(|cell| {
                    cell != breach.captured
                        && friendly(cell)
                        && cell.distance_to(breach.objective)
                            >= breach.origin.distance_to(breach.objective)
                });
        let shoulders = neighbours
            .iter()
            .filter(|cell| {
                **cell != rear
                    && friendly(**cell)
                    && cell.distance_to(breach.objective) >= target.distance_to(breach.objective)
            })
            .count() as u8;
        let support = neighbours
            .into_iter()
            .chain([target])
            .flat_map(|cell| self.occupants_at(cell))
            .filter(|id| {
                **id != unit
                    && self.unit(**id).is_some_and(|u| {
                        u.faction() == plan.faction && u.is_organised_combat_unit()
                    })
                    && execution.participants.iter().any(|p| {
                        p.unit_id == **id
                            && p.responsibility == breach.responsibility
                            && p.status != Status::Removed
                    })
            })
            .count()
            .min(usize::from(u8::MAX)) as u8;
        (connected, shoulders, support)
    }

    fn friendly_breach_connected(
        &self,
        faction: FactionId,
        origin: MicroHexCoord,
        target: MicroHexCoord,
        allowed: &BTreeSet<MicroHexCoord>,
    ) -> bool {
        self.record_work(crate::WorkMetric::OffensiveBreachConnectionSearches, 1);
        let friendly = |cell| {
            allowed.contains(&cell)
                && self.control_at(cell) == Some(TerritorialControl::Controlled(faction))
                && self.map.get(cell).is_some_and(|t| t.is_traversable())
        };
        if !friendly(origin) || !friendly(target) {
            return false;
        }
        let mut seen = BTreeSet::from([origin]);
        let mut pending = std::collections::VecDeque::from([origin]);
        while let Some(cell) = pending.pop_front() {
            self.record_work(crate::WorkMetric::OffensiveBreachConnectionNodes, 1);
            if cell == target {
                return true;
            }
            for next in cell.checked_neighbours().into_iter().flatten() {
                if friendly(next) && seen.insert(next) {
                    pending.push_back(next);
                }
            }
        }
        false
    }

    fn breach_widening_target(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        breach: &OffensiveBreach,
    ) -> Option<MicroHexCoord> {
        let origin = self.unit(breach.unit_id)?.position();
        if origin.distance_to(breach.captured) > 1 {
            return None;
        }
        origin
            .checked_neighbours()?
            .into_iter()
            .filter(|cell| {
                breach.ribbon.contains(cell)
                    && cell.distance_to(breach.captured) == 1
                    && cell.distance_to(breach.objective)
                        >= breach.captured.distance_to(breach.objective)
                    && self.control_at(*cell) != Some(TerritorialControl::Controlled(plan.faction))
                    && self.map.get(*cell).is_some_and(|t| t.is_traversable())
                    && !execution.failed_contacts.contains(cell)
            })
            .min_by_key(|cell| {
                (
                    self.estimate_enemy_strength(plan.faction, *cell)
                        .defence_power,
                    *cell,
                )
            })
    }

    fn has_active_offensive_action(&self, plan: crate::OffensivePlanId, unit: UnitId) -> bool {
        self.destination_intents.get(&unit).is_some_and(|i| {
            i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan })
                && i.status().is_active()
        })
    }

    pub(super) fn halt_exploitation_unit(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        unit: UnitId,
        reason: Halt,
    ) {
        let Some(commitment) = execution.breakthroughs.commitments.get_mut(&unit) else {
            return;
        };
        let state = if matches!(
            reason,
            Halt::ManualOverride
                | Halt::MembershipRemoved
                | Halt::PolicyDisabled
                | Halt::Completed
                | Halt::Cancelled
        ) {
            ExploitState::Released
        } else {
            ExploitState::Halted
        };
        if commitment.state == state && commitment.halt_reason == Some(reason) {
            return;
        }
        commitment.state = state;
        commitment.halt_reason = Some(reason);
        commitment.last_inputs = None;
        if reason == Halt::FailedContact {
            commitment.acknowledged_failure_revision = self
                .destination_intents
                .get(&unit)
                .filter(|i| {
                    i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                })
                .map(DestinationIntent::revision);
        }
        execution.breakthroughs.revision = execution.breakthroughs.revision.saturating_add(1);
        if reason == Halt::FailedContact
            && let Some(target) = execution
                .participants
                .iter()
                .find(|p| p.unit_id == unit)
                .and_then(|p| p.decision.target)
        {
            execution.failed_contacts.insert(target);
        }
        // Release matching actions without relinquishing plan membership. A
        // manual queue survives; global lifecycle handles controller removal.
        if let Some(intent) = self
            .destination_intents
            .get(&unit)
            .filter(|i| i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id }))
        {
            if let DestinationIntentStatus::WaitingForCombat { combat_id, .. } = intent.status() {
                self.withdraw_offensive_attacker(combat_id, unit);
            }
            self.cancel_destination_intent_only(
                unit,
                DestinationIntentCancellationReason::ExplicitStop,
            );
        }
        if self
            .orders
            .get(&unit)
            .is_some_and(|o| o.source() == (MovementPlanSource::OffensivePlan { plan_id: plan.id }))
        {
            self.clear_order_for_engagement(unit);
        }
        if reason == Halt::MembershipRemoved {
            self.release_offensive_participant(plan.id, unit);
        }
        if let Some(p) = execution
            .participants
            .iter_mut()
            .find(|p| p.unit_id == unit)
        {
            p.status = match reason {
                Halt::ManualOverride => Status::ManualOverride,
                Halt::MembershipRemoved => Status::Removed,
                Halt::FailedContact => Status::Failed,
                _ => Status::Stalled,
            };
            p.decision.role = Role::Reserve;
            p.decision.reason = match reason {
                Halt::ManualOverride => Reason::ManualOverride,
                Halt::MembershipRemoved => Reason::Removed,
                Halt::FailedContact => Reason::FailedContact,
                Halt::ExcessiveOpposition => Reason::InsufficientEstimatedStrength,
                Halt::InsufficientOrganisation => Reason::InsufficientOrganisation,
                Halt::DepthLimit | Halt::ObjectiveReached => Reason::ObjectiveSatisfied,
                Halt::UnsafeShoulders | Halt::Disconnected => Reason::ExposedAdvance,
                _ => Reason::OperationalReserve,
            };
        }
    }

    fn coordinate_exploitation_unit(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        inputs: &OffensivePlannerInputs,
        unit: UnitId,
        members: &BTreeSet<UnitId>,
        handled: &mut BTreeSet<UnitId>,
    ) {
        let Some(commitment) = execution.breakthroughs.commitments.get(&unit).cloned() else {
            return;
        };
        let Some(breach) = execution
            .breakthroughs
            .breaches
            .iter()
            .find(|b| b.id == commitment.breach_id)
            .cloned()
        else {
            return;
        };
        let halt = if !members.contains(&unit)
            || !self
                .unit(unit)
                .is_some_and(|u| u.disposition() != UnitDisposition::Defeated)
        {
            Some(Halt::MembershipRemoved)
        } else if self.has_offensive_manual_override(plan.id, unit) {
            Some(Halt::ManualOverride)
        } else if self.destination_intents.get(&unit).is_some_and(|i| {
            i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                && Some(i.revision()) != commitment.acknowledged_failure_revision
                && match i.status() {
                    DestinationIntentStatus::Failed { .. } => true,
                    DestinationIntentStatus::WaitingForCombat { combat_id, .. } => {
                        self.combat(combat_id).is_none_or(|combat| {
                            !combat.attackers().any(|p| {
                                p.unit_id() == unit
                                    && matches!(
                                        p.state(),
                                        ParticipantState::Active | ParticipantState::Reserve
                                    )
                            })
                        })
                    }
                    _ => false,
                }
        }) {
            Some(Halt::FailedContact)
        } else if !self.offensive_ready(unit, execution.posture) {
            Some(Halt::InsufficientOrganisation)
        } else {
            None
        };
        if let Some(reason) = halt {
            self.halt_exploitation_unit(plan, execution, unit, reason);
            return;
        }
        if commitment.state == ExploitState::Halted {
            return;
        }
        let Some(position) = self.unit(unit).map(Unit::position) else {
            return;
        };
        let reached = commitment.reached_breach || position == breach.captured;
        let depth = if reached {
            commitment.depth.max(position.distance_to(breach.captured))
        } else {
            commitment.depth
        };
        if let Some(c) = execution.breakthroughs.commitments.get_mut(&unit)
            && (c.depth != depth || c.reached_breach != reached)
        {
            c.depth = depth;
            c.reached_breach = reached;
            execution.breakthroughs.revision = execution.breakthroughs.revision.saturating_add(1);
        }
        if position == breach.objective {
            self.halt_exploitation_unit(plan, execution, unit, Halt::ObjectiveReached);
            return;
        }
        if reached && depth >= commitment.maximum_depth {
            self.halt_exploitation_unit(plan, execution, unit, Halt::DepthLimit);
            return;
        }
        let active_action = self.has_active_offensive_action(plan.id, unit);
        if !active_action && execution.safety.critical_deficit > 0 {
            return; // Retain breach/depth; the same controller is repairing its front.
        }
        let remaining_budget = if active_action {
            0
        } else {
            self.offensive_operational_budget(plan, execution)
        };
        let local = OffensiveExploitationInputs {
            posture: execution.posture,
            generation: inputs.source_generation,
            breach_revision: breach.revision,
            movement_rule_revision: inputs.movement_rule_revision,
            remaining_budget,
            unit: inputs.units.iter().find(|i| i.id == unit).cloned(),
            supporters: self.exploitation_supporter_inputs(
                execution,
                inputs,
                unit,
                breach.responsibility,
            ),
            cells: inputs
                .cells
                .iter()
                .filter(|i| {
                    breach
                        .ribbon
                        .iter()
                        .chain(&commitment.envelope)
                        .any(|c| c.distance_to(i.cell) <= 1)
                })
                .cloned()
                .collect(),
            failed: execution
                .failed_contacts
                .intersection(&commitment.envelope)
                .copied()
                .collect(),
        };
        if commitment.last_inputs.as_ref() == Some(&local) {
            return;
        }
        self.record_work(crate::WorkMetric::OffensiveExploitationReconsiderations, 1);
        if let Some(c) = execution.breakthroughs.commitments.get_mut(&unit) {
            c.last_inputs = Some(local);
        }
        if active_action {
            if let Some(target) = self
                .destination_intents
                .get(&unit)
                .and_then(DestinationIntent::current_destination)
            {
                let (connected, shoulders, support) =
                    self.breach_security(plan, execution, &breach, target, unit);
                if !connected
                    || (!reached
                        && self.control_at(target)
                            != Some(TerritorialControl::Controlled(plan.faction)))
                {
                    self.halt_exploitation_unit(plan, execution, unit, Halt::Disconnected);
                } else if reached
                    && !Self::breach_shoulders_secure(
                        execution.posture,
                        shoulders,
                        support,
                        target.distance_to(breach.captured),
                    )
                {
                    self.halt_exploitation_unit(plan, execution, unit, Halt::UnsafeShoulders);
                }
            }
            return;
        }
        if self.engagement_for_unit(unit).is_some() {
            return;
        }
        if remaining_budget == 0 {
            return;
        }
        let target = if !reached {
            let cells = commitment
                .envelope
                .iter()
                .copied()
                .filter(|c| {
                    self.control_at(*c) == Some(TerritorialControl::Controlled(plan.faction))
                })
                .collect::<BTreeSet<_>>();
            self.record_work(crate::WorkMetric::OffensiveExploitationPathRequests, 1);
            match crate::movement::plan_advance_route_in_cells(
                self,
                unit,
                position,
                breach.captured,
                crate::UNBOUNDED_ROUTE_HORIZON,
                Some(&cells),
            ) {
                Ok(AdvanceRoutePlan::Found(route)) => route.peaceful_route().path().get(1).copied(),
                _ => None,
            }
        } else {
            position
                .checked_neighbours()
                .into_iter()
                .flatten()
                .filter(|cell| {
                    commitment.envelope.contains(cell)
                        && cell.distance_to(breach.captured) <= commitment.maximum_depth
                        && cell.distance_to(breach.objective)
                            < position.distance_to(breach.objective)
                        && !execution.failed_contacts.contains(cell)
                        && self.map.get(*cell).is_some_and(|t| t.is_traversable())
                })
                .min_by_key(|cell| {
                    (
                        self.estimate_enemy_strength(plan.faction, *cell)
                            .defence_power,
                        cell.distance_to(breach.objective),
                        *cell,
                    )
                })
        };
        let Some(target) = target else {
            self.halt_exploitation_unit(plan, execution, unit, Halt::NoLegalApproach);
            return;
        };
        let (connected, shoulders, support) =
            self.breach_security(plan, execution, &breach, target, unit);
        if !connected {
            self.halt_exploitation_unit(plan, execution, unit, Halt::Disconnected);
            return;
        }
        if reached
            && !Self::breach_shoulders_secure(
                execution.posture,
                shoulders,
                support,
                target.distance_to(breach.captured),
            )
        {
            self.halt_exploitation_unit(plan, execution, unit, Halt::UnsafeShoulders);
            return;
        }
        match self.issue_breakthrough_step(
            plan,
            execution,
            BreakthroughStep {
                primary: unit,
                target,
                responsibility: breach.responsibility,
                exploitation: true,
            },
            members,
        ) {
            Ok(issued) => {
                handled.extend(issued);
                if let Some(c) = execution.breakthroughs.commitments.get_mut(&unit)
                    && c.state != ExploitState::Exploiting
                {
                    c.state = ExploitState::Exploiting;
                    execution.breakthroughs.revision =
                        execution.breakthroughs.revision.saturating_add(1);
                }
            }
            Err(reason) => self.halt_exploitation_unit(plan, execution, unit, reason),
        }
    }

    /// One adjacent step through existing admission/combat/movement authority.
    /// Group construction is greedy, local, responsibility-bound and capped.
    fn issue_breakthrough_step(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        step: BreakthroughStep,
        members: &BTreeSet<UnitId>,
    ) -> Result<BTreeSet<UnitId>, Halt> {
        let BreakthroughStep {
            primary,
            target,
            responsibility,
            exploitation,
        } = step;
        if execution.safety.holds.contains_key(&primary) || execution.safety.critical_deficit > 0 {
            return Err(Halt::NoLegalApproach);
        }
        if self
            .secondary_frontage_contact_cells(plan.source)
            .contains(&target)
        {
            return Err(Halt::NoLegalApproach);
        }
        if execution.failed_contacts.contains(&target) {
            return Err(Halt::FailedContact);
        }
        // A reviewed multi-lane point order has explicit terminal
        // responsibilities. A branch's retained breach ribbon can include
        // several such lanes, but must not grant its reserve or widening
        // element permission to skip a shoulder or enter another hostile axis.
        let cohesive = self.cohesive_tactical_advance(plan);
        let held_targets = if cohesive {
            self.tactical_held_targets(plan)
        } else {
            BTreeSet::new()
        };
        if cohesive {
            let Some(participant) = execution
                .participants
                .iter()
                .find(|p| p.unit_id == primary)
                .filter(|p| members.contains(&p.unit_id) && p.lane.contains(&target))
            else {
                return Err(Halt::NoLegalApproach);
            };
            if !self.tactical_step_supported(plan, participant, target, &held_targets) {
                return Err(Halt::UnsafeShoulders);
            }
        }
        let Some(position) = self.unit(primary).map(Unit::position) else {
            return Err(Halt::MembershipRemoved);
        };
        if position.distance_to(target) != 1 {
            return Err(Halt::NoLegalApproach);
        }
        self.record_work(crate::WorkMetric::OffensiveLocalTargets, 1);
        let rules = execution.posture.rules();
        let budget = self.offensive_operational_budget(plan, execution);
        if budget == 0 {
            return Err(Halt::NoLegalApproach);
        }
        let mut issued = BTreeSet::new();
        if self.coordinate_has_hostile_occupant_for(primary, target) {
            self.record_work(crate::WorkMetric::OffensiveCandidateGroups, 1);
            let mut group = execution
                .participants
                .iter()
                .filter(|p| {
                    p.responsibility == responsibility
                        && (!cohesive
                            || (p.lane.contains(&target)
                                && self.tactical_step_supported(plan, p, target, &held_targets)))
                        && !execution.safety.holds.contains_key(&p.unit_id)
                        && members.contains(&p.unit_id)
                        && p.status != Status::Removed
                        && p.status != Status::Failed
                        && if let Some(commitment) =
                            execution.breakthroughs.commitments.get(&p.unit_id)
                        {
                            execution.breakthroughs.is_committed(p.unit_id)
                                && commitment.envelope.contains(&target)
                                && execution
                                    .breakthroughs
                                    .breaches
                                    .iter()
                                    .find(|b| b.id == commitment.breach_id)
                                    .is_some_and(|b| {
                                        target.distance_to(b.captured) <= commitment.maximum_depth
                                    })
                        } else {
                            !execution.reserves.selected.contains(&p.unit_id)
                                && p.lane.iter().any(|cell| cell.distance_to(target) <= 1)
                        }
                        && self.offensive_ready(p.unit_id, execution.posture)
                        && !self.has_offensive_manual_override(plan.id, p.unit_id)
                        && !self.has_active_offensive_action(plan.id, p.unit_id)
                        && self.attack_eligibility(p.unit_id, target).is_ok()
                })
                .map(|p| p.unit_id)
                .collect::<Vec<_>>();
            group.sort_by_key(|unit| (*unit != primary, *unit));
            group.truncate(budget.min(rules.maximum_local_attackers));
            if !group.contains(&primary)
                || (cohesive
                    && !self.coverage_removal_safe(
                        plan.source,
                        self.defensive.records.get(&plan.source),
                        &group.iter().copied().collect(),
                    ))
            {
                return Err(Halt::NoLegalApproach);
            }
            let friendly = self.estimate_friendly_attack(&group, target);
            let enemy = self.estimate_enemy_strength(plan.faction, target);
            if u64::from(friendly.attack_power) * 100
                < u64::from(enemy.defence_power) * u64::from(rules.required_ratio_percent)
            {
                if let Some(p) = execution
                    .participants
                    .iter_mut()
                    .find(|p| p.unit_id == primary)
                {
                    p.decision = Decision {
                        target: Some(target),
                        friendly,
                        enemy,
                        required_ratio_percent: rules.required_ratio_percent,
                        reason: Reason::InsufficientEstimatedStrength,
                        ..Decision::default()
                    };
                }
                return Err(Halt::ExcessiveOpposition);
            }
            let result = self.issue_attack_order(
                &group,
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
                    p.status = Status::Advancing;
                    p.decision = Decision {
                        role: if unit == primary {
                            Role::Attack
                        } else {
                            Role::Support
                        },
                        reason: Reason::Favourable,
                        target: Some(target),
                        friendly,
                        enemy,
                        required_ratio_percent: rules.required_ratio_percent,
                        ..Decision::default()
                    };
                }
                issued.insert(unit);
            }
            if !issued.contains(&primary) {
                return Err(Halt::NoLegalApproach);
            }
        } else {
            if cohesive
                && !self.coverage_removal_safe(
                    plan.source,
                    self.defensive.records.get(&plan.source),
                    &BTreeSet::from([primary]),
                )
            {
                return Err(Halt::NoLegalApproach);
            }
            self.record_work(
                if exploitation {
                    crate::WorkMetric::OffensiveExploitationPathRequests
                } else {
                    crate::WorkMetric::OffensivePathRequests
                },
                1,
            );
            let cells = BTreeSet::from([position, target]);
            let Ok(AdvanceRoutePlan::Found(route)) = crate::movement::plan_advance_route_in_cells(
                self,
                primary,
                position,
                target,
                crate::UNBOUNDED_ROUTE_HORIZON,
                Some(&cells),
            ) else {
                return Err(Halt::NoLegalApproach);
            };
            self.install_offensive_intent(plan, primary, target);
            self.apply_planned_destination_leg(
                primary,
                &route,
                DestinationIntentSource::OffensivePlan { plan_id: plan.id },
            );
            if let Some(p) = execution
                .participants
                .iter_mut()
                .find(|p| p.unit_id == primary)
            {
                p.status = Status::Advancing;
                p.decision = Decision {
                    role: Role::Attack,
                    reason: Reason::Favourable,
                    target: Some(target),
                    required_ratio_percent: rules.required_ratio_percent,
                    ..Decision::default()
                };
            }
            issued.insert(primary);
        }
        Ok(issued)
    }

    fn offensive_operational_budget(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
    ) -> usize {
        let count = execution
            .participants
            .iter()
            .filter(|p| p.status != Status::Removed)
            .count();
        let active = execution
            .participants
            .iter()
            .filter(|p| self.has_active_offensive_action(plan.id, p.unit_id))
            .count();
        (count * usize::from(execution.posture.rules().commitment_percent))
            .div_ceil(100)
            .saturating_sub(active)
    }

    fn exploitation_supporter_inputs(
        &self,
        execution: &OffensiveExecution,
        inputs: &OffensivePlannerInputs,
        primary: UnitId,
        responsibility: FormationId,
    ) -> Vec<(crate::offensive::OffensivePlannerUnitInput, Status)> {
        let Some(origin) = self.unit(primary).map(Unit::position) else {
            return Vec::new();
        };
        execution
            .participants
            .iter()
            .filter(|p| p.responsibility == responsibility)
            .filter_map(|p| {
                inputs
                    .units
                    .iter()
                    .find(|i| i.id == p.unit_id)
                    .map(|i| (i, p.status))
            })
            .filter(|(i, _)| i.position.is_some_and(|cell| cell.distance_to(origin) <= 2))
            .map(|(i, status)| (i.clone(), status))
            .collect()
    }
}

#[cfg(test)]
mod tactical_lane_tests {
    use super::*;
    use crate::{TacticalAdvanceMode, build_northern_italy_free_play};
    use ech_core::imported_map::ImportedMap;

    #[test]
    #[ignore = "requires installed Northern Italy V3 assets"]
    fn cohesive_breakthrough_cannot_widen_outside_reviewed_lane() {
        let assets =
            std::env::var_os("ECH_V3_ASSET_DIR").expect("set installed V3 asset directory");
        let data = ImportedMap::load(std::path::Path::new(&assets)).unwrap();
        let rivers = crate::RiverCrossings::from_imported(
            &data.rivers,
            &data.map,
            crate::RiverCrossingRules::v1(),
        )
        .unwrap();
        let mut state = build_northern_italy_free_play(data.map, rivers).unwrap();
        let faction = FactionId::SideA;
        let owner = FormationId::new(110);
        let review = state
            .preview_formation_advance_with_mode(
                owner,
                faction,
                MicroHexCoord::new(2, 5),
                false,
                TacticalAdvanceMode::Broad,
            )
            .unwrap();
        let actor = state.unique_country_for_faction(faction).unwrap();
        let CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated {
            source,
            ..
        }) = state
            .apply_country_command(actor, &review.command())
            .unwrap()
        else {
            panic!("explicit broad order refused");
        };
        let plan = state
            .offensive_plan(
                state
                    .objective_for_source(source)
                    .unwrap()
                    .offensive_plan
                    .unwrap(),
            )
            .unwrap()
            .clone();
        assert!(state.cohesive_tactical_advance(&plan));
        let mut execution = plan.execution.clone();
        execution.safety = Default::default();
        let members = execution
            .participants
            .iter()
            .map(|p| p.unit_id)
            .collect::<BTreeSet<_>>();
        for &id in &members {
            state.clear_order_for_engagement(id);
        }
        assert!(state.offensive_operational_budget(&plan, &execution) > 0);
        let (primary, responsibility, target) = execution
            .participants
            .iter()
            .find_map(|p| {
                let origin = state.unit(p.unit_id)?.position();
                origin
                    .checked_neighbours()?
                    .into_iter()
                    .find(|&cell| {
                        !p.lane.contains(&cell)
                            && state.coverage_friendly_cell(faction, cell)
                            && state
                                .map()
                                .get(cell)
                                .is_some_and(|tile| tile.is_traversable())
                            && state
                                .remaining_capacity(cell, faction)
                                .is_some_and(|capacity| {
                                    capacity.value()
                                        >= state.unit(p.unit_id).unwrap().stack_cost().value()
                                })
                    })
                    .map(|cell| (p.unit_id, p.responsibility, cell))
            })
            .expect("an adjacent traversable friendly cell outside the reviewed lane");
        let before = state.clone();
        let before_execution = execution.clone();
        let result = state.issue_breakthrough_step(
            &plan,
            &mut execution,
            BreakthroughStep {
                primary,
                target,
                responsibility,
                exploitation: false,
            },
            &members,
        );
        assert_eq!(result, Err(Halt::NoLegalApproach));
        assert_eq!(state, before);
        assert_eq!(execution, before_execution);
    }
}
