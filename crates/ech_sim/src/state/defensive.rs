//! Local threat-and-response planning above ordinary movement and offensives.
use super::*;
use crate::defensive::*;
use crate::{FrontComponentId, OffensiveExecutionPhase, OffensivePlanCommandResult};

impl DefensiveRules {
    fn needs_relief(unit: &Unit) -> bool {
        u32::from(unit.organisation().value()) * 100
            < u32::from(unit.maximum_organisation().value()) * 30
    }
}

impl DefensiveThreat {
    /// Frontage continuity and real losses outrank equally severe forecasts.
    fn priority(&self) -> impl Ord + use<> {
        (
            Reverse(self.severity),
            Reverse(self.kind == DefensiveThreatKind::Continuity),
            Reverse(self.recent_losses),
            self.kind == DefensiveThreatKind::Approach,
            Reverse(self.enemy_power.saturating_sub(self.friendly_power)),
            self.anchor,
        )
    }
}

impl DefensiveOperation {
    fn current_threats(&self) -> impl Iterator<Item = &DefensiveThreat> {
        self.response_threats(false)
    }

    // Timed scenarios keep the original response window through the quiet
    // period. In Free Play hysteresis retains history without issuing new work.
    fn response_threats(&self, timed: bool) -> impl Iterator<Item = &DefensiveThreat> {
        self.threats
            .values()
            .filter(move |t| !self.suspended && (timed || t.quiet_since.is_none()))
    }

    /// Highest priority current local observation. The planner and the
    /// inspector share this ordering without re-running the assessment.
    pub fn priority_threat(&self) -> Option<&DefensiveThreat> {
        self.current_threats().min_by_key(|t| t.priority())
    }

    fn live_responses(&self) -> impl Iterator<Item = &DefensiveResponse> {
        self.active_responses
            .iter()
            .filter(|_| !self.suspended && self.conflict.is_none())
            .filter_map(|id| self.responses.get(id))
    }

    /// Number of local reinforcement or relief missions still on the move.
    pub fn active_reinforcements(&self) -> usize {
        self.live_responses()
            .filter(|r| r.status == DefensiveResponseStatus::Moving)
            .count()
    }

    /// Current Serious/Critical anchors without a live nearby mission on
    /// their own component. Arrivals count through reassessed local power.
    pub fn unmet_threats(&self) -> usize {
        self.current_threats()
            .filter(|t| t.severity >= DefensiveSeverity::Serious)
            .filter(|t| {
                !self
                    .live_responses()
                    .any(|r| r.component == t.component && r.threat.distance_to(t.anchor) <= 2)
            })
            .count()
    }
}

impl GameState {
    /// Passive inspection: no projection, routing or planning is performed.
    pub fn defensive_operation(&self, source: FrontLineOrderId) -> Option<&DefensiveOperation> {
        self.defensive.records.get(&source)
    }

    pub(super) fn set_defensive_intent(
        &mut self,
        faction: FactionId,
        source: FrontLineOrderId,
        intent: Option<DefensiveIntent>,
    ) -> DefensiveCommandResult {
        let owner = match self.offensive_source_eligibility(source, faction) {
            Ok(owner) => owner,
            Err(reason) => return DefensiveCommandResult::Rejected(reason),
        };
        let Some(intent) = intent else {
            self.release_defensive_operation(source);
            return DefensiveCommandResult::Disabled(source);
        };
        let changed_target = self.defensive.records.get(&source).is_some_and(|r| {
            r.intent
                .reserve_policy
                .percentage(r.intent.posture.offensive_posture())
                != intent
                    .reserve_policy
                    .percentage(intent.posture.offensive_posture())
        });
        if changed_target {
            let groups = self
                .command
                .reserves
                .values()
                .filter(|r| r.automatic_source == Some(source) && r.committed.is_empty())
                .map(|r| r.formation)
                .collect::<Vec<_>>();
            for group in groups {
                self.set_reserve_formation(faction, owner, group, false);
            }
        }
        if let Some(record) = self.defensive.records.get_mut(&source) {
            if record.intent != intent {
                record.intent = intent;
                record.revision = record.revision.saturating_add(1);
            }
        } else {
            let participants = self
                .front_line_order(source)
                .into_iter()
                .flat_map(|line| line.deployment().unit_ids().iter().copied())
                .filter(|id| self.front_line_assignment_by_unit.get(id) == Some(&source))
                .collect();
            self.defensive.records.insert(
                source,
                DefensiveOperation {
                    coverage_assignments: BTreeMap::new(),
                    gap_reserve_units: BTreeSet::new(),
                    source,
                    continuity: BTreeMap::new(),
                    conflict: None,
                    owner,
                    faction,
                    intent,
                    participants,
                    reserves: BTreeMap::new(),
                    surplus: BTreeMap::new(),
                    rear_holds: BTreeMap::new(),
                    threats: BTreeMap::new(),
                    responses: BTreeMap::new(),
                    active_responses: BTreeSet::new(),
                    missions: BTreeMap::new(),
                    response_counts: BTreeMap::new(),
                    reserve_target_power: 0,
                    reserve_available_power: 0,
                    counterattack_reason: DefensiveCounterattackReason::NoLocalOpportunity,
                    suspended: false,
                    revision: 1,
                    next_response: 1,
                    manual_units: BTreeSet::new(),
                    retained_until: BTreeMap::new(),
                    losses: BTreeMap::new(),
                    replenish_after: 0,
                    last_inputs: None,
                },
            );
        }
        if let Some(mut record) = self.defensive.records.get(&source).cloned() {
            self.select_defensive_reserve_formations(&mut record);
            self.defensive.records.insert(source, record);
        }
        self.defensive.pending.insert(source);
        DefensiveCommandResult::Updated(source)
    }

    pub(super) fn release_defensive_operation(&mut self, source: FrontLineOrderId) {
        let groups = self
            .command
            .reserves
            .values()
            .filter(|r| r.automatic_source == Some(source))
            .map(|r| (r.owner, r.formation))
            .collect::<Vec<_>>();
        for (owner, group) in groups {
            if let Some(faction) = self.oob.formation(owner).map(FormationRecord::faction) {
                self.set_reserve_formation(faction, owner, group, false);
            }
        }
        if let Some(record) = self.defensive.records.remove(&source) {
            for response in record.responses.values() {
                if let Some(id) = response.offensive_plan.filter(|id| {
                    self.offensive_plan(*id)
                        .is_some_and(|p| p.participant_scope.is_some())
                }) {
                    self.delete_offensive_plan(record.faction, id);
                }
            }
            for unit in record.participants {
                self.clear_defensive_movement(source, unit);
                self.mark_assigned_front_line_pending(unit);
            }
        }
        self.clear_defensive_watches(source);
        self.defensive.pending.remove(&source);
        self.defensive.due.retain(|_, sources| {
            sources.remove(&source);
            !sources.is_empty()
        });
    }

    fn clear_defensive_watches(&mut self, source: FrontLineOrderId) {
        if let Some(cells) = self.defensive.coordinates.remove(&source) {
            for cell in cells {
                if let Some(sources) = self.defensive.watched.get_mut(&cell) {
                    sources.remove(&source);
                    if sources.is_empty() {
                        self.defensive.watched.remove(&cell);
                    }
                }
            }
        }
    }

    pub(crate) fn wake_defensive_source(&mut self, source: FrontLineOrderId) {
        if self.defensive.records.contains_key(&source) {
            self.defensive.pending.insert(source);
        }
        if let Some(id) = self.fallback.by_source.get(&source) {
            self.fallback.pending.insert(*id);
        }
    }

    pub(super) fn wake_defensive_at(&mut self, coordinates: &[MicroHexCoord]) {
        self.wake_fallback_at(coordinates);
        for cell in coordinates {
            if let Some(sources) = self.defensive.watched.get(cell) {
                self.defensive.pending.extend(sources);
            }
        }
    }

    pub(super) fn note_defensive_control_change(
        &mut self,
        cell: MicroHexCoord,
        before: TerritorialControl,
        after: TerritorialControl,
    ) {
        let sources = self
            .defensive
            .watched
            .get(&cell)
            .cloned()
            .unwrap_or_default();
        for source in sources {
            if let Some(record) = self.defensive.records.get_mut(&source) {
                if before == TerritorialControl::Controlled(record.faction)
                    && matches!(after, TerritorialControl::Controlled(f) if f != record.faction)
                {
                    record.losses.insert(cell, self.clock.elapsed().value());
                } else if after == TerritorialControl::Controlled(record.faction) {
                    record.losses.remove(&cell);
                }
                self.defensive.pending.insert(source);
            }
        }
    }

    pub(super) fn defensive_manual(&self, unit: UnitId) -> bool {
        let manual_attack = self
            .engagement_for_unit(unit)
            .and_then(|id| self.combat(id))
            .is_some_and(|combat| combat.attackers().any(|p| p.unit_id() == unit))
            && !self.destination_intents.get(&unit).is_some_and(|intent| {
                intent.status().is_active()
                    && matches!(
                        intent.source(),
                        DestinationIntentSource::OffensivePlan { .. }
                    )
            });
        self.has_player_order(unit)
            || self.relocation_owner(unit).is_some()
            || manual_attack
            || self.destination_intents.get(&unit).is_some_and(|i| {
                i.status().is_active()
                    && matches!(
                        i.source(),
                        DestinationIntentSource::Direct | DestinationIntentSource::GroupArea
                    )
            })
            || self.orders.get(&unit).is_some_and(|o| {
                o.status().is_active()
                    && matches!(
                        o.source(),
                        MovementPlanSource::Direct | MovementPlanSource::GroupArea
                    )
            })
    }

    pub(super) fn defensive_holds_unit(&self, source: FrontLineOrderId, unit: UnitId) -> bool {
        self.objective_holds_unit(source, unit)
            || self.coherent_reserve_holds(unit)
            || self.fallback_holds_unit(source, unit)
            || self.defensive.records.get(&source).is_some_and(|r| {
                !r.suspended
                    && (r.reserves.contains_key(&unit)
                        || r.coverage_assignments.contains_key(&unit)
                        || r.retained_until.contains_key(&unit)
                        || r.missions.contains_key(&unit))
            })
    }

