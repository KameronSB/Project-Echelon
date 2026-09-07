//! Local formation coordination. All retained decisions and retry inputs live
//! in OffensiveExecution; the planner has no disposable decision-making cache.
use super::*;
use crate::offensive::{
    OffensivePlannerCellInput, OffensivePlannerInputs, OffensivePlannerUnitInput,
};
use crate::{
    EnemyStrengthEstimate, FriendlyAttackEstimate, OffensiveDecisionReason as Reason,
    OffensiveExecution, OffensiveExposure as Exposure, OffensiveLocalDecision as Decision,
    OffensiveLocalRole as Role, OffensiveParticipant, OffensiveParticipantStatus as Status,
    OffensivePlan, OffensivePlanCommandResult, OffensivePlanId, OffensivePlanRejection,
    OffensivePosture,
};

struct LocalStep {
    participant: usize,
    target: MicroHexCoord,
    duration: TravelTicks,
}

struct LocalAttack {
    primary: usize,
    participants: Vec<usize>,
    decision: Decision,
}

impl GameState {
    pub(crate) fn set_offensive_posture(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        posture: OffensivePosture,
    ) -> OffensivePlanCommandResult {
        let Some(plan) = self.offensive_plan(id) else {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::UnknownPlan);
        };
        if plan.faction != faction {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::WrongFaction);
        }
        if plan.execution.posture != posture {
            let mut execution = plan.execution.clone();
            execution.posture = posture;
            execution.last_inputs = None;
            let source = plan.source;
            self.store_offensive_execution(id, execution);
            self.wake_offensive_source(source);
        }
        OffensivePlanCommandResult::PostureChanged(id)
    }

    /// Temporary sandbox observation adapter. Only this boundary reads enemy
    /// combat attributes. Replace/refine it with faction intelligence later.
    /// Combat currently has no terrain defence modifier or Organisation multiplier.
    pub fn estimate_enemy_strength(
        &self,
        faction: FactionId,
        target: MicroHexCoord,
    ) -> EnemyStrengthEstimate {
        let defenders =
            if let Some(combat) = self.active_combat_at(target).and_then(|id| self.combat(id)) {
                if combat.defending_faction() == faction {
                    return EnemyStrengthEstimate::default();
                }
                combat
                    .active_defenders()
                    .map(CombatParticipant::unit_id)
                    .collect::<Vec<_>>()
            } else {
                self.occupants_at(target)
                    .iter()
                    .copied()
                    .filter(|id| {
                        self.units.get(id).is_some_and(|unit| {
                            unit.faction() != faction
                                && unit.is_organised_combat_unit()
                                && self.engagement_for_unit(*id).is_none()
                        })
                    })
                    .take(usize::from(
                        self.combat_rules.maximum_active_defenders.value(),
                    ))
                    .collect()
            };
        EnemyStrengthEstimate {
            defence_power: aggregate_combat_value(&self.units, &defenders, false),
            known_defenders: defenders.len(),
        }
    }

    /// Estimates the same active slots, Strength scaling and axis pressure that
    /// actual admission/resolution use. Reserves contribute no immediate power.
    pub fn estimate_friendly_attack(
        &self,
        submitted: &[UnitId],
        target: MicroHexCoord,
    ) -> FriendlyAttackEstimate {
        let mut active = Vec::new();
        let mut axes = BTreeMap::<HexDirection, usize>::new();
        if let Some(combat) = self.active_combat_at(target).and_then(|id| self.combat(id)) {
            for p in combat.active_attackers() {
                if let Some(axis) = p.axis() {
                    active.push(p.unit_id());
                    *axes.entry(axis).or_default() += 1;
                }
            }
        }
        for (id, eligibility) in self.attack_eligibilities(submitted, target) {
            let Ok(eligibility) = eligibility else {
                continue;
            };
            if active.len() >= usize::from(self.combat_rules.maximum_active_attackers.value()) {
                break;
            }
            let count = axes.entry(eligibility.axis).or_default();
            if *count < usize::from(self.combat_rules.maximum_active_attackers_per_axis.value()) {
                active.push(id);
                *count += 1;
            }
        }
        let active_axes = axes.values().filter(|count| **count > 0).count() as u32;
        FriendlyAttackEstimate {
            attack_power: crate::combat::apply_basis_points(
                aggregate_combat_value(&self.units, &active, true),
                self.combat_rules.multi_axis_bonus(active_axes),
            ),
            active_attackers: active.len(),
            active_axes,
        }
    }

    fn offensive_ready(&self, id: UnitId, posture: OffensivePosture) -> bool {
        self.units.get(&id).is_some_and(|unit| {
            unit.is_organised_combat_unit()
                && u32::from(unit.organisation().value()) * 100
                    >= u32::from(unit.maximum_organisation().value())
                        * u32::from(posture.rules().minimum_organisation_percent)
        })
    }

    /// Six neighbours of the next cell and of its origin only. Friendly rear
    /// connection is mandatory. Shoulders or nearby organised peers support
    /// narrow progress; an isolated projection is never legal under any posture.
    pub fn offensive_exposure(
        &self,
        faction: FactionId,
        participant: &OffensiveParticipant,
        target: MicroHexCoord,
    ) -> Exposure {
        let Some(unit) = self.units.get(&participant.unit_id) else {
            return Exposure::Disconnected;
        };
        let origin = unit.position();
        let friendly =
            |cell| self.control_at(cell) == Some(TerritorialControl::Controlled(faction));
        let Some(neighbours) = target.checked_neighbours() else {
            return Exposure::Disconnected;
        };
        let depth = target.distance_to(participant.source_anchor);
        let connected = friendly(origin)
            && neighbours
                .iter()
                .any(|cell| friendly(*cell) && cell.distance_to(participant.source_anchor) < depth);
        if !connected && !friendly(target) {
            return Exposure::Disconnected;
        }
        if friendly(target) || depth <= 1 {
            return Exposure::Supported;
        }
        let shoulders = neighbours
            .iter()
            .filter(|cell| **cell != origin && friendly(**cell))
            .count();
        if shoulders >= 2 {
            return Exposure::Supported;
        }
        let peers = origin
            .checked_neighbours()
            .into_iter()
            .flatten()
            .chain([origin])
            .flat_map(|cell| self.occupants_at(cell))
            .any(|id| {
                *id != participant.unit_id
                    && self.units.get(id).is_some_and(|other| {
                        other.faction() == faction && other.is_organised_combat_unit()
                    })
            });
        if shoulders >= 1 || peers {
            Exposure::Exposed
        } else {
            Exposure::DangerouslyExposed
        }
    }

    pub(super) fn offensive_planner_inputs(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
    ) -> OffensivePlannerInputs {
        let members = self
            .oob
            .effective_descendant_unit_ids(plan.owner, self.clock.elapsed())
            .into_iter()
            .collect::<BTreeSet<_>>();
        let cells = execution
            .participants
            .iter()
            .flat_map(|p| p.lane.iter().copied())
            .flat_map(|cell| {
                std::iter::once(cell).chain(cell.checked_neighbours().into_iter().flatten())
            })
            .filter(|cell| self.map.get(*cell).is_some())
            .collect::<BTreeSet<_>>();
        OffensivePlannerInputs {
            posture: execution.posture,
            source_generation: self.front_line_effective_generation(plan.source),
            units: execution
                .participants
                .iter()
                .map(|p| {
                    let unit = self.units.get(&p.unit_id);
                    OffensivePlannerUnitInput {
                        id: p.unit_id,
                        position: unit.map(Unit::position),
                        strength: unit.map_or(0, |u| u.strength().value()),
                        ready: self.offensive_ready(p.unit_id, execution.posture),
                        organised: unit.is_some_and(Unit::is_organised_combat_unit),
                        member: members.contains(&p.unit_id)
                            && self.front_line_assignment_by_unit.get(&p.unit_id)
                                == Some(&plan.source),
                        engagement: self.engagement_for_unit(p.unit_id),
                        movement: self
                            .orders
                            .get(&p.unit_id)
                            .map(|o| (o.revision(), o.status())),
                        intent: self
                            .destination_intents
                            .get(&p.unit_id)
                            .map(|i| (i.revision(), i.status())),
                    }
                })
                .collect(),
            cells: cells
                .into_iter()
                .map(|cell| OffensivePlannerCellInput {
                    cell,
                    control: self.control_at(cell),
                    occupants: self.occupants_at(cell).to_vec(),
                    organised_friends: self
                        .occupants_at(cell)
                        .iter()
                        .filter(|id| {
                            self.units.get(id).is_some_and(|u| {
                                u.faction() == plan.faction && u.is_organised_combat_unit()
                            })
                        })
                        .count(),
                    enemy: self.estimate_enemy_strength(plan.faction, cell),
                    combat: self
                        .active_combat_at(cell)
                        .and_then(|id| self.combat(id).map(|c| (id, c.revision()))),
                })
                .collect(),
        }
    }

    fn refresh_offensive_role(
        &mut self,
        plan: &OffensivePlan,
        p: &mut OffensiveParticipant,
        member: bool,
    ) -> bool {
        if p.status == Status::Removed {
            return false;
        }
        if !member
            || !self.units.get(&p.unit_id).is_some_and(|unit| {
                unit.disposition() != UnitDisposition::Defeated
                    && unit.role() != UnitRole::Headquarters
            })
        {
            self.release_offensive_participant(plan.id, p.unit_id);
            p.status = Status::Removed;
            p.decision = Decision {
                reason: Reason::Removed,
                ..Decision::default()
            };
            return false;
        }
        let intent = self.destination_intents.get(&p.unit_id);
        let manual = intent.is_some_and(|i| {
            i.status().is_active()
                && i.source() != (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
        }) || self.orders.get(&p.unit_id).is_some_and(|o| {
            o.status().is_active()
                && matches!(
                    o.source(),
                    MovementPlanSource::Direct | MovementPlanSource::GroupArea
                )
        });
        if manual {
            p.status = Status::ManualOverride;
            p.decision = Decision {
                reason: Reason::ManualOverride,
                ..Decision::default()
            };
            return false;
        }
        if p.status == Status::Advancing
            && intent.is_some_and(|i| {
                matches!(
                    i.status(),
                    DestinationIntentStatus::Failed { .. }
                        | DestinationIntentStatus::Cancelled { .. }
                )
            })
        {
            p.status = Status::Failed;
        }
        if p.status == Status::Failed {
            p.decision = Decision {
                reason: Reason::FailedContact,
                ..p.decision.clone()
            };
            p.decision.role = Role::Hold;
            return false;
        }
        if intent.is_some_and(|i| i.status().is_active()) {
            p.status = Status::Advancing;
            return false;
        }
        p.decision = Decision::default();
        if self.engagement_for_unit(p.unit_id).is_some() {
            p.decision.reason = Reason::AlreadyEngaged;
            return false;
        }
        p.status = Status::Stalled;
        true
    }

    pub(super) fn coordinate_offensive(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        inputs: &OffensivePlannerInputs,
    ) {
        let rules = execution.posture.rules();
        // Preserve contact failure before defeated participants are permanently
        // removed and their local role/target diagnostics are cleared.
        execution.failed_contacts.extend(
            execution
                .participants
                .iter()
                .filter(|p| {
                    matches!(p.status, Status::Advancing | Status::Failed)
                        && self
                            .destination_intents
                            .get(&p.unit_id)
                            .is_some_and(|intent| {
                                intent.source()
                                    == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                                    && matches!(
                                        intent.status(),
                                        DestinationIntentStatus::Failed { .. }
                                    )
                            })
                })
                .filter_map(|p| p.decision.target),
        );
        let mut available = BTreeSet::new();
        let mut steps = Vec::new();
        for (index, p) in execution.participants.iter_mut().enumerate() {
            if !self.refresh_offensive_role(
                plan,
                p,
                inputs.units.get(index).is_some_and(|u| u.member),
            ) {
                continue;
            }
            if !self.offensive_ready(p.unit_id, execution.posture) {
                p.decision.reason = Reason::InsufficientOrganisation;
                continue;
            }
            available.insert(index);
            let Some(destination) = p.objectives.iter().copied().find(|cell| {
                self.control_at(*cell) != Some(TerritorialControl::Controlled(plan.faction))
            }) else {
                p.status = Status::Satisfied;
                p.decision.reason = Reason::ObjectiveSatisfied;
                continue;
            };
            let Some(unit) = self.units.get(&p.unit_id) else {
                continue;
            };
            #[cfg(test)]
            {
                *self.destination_intent_route_search_count += 1;
            }
            let route = crate::movement::plan_advance_route_in_cells(
                self,
                p.unit_id,
                unit.position(),
                destination,
                crate::UNBOUNDED_ROUTE_HORIZON,
                Some(&p.lane),
            );
            if let Ok(AdvanceRoutePlan::Found(route)) = route {
                if let Some(target) = route
                    .peaceful_route()
                    .path()
                    .get(1)
                    .copied()
                    .or(route.immediate_contact())
                {
                    steps.push(LocalStep {
                        participant: index,
                        target,
                        duration: route.projected_total_duration(),
                    });
                }
            } else {
                p.decision.reason = if p.lane.contains(&unit.position()) {
                    Reason::NoLegalApproach
                } else {
                    Reason::OutsideLocalResponsibility
                };
            }
        }
        let count = execution
            .participants
            .iter()
            .filter(|p| p.status != Status::Removed)
            .count();
        execution.failed_contacts.extend(
            execution
                .participants
                .iter()
                .filter(|p| p.status == Status::Failed)
                .filter_map(|p| p.decision.target),
        );
        let budget = (count * usize::from(rules.commitment_percent)).div_ceil(100);
        let committed = execution
            .participants
            .iter()
            .filter(|p| p.status == Status::Advancing)
            .count();
        let mut remaining = budget.saturating_sub(committed);
        // Rank distinct local targets by quality, then original frontage order,
        // route cost (terrain), coordinate. No global routes or lane reassignment.
        let mut attacks = steps
            .iter()
            .filter(|step| {
                self.coordinate_has_hostile_occupant_for(
                    execution.participants[step.participant].unit_id,
                    step.target,
                )
            })
            .map(|step| self.local_attack(plan, execution, step, &available, remaining))
            .collect::<Vec<_>>();
        attacks.sort_by_key(|a| {
            let quality = u64::from(a.decision.friendly.attack_power) * 100
                / u64::from(a.decision.enemy.defence_power.max(1));
            (
                a.decision.reason != Reason::Favourable,
                std::cmp::Reverse(quality),
                a.primary,
                a.decision.target,
            )
        });
        for attack in attacks {
            let Some(step) = steps.iter().find(|step| step.participant == attack.primary) else {
                continue;
            };
            if !available.contains(&step.participant) {
                continue;
            }
            let attack = self.local_attack(plan, execution, step, &available, remaining);
            if attack.decision.reason != Reason::Favourable {
                if attack.decision.reason == Reason::NoLegalApproach
                    && matches!(
                        self.attack_eligibility(
                            execution.participants[step.participant].unit_id,
                            step.target
                        ),
                        Err(AttackUnitFailureReason::NoHostileCombatParticipant)
                    )
                {
                    execution.participants[step.participant].status = Status::Failed;
                }
                execution.participants[step.participant].decision = attack.decision;
                continue;
            }
            let ids = attack
                .participants
                .iter()
                .map(|i| execution.participants[*i].unit_id)
                .collect::<Vec<_>>();
            let primary = execution.participants[attack.primary].unit_id;
            let result = self.issue_attack_order(
                &ids,
                step.target,
                AttackOrderProvenance::CoordinatedOffensive { primary },
            );
            for index in attack.participants {
                let p = &mut execution.participants[index];
                p.decision = attack.decision.clone();
                if result.accepted_attackers().any(|id| id == p.unit_id) {
                    let Some(combat_id) = result.combat_id else {
                        continue;
                    };
                    p.decision.role = if index == attack.primary {
                        Role::Attack
                    } else {
                        Role::Support
                    };
                    self.install_offensive_intent(plan, p.unit_id, step.target);
                    if let Some(intent) = self.destination_intents.get_mut(&p.unit_id) {
                        intent.wait_for_combat(combat_id, step.target);
                    }
                    p.status = Status::Advancing;
                    remaining = remaining.saturating_sub(1);
                    available.remove(&index);
                } else {
                    p.decision.reason = Reason::NoLegalApproach;
                    p.status = Status::Failed;
                }
            }
        }
        steps.sort_by_key(|step| (step.participant, step.duration, step.target));
        for step in steps {
            if !available.contains(&step.participant) {
                continue;
            }
            let p = &mut execution.participants[step.participant];
            if self.coordinate_has_hostile_occupant_for(p.unit_id, step.target) {
                continue;
            }
            let exposure = self.offensive_exposure(plan.faction, p, step.target);
            p.decision = Decision {
                target: Some(step.target),
                exposure,
                required_ratio_percent: rules.required_ratio_percent,
                ..Decision::default()
            };
            if !self.offensive_exposure_allowed(plan.faction, p, step.target, execution.posture) {
                p.decision.reason = Reason::ExposedAdvance;
                continue;
            }
            if remaining == 0 {
                p.decision.reason = Reason::FrontageHold;
                continue;
            }
            let Some(position) = self.units.get(&p.unit_id).map(Unit::position) else {
                continue;
            };
            let cells = BTreeSet::from([position, step.target]);
            if let Ok(AdvanceRoutePlan::Found(route)) = crate::movement::plan_advance_route_in_cells(
                self,
                p.unit_id,
                position,
                step.target,
                crate::UNBOUNDED_ROUTE_HORIZON,
                Some(&cells),
            ) {
                self.install_offensive_intent(plan, p.unit_id, step.target);
                self.apply_planned_destination_leg(
                    p.unit_id,
                    &route,
                    DestinationIntentSource::OffensivePlan { plan_id: plan.id },
                );
                p.status = Status::Advancing;
                p.decision.role = Role::Attack;
                p.decision.reason = Reason::Favourable;
                remaining = remaining.saturating_sub(1);
            } else {
                p.decision.reason = Reason::NoLegalApproach;
            }
        }
        execution.planner_revision = execution.planner_revision.saturating_add(1);
    }

    fn offensive_exposure_allowed(
        &self,
        faction: FactionId,
        p: &OffensiveParticipant,
        target: MicroHexCoord,
        posture: OffensivePosture,
    ) -> bool {
        let exposure = self.offensive_exposure(faction, p, target);
        // Aggressive may project two cells beyond its anchor without shoulders;
        // deeper unsupported tendrils remain forbidden under every posture.
        exposure <= posture.rules().maximum_exposure
            && (exposure != Exposure::DangerouslyExposed
                || target.distance_to(p.source_anchor) <= 2)
    }

    fn local_attack(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        step: &LocalStep,
        available: &BTreeSet<usize>,
        budget: usize,
    ) -> LocalAttack {
        let primary = &execution.participants[step.participant];
        let rules = execution.posture.rules();
        let mut participants = available
            .iter()
            .copied()
            .filter(|index| {
                let p = &execution.participants[*index];
                p.source_anchor.distance_to(primary.source_anchor) <= 2
                    && p.lane.iter().any(|cell| cell.distance_to(step.target) <= 1)
                    && self.attack_eligibility(p.unit_id, step.target).is_ok()
            })
            .collect::<Vec<_>>();
        participants.sort_by_key(|i| {
            let p = &execution.participants[*i];
            (
                *i != step.participant,
                !p.lane.contains(&step.target),
                i.abs_diff(step.participant),
                p.unit_id,
            )
        });
        participants.truncate(budget.min(rules.maximum_local_attackers));
        let ids = participants
            .iter()
            .map(|i| execution.participants[*i].unit_id)
            .collect::<Vec<_>>();
        let friendly = self.estimate_friendly_attack(&ids, step.target);
        let enemy = self.estimate_enemy_strength(plan.faction, step.target);
        let exposure = self.offensive_exposure(plan.faction, primary, step.target);
        let reason = if execution.failed_contacts.contains(&step.target) {
            Reason::FailedContact
        } else if !self.offensive_exposure_allowed(
            plan.faction,
            primary,
            step.target,
            execution.posture,
        ) {
            Reason::ExposedAdvance
        } else if budget == 0 {
            Reason::FrontageHold
        } else if !participants.contains(&step.participant) || enemy.known_defenders == 0 {
            Reason::NoLegalApproach
        } else if u64::from(friendly.attack_power) * 100
            < u64::from(enemy.defence_power) * u64::from(rules.required_ratio_percent)
        {
            Reason::InsufficientEstimatedStrength
        } else {
            Reason::Favourable
        };
        LocalAttack {
            primary: step.participant,
            participants,
            decision: Decision {
                target: Some(step.target),
                friendly,
                enemy,
                required_ratio_percent: rules.required_ratio_percent,
                exposure,
                reason,
                role: Role::Hold,
            },
        }
    }

    fn install_offensive_intent(
        &mut self,
        plan: &OffensivePlan,
        unit: UnitId,
        target: MicroHexCoord,
    ) {
        let revision = self
            .destination_intents
            .get(&unit)
            .map_or(1, |i| i.revision().saturating_add(1));
        self.clear_owned_front_line_movement_plan(unit, plan.source);
        self.destination_intents.insert(
            unit,
            DestinationIntent::new(
                unit,
                target,
                self.clock.elapsed(),
                revision,
                DestinationIntentSource::OffensivePlan { plan_id: plan.id },
            ),
        );
        self.active_destination_intent_ids.insert(unit);
        self.mark_assigned_front_line_pending(unit);
    }

    /// A completed local step or won contact returns to formation authority.
    /// Supporters finish at their origin; they never path into the won target.
    pub(super) fn complete_offensive_step(&mut self, unit_id: UnitId) -> Vec<UnitId> {
        self.clear_order_for_engagement(unit_id);
        if let Some(intent) = self.destination_intents.get_mut(&unit_id) {
            intent.complete();
        }
        self.synchronize_destination_intent_index(unit_id);
        self.mark_assigned_front_line_pending(unit_id);
        vec![unit_id]
    }
}
