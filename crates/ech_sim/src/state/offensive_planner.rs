//! Local formation coordination. All retained decisions and retry inputs live
//! in OffensiveExecution; the planner has no disposable decision-making cache.
use super::*;
use crate::offensive::{
    OffensivePlannerCellInput, OffensivePlannerCombatInput, OffensivePlannerInputs,
    OffensivePlannerUnitInput,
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
}

struct LocalAttack {
    primary: usize,
    participants: Vec<usize>,
    decision: Decision,
}

/// A disposable lookup for this single review. Only available, physically
/// adjacent members can support a contact. Recheck availability after each
/// group consumes its members, even when several proposals share an axis.
struct LocalForces {
    positions: BTreeMap<MicroHexCoord, Vec<usize>>,
    tactical: bool,
    cohesive: bool,
    held_targets: BTreeSet<MicroHexCoord>,
}

impl LocalForces {
    fn adjacent(&self, cell: MicroHexCoord) -> impl Iterator<Item = usize> + '_ {
        HexDirection::ALL
            .into_iter()
            .filter_map(move |direction| crate::frontline::offset_coordinate(cell, direction))
            .flat_map(|c| self.positions.get(&c).into_iter().flatten().copied())
    }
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
        self.record_work(crate::WorkMetric::OffensiveEnemyEstimates, 1);
        self.observe_local_enemy_strength(faction, target)
    }

    // The same adapter serves staff observations, which account for their work
    // separately from offensive planner decisions.
    pub(super) fn observe_local_enemy_strength(
        &self,
        faction: FactionId,
        target: MicroHexCoord,
    ) -> EnemyStrengthEstimate {
        let defenders = self.observed_enemy_defenders(faction, target);
        // One observed defending stack may receive the actual adjacent
        // preparation bonus. Publish only its effect on local resistance.
        let (prepared, _) = self.prepared_defence(target, &defenders);
        EnemyStrengthEstimate {
            defence_power: self
                .aggregate_unit_combat_value(&defenders, false)
                .saturating_add(prepared),
            known_defenders: defenders.len(),
        }
    }

    /// The national review can identify armour in the same contact sample
    /// used for strength. It receives no IDs, orders or hidden reserve data.
    pub(super) fn observes_local_armour(&self, faction: FactionId, target: MicroHexCoord) -> bool {
        self.observed_enemy_defenders(faction, target)
            .into_iter()
            .any(|id| {
                self.unit(id)
                    .and_then(Unit::battalion_type)
                    .is_some_and(crate::BattalionType::is_armoured)
            })
    }

    fn observed_enemy_defenders(&self, faction: FactionId, target: MicroHexCoord) -> Vec<UnitId> {
        if let Some(combat) = self.active_combat_at(target).and_then(|id| self.combat(id)) {
            if combat.defending_faction() == faction {
                return Vec::new();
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
        }
    }

    /// Estimates the same active slots, Strength scaling and axis pressure that
    /// actual admission/resolution use. Reserves contribute no immediate power.
    pub fn estimate_friendly_attack(
        &self,
        submitted: &[UnitId],
        target: MicroHexCoord,
    ) -> FriendlyAttackEstimate {
        self.record_work(crate::WorkMetric::OffensiveFriendlyEstimates, 1);
        self.observe_local_friendly_attack(submitted, target)
    }

    pub(super) fn observe_local_friendly_attack(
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
                self.aggregate_attacker_value(&active, target),
                self.combat_rules.multi_axis_bonus(active_axes),
            ),
            active_attackers: active.len(),
            active_axes,
        }
    }

    pub(super) fn offensive_ready(&self, id: UnitId, posture: OffensivePosture) -> bool {
        self.units
            .get(&id)
            .is_some_and(|unit| Self::unit_ready(unit, posture))
    }

    pub(super) fn unit_ready(unit: &Unit, posture: OffensivePosture) -> bool {
        unit.is_organised_combat_unit()
            && u32::from(unit.organisation().value()) * 100
                >= u32::from(unit.maximum_organisation().value())
                    * u32::from(posture.rules().minimum_organisation_percent)
    }

    /// Six neighbours of the next cell and of its origin only. Friendly rear
    /// connection is mandatory. Shoulders or nearby organised peers support
    /// narrow progress; posture separately limits unsupported projection depth.
    pub fn offensive_exposure(
        &self,
        faction: FactionId,
        participant: &OffensiveParticipant,
        target: MicroHexCoord,
    ) -> Exposure {
        self.record_work(crate::WorkMetric::OffensiveExposureEvaluations, 1);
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

    #[cfg(test)]
    pub(super) fn offensive_planner_inputs(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
    ) -> OffensivePlannerInputs {
        self.observe_offensive_inputs(plan, execution, &Self::offensive_lane_cells(execution))
    }

    /// Only the admitted lane geometry is invariant within a single pass.
    /// Re-read every occupant, commitment and mutable watch after coordination.
    pub(super) fn offensive_lane_cells(execution: &OffensiveExecution) -> BTreeSet<MicroHexCoord> {
        execution
            .participants
            .iter()
            .flat_map(|p| p.lane.iter().copied())
            .flat_map(|cell| {
                std::iter::once(cell).chain(cell.checked_neighbours().into_iter().flatten())
            })
            .collect()
    }

    pub(super) fn observe_offensive_inputs(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        lanes: &BTreeSet<MicroHexCoord>,
    ) -> OffensivePlannerInputs {
        let members = self
            .oob
            .effective_descendant_unit_ids(
                self.tactical_advance_owner(plan.id).unwrap_or(plan.owner),
                self.clock.elapsed(),
            )
            .into_iter()
            .collect::<BTreeSet<_>>();
        let cells = lanes
            .iter()
            .copied()
            .chain(execution.breakthroughs.watched_cells())
            .chain(self.enemy_handling_watched_cells(execution))
            .chain(self.offensive_safety_cells(plan, execution))
            .chain(self.offensive_reserve_staging_cells(plan, execution))
            .collect::<BTreeSet<_>>();
        OffensivePlannerInputs {
            formation_reserves: self
                .reserve_input_revisions(execution.participants.iter().map(|p| p.unit_id)),
            coverage: self.derive_coverage_with_offensive_holds(
                plan.source,
                self.defensive.records.get(&plan.source),
                &BTreeSet::new(),
                Some(&execution.safety.holds),
            ),
            enemy_handling: plan.enemy_handling,
            local_task_revision: execution.local_tasks.revision,
            rejoin_cells: execution.local_tasks.rejoin_cells.clone(),
            posture: execution.posture,
            reserve_policy: execution.reserve_policy,
            exploitation_policy: execution.exploitation_policy,
            breakthrough_revision: execution.breakthroughs.revision,
            source_generation: self.front_line_effective_generation(plan.source),
            excluded_frontage_cells: self.secondary_frontage_contact_cells(plan.source),
            movement_rule_revision: self.movement_rule_revision,
            units: execution
                .participants
                .iter()
                .map(|p| {
                    let unit = self.units.get(&p.unit_id);
                    OffensivePlannerUnitInput {
                        id: p.unit_id,
                        position: unit.map(Unit::position),
                        movement_profile: unit.map(Unit::movement_profile),
                        attack_power: self.aggregate_unit_combat_value(&[p.unit_id], true),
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
                .filter(|cell| self.map.get(*cell).is_some())
                .map(|cell| OffensivePlannerCellInput {
                    cell,
                    tile: self.map.get(cell).copied(),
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
                    enemy: if self.occupants_at(cell).iter().any(|id| {
                        self.units
                            .get(id)
                            .is_some_and(|u| u.faction() != plan.faction)
                    }) {
                        self.estimate_enemy_strength(plan.faction, cell)
                    } else {
                        EnemyStrengthEstimate::default()
                    },
                    combat: self
                        .active_combat_at(cell)
                        .and_then(|id| self.combat(id))
                        .map(|combat| OffensivePlannerCombatInput {
                            id: combat.id(),
                            participants: combat
                                .participants()
                                .map(|p| (p.unit_id(), p.state(), p.axis()))
                                .collect(),
                            active_attack_power: self.aggregate_unit_combat_value(
                                &combat
                                    .active_attackers()
                                    .map(CombatParticipant::unit_id)
                                    .collect::<Vec<_>>(),
                                true,
                            ),
                        }),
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
        if self.has_offensive_manual_override(plan.id, p.unit_id) {
            self.offensive_recovery.end_avoidance(plan.id, p.unit_id);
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
            self.record_work(crate::WorkMetric::OffensiveIdenticalIntentsAvoided, 1);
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
        let cohesive = self.cohesive_tactical_advance(plan);
        let held_targets = if cohesive {
            self.tactical_held_targets(plan)
        } else {
            BTreeSet::new()
        };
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
        let groups = self.separated_enemy_groups(plan, execution);
        self.reconcile_enemy_task_endings(plan, execution, &groups);
        let mut safety = self.coordinate_offensive_safety(plan, execution);
        if self.point_objective_for_plan(plan.id).is_some() {
            let primaries = self
                .physical_frontage_observation(plan.source)
                .into_iter()
                .flat_map(|observation| {
                    observation
                        .positions
                        .into_iter()
                        .filter_map(|position| position.primary)
                })
                .collect::<BTreeSet<_>>();
            for participant in &mut execution.participants {
                if primaries.contains(&participant.unit_id) {
                    safety.insert(participant.unit_id);
                    participant.decision.role = Role::Hold;
                    participant.decision.reason = Reason::FrontageSafety;
                }
            }
        }
        for p in &mut execution.participants {
            if self.coherent_reserve_holds(p.unit_id) {
                safety.insert(p.unit_id);
                p.decision.role = Role::Reserve;
                p.decision.reason = Reason::OperationalReserve;
            }
        }
        if cohesive {
            for p in &mut execution.participants {
                if p.objectives.last().is_some_and(|target| {
                    held_targets.contains(target)
                        && self
                            .unit(p.unit_id)
                            .is_some_and(|u| u.position() == *target)
                }) && !self.offensive_hard_commitment(plan, p.unit_id)
                    && !matches!(
                        p.status,
                        Status::Failed | Status::Removed | Status::ManualOverride
                    )
                {
                    safety.insert(p.unit_id);
                    p.status = Status::Satisfied;
                    p.decision.role = Role::Hold;
                    p.decision.reason = Reason::ObjectiveSatisfied;
                }
            }
        }
        self.refresh_operational_reserves(plan, execution, inputs);
        for p in &mut execution.participants {
            if safety.contains(&p.unit_id) && execution.reserves.selected.contains(&p.unit_id) {
                p.decision.role = Role::Reserve;
            }
        }
        if self.offensive_reorganising(plan, execution, inputs) {
            for (index, p) in execution.participants.iter_mut().enumerate() {
                if !self.refresh_offensive_role(
                    plan,
                    p,
                    inputs.units.get(index).is_some_and(|u| u.member),
                ) {
                    continue;
                }
                if !safety.contains(&p.unit_id)
                    && !self.offensive_hard_commitment(plan, p.unit_id)
                    && !matches!(p.status, Status::Removed | Status::Failed)
                {
                    p.decision.role = Role::Hold;
                    p.decision.reason = Reason::InsufficientOrganisation;
                    self.refresh_recovery_candidate(p.unit_id);
                }
            }
            self.record_work(crate::WorkMetric::OffensivePlannerRevisions, 1);
            execution.planner_revision = execution.planner_revision.saturating_add(1);
            return;
        }
        let mut operational = self.coordinate_offensive_breakthroughs(plan, execution, inputs);
        operational.extend(safety);
        let local = self.coordinate_enemy_handling(plan, execution, &operational, groups);
        operational.extend(local);
        let staging = self.stage_offensive_reserves(plan, execution, &operational);
        operational.extend(staging);
        let mut available = BTreeSet::new();
        let mut steps = Vec::new();
        let previous_inputs = execution.last_inputs.as_ref();
        for (index, p) in execution.participants.iter_mut().enumerate() {
            if operational.contains(&p.unit_id) {
                continue;
            }
            self.record_work(crate::WorkMetric::OffensiveParticipantsReconsidered, 1);
            let had_proposal = Self::has_idle_route_proposal(p);
            let previous_decision = p.decision.clone();
            if !self.refresh_offensive_role(
                plan,
                p,
                inputs.units.get(index).is_some_and(|u| u.member),
            ) {
                continue;
            }
            if execution.reserves.selected.contains(&p.unit_id) {
                let decision = Decision {
                    role: Role::Reserve,
                    reason: Reason::OperationalReserve,
                    ..Decision::default()
                };
                if previous_decision != decision {
                    self.record_work(crate::WorkMetric::OffensiveReserveRoleWrites, 1);
                }
                p.decision = decision;
                continue;
            }
            if !self.offensive_ready(p.unit_id, execution.posture) {
                p.decision.reason = Reason::InsufficientOrganisation;
                continue;
            }
            if self.point_objective_for_plan(plan.id).is_some()
                && !self.coverage_removal_safe(
                    plan.source,
                    self.defensive.records.get(&plan.source),
                    &BTreeSet::from([p.unit_id]),
                )
            {
                p.decision.role = Role::Hold;
                p.decision.reason = Reason::FrontageSafety;
                continue;
            }
            available.insert(index);
            let Some(unit) = self.units.get(&p.unit_id) else {
                continue;
            };
            let recovery = self.recovery_corridor(plan.id, p.unit_id);
            let rejoin = execution.local_tasks.rejoin_cells.get(&p.unit_id);
            let mut destinations = if let Some(bridge) = rejoin {
                p.lane
                    .intersection(bridge)
                    .copied()
                    .filter(|cell| self.coverage_friendly_cell(plan.faction, *cell))
                    .collect::<Vec<_>>()
            } else {
                p.objectives
                    .iter()
                    .copied()
                    .find(|cell| {
                        if cohesive {
                            !held_targets.contains(cell)
                        } else {
                            self.control_at(*cell)
                                != Some(TerritorialControl::Controlled(plan.faction))
                        }
                    })
                    .into_iter()
                    .collect()
            };
            destinations.sort_by_key(|cell| (unit.position().distance_to(*cell), *cell));
            if destinations.is_empty() {
                if rejoin.is_some() {
                    p.decision.reason = Reason::OutsideLocalResponsibility;
                } else {
                    p.status = Status::Satisfied;
                    p.decision.reason = Reason::ObjectiveSatisfied;
                }
                continue;
            }
            if rejoin.is_none()
                && recovery.is_none()
                && had_proposal
                && Self::offensive_route_inputs_unchanged(previous_inputs, inputs, p, index)
            {
                self.record_work(crate::WorkMetric::OffensiveRouteProposalsReused, 1);
                if let Some(target) = previous_decision.target {
                    steps.push(LocalStep {
                        participant: index,
                        target,
                    });
                } else {
                    p.decision = previous_decision;
                }
                continue;
            }
            self.record_work(crate::WorkMetric::OffensivePathRequests, 1);
            let rejoin = execution.local_tasks.rejoin_cells.get(&p.unit_id);
            let permitted_lane = (!inputs.excluded_frontage_cells.is_empty()
                || rejoin.is_some()
                || recovery.is_some())
            .then(|| {
                p.lane
                    .iter()
                    .copied()
                    .chain(
                        rejoin
                            .into_iter()
                            .flat_map(|cells| cells.iter().copied())
                            .filter(|cell| {
                                self.control_at(*cell)
                                    == Some(TerritorialControl::Controlled(plan.faction))
                                    && !self.coordinate_has_hostile_occupant_for(p.unit_id, *cell)
                            }),
                    )
                    .chain(recovery.into_iter().flat_map(|(_, shoulder)| {
                        shoulder
                            .iter()
                            .copied()
                            .filter(|&cell| self.coverage_friendly_cell(plan.faction, cell))
                    }))
                    .filter(|cell| !inputs.excluded_frontage_cells.contains(cell))
                    .filter(|cell| {
                        recovery.is_none_or(|(avoid, _)| {
                            *cell != avoid && !execution.failed_contacts.contains(cell)
                        })
                    })
                    .collect()
            });
            // Rejoin is friendly-only and bounded by the retained local domain.
            // A blocked nearest lane cell must not hide another reachable join.
            let friendly_bridge = rejoin.map(|bridge| {
                bridge
                    .iter()
                    .copied()
                    .filter(|cell| {
                        self.coverage_friendly_cell(plan.faction, *cell)
                            && !inputs.excluded_frontage_cells.contains(cell)
                    })
                    .collect::<BTreeSet<_>>()
            });
            let allowed = friendly_bridge
                .as_ref()
                .or(permitted_lane.as_ref())
                .unwrap_or(&p.lane);
            #[cfg(test)]
            {
                *self.destination_intent_route_search_count += 1;
            }
            let route = destinations.into_iter().find_map(|destination| {
                match crate::movement::plan_advance_route_in_cells(
                    self,
                    p.unit_id,
                    unit.position(),
                    destination,
                    crate::UNBOUNDED_ROUTE_HORIZON,
                    Some(allowed),
                ) {
                    Ok(AdvanceRoutePlan::Found(route)) => Some(route),
                    _ => None,
                }
            });
            if let Some(route) = route {
                if let Some(target) = route
                    .peaceful_route()
                    .path()
                    .get(1)
                    .copied()
                    .or(route.immediate_contact())
                {
                    self.record_work(crate::WorkMetric::OffensiveLocalTargets, 1);
                    steps.push(LocalStep {
                        participant: index,
                        target,
                    });
                } else {
                    p.decision.reason = Reason::NoLegalTarget;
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
        // A point operation cannot donate every individually replaceable member
        // of a stack at once. Build one stable jointly safe subset before the
        // existing coordinator estimates and admits local attack groups.
        if self.point_objective_for_plan(plan.id).is_some() {
            let mut donors = BTreeSet::new();
            let candidates = available.iter().copied().collect::<Vec<_>>();
            for index in candidates {
                let id = execution.participants[index].unit_id;
                donors.insert(id);
                if !self.coverage_removal_safe(
                    plan.source,
                    self.defensive.records.get(&plan.source),
                    &donors,
                ) {
                    donors.remove(&id);
                    available.remove(&index);
                    execution.participants[index].decision.reason = Reason::FrontageSafety;
                }
            }
            steps.retain(|step| available.contains(&step.participant));
        }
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
        // Rank local targets by quality, original frontage order and coordinate.
        // Route search already accounts for terrain within each fixed lane.
        let tactical = self.is_tactical_point(plan.id);
        let mut forces = LocalForces {
            positions: BTreeMap::new(),
            tactical,
            cohesive,
            held_targets,
        };
        let contacts = steps
            .iter()
            .filter(|step| {
                self.coordinate_has_hostile_occupant_for(
                    execution.participants[step.participant].unit_id,
                    step.target,
                )
            })
            .collect::<Vec<_>>();
        if !contacts.is_empty() {
            for &index in &available {
                if let Some(cell) = inputs.units.get(index).and_then(|u| u.position) {
                    forces.positions.entry(cell).or_default().push(index);
                }
            }
        }
        let mut attacks = contacts
            .into_iter()
            .map(|step| self.local_attack(plan, execution, step, &available, remaining, &forces))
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
        let mut selection_changed = false;
        for attack in attacks {
            let Some(step) = steps.iter().find(|step| step.participant == attack.primary) else {
                continue;
            };
            if !available.contains(&step.participant) {
                continue;
            }
            let mut attack = if selection_changed {
                self.local_attack(plan, execution, step, &available, remaining, &forces)
            } else {
                attack
            };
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
                    attack.decision.reason = Reason::FailedContact;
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
            if self.point_objective_for_plan(plan.id).is_some()
                && !self.coverage_removal_safe(
                    plan.source,
                    self.defensive.records.get(&plan.source),
                    &ids.iter().copied().collect(),
                )
            {
                execution.participants[attack.primary].decision.reason = Reason::FrontageSafety;
                continue;
            }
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
                    selection_changed = true;
                } else {
                    p.decision.reason = Reason::NoLegalApproach;
                    p.status = Status::Failed;
                }
            }
        }
        let mut advancing = BTreeSet::new();
        let mut inbound = BTreeMap::<MicroHexCoord, u16>::new();
        if tactical {
            // Spend the existing commitment budget on one leading element per
            // effective branch before sending follow-on elements. A moving
            // member keeps its place. Use only retained attack power (including
            // supply), watched terrain, contact friction and crossing costs.
            for p in &execution.participants {
                if p.status == Status::Advancing {
                    advancing.insert((
                        if cohesive {
                            plan.owner
                        } else {
                            p.responsibility
                        },
                        if cohesive {
                            p.objectives.last().copied()
                        } else {
                            None
                        },
                    ));
                }
                // Include still-moving staging and safety orders, even before
                // a lead is chosen. Other formations remain under ordinary
                // stack admission and are never read through unwatched orders.
                if let Some(cell) = self
                    .order(p.unit_id)
                    .filter(|order| {
                        order.status().is_active()
                            && order.source()
                                == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
                    })
                    .and_then(MovementOrder::destination)
                    && let Some(unit) = self.unit(p.unit_id)
                    && unit.position() != cell
                {
                    let load = inbound.entry(cell).or_default();
                    *load = load.saturating_add(unit.stack_cost().value());
                }
            }
            steps.retain(|s| {
                available.contains(&s.participant)
                    && !self.coordinate_has_hostile_occupant_for(
                        execution.participants[s.participant].unit_id,
                        s.target,
                    )
            });
            steps.sort_by_cached_key(|step| {
                let p = &execution.participants[step.participant];
                let input = inputs.units.get(step.participant);
                let time = input
                    .and_then(|u| u.position)
                    .and_then(|from| self.adjacent_travel_cost(p.unit_id, from, step.target))
                    .map_or(u64::MAX, |cost| cost.total.value());
                let distance = p
                    .objectives
                    .first()
                    .map_or(u64::MAX, |target| step.target.distance_to(*target));
                (
                    distance,
                    time,
                    std::cmp::Reverse(input.map_or(0, |u| u.attack_power)),
                    p.unit_id,
                )
            });
            let mut led = advancing.clone();
            let leads = steps
                .iter()
                .filter_map(|s| {
                    let p = &execution.participants[s.participant];
                    led.insert((
                        if cohesive {
                            plan.owner
                        } else {
                            p.responsibility
                        },
                        if cohesive {
                            p.objectives.last().copied()
                        } else {
                            None
                        },
                    ))
                    .then_some(s.participant)
                })
                .collect::<BTreeSet<_>>();
            steps.sort_by_key(|s| !leads.contains(&s.participant));
        } else {
            steps.sort_by_key(|step| (step.participant, step.target));
        }
        for step in steps {
            if !available.contains(&step.participant) {
                continue;
            }
            let p = &mut execution.participants[step.participant];
            if self.point_objective_for_plan(plan.id).is_some()
                && !self.coverage_removal_safe(
                    plan.source,
                    self.defensive.records.get(&plan.source),
                    &BTreeSet::from([p.unit_id]),
                )
            {
                p.decision.reason = Reason::FrontageSafety;
                continue;
            }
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
            let rejoining = execution.local_tasks.rejoin_cells.contains_key(&p.unit_id)
                && self.coverage_friendly_cell(plan.faction, step.target);
            if !rejoining
                && (!self.offensive_exposure_allowed(
                    plan.faction,
                    p,
                    step.target,
                    execution.posture,
                ) || (cohesive
                    && !self.tactical_step_supported(plan, p, step.target, &forces.held_targets)))
            {
                p.decision.reason = Reason::ExposedAdvance;
                continue;
            }
            if remaining == 0 && !rejoining {
                p.decision.reason = Reason::FrontageHold;
                continue;
            }
            let Some(unit) = self.units.get(&p.unit_id) else {
                continue;
            };
            let position = unit.position();
            // A pending approach does not yet consume physical stack points.
            // Reserve its space locally until the next watched change. Actual
            // movement still validates each entry and owns all travel timing.
            let cost = unit.stack_cost().value();
            if tactical
                && !rejoining
                && inbound
                    .get(&step.target)
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(cost)
                    > self
                        .remaining_capacity(step.target, plan.faction)
                        .map_or(0, |v| v.value())
            {
                p.decision.reason = Reason::NoLegalApproach;
                continue;
            }
            let cells = BTreeSet::from([position, step.target]);
            self.record_work(crate::WorkMetric::OffensivePathRequests, 1);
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
                p.decision.role = if tactical {
                    let load = inbound.entry(step.target).or_default();
                    *load = load.saturating_add(cost);
                    if advancing.insert((
                        if cohesive {
                            plan.owner
                        } else {
                            p.responsibility
                        },
                        if cohesive {
                            p.objectives.last().copied()
                        } else {
                            None
                        },
                    )) {
                        Role::Attack
                    } else {
                        Role::Support
                    }
                } else {
                    Role::Attack
                };
                p.decision.reason = if execution.local_tasks.rejoin_cells.contains_key(&p.unit_id) {
                    Reason::RejoiningObjective
                } else {
                    Reason::Favourable
                };
                remaining = remaining.saturating_sub(1);
            } else {
                p.decision.reason = Reason::NoLegalApproach;
            }
        }
        // Terminal contact diagnostics and their target latch publish together;
        // no later unrelated planner wakeup is needed to finish the transition.
        execution.failed_contacts.extend(
            execution
                .participants
                .iter()
                .filter(|p| p.status == Status::Failed)
                .filter_map(|p| p.decision.target),
        );
        self.record_work(crate::WorkMetric::OffensivePlannerRevisions, 1);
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

    /// A temporary duty can end without changing a single cell in the lane.
    /// Reserve, recovery and safety holds never queried an ordinary approach.
    /// Only retain an actual step or the negative result of a route query.
    fn has_idle_route_proposal(participant: &OffensiveParticipant) -> bool {
        let decision = &participant.decision;
        participant.status == Status::Stalled
            && decision.role == Role::Hold
            && match decision.target {
                Some(_) => matches!(
                    decision.reason,
                    Reason::FrontageHold
                        | Reason::InsufficientEstimatedStrength
                        | Reason::ExposedAdvance
                        | Reason::NoLegalApproach
                        | Reason::FailedContact
                ),
                None => matches!(
                    decision.reason,
                    Reason::NoLegalTarget
                        | Reason::NoLegalApproach
                        | Reason::OutsideLocalResponsibility
                ),
            }
    }

    /// Reuse a proposal only when every queried local route input is equal.
    /// Fixed lane/objective allocation and immutable unit faction/stack role
    /// survive this execution; control chooses the first outstanding objective,
    /// lane occupancy controls capacity and the neighbour shell controls friction.
    /// Strength, combat scheduling, and distant frontage changes do not reroute.
    fn offensive_route_inputs_unchanged(
        previous: Option<&OffensivePlannerInputs>,
        current: &OffensivePlannerInputs,
        participant: &OffensiveParticipant,
        index: usize,
    ) -> bool {
        let Some(previous) = previous else {
            return false;
        };
        let (Some(before), Some(after)) = (previous.units.get(index), current.units.get(index))
        else {
            return false;
        };
        if previous.rejoin_cells.get(&participant.unit_id)
            != current.rejoin_cells.get(&participant.unit_id)
            || previous.movement_rule_revision != current.movement_rule_revision
            || previous
                .excluded_frontage_cells
                .intersection(&participant.lane)
                .ne(current
                    .excluded_frontage_cells
                    .intersection(&participant.lane))
            || before.position != after.position
            || before.movement_profile != after.movement_profile
            || before.ready != after.ready
            || before.organised != after.organised
            || before.member != after.member
            || before.engagement != after.engagement
            || before.movement != after.movement
            || before.intent != after.intent
            || previous.cells.len() != current.cells.len()
        {
            return false;
        }
        previous
            .cells
            .iter()
            .zip(&current.cells)
            .all(|(before, after)| {
                before.cell == after.cell
                    && ((before.tile == after.tile
                        && before.control == after.control
                        && before.occupants == after.occupants)
                        || !participant
                            .lane
                            .iter()
                            .any(|cell| cell.distance_to(after.cell) <= 1))
            })
    }

    fn local_attack(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        step: &LocalStep,
        available: &BTreeSet<usize>,
        budget: usize,
        forces: &LocalForces,
    ) -> LocalAttack {
        self.record_work(crate::WorkMetric::OffensiveCandidateGroups, 1);
        let primary = &execution.participants[step.participant];
        let rules = execution.posture.rules();
        let mut participants = forces
            .adjacent(step.target)
            .filter(|i| available.contains(i))
            .filter(|index| {
                let p = &execution.participants[*index];
                p.source_anchor.distance_to(primary.source_anchor) <= 2
                    && p.lane.iter().any(|cell| cell.distance_to(step.target) <= 1)
                    && (p.lane.contains(&step.target)
                        || (!forces.cohesive
                            && self.recovery_corridor(plan.id, p.unit_id).is_none()))
                    && self.attack_eligibility(p.unit_id, step.target).is_ok()
            })
            .collect::<Vec<_>>();
        participants.sort_by_key(|i| {
            let p = &execution.participants[*i];
            (
                *i != step.participant,
                !p.lane.contains(&step.target),
                forces.tactical && p.responsibility != primary.responsibility,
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
        ) || (forces.cohesive
            && !self.tactical_step_supported(plan, primary, step.target, &forces.held_targets))
        {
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

    pub(super) fn install_offensive_intent(
        &mut self,
        plan: &OffensivePlan,
        unit: UnitId,
        target: MicroHexCoord,
    ) {
        if self.destination_intents.get(&unit).is_some_and(|intent| {
            intent.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                && intent.status().is_active()
                && intent.current_destination() == Some(target)
        }) {
            self.record_work(crate::WorkMetric::OffensiveIdenticalIntentsAvoided, 1);
            return;
        }
        self.record_work(crate::WorkMetric::OffensiveIntentWrites, 1);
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
        if let Some(&plan) = self.offensive.controllers.get(&unit_id) {
            self.complete_recovery_transit(plan, unit_id);
        }
        self.clear_order_for_engagement(unit_id);
        if let Some(intent) = self.destination_intents.get_mut(&unit_id) {
            intent.complete();
        }
        self.synchronize_destination_intent_index(unit_id);
        self.mark_assigned_front_line_pending(unit_id);
        self.request_operational_reintegration(unit_id);
        vec![unit_id]
    }
}