    pub(super) fn defensive_positions(
        &self,
        source: FrontLineOrderId,
        component: &crate::FrontComponent,
    ) -> Vec<MicroHexCoord> {
        if let Some(plan) = self
            .fallback_for_source(source)
            .filter(|p| p.phase == crate::FallbackPhase::Complete)
        {
            return plan
                .segments
                .iter()
                .flat_map(|s| s.cells.iter().copied())
                .collect();
        }
        component.positions()
    }

    pub(super) fn defensive_available(&self, record: &DefensiveOperation, unit: UnitId) -> bool {
        !self.objective_holds_unit(record.source, unit)
            && self.defensive_available_for_objective(record, unit)
    }

    /// Shared defensive eligibility. The objective allocator may retain its own
    /// hold duty; ordinary reserves and responses must yield to that duty.
    pub(super) fn defensive_available_for_objective(
        &self,
        record: &DefensiveOperation,
        unit: UnitId,
    ) -> bool {
        self.reserve_authority_permits(record.owner, unit)
            && !self.mission_owns_unit(unit)
            && (!self.fallback_holds_unit(record.source, unit)
                || self
                    .fallback_for_source(record.source)
                    .is_some_and(|p| p.phase == crate::FallbackPhase::Complete))
            && !self.player_offensive_reserves(record.source)
            && record.participants.contains(&unit)
            && self.front_line_assignment_by_unit.get(&unit) == Some(&record.source)
            && self
                .units
                .get(&unit)
                .is_some_and(Unit::is_organised_combat_unit)
            && !self.defensive_manual(unit)
            && !record.retained_until.contains_key(&unit)
            && !self.offensive.controllers.contains_key(&unit)
            && self.engagement_for_unit(unit).is_none()
            && !record.missions.contains_key(&unit)
    }

    pub(super) fn clear_defensive_movement(&mut self, source: FrontLineOrderId, unit: UnitId) {
        if self.orders.get(&unit).is_some_and(|order| {
            order.source() == (MovementPlanSource::DefensiveResponse { source })
        }) {
            self.clear_order_for_engagement(unit);
        }
    }

    /// Friendly-only bounded route search. No manual order is replaced even if
    /// a previously assessed candidate became unavailable before admission.
    pub(super) fn defensive_move(
        &mut self,
        record: &DefensiveOperation,
        unit: UnitId,
        target: MicroHexCoord,
    ) -> bool {
        self.defensive_move_with_horizon(
            record,
            unit,
            target,
            record.intent.posture.rules().route_horizon_ticks,
        )
    }

    fn defensive_move_with_horizon(
        &mut self,
        record: &DefensiveOperation,
        unit: UnitId,
        target: MicroHexCoord,
        horizon_ticks: u32,
    ) -> bool {
        self.defensive_move_with_source(
            record,
            unit,
            target,
            horizon_ticks,
            MovementPlanSource::DefensiveResponse {
                source: record.source,
            },
        )
    }

    /// The existing friendly-only movement admission with explicit provenance.
    /// A point objective changes ownership, never route or movement rules.
    pub(super) fn defensive_move_with_source(
        &mut self,
        record: &DefensiveOperation,
        unit: UnitId,
        target: MicroHexCoord,
        horizon_ticks: u32,
        source: MovementPlanSource,
    ) -> bool {
        let eligible = if matches!(source, MovementPlanSource::ObjectiveHold { .. }) {
            self.defensive_available_for_objective(record, unit)
        } else {
            self.defensive_available(record, unit)
        };
        if !eligible {
            return false;
        }
        let Some(position) = self.unit(unit).map(Unit::position) else {
            return false;
        };
        if position == target {
            self.clear_defensive_movement(record.source, unit);
            self.clear_owned_front_line_movement_plan(unit, record.source);
            return true;
        }
        if self.orders.get(&unit).is_some_and(|o| {
            o.status().is_active() && o.source() == source && o.destination() == Some(target)
        }) {
            return true;
        }
        self.record_work(crate::WorkMetric::DefensiveRoutes, 1);
        let Ok(RoutePlan::Found(route)) = crate::movement::plan_friendly_route_from(
            self,
            unit,
            position,
            target,
            TravelTicks::new(u64::from(horizon_ticks)),
        ) else {
            return false;
        };
        let revision = self
            .orders
            .get(&unit)
            .map_or(1, |o| o.revision().saturating_add(1));
        self.orders.insert(
            unit,
            MovementOrder::new(
                unit,
                target,
                route,
                self.clock.elapsed(),
                revision,
                UnitEntryCause::FrontlineDeployment,
                source,
            ),
        );
        self.synchronize_movement_order_index(unit);
        self.recovery_candidates.remove(&unit);
        true
    }

    /// Faction-aware observation adapter, reusing actual Strength-scaled combat
    /// values. Local concentration is distinct from attack admission/axis odds.
    fn defensive_local_power(&self, faction: FactionId, cell: MicroHexCoord) -> (u64, u64, bool) {
        let ids = local_cells(cell, 1)
            .into_iter()
            .flat_map(|c| self.occupants_at(c).iter().copied())
            .collect::<BTreeSet<_>>();
        let mut friends = Vec::new();
        let mut enemies = Vec::new();
        let mut depleted = false;
        for id in ids {
            let Some(unit) = self.unit(id) else {
                continue;
            };
            if !unit.is_organised_combat_unit() {
                continue;
            }
            if unit.faction() == faction {
                if !self.defensive_manual(id) {
                    friends.push(id);
                    depleted |= DefensiveRules::needs_relief(unit);
                }
            } else {
                enemies.push(id);
            }
        }
        (
            u64::from(self.aggregate_unit_combat_value(&friends, false)),
            u64::from(self.aggregate_unit_combat_value(&enemies, true)),
            depleted,
        )
    }

    /// Only a visible stack behind a traversable hostile shoulder qualifies.
    /// This is a warning about concentration, not a prediction of attack
    /// orders. Use the existing local estimator, never inspect foreign orders.
    /// The existing defensive watches and retry inputs cover both rings.
    fn defensive_approach(&self, record: &DefensiveOperation, anchor: MicroHexCoord) -> u64 {
        let minimum = record.intent.posture.rules().approach_minimum_stack;
        let hostile = |cell| {
            self.control_at(cell) == Some(TerritorialControl::Controlled(record.faction.opposite()))
                && self.map.get(cell).is_some_and(|tile| tile.is_traversable())
        };
        local_cells(anchor, 2)
            .into_iter()
            .filter(|cell| {
                anchor.distance_to(*cell) == 2
                    && self.occupants_at(*cell).len() >= minimum
                    && self.active_combat_at(*cell).is_none()
            })
            .filter(|cell| {
                hostile(*cell)
                    && cell
                        .checked_neighbours()
                        .into_iter()
                        .flatten()
                        .any(|step| anchor.distance_to(step) == 1 && hostile(step))
            })
            .map(|cell| self.estimate_enemy_strength(record.faction, cell))
            .filter(|estimate| estimate.known_defenders >= minimum)
            .map(|estimate| u64::from(estimate.defence_power))
            .max()
            .unwrap_or(0)
    }

    pub(super) fn process_defensive_operations(&mut self) -> Vec<UnitId> {
        let now = self.clock.elapsed().value();
        let mut timed = BTreeSet::new();
        while self
            .defensive
            .due
            .first_key_value()
            .is_some_and(|(&tick, _)| tick <= now)
        {
            if let Some((_, sources)) = self.defensive.due.pop_first() {
                timed.extend(sources.iter().copied());
                self.defensive.pending.extend(sources);
            }
        }
        let pending = std::mem::take(&mut self.defensive.pending);
        let mut changed = Vec::new();
        for source in pending {
            let Some(mut record) = self.defensive.records.get(&source).cloned() else {
                continue;
            };
            if self.is_army(record.owner) {
                continue;
            }
            let previous = record.clone();
            let topology = self.committed_frontage_topology(source).cloned();
            let valid = self.offensive_source_eligibility(source, record.faction)
                == Ok(record.owner)
                && topology
                    .as_ref()
                    .is_some_and(|t| t.unresolved.is_none() && !t.components.is_empty());
            record.suspended = !valid;
            record.conflict = (!valid).then_some(DefensiveConflict::SourceUnresolved);
            if !valid {
                for &unit in &record.participants {
                    self.clear_defensive_movement(source, unit);
                }
                self.defensive.records.insert(source, record);
                continue;
            }
            let Some(topology) = topology else {
                continue;
            };
            let inputs = self.defensive_inputs(&record, &topology);
            if !timed.contains(&source)
                && !previous.suspended
                && record.last_inputs.as_ref() == Some(&inputs)
            {
                continue;
            }
            self.record_work(crate::WorkMetric::DefensiveReconsiderations, 1);
            let members = inputs.members.iter().copied().collect::<BTreeSet<_>>();
            let removed = record
                .participants
                .iter()
                .copied()
                .filter(|id| {
                    !members.contains(id)
                        || self.front_line_assignment_by_unit.get(id) != Some(&source)
                })
                .collect::<Vec<_>>();
            for unit in removed {
                record.participants.remove(&unit);
                record.reserves.remove(&unit);
                self.clear_defensive_movement(source, unit);
            }
            for unit in record
                .retained_until
                .iter()
                .filter_map(|(&id, &until)| (until <= now).then_some(id))
                .collect::<Vec<_>>()
            {
                self.request_operational_reintegration(unit);
            }
            record
                .retained_until
                .retain(|unit, until| record.participants.contains(unit) && *until > now);
            let manual = record
                .participants
                .iter()
                .copied()
                .filter(|id| self.defensive_manual(*id))
                .collect::<BTreeSet<_>>();
            for unit in record.manual_units.difference(&manual) {
                record.retained_until.insert(
                    *unit,
                    now.saturating_add(record.intent.posture.rules().manual_retention_ticks),
                );
                if let Some(reserve) = record.reserves.get_mut(unit) {
                    reserve.destination = None;
                }
            }
            record.manual_units = manual;
            record.losses.retain(|_, tick| {
                now.saturating_sub(*tick) < record.intent.posture.rules().loss_memory_ticks
            });
            self.update_defensive_responses(&mut record, &topology);
            self.refresh_coverage_assignments(&mut record, &topology);
            self.assess_defensive_threats(&mut record, &topology, now);
            self.assess_continuity(&mut record, &topology, now);
            if self.player_offensive_reserves(source)
                || self.fallback_for_source(source).is_some_and(|p| {
                    p.phase.holds_responsibility() && p.phase != crate::FallbackPhase::Complete
                })
            {
                record.conflict = Some(if self.player_offensive_reserves(source) {
                    DefensiveConflict::PlayerOffensivePlan
                } else {
                    DefensiveConflict::FallbackResponsibility
                });
                for &unit in &record.participants {
                    self.clear_defensive_movement(source, unit);
                }
            } else {
                // A direct recapture which restores a severed local connection
                // is itself emergency coverage work, ahead of ordinary staging.
                self.repair_critical_continuity(&mut record, &topology);
                self.repair_frontage_coverage(&mut record, now);
                self.reinforce_frontline_objective(&mut record, &topology, now);
                self.select_defensive_reserves(&mut record, &topology, now);
                self.respond_defensively(&mut record, &topology, now);
                self.consider_automatic_fallback(&record, &topology, now);
            }
            record.reserve_available_power = record
                .reserves
                .keys()
                .copied()
                .chain(
                    self.command
                        .reserves
                        .values()
                        .filter(|r| r.owner == record.owner)
                        .flat_map(|r| {
                            r.participants
                                .iter()
                                .filter(|id| {
                                    !r.committed.contains(id) && !r.withdrawing.contains_key(id)
                                })
                                .copied()
                        }),
                )
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter(|id| self.defensive_available(&record, *id))
                .map(|id| u64::from(self.aggregate_unit_combat_value(&[id], false)))
                .sum();
            let committed_inputs = self.defensive_inputs(&record, &topology);
            self.register_defensive_inputs(&record, &committed_inputs, now);
            record.last_inputs = Some(committed_inputs);
            if record != previous {
                record.revision = previous.revision.saturating_add(1);
                changed.extend(record.participants.iter().copied());
            }
            self.defensive.records.insert(source, record);
            self.dirty_command_source(source);
        }
        changed
    }

    fn defensive_inputs(
        &self,
        record: &DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
    ) -> DefensiveInputs {
        let cells = topology
            .components
            .iter()
            .flat_map(|c| self.defensive_positions(record.source, c))
            .flat_map(|cell| local_cells(cell, record.intent.posture.rules().continuity_radius + 2))
            .chain(
                record
                    .participants
                    .iter()
                    .filter_map(|id| self.unit(*id))
                    .flat_map(|u| local_cells(u.position(), 1)),
            )
            .chain(record.losses.keys().flat_map(|c| local_cells(*c, 2)))
            .chain(self.pending_reserve_route_cells(record))
            .filter(|c| self.map.get(*c).is_some())
            .collect::<BTreeSet<_>>();
        let units = cells
            .iter()
            .flat_map(|c| self.occupants_at(*c).iter().copied())
            .chain(record.participants.iter().copied())
            .collect::<BTreeSet<_>>();
        DefensiveInputs {
            objective_revision: self
                .objective_for_source(record.source)
                .filter(|objective| objective.phase != crate::FrontLineObjectivePhase::Cleared)
                .map(|objective| (objective.revision, objective.phase)),
            formation_reserves: self.reserve_input_revisions(record.participants.iter().copied()),
            deployment_revision: self
                .front_line_order(record.source)
                .map_or(0, |line| line.deployment().revision()),
            fallback_revision: self.fallback_for_source(record.source).map(|p| p.revision),
            losses: record
                .losses
                .iter()
                .map(|(&cell, &tick)| (cell, tick))
                .collect(),
            intent: record.intent,
            generation: topology.generation,
            responsibility_revision: topology.responsibility_revision,
            movement_rule_revision: self.movement_rule_revision,
            cells: cells
                .into_iter()
                .map(|cell| (cell, self.control_at(cell)))
                .collect(),
            units: units
                .into_iter()
                .filter_map(|id| {
                    self.unit(id).map(|unit| DefensiveUnitInput {
                        id,
                        faction: unit.faction(),
                        position: unit.position(),
                        movement_profile: unit.movement_profile(),
                        organised: unit.is_organised_combat_unit(),
                        organisation: unit.organisation().value(),
                        maximum_organisation: unit.maximum_organisation().value(),
                        attack_power: self.aggregate_unit_combat_value(&[id], true),
                        defence_power: self.aggregate_unit_combat_value(&[id], false),
                        manual: self.defensive_manual(id),
                        engagement: self.engagement_for_unit(id),
                    })
                })
                .collect(),
            // Membership can invalidate an admitted participant. An unrelated
            // arrival under the same Corps is not an input to this operation.
            members: self
                .effective_operational_manoeuvre_battalion_ids(record.owner)
                .into_iter()
                .filter(|unit| record.participants.contains(unit))
                .collect(),
            orders: record
                .participants
                .iter()
                .map(|&unit| DefensiveOrderInput {
                    unit,
                    assigned: self.front_line_assignment_by_unit.get(&unit).copied(),
                    movement: self
                        .orders
                        .get(&unit)
                        .map(|o| (o.revision(), o.status(), o.source())),
                    intent: self
                        .destination_intents
                        .get(&unit)
                        .map(|i| (i.revision(), i.status())),
                })
                .collect(),
            offensive_revision: self
                .offensive_plan_for_source(record.source)
                .map(|p| p.revision),
        }
    }

    fn register_defensive_inputs(
        &mut self,
        record: &DefensiveOperation,
        inputs: &DefensiveInputs,
        now: u64,
    ) {
        self.replace_defensive_watches(record.source, inputs.cells.iter().map(|&(cell, _)| cell));
        // Replace due work, so repeated local events cannot accumulate timer entries.
        self.defensive.due.retain(|_, sources| {
            sources.remove(&record.source);
            !sources.is_empty()
        });
        let rules = record.intent.posture.rules();
        let next = record
            .retained_until
            .values()
            .copied()
            .chain(record.continuity.values().filter_map(|t| {
                t.quiet_since
                    .map(|tick| tick.saturating_add(rules.quiet_ticks))
            }))
            .chain(
                record
                    .continuity
                    .values()
                    .filter(|t| t.severity == DefensiveSeverity::Critical)
                    .map(|t| t.started_at.saturating_add(rules.quiet_ticks)),
            )
            .chain(record.threats.values().filter_map(|t| {
                t.quiet_since
                    .map(|tick| tick.saturating_add(rules.quiet_ticks))
            }))
            .chain(
                record
                    .losses
                    .values()
                    .map(|tick| tick.saturating_add(rules.loss_memory_ticks)),
            )
            .chain([record.replenish_after])
            .chain(
                self.objective_for_source(record.source)
                    .filter(|objective| objective.phase == crate::FrontLineObjectivePhase::Holding)
                    .map(|objective| objective.next_hold_decision),
            )
            .filter(|tick| *tick > now)
            .min();
        if let Some(tick) = next {
            self.defensive
                .due
                .entry(tick)
                .or_default()
                .insert(record.source);
        }
    }

    /// The sorted post-action input cells already include every watch dependency.
    fn replace_defensive_watches(
        &mut self,
        source: FrontLineOrderId,
        cells: impl Iterator<Item = MicroHexCoord> + Clone,
    ) {
        let previous = self.defensive.coordinates.entry(source).or_default();
        if previous.iter().copied().eq(cells.clone()) {
            return;
        }
        let next = cells.collect::<BTreeSet<_>>();
        let mut writes = 0;
        for cell in previous.difference(&next) {
            if let Some(sources) = self.defensive.watched.get_mut(cell) {
                writes += u64::from(sources.remove(&source));
                if sources.is_empty() {
                    self.defensive.watched.remove(cell);
                }
            }
        }
        for &cell in next.difference(previous) {
            writes += u64::from(
                self.defensive
                    .watched
                    .entry(cell)
                    .or_default()
                    .insert(source),
            );
        }
        *previous = next;
        self.record_work(crate::WorkMetric::DefensiveWatchWrites, writes);
    }

    /// A failed staging attempt has no admitted path. Both retained input
    /// equality and coordinate wakeups must cover the bounded route search,
    /// including one neighbour beyond its maximum affordable edge count.
    fn pending_reserve_route_cells(&self, record: &DefensiveOperation) -> Vec<MicroHexCoord> {
        let horizon = record.intent.posture.rules().reserve_staging_route_ticks;
        record
            .reserves
            .values()
            .chain(record.surplus.values())
            .filter(|reserve| {
                reserve.destination.is_none() && self.defensive_available(record, reserve.unit)
            })
            .filter_map(|reserve| self.unit(reserve.unit))
            .flat_map(|unit| {
                let minimum = [
                    ech_core::TerrainClass::Plains,
                    ech_core::TerrainClass::Hills,
                    ech_core::TerrainClass::Mountains,
                ]
                .into_iter()
                .map(|terrain| {
                    unit.movement_profile()
                        .terrain_entry_duration(terrain)
                        .value()
                })
                .min()
                .unwrap_or(1)
                .max(1);
                // Elevation and contact friction only increase actual entry cost.
                let radius = (u64::from(horizon) / minimum + 1).min(u64::from(u32::MAX)) as u32;
                local_cells(unit.position(), radius)
            })
            .collect()
    }

    fn assess_defensive_threats(
        &self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
        now: u64,
    ) {
        let rules = record.intent.posture.rules();
        let mut observations = BTreeMap::new();
        // Timed encounters retain their authored contact-only policy. The
        // persisted encounter survives restore and isolates these from Free Play.
        let adaptive = self.playable_encounter().is_none();
        let watch_approach = adaptive && !self.player_offensive_reserves(record.source);
        for component in &topology.components {
            for cell in self.defensive_positions(record.source, component) {
                self.record_work(crate::WorkMetric::DefensiveCellsAssessed, 1);
                let (friendly, adjacent, depleted) =
                    self.defensive_local_power(record.faction, cell);
                let losses = record
                    .losses
                    .keys()
                    .filter(|c| c.distance_to(cell) <= 3)
                    .count();
                // An approach can justify a local reserve but cannot trigger
                // critical permissions or displace evidence of actual contact.
                let approach = if watch_approach && adjacent == 0 && losses == 0 {
                    self.defensive_approach(record, cell)
                } else {
                    0
                };
                let enemy = adjacent.max(approach);
                let severity = if losses >= 2
                    || (adjacent > 0 && adjacent * 100 > friendly * rules.critical_percent)
                {
                    DefensiveSeverity::Critical
                } else if losses > 0
                    || (enemy > 0 && (depleted || enemy * 100 > friendly * rules.pressure_percent))
                {
                    DefensiveSeverity::Serious
                } else {
                    DefensiveSeverity::Watch
                };
                let kind = if losses > 0 {
                    DefensiveThreatKind::Penetration
                } else if approach > 0 {
                    DefensiveThreatKind::Approach
                } else if friendly == 0 && enemy > 0 {
                    DefensiveThreatKind::CoverageGap
                } else if depleted {
                    DefensiveThreatKind::Depleted
                } else {
                    DefensiveThreatKind::Pressure
                };
                // A forecast belongs only to the observed position. It must
                // never draw contact from a neighbouring sector onto a stale
                // anchor. Real pressure can migrate with its own component.
                let anchor = if approach > 0 {
                    cell
                } else {
                    record
                        .threats
                        .values()
                        .filter(|t| {
                            t.kind != DefensiveThreatKind::Approach
                                && t.anchor.distance_to(cell) <= 2
                                && component_descends(topology, component.id, t.component)
                        })
                        .min_by_key(|t| (t.anchor.distance_to(cell), t.anchor))
                        .map_or(cell, |t| t.anchor)
                };
                let depth = record
                    .losses
                    .keys()
                    .filter(|c| c.distance_to(anchor) <= 4)
                    .map(|c| c.distance_to(anchor))
                    .max()
                    .unwrap_or(0);
                let candidate = DefensiveThreat {
                    started_at: now,
                    anchor,
                    component: component.id,
                    kind,
                    severity,
                    friendly_power: friendly,
                    enemy_power: enemy,
                    recent_losses: losses,
                    peak_depth: depth,
                    quiet_since: None,
                };
                let entry = observations
                    .entry(anchor)
                    .or_insert_with(|| candidate.clone());
                if (severity, enemy, Reverse(friendly))
                    > (
                        entry.severity,
                        entry.enemy_power,
                        Reverse(entry.friendly_power),
                    )
                {
                    *entry = candidate;
                }
            }
        }
        for (&anchor, old) in &record.threats {
            observations.entry(anchor).or_insert_with(|| {
                let mut quiet = old.clone();
                quiet.severity = DefensiveSeverity::Watch;
                quiet.enemy_power = 0;
                quiet.recent_losses = 0;
                quiet
            });
        }
        for (anchor, mut threat) in observations {
            if let Some(old) = record.threats.get(&anchor) {
                if (old.severity == DefensiveSeverity::Watch
                    && threat.severity > DefensiveSeverity::Watch)
                    || (adaptive && old.recent_losses == 0 && threat.recent_losses > 0)
                {
                    // A new crisis or first real penetration after pressure
                    // gets a response budget. Further losses in this episode
                    // retain it, even when the line moves or a route fails.
                    threat.started_at = now;
                } else {
                    threat.started_at = old.started_at;
                    threat.peak_depth = threat.peak_depth.max(old.peak_depth);
                }
                if threat.severity < old.severity {
                    let since = old.quiet_since.unwrap_or(now);
                    if now.saturating_sub(since) < rules.quiet_ticks {
                        threat.severity = old.severity;
                        threat.quiet_since = Some(since);
                    }
                }
            }
            if threat.severity == DefensiveSeverity::Watch
                && threat.enemy_power == 0
                && threat.recent_losses == 0
            {
                record.threats.remove(&anchor);
            } else {
                record.threats.insert(anchor, threat);
            }
        }
    }

    /// Donor removal must preserve nearby coverage and locally observed power.
    /// This deliberately rejects risky donors even for a critical emergency.
    pub(super) fn defensive_safe_donor(
        &self,
        record: &DefensiveOperation,
        unit: UnitId,
        topology: &crate::EffectiveFrontageTopology,
    ) -> bool {
        let removed = BTreeSet::from([unit]);
        self.coverage_removal_safe(record.source, Some(record), &removed)
            && self.defensive_support_remains(record, unit, topology, &removed)
    }

    fn defensive_support_remains(
        &self,
        record: &DefensiveOperation,
        unit: UnitId,
        topology: &crate::EffectiveFrontageTopology,
        removed: &BTreeSet<UnitId>,
    ) -> bool {
        let Some(component) = topology.responsibilities.get(&unit) else {
            return false;
        };
        let Some(position) = self.unit(unit).map(Unit::position) else {
            return false;
        };
        if self.fallback_for_source(record.source).is_some_and(|p| {
            p.phase == crate::FallbackPhase::Complete && p.cells.contains(&position)
        }) && !self.occupants_at(position).iter().any(|id| {
            !removed.contains(id)
                && record.participants.contains(id)
                && self.unit(*id).is_some_and(Unit::is_organised_combat_unit)
                && !self.defensive_manual(*id)
        }) {
            return false;
        }
        let remaining = local_cells(position, 2)
            .into_iter()
            .flat_map(|c| self.occupants_at(c).iter().copied())
            .filter(|id| {
                record.participants.contains(id)
                    && !removed.contains(id)
                    && !record.reserves.contains_key(id)
                    && self.defensive_available(record, *id)
                    && topology.responsibilities.get(id) == Some(component)
                    && self
                        .unit(*id)
                        .is_some_and(|u| u.position().distance_to(position) <= 2)
            })
            .collect::<Vec<_>>();
        if remaining.is_empty() {
            return false;
        }
        let (_, enemy, _) = self.defensive_local_power(record.faction, position);
        u64::from(self.aggregate_unit_combat_value(&remaining, false)) >= enemy
    }

    /// A distant approach can be abreast of a sector endpoint. On a hex grid
    /// both ends of a border edge may then be equally far away even deep in
    /// friendly territory. Check the actual neighbourhood for transit legs.
    fn defensive_interior(&self, faction: FactionId, cell: MicroHexCoord) -> bool {
        self.coverage_friendly_cell(faction, cell)
            && !self.has_hostile_adjacent(faction, cell)
            && local_cells(cell, 1).iter().all(|c| {
                self.control_at(*c)
                    .is_none_or(|control| control == TerritorialControl::Controlled(faction))
            })
    }

    /// Final staging also requires a position behind the owned contact.
    fn safe_defensive_rear_cell(
        &self,
        faction: FactionId,
        positions: &[MicroHexCoord],
        component: &crate::FrontComponent,
        cell: MicroHexCoord,
    ) -> bool {
        self.defensive_interior(faction, cell)
            && positions
                .iter()
                .map(|front| cell.distance_to(*front))
                .min()
                .is_some_and(|distance| {
                    distance > 0
                        && Some(distance)
                            < component
                                .edges
                                .iter()
                                .map(|edge| cell.distance_to(edge.opposing()))
                                .min()
                })
    }

    /// A bounded local advance through friendly territory for a still-distant
    /// rear participant. A shared bounded reachability search selects a safe
    /// endpoint and one ordinary movement admission retains the route. Neither
    /// query can exceed the existing staging horizon.
    fn progress_defensive_rear_staging(
        &mut self,
        record: &DefensiveOperation,
        id: UnitId,
        positions: &[MicroHexCoord],
        component: &crate::FrontComponent,
        whole_front: Option<&[MicroHexCoord]>,
        cached_reach: Option<&crate::movement::ReachableArea>,
    ) -> Option<MicroHexCoord> {
        let rules = record.intent.posture.rules();
        let position = self.unit(id)?.position();
        let distance =
            |cell: MicroHexCoord| positions.iter().map(|front| cell.distance_to(*front)).min();
        let from = distance(position)?;
        if from <= rules.reserve_acceptable_distance
            || record.coverage_assignments.contains_key(&id)
            || !self.defensive_interior(record.faction, position)
            || !self.physical_donors_safe(record.source, &BTreeSet::from([id]))
        {
            return None;
        }
        // Include existing inbound destinations in capacity checks. A hop must
        // get closer without consuming one of the actual front positions.
        let stack_cost = self.unit(id)?.stack_cost().value();
        let candidates = local_cells(position, rules.reserve_staging_radius)
            .into_iter()
            .filter_map(|cell| {
                let to = distance(cell)?;
                (to < from
                    && if to > rules.reserve_acceptable_distance {
                        self.defensive_interior(record.faction, cell)
                    } else {
                        self.safe_defensive_rear_cell(record.faction, positions, component, cell)
                            && whole_front.is_none_or(|whole| {
                                Self::rear_sector_affinity(
                                    cell,
                                    positions.iter().copied(),
                                    whole.iter().copied(),
                                )
                            })
                    }
                    && self.rear_inbound_load(id, cell).saturating_add(stack_cost)
                        <= self.stack_capacity(cell).value())
                .then_some((cell, to))
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return None;
        }
        let computed;
        let reachable = if let Some(reachable) = cached_reach {
            reachable
        } else {
            self.record_work(crate::WorkMetric::DefensiveRoutes, 1);
            computed = crate::movement::reachable_friendly_area_from(
                self,
                id,
                position,
                TravelTicks::new(u64::from(rules.reserve_staging_route_ticks)),
            )
            .ok()?;
            &computed
        };
        let (_, _, _, target) = candidates
            .into_iter()
            .filter_map(|(cell, to)| {
                Some((
                    to,
                    self.rear_inbound_load(id, cell),
                    reachable.arrival_at(cell)?,
                    cell,
                ))
            })
            .min()?;
        self.defensive_move_with_horizon(record, id, target, rules.reserve_staging_route_ticks)
            .then_some(target)
    }

    fn select_defensive_reserves(
        &mut self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
        now: u64,
    ) {
        self.select_defensive_reserve_formations(record);
        let previous_reserves = record.reserves.keys().copied().collect::<BTreeSet<_>>();
        record.reserves.retain(|id, reserve| {
            if !record.participants.contains(id)
                || !self.unit(*id).is_some_and(Unit::is_organised_combat_unit)
            {
                return false;
            }
            if let Some(component) = migrated_component(topology, reserve.component, reserve.anchor)
            {
                reserve.component = component;
                true
            } else {
                false
            }
        });
        for removed in previous_reserves
            .into_iter()
            .filter(|unit| !record.reserves.contains_key(unit))
        {
            self.clear_defensive_movement(record.source, removed);
        }
        let total: u64 = record
            .participants
            .iter()
            .filter(|id| self.unit(**id).is_some_and(Unit::is_organised_combat_unit))
            .map(|id| u64::from(self.aggregate_unit_combat_value(&[*id], false)))
            .sum();
        let percent = record
            .intent
            .reserve_policy
            .percentage(record.intent.posture.offensive_posture());
        record.reserve_target_power = total * u64::from(percent) / 100;
        let formation_units = self
            .command
            .reserves
            .values()
            .filter(|r| r.owner == record.owner)
            .flat_map(|r| r.participants.iter().copied())
            .filter(|id| record.participants.contains(id))
            .collect::<BTreeSet<_>>();
        let formation_power: u64 = formation_units
            .iter()
            .map(|id| u64::from(self.aggregate_unit_combat_value(&[*id], false)))
            .sum();
        let mut selected: u64 = formation_power
            + record
                .reserves
                .keys()
                .map(|id| u64::from(self.aggregate_unit_combat_value(&[*id], false)))
                .sum::<u64>();
        let crisis = self
            .derive_frontage_coverage(record.source, Some(record), &BTreeSet::new())
            .is_some_and(|o| o.windows.iter().any(|w| w.present_power < w.required_power))
            || record
                .threats
                .values()
                .any(|t| t.severity >= DefensiveSeverity::Serious);
        // Timed legacy encounters and existing national-opponent operations
        // retain their original rear-staging policy. An intermediate leg is
        // ordinary administrative staging, not a response to a current crisis,
        // fallback or a separate objective.
        let allow_rear_progress = !crisis
            && record.intent.policy != DefensivePolicy::Hold
            && self
                .opponent()
                .is_none_or(|ai| ai.faction != record.faction)
            && self.playable_encounter().is_none()
            && self.fallback_for_source(record.source).is_none()
            && self
                .objective_for_source(record.source)
                .is_none_or(|objective| objective.phase == crate::FrontLineObjectivePhase::Cleared);
        let sector_aware = self.sector_rear_staging(record.faction, record.source)
            && record.intent.policy != DefensivePolicy::Hold
            && self.fallback_for_source(record.source).is_none()
            && self
                .objective_for_source(record.source)
                .is_none_or(|objective| objective.phase == crate::FrontLineObjectivePhase::Cleared);
        let primary_sectors = if sector_aware {
            self.primary_rear_sectors(record.source)
        } else {
            Vec::new()
        };
        let primary_front = (!primary_sectors.is_empty())
            .then(|| {
                topology
                    .primary
                    .and_then(|component| topology.component(component))
            })
            .flatten()
            .map(|component| self.defensive_positions(record.source, component));
        if !crisis && selected > record.reserve_target_power + total / 10 {
            for id in record.reserves.keys().copied().rev().collect::<Vec<_>>() {
                if selected <= record.reserve_target_power + total / 10 {
                    break;
                }
                if !self.defensive_available(record, id) {
                    continue;
                }
                record.reserves.remove(&id);
                selected = selected
                    .saturating_sub(u64::from(self.aggregate_unit_combat_value(&[id], false)));
                self.clear_defensive_movement(record.source, id);
                self.mark_assigned_front_line_pending(id);
            }
        }
        if percent == 0 {
            let units = std::mem::take(&mut record.reserves);
            for id in units.keys() {
                self.clear_defensive_movement(record.source, *id);
                self.mark_assigned_front_line_pending(*id);
            }
            for id in std::mem::take(&mut record.surplus).keys() {
                self.clear_defensive_movement(record.source, *id);
            }
            return;
        }
        if !crisis
            && now >= record.replenish_after
            && selected < record.reserve_target_power.saturating_sub(total / 20)
        {
            let mut candidates = record
                .participants
                .iter()
                .copied()
                .filter(|id| {
                    !record.reserves.contains_key(id)
                        && !self.command.reserve_by_unit.contains_key(id)
                        && self.defensive_available(record, *id)
                })
                .collect::<Vec<_>>();
            let parent = |id: UnitId| {
                self.oob
                    .battalion_formation_for_unit(id)
                    .and_then(|leaf| self.oob.effective_parent(leaf.id(), self.clock.elapsed()))
                    .map(FormationRecord::id)
            };
            let retained_parents = record
                .reserves
                .keys()
                .filter_map(|id| parent(*id))
                .collect::<BTreeSet<_>>();
            candidates.sort_by_key(|id| {
                let distance = self.unit(*id).map_or(0, |u| {
                    topology
                        .components
                        .iter()
                        .flat_map(|c| c.edges.iter())
                        .map(|edge| u.position().distance_to(edge.friendly()))
                        .min()
                        .unwrap_or(0)
                });
                let formation = parent(*id);
                (
                    formation.is_none_or(|f| !retained_parents.contains(&f)),
                    formation,
                    Reverse(distance),
                    *id,
                )
            });
            let required = topology
                .components
                .iter()
                .flat_map(|c| self.defensive_positions(record.source, c))
                .collect::<BTreeSet<_>>()
                .len();
            let usable = record
                .participants
                .iter()
                .filter(|id| {
                    self.unit(**id).is_some_and(Unit::is_organised_combat_unit)
                        && !self.defensive_manual(**id)
                })
                .count();
            let mut departures = BTreeSet::new();
            for id in candidates {
                let power = u64::from(self.aggregate_unit_combat_value(&[id], false));
                if record.reserves.len() + formation_units.len() >= usable.saturating_sub(required)
                    || selected >= record.reserve_target_power
                    || selected + power > record.reserve_target_power + (total / 10).min(power)
                    || (formation_power > 0 && selected + power > record.reserve_target_power)
                {
                    continue;
                }
                if !self.defensive_safe_donor(record, id, topology) {
                    continue;
                }
                let Some(component) = topology.responsibilities.get(&id).copied() else {
                    continue;
                };
                let Some(anchor) = self.unit(id).map(Unit::position) else {
                    continue;
                };
                // The physical holder check normally sees the published
                // record. Include every reserve selected during this pass
                // before allowing the next holder to leave the same stack.
                departures.insert(id);
                if departures.len() > 1 && !self.physical_donors_safe(record.source, &departures) {
                    departures.remove(&id);
                    continue;
                }
                record.reserves.insert(
                    id,
                    DefensiveReserve {
                        unit: id,
                        component,
                        anchor,
                        destination: None,
                    },
                );
                record.coverage_assignments.remove(&id);
                self.clear_owned_front_line_movement_plan(id, record.source);
                self.mark_assigned_front_line_pending(id);
                selected += power;
            }
        }
        let assigned = self
            .front_line_order(record.source)
            .into_iter()
            .flat_map(|line| line.deployment().assignments().iter().map(|a| a.unit_id()))
            .collect::<BTreeSet<_>>();
        let old_surplus = std::mem::take(&mut record.surplus);
        record.rear_holds.clear();
        for id in record.participants.iter().copied() {
            let exclusion = if self.defensive_manual(id) {
                Some(RearStagingHold::ProtectedOrder)
            } else if !self.unit(id).is_some_and(Unit::is_organised_combat_unit) {
                Some(RearStagingHold::Recovery)
            } else if !self.reserve_authority_permits(record.owner, id) {
                Some(RearStagingHold::Authority)
            } else if record.retained_until.contains_key(&id) {
                Some(RearStagingHold::Reintegration)
            } else if self.engagement_for_unit(id).is_some()
                || record.missions.contains_key(&id)
                || self.fallback_holds_unit(record.source, id)
                || record.coverage_assignments.contains_key(&id)
            {
                Some(RearStagingHold::Commitment)
            } else {
                None
            };
            if let Some(reason) = exclusion {
                record.rear_holds.insert(id, reason);
            }
            if assigned.contains(&id)
                || record.reserves.contains_key(&id)
                || self.command.reserve_by_unit.contains_key(&id)
                || self.fallback_holds_unit(record.source, id)
                || crisis
                || !self.defensive_available(record, id)
                || record.coverage_assignments.contains_key(&id)
                || !self.coverage_removal_safe(record.source, Some(record), &BTreeSet::from([id]))
            {
                if !assigned.contains(&id)
                    && exclusion.is_none()
                    && !self.command.reserve_by_unit.contains_key(&id)
                    && !record.reserves.contains_key(&id)
                {
                    record.rear_holds.insert(id, RearStagingHold::Replacement);
                }
                continue;
            }
            if let Some(unit) = self.unit(id)
                && self.physical_component_contains(record.source, id, unit.position())
                && !self.occupants_at(unit.position()).iter().any(|other| {
                    *other != id
                        && !record.reserves.contains_key(other)
                        && !self.physical_reserve_candidate(record.source, *other)
                        && self.front_line_assignment_by_unit.get(other) == Some(&record.source)
                        && self
                            .unit(*other)
                            .is_some_and(Unit::is_organised_combat_unit)
                        && !self.defensive_manual(*other)
                        && self.order(*other).is_none_or(|o| {
                            !o.status().is_active() || o.destination() == Some(unit.position())
                        })
                })
            {
                record.rear_holds.insert(id, RearStagingHold::Replacement);
                continue;
            }
            if let (Some(component), Some(unit)) =
                (topology.responsibilities.get(&id), self.unit(id))
            {
                let mut rear = old_surplus.get(&id).cloned().unwrap_or(DefensiveReserve {
                    unit: id,
                    component: *component,
                    anchor: unit.position(),
                    destination: None,
                });
                rear.component = *component;
                record.surplus.insert(id, rear);
            }
        }
        for id in old_surplus
            .keys()
            .filter(|id| !record.surplus.contains_key(id))
        {
            self.clear_defensive_movement(record.source, *id);
        }
        for id in record
            .reserves
            .keys()
            .chain(record.surplus.keys())
            .copied()
            .collect::<Vec<_>>()
        {
            if !self.defensive_available(record, id) {
                continue;
            }
            // Orders admitted earlier in this batch count as departures. A
            // physically present surplus holder waits for its replacement.
            if record.surplus.contains_key(&id)
                && let Some(unit) = self.unit(id)
                && self.physical_component_contains(record.source, id, unit.position())
                && !self.occupants_at(unit.position()).iter().any(|other| {
                    *other != id
                        && !record.reserves.contains_key(other)
                        && !self.physical_reserve_candidate(record.source, *other)
                        && self.front_line_assignment_by_unit.get(other) == Some(&record.source)
                        && self
                            .unit(*other)
                            .is_some_and(Unit::is_organised_combat_unit)
                        && !self.defensive_manual(*other)
                        && self.order(*other).is_none_or(|o| {
                            !o.status().is_active() || o.destination() == Some(unit.position())
                        })
                })
            {
                record.rear_holds.insert(id, RearStagingHold::Replacement);
                continue;
            }
            let Some(reserve) = record
                .reserves
                .get(&id)
                .or_else(|| record.surplus.get(&id))
                .cloned()
            else {
                continue;
            };
            let Some(component) = topology.component(reserve.component) else {
                continue;
            };
            let completed_fallback = self
                .fallback_for_source(record.source)
                .filter(|plan| plan.phase == crate::FallbackPhase::Complete);
            // Withdrawal may turn a previously surplus reserve into the sole
            // holder of an established rear slot. Revalidate that retained duty
            // before allowing ordinary reserve staging to take it away.
            if completed_fallback.is_some_and(|plan| {
                self.unit(id)
                    .is_some_and(|unit| plan.cells.contains(&unit.position()))
            }) && !self.defensive_safe_donor(record, id, topology)
            {
                record.reserves.remove(&id);
                record.surplus.remove(&id);
                self.clear_defensive_movement(record.source, id);
                self.mark_assigned_front_line_pending(id);
                continue;
            }
            // Responsibility follows the committed component/sector, never the
            // coordinate where a surplus battalion happened to become reserve.
            let primary_sector = (topology.primary == Some(reserve.component))
                .then(|| primary_sectors.iter().find(|s| s.units.contains(&id)))
                .flatten();
            let whole_front = primary_sector.and(primary_front.as_deref());
            let positions = if completed_fallback.is_some() {
                self.defensive_positions(record.source, component)
            } else if let Some(sector) = primary_sector {
                sector.positions.clone()
            } else {
                topology
                    .sectors
                    .iter()
                    .find(|sector| {
                        sector.component == reserve.component && sector.units.contains(&id)
                    })
                    .map_or_else(
                        || self.defensive_positions(record.source, component),
                        |sector| sector.positions.clone(),
                    )
            };
            let Some(anchor) = positions
                .iter()
                .copied()
                .min_by_key(|cell| (cell.distance_to(reserve.anchor), *cell))
            else {
                continue;
            };
            if let Some(retained) = record
                .reserves
                .get_mut(&id)
                .or_else(|| record.surplus.get_mut(&id))
            {
                retained.anchor = anchor;
            }
            let Some(unit) = self.unit(id) else {
                continue;
            };
            let position = unit.position();
            let rules = record.intent.posture.rules();
            let distance =
                |cell: MicroHexCoord| positions.iter().map(|front| cell.distance_to(*front)).min();
            let rear = |cell| {
                self.safe_defensive_rear_cell(record.faction, &positions, component, cell)
                    && distance(cell).is_some_and(|d| d <= rules.reserve_acceptable_distance)
                    && whole_front.is_none_or(|whole| {
                        Self::rear_sector_affinity(
                            cell,
                            positions.iter().copied(),
                            whole.iter().copied(),
                        )
                    })
            };
            if rear(position)
                && reserve
                    .destination
                    .is_none_or(|cell| cell == position || !rear(cell))
            {
                self.clear_defensive_movement(record.source, id);
                if let Some(retained) = record
                    .reserves
                    .get_mut(&id)
                    .or_else(|| record.surplus.get_mut(&id))
                {
                    retained.destination = Some(position);
                }
                continue;
            }
            if reserve.destination.is_some_and(|cell| {
                self.orders.get(&id).is_some_and(|order| {
                    if !order.status().is_active() || order.destination() != Some(cell) {
                        return false;
                    }
                    if sector_aware
                        && (order.status() == OrderStatus::Blocked
                            || !order
                                .remaining_path()
                                .iter()
                                .all(|cell| self.coverage_friendly_cell(record.faction, *cell)))
                    {
                        return false;
                    }
                    // The origin of the retained leg remains available after
                    // saving and restoring and after transient route detours.
                    // Revalidate progress against the current responsibility,
                    // not merely the unit's instantaneous coordinate.
                    rear(cell)
                        || (allow_rear_progress
                            && order.source()
                                == (MovementPlanSource::DefensiveResponse {
                                    source: record.source,
                                })
                            && self.defensive_interior(record.faction, cell)
                            && order
                                .active_route()
                                .and_then(|leg| leg.route().path().first())
                                .and_then(|origin| distance(*origin))
                                .is_some_and(|from| {
                                    distance(cell).is_some_and(|to| {
                                        to > rules.reserve_acceptable_distance && to < from
                                    })
                                }))
                })
            }) {
                continue;
            }
            let mut candidates =
                local_cells(anchor, record.intent.posture.rules().reserve_staging_radius)
                    .into_iter()
                    .filter(|cell| {
                        rear(*cell)
                            && self.map.get(*cell).is_some_and(|t| t.is_traversable())
                            && self.blocking_occupant_for(id, *cell).is_none()
                            && (!sector_aware
                                || self
                                    .rear_inbound_load(id, *cell)
                                    .saturating_add(unit.stack_cost().value())
                                    <= self.stack_capacity(*cell).value())
                    })
                    .collect::<Vec<_>>();
            self.clear_defensive_movement(record.source, id);
            if let Some(retained) = record
                .reserves
                .get_mut(&id)
                .or_else(|| record.surplus.get_mut(&id))
            {
                retained.destination = None;
            }
            let mut destination = None;
            let reachable = if sector_aware && !candidates.is_empty() {
                // One bounded reachability search ranks all legal rear slots by
                // real travel cost, including river crossings and terrain.
                self.record_work(crate::WorkMetric::DefensiveRoutes, 1);
                crate::movement::reachable_friendly_area_from(
                    self,
                    id,
                    position,
                    TravelTicks::new(u64::from(rules.reserve_staging_route_ticks)),
                )
                .ok()
            } else {
                None
            };
            if sector_aware {
                if let Some(reachable) = reachable.as_ref() {
                    let hq = self
                        .rear_hq_position(primary_sector.map_or(record.owner, |s| s.formation))
                        .or_else(|| self.rear_hq_position(record.owner));
                    let target = candidates
                        .iter()
                        .filter_map(|&cell| {
                            Some((
                                distance(cell)?.abs_diff(2),
                                self.rear_inbound_load(id, cell),
                                cell.distance_to(anchor),
                                hq.map_or(0, |hq| hq.distance_to(cell)),
                                reachable.arrival_at(cell)?,
                                self.rear_supply_distance(record.faction, cell),
                                cell,
                            ))
                        })
                        .min()
                        .map(|(_, _, _, _, _, _, cell)| cell);
                    if let Some(cell) = target
                        && self.defensive_move_with_horizon(
                            record,
                            id,
                            cell,
                            rules.reserve_staging_route_ticks,
                        )
                    {
                        destination = Some(cell);
                    }
                }
            } else {
                candidates.sort_by_key(|cell| {
                    (
                        if record.surplus.contains_key(&id) {
                            self.rear_inbound_load(id, *cell)
                        } else {
                            0
                        },
                        if record.surplus.contains_key(&id) {
                            positions
                                .iter()
                                .map(|p| p.distance_to(*cell))
                                .min()
                                .unwrap_or(0)
                                .abs_diff(2)
                        } else {
                            0
                        },
                        position.distance_to(*cell),
                        cell.distance_to(anchor),
                        *cell,
                    )
                });
                for cell in candidates.into_iter().take(rules.candidate_limit) {
                    if self.defensive_move_with_horizon(
                        record,
                        id,
                        cell,
                        rules.reserve_staging_route_ticks,
                    ) {
                        destination = Some(cell);
                        break;
                    }
                }
            }
            if destination.is_none() && allow_rear_progress {
                destination = self.progress_defensive_rear_staging(
                    record,
                    id,
                    &positions,
                    component,
                    whole_front,
                    reachable.as_ref(),
                );
            }
            if let Some(reserve) = record
                .reserves
                .get_mut(&id)
                .or_else(|| record.surplus.get_mut(&id))
            {
                reserve.destination = destination;
            }
        }
    }

    fn update_defensive_responses(
        &mut self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
    ) {
        let mut reliefs = Vec::new();
        for response_id in record.active_responses.clone() {
            let Some(response) = record.responses.get_mut(&response_id) else {
                continue;
            };
            if !matches!(
                response.status,
                DefensiveResponseStatus::Moving | DefensiveResponseStatus::Committed
            ) {
                continue;
            }
            if response
                .offensive_plan
                .and_then(|id| self.offensive_plan(id))
                .is_some_and(|p| p.participant_scope.is_none())
            {
                response.status = DefensiveResponseStatus::Cancelled;
                continue;
            }
            let component = migrated_component(topology, response.component, response.target);
            if let Some(component) = component {
                response.component = component;
            }
            let cancelled = component.is_none()
                || (response.offensive_plan.is_some() && !record.intent.counterattacks)
                || (response.offensive_plan.is_none()
                    && self.control_at(response.target)
                        != Some(TerritorialControl::Controlled(record.faction)))
                || response
                    .units
                    .iter()
                    .any(|id| !record.participants.contains(id) || self.defensive_manual(*id));
            if cancelled {
                response.status = DefensiveResponseStatus::Cancelled;
                // Offensive cancellation releases only its own actions; manual
                // orders and unrelated shared-combat participants survive.
                if let Some(id) = response.offensive_plan {
                    self.set_offensive_execution(
                        record.faction,
                        id,
                        crate::OffensiveExecutionAction::Pause,
                    );
                }
                for &id in &response.units {
                    self.clear_defensive_movement(record.source, id);
                }
            } else if let Some(id) = response.offensive_plan {
                response.status = match self.offensive_plan(id) {
                    Some(plan) if plan.execution.phase == OffensiveExecutionPhase::Completed => {
                        DefensiveResponseStatus::Satisfied
                    }
                    Some(plan)
                        if plan.execution.phase == OffensiveExecutionPhase::Active
                            && plan.execution.failed_contacts.is_empty() =>
                    {
                        DefensiveResponseStatus::Committed
                    }
                    _ => DefensiveResponseStatus::Failed,
                };
                if response.status == DefensiveResponseStatus::Failed {
                    self.set_offensive_execution(
                        record.faction,
                        id,
                        crate::OffensiveExecutionAction::Pause,
                    );
                }
            } else if response.units.iter().all(|id| {
                self.unit(*id).is_some_and(|u| {
                    u.position() == response.target && u.is_organised_combat_unit()
                })
            }) {
                response.status = DefensiveResponseStatus::Satisfied;
                reliefs.push((response.id, response.target, response.component));
                for &id in &response.units {
                    record.retained_until.insert(
                        id,
                        self.clock
                            .elapsed()
                            .value()
                            .saturating_add(record.intent.posture.rules().quiet_ticks),
                    );
                }
            } else if response.units.iter().any(|id| {
                !self.unit(*id).is_some_and(Unit::is_organised_combat_unit)
                    || !self.orders.get(id).is_some_and(|o| o.status().is_active())
            }) {
                response.status = DefensiveResponseStatus::Failed;
            }
        }
        for id in record.active_responses.clone() {
            if let Some(response) = record.responses.get(&id)
                && !matches!(
                    response.status,
                    DefensiveResponseStatus::Moving | DefensiveResponseStatus::Committed
                )
            {
                record.active_responses.remove(&id);
                for unit in &response.units {
                    record.missions.remove(unit);
                    if response.offensive_plan.is_none() {
                        self.clear_defensive_movement(record.source, *unit);
                    }
                    self.mark_assigned_front_line_pending(*unit);
                }
                if response.status == DefensiveResponseStatus::Cancelled
                    && let Some(count) = record
                        .response_counts
                        .get_mut(&(response.threat, response.threat_started_at))
                {
                    *count = count.saturating_sub(1);
                }
            }
        }
        for (response_id, target, component) in reliefs {
            let candidate = self
                .occupants_at(target)
                .iter()
                .copied()
                .filter(|id| {
                    self.defensive_available(record, *id)
                        && !record.reserves.contains_key(id)
                        && self.unit(*id).is_some_and(DefensiveRules::needs_relief)
                })
                .min_by_key(|id| {
                    (
                        self.unit(*id)
                            .map_or(u16::MAX, |u| u.organisation().value()),
                        *id,
                    )
                });
            if let Some(id) = candidate {
                // The replacement has physically arrived before any withdrawal.
                record.coverage_assignments.remove(&id);
                record.reserves.insert(
                    id,
                    DefensiveReserve {
                        unit: id,
                        component,
                        anchor: target,
                        destination: None,
                    },
                );
                self.clear_owned_front_line_movement_plan(id, record.source);
                self.mark_assigned_front_line_pending(id);
                if let Some(response) = record.responses.get_mut(&response_id) {
                    response.kind = DefensiveResponseKind::Relief;
                    response.relieved_unit = Some(id);
                }
            }
        }
    }

    fn repair_critical_continuity(
        &mut self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
    ) {
        if !record.intent.counterattacks
            || record.next_response == u64::MAX
            || self.offensive_plan_for_source(record.source).is_some()
        {
            return;
        }
        let timed = self.playable_encounter().is_some();
        let mut threats = record
            .response_threats(timed)
            .filter(|t| {
                t.kind == DefensiveThreatKind::Continuity
                    && t.severity == DefensiveSeverity::Critical
            })
            .cloned()
            .collect::<Vec<_>>();
        if !timed {
            threats.sort_by_key(DefensiveThreat::priority);
        }
        for threat in threats {
            let mut candidates =
                local_cells(threat.anchor, record.intent.posture.rules().response_radius)
                    .into_iter()
                    .flat_map(|cell| self.occupants_at(cell).iter().copied())
                    .filter(|id| record.participants.contains(id))
                    .collect::<Vec<_>>();
            candidates.sort_unstable();
            candidates.dedup();
            if self.try_defensive_counterattack(record, topology, &threat, &candidates, true) {
                break;
            }
        }
    }

    fn respond_defensively(
        &mut self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
        now: u64,
    ) {
        let critical_open = self
            .derive_frontage_coverage(record.source, Some(record), &BTreeSet::new())
            .is_some_and(|o| {
                o.windows
                    .iter()
                    .any(|w| w.condition == crate::FrontageCoverageCondition::CriticalGap)
            });
        let mut threats = record
            .response_threats(self.playable_encounter().is_some())
            .filter(|t| t.severity >= DefensiveSeverity::Serious)
            .cloned()
            .collect::<Vec<_>>();
        threats.sort_by_key(DefensiveThreat::priority);
        let mut responded_here = Vec::<MicroHexCoord>::new();
        record.counterattack_reason = if critical_open {
            DefensiveCounterattackReason::CriticalCoverage
        } else if record.intent.counterattacks {
            DefensiveCounterattackReason::NoLocalOpportunity
        } else {
            DefensiveCounterattackReason::Disabled
        };
        for threat in threats {
            if responded_here
                .iter()
                .any(|c| c.distance_to(threat.anchor) <= 2)
            {
                continue;
            }
            if record.next_response == u64::MAX {
                break;
            }
            let responses: usize = local_cells(threat.anchor, 2)
                .iter()
                .filter_map(|cell| record.response_counts.get(&(*cell, threat.started_at)))
                .sum();
            let limit = if threat.severity == DefensiveSeverity::Critical {
                2
            } else {
                1
            };
            if responses >= limit {
                continue;
            }
            let Some(component) = topology.component(threat.component) else {
                continue;
            };
            let target = self
                .defensive_positions(record.source, component)
                .into_iter()
                .min_by_key(|c| (c.distance_to(threat.anchor), *c));
            let Some(target) = target else {
                continue;
            };
            let approach = threat.kind == DefensiveThreatKind::Approach;
            let mut candidates = record
                .reserves
                .iter()
                .filter(|(_, r)| !approach || r.component == threat.component)
                .map(|(&id, _)| id)
                .filter(|id| {
                    self.defensive_available(record, *id)
                        && (!self.coherent_reserve_holds(*id)
                            || threat.severity == DefensiveSeverity::Critical)
                        && self.unit(*id).is_some_and(|u| {
                            // A precaution cannot spend a recovering reserve.
                            (!approach || !DefensiveRules::needs_relief(u))
                                && u.position().distance_to(target)
                                    <= u64::from(record.intent.posture.rules().response_radius)
                        })
                })
                .collect::<Vec<_>>();
            candidates.sort_by_key(|id| {
                (
                    record
                        .reserves
                        .get(id)
                        .is_none_or(|r| r.component != threat.component),
                    self.unit(*id)
                        .map_or(u64::MAX, |u| u.position().distance_to(target)),
                    *id,
                )
            });
            // A distant concentration cannot pull a holder out of position.
            if !approach {
                candidates.extend(
                    local_cells(target, 2)
                        .into_iter()
                        .flat_map(|c| self.occupants_at(c).iter().copied())
                        .filter(|id| {
                            record.participants.contains(id)
                                && !record.reserves.contains_key(id)
                                && (!self.coherent_reserve_holds(*id)
                                    || threat.severity == DefensiveSeverity::Critical)
                                && self.defensive_available(record, *id)
                                && self.defensive_safe_donor(record, *id, topology)
                                && self.unit(*id).is_some_and(|u| {
                                    u.position().distance_to(target) <= 2 && u.position() != target
                                })
                        }),
                );
            }
            if record.intent.counterattacks
                && !approach
                && (threat.kind != DefensiveThreatKind::Continuity
                    || responses > 0
                    || candidates.is_empty())
                && self.try_defensive_counterattack(
                    record,
                    topology,
                    &threat,
                    &candidates,
                    critical_open,
                )
            {
                responded_here.push(threat.anchor);
                continue;
            }
            for id in candidates
                .into_iter()
                .take(record.intent.posture.rules().candidate_limit)
            {
                if self.defensive_move(record, id, target) {
                    self.commit_reserve_unit(record.owner, id);
                    record.coverage_assignments.remove(&id);
                    record.reserves.remove(&id);
                    responded_here.push(threat.anchor);
                    let response = DefensiveResponse {
                        relieved_unit: None,
                        threat_started_at: threat.started_at,
                        id: record.next_response,
                        threat: threat.anchor,
                        component: threat.component,
                        kind: if threat.kind == DefensiveThreatKind::CoverageGap {
                            DefensiveResponseKind::EmergencyPlug
                        } else {
                            DefensiveResponseKind::Reinforce
                        },
                        target,
                        units: BTreeSet::from([id]),
                        status: DefensiveResponseStatus::Moving,
                        offensive_plan: None,
                    };
                    record.next_response = record.next_response.saturating_add(1);
                    record.active_responses.insert(response.id);
                    for &unit in &response.units {
                        record.missions.insert(unit, response.id);
                    }
                    *record
                        .response_counts
                        .entry((response.threat, response.threat_started_at))
                        .or_default() += 1;
                    record.responses.insert(response.id, response);
                    record.replenish_after =
                        now.saturating_add(record.intent.posture.rules().quiet_ticks);
                    break;
                }
            }
        }
    }

    /// A stack may have several individually replaceable donors but still need
    /// a holder. Check only the adjacent group actually considered for this
    /// target, including its combined effect on each donor's local support.
    fn counterattack_donors(
        &self,
        record: &DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
        candidates: &[UnitId],
        target: MicroHexCoord,
    ) -> Vec<UnitId> {
        let mut donors = BTreeSet::new();
        let mut participants = Vec::new();
        let mut remaining = record.intent.posture.rules().candidate_limit;
        for &id in candidates {
            if remaining == 0 {
                break;
            }
            if topology.responsibilities.get(&id).copied() != topology.primary
                || !self.defensive_available(record, id)
                || !self.offensive_ready(id, record.intent.posture.offensive_posture())
                || self
                    .attack_eligibility_with_context(id, target, Some(record.faction), donors.len())
                    .is_err()
                || !donors.insert(id)
            {
                continue;
            }
            remaining -= 1;
            if self.coverage_removal_safe(record.source, Some(record), &donors)
                && donors.iter().all(|&donor| {
                    record.reserves.contains_key(&donor)
                        || self.defensive_support_remains(record, donor, topology, &donors)
                })
            {
                participants.push(id);
            } else {
                donors.remove(&id);
            }
        }
        participants
    }

    fn try_defensive_counterattack(
        &mut self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
        threat: &DefensiveThreat,
        candidates: &[UnitId],
        critical_open: bool,
    ) -> bool {
        let completed = self
            .offensive_plan_for_source(record.source)
            .filter(|plan| {
                plan.participant_scope.is_some()
                    && plan.execution.phase == OffensiveExecutionPhase::Completed
                    && record.responses.values().any(|r| {
                        r.offensive_plan == Some(plan.id)
                            && r.status == DefensiveResponseStatus::Satisfied
                    })
            })
            .map(|plan| plan.id);
        if let Some(id) = completed {
            self.delete_offensive_plan(record.faction, id);
        }
        if self.offensive_plan_for_source(record.source).is_some() {
            record.counterattack_reason = DefensiveCounterattackReason::ExistingOffensivePlan;
            return false;
        }
        // Existing offensive authority is explicitly primary-lineage only.
        if topology.primary != Some(threat.component)
            || (threat.recent_losses == 0 && threat.kind != DefensiveThreatKind::Continuity)
        {
            return false;
        }
        let Some(component) = topology.primary_component() else {
            return false;
        };
        let mut objectives = component
            .edges
            .iter()
            .filter(|edge| {
                ((!critical_open && record.losses.contains_key(&edge.opposing()))
                    || ((critical_open || threat.kind == DefensiveThreatKind::Continuity)
                        && self.restores_local_continuity(record.faction, edge.opposing())))
                    && edge.opposing().distance_to(threat.anchor) <= 3
            })
            .map(|edge| (edge.opposing(), edge.friendly()))
            .collect::<Vec<_>>();
        objectives.sort_unstable();
        objectives.dedup();
        // Local shoulders are actual friendly territorial neighbours. No map
        // flood fill, original-authored-front comparison or topology mutation.
        objectives.sort_by_key(|(target, _)| {
            (
                Reverse(
                    local_cells(*target, 1)
                        .iter()
                        .filter(|c| {
                            self.control_at(**c)
                                == Some(TerritorialControl::Controlled(record.faction))
                        })
                        .count(),
                ),
                *target,
            )
        });
        for (target, anchor) in objectives
            .into_iter()
            .take(record.intent.posture.rules().candidate_limit)
        {
            let shoulders = local_cells(target, 1)
                .iter()
                .filter(|c| {
                    self.control_at(**c) == Some(TerritorialControl::Controlled(record.faction))
                })
                .count();
            if shoulders < 2 {
                continue;
            }
            let participants = self.counterattack_donors(record, topology, candidates, target);
            if participants.is_empty() {
                record.counterattack_reason = DefensiveCounterattackReason::InsufficientOdds;
                continue;
            }
            let friendly = self.estimate_friendly_attack(&participants, target);
            let enemy = self.estimate_enemy_strength(record.faction, target);
            let threshold = record.intent.posture.rules().counterattack_ratio_percent;
            if friendly.active_attackers == 0
                || u64::from(friendly.attack_power) * 100
                    < u64::from(enemy.defence_power) * threshold
            {
                record.counterattack_reason = DefensiveCounterattackReason::InsufficientOdds;
                continue;
            }
            let OffensivePlanCommandResult::Created(plan_id) =
                self.create_offensive_plan(record.faction, record.source, &[anchor, target])
            else {
                continue;
            };
            if let Some(plan) = self.offensive.records.get_mut(&plan_id) {
                plan.participant_scope =
                    Some(participants.iter().map(|id| (*id, anchor)).collect());
                plan.execution.posture = record.intent.posture.offensive_posture();
                plan.execution.reserve_policy = crate::OffensiveReservePolicy::None;
                plan.execution.exploitation_policy = crate::OffensiveExploitationPolicy::None;
            }
            if self.set_offensive_execution(
                record.faction,
                plan_id,
                crate::OffensiveExecutionAction::Execute,
            ) != OffensivePlanCommandResult::ExecutionChanged(plan_id)
            {
                self.delete_offensive_plan(record.faction, plan_id);
                continue;
            }
            for id in &participants {
                self.commit_reserve_unit(record.owner, *id);
                self.clear_defensive_movement(record.source, *id);
                record.reserves.remove(id);
                record.coverage_assignments.remove(id);
            }
            let response = DefensiveResponse {
                relieved_unit: None,
                threat_started_at: threat.started_at,
                id: record.next_response,
                threat: threat.anchor,
                component: threat.component,
                kind: DefensiveResponseKind::Counterattack,
                target,
                units: participants.into_iter().collect(),
                status: DefensiveResponseStatus::Committed,
                offensive_plan: Some(plan_id),
            };
            record.next_response = record.next_response.saturating_add(1);
            record.active_responses.insert(response.id);
            for &unit in &response.units {
                record.missions.insert(unit, response.id);
            }
            *record
                .response_counts
                .entry((response.threat, response.threat_started_at))
                .or_default() += 1;
            record.responses.insert(response.id, response);
            record.counterattack_reason = DefensiveCounterattackReason::Issued;
            return true;
        }
        false
    }
}

/// Checked local enumeration also works at the signed coordinate boundary.
pub(super) fn local_cells(centre: MicroHexCoord, radius: u32) -> Vec<MicroHexCoord> {
    let radius = i32::try_from(radius.min(16)).unwrap_or(16);
    let mut cells = Vec::new();
    for dq in -radius..=radius {
        for dr in (-radius).max(-dq - radius)..=radius.min(-dq + radius) {
            if let (Some(q), Some(r)) = (centre.q().checked_add(dq), centre.r().checked_add(dr)) {
                cells.push(MicroHexCoord::new(q, r));
            }
        }
    }
    cells
}

fn component_descends(
    topology: &crate::EffectiveFrontageTopology,
    current: FrontComponentId,
    previous: FrontComponentId,
) -> bool {
    current == previous || topology.component(current).is_some_and(|c| c.parents.contains(&previous))
        || topology.changes.iter().any(|change| matches!(change,
            crate::FrontTopologyChange::Merged { survivor, retired } if *survivor == current && retired.contains(&previous)))
}

pub(super) fn migrated_component(
    topology: &crate::EffectiveFrontageTopology,
    previous: FrontComponentId,
    anchor: MicroHexCoord,
) -> Option<FrontComponentId> {
    topology
        .components
        .iter()
        .filter(|c| component_descends(topology, c.id, previous))
        .min_by_key(|c| {
            (
                c.edges
                    .iter()
                    .map(|e| e.friendly().distance_to(anchor))
                    .min()
                    .unwrap_or(u64::MAX),
                c.id,
            )
        })
        .map(|c| c.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defensive_watch_updates_touch_only_changed_coordinate_memberships() {
        let mut state = GameState::new(MicroHexMap::new());
        let primary = FrontLineOrderId::new(1);
        let neighbour = FrontLineOrderId::new(2);
        let before = local_cells(MicroHexCoord::new(-5, 2), 4)
            .into_iter()
            .collect::<BTreeSet<_>>();
        let removed = *before.first().unwrap();
        let retained = *before.last().unwrap();
        let added = MicroHexCoord::new(0, 2);

        state.replace_defensive_watches(primary, before.iter().copied());
        state.replace_defensive_watches(neighbour, [removed, retained].into_iter());
        let work = state.work_diagnostics();
        state.replace_defensive_watches(primary, before.iter().copied());
        assert_eq!(
            state.work_diagnostics().since(work).defensive_watch_writes,
            0
        );

        let mut after = before;
        assert!(after.remove(&removed));
        assert!(after.insert(added));
        state.replace_defensive_watches(primary, after.iter().copied());
        assert_eq!(
            state.work_diagnostics().since(work).defensive_watch_writes,
            2
        );
        assert_eq!(state.defensive.coordinates[&primary], after);
        for (cell, expected) in [
            (removed, BTreeSet::from([neighbour])),
            (retained, BTreeSet::from([primary, neighbour])),
            (added, BTreeSet::from([primary])),
        ] {
            assert_eq!(state.defensive.watched[&cell], expected);
            state.defensive.pending.clear();
            state.wake_defensive_at(&[cell]);
            assert_eq!(state.defensive.pending, expected);
        }
    }

    #[test]
    fn defensive_local_windows_are_bounded_at_negative_and_extreme_coordinates() {
        for centre in [
            MicroHexCoord::new(-8, -9),
            MicroHexCoord::new(i32::MIN, i32::MAX),
            MicroHexCoord::new(i32::MAX, i32::MIN),
        ] {
            let cells = local_cells(centre, 4);
            assert!(cells.len() <= 61);
            assert!(cells.contains(&centre));
            assert!(cells.iter().all(|c| c.distance_to(centre) <= 4));
            assert_eq!(cells.iter().collect::<BTreeSet<_>>().len(), cells.len());
        }
    }
}
