//! Coherent reserve preference, with explicit ownership and retained commitments.
use super::*;
use crate::{
    CommandHierarchyRejection as Rejection, ReserveFormation, ReserveFormationResult as Result,
    ReserveFormationState as Phase,
};

impl GameState {
    pub(super) fn reserve_input_revisions(
        &self,
        units: impl Iterator<Item = UnitId>,
    ) -> Vec<(FormationId, u64)> {
        units
            .filter_map(|id| self.command.reserve_by_unit.get(&id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| self.command.reserves.get(id).map(|r| (*id, r.revision)))
            .collect()
    }
    pub(super) fn wake_reserves_at(&mut self, cells: &[MicroHexCoord]) {
        for cell in cells {
            if let Some(formations) = self.command.reserve_watched.get(cell) {
                self.command.reserve_pending.extend(formations);
            }
        }
    }
    fn register_reserve_coordinates(&mut self, reserve: &ReserveFormation) {
        if let Some(previous) = self.command.reserve_coordinates.remove(&reserve.formation) {
            for cell in previous {
                if let Some(ids) = self.command.reserve_watched.get_mut(&cell) {
                    ids.remove(&reserve.formation);
                    if ids.is_empty() {
                        self.command.reserve_watched.remove(&cell);
                    }
                }
            }
        }
        let mut cells = reserve
            .staging
            .map(|c| super::defensive::local_cells(c, 3))
            .unwrap_or_default()
            .into_iter()
            .collect::<BTreeSet<_>>();
        for unit in &reserve.participants {
            if let Some(u) = self.unit(*unit) {
                cells.extend(super::defensive::local_cells(u.position(), 1));
            }
            if let Some(order) = self.order(*unit) {
                cells.extend(order.remaining_path());
            }
        }
        for cell in &cells {
            self.command
                .reserve_watched
                .entry(*cell)
                .or_default()
                .insert(reserve.formation);
        }
        self.command
            .reserve_coordinates
            .insert(reserve.formation, cells);
    }

    pub fn reserve_formation(&self, formation: FormationId) -> Option<&ReserveFormation> {
        self.command.reserves.get(&formation)
    }

    pub(super) fn reserve_authority_permits(&self, owner: FormationId, unit: UnitId) -> bool {
        self.command
            .reserve_by_unit
            .get(&unit)
            .and_then(|id| self.command.reserves.get(id))
            .is_none_or(|r| {
                r.owner == owner
                    || (r.committed.contains(&unit)
                        && (owner == r.formation
                            || self.oob.is_effective_ancestor_of(
                                r.formation,
                                owner,
                                self.clock.elapsed(),
                            )))
            })
    }

    pub(super) fn coherent_reserve_holds(&self, unit: UnitId) -> bool {
        self.command
            .reserve_by_unit
            .get(&unit)
            .and_then(|id| self.command.reserves.get(id))
            .is_some_and(|r| !r.committed.contains(&unit))
    }

    pub(super) fn commit_reserve_unit(&mut self, owner: FormationId, unit: UnitId) {
        let Some(formation) = self.command.reserve_by_unit.get(&unit).copied() else {
            return;
        };
        if let Some(r) = self.command.reserves.get_mut(&formation)
            && r.owner == owner
        {
            r.committed.insert(unit);
            r.state = if r.committed.len() == r.participants.len() {
                Phase::Committed
            } else {
                Phase::PartiallyCommitted
            };
            r.retain_until = self
                .clock
                .elapsed()
                .value()
                .saturating_add(crate::CommandCohesionRules::default().reserve_retention_ticks);
            r.revision += 1;
            self.command
                .reserve_due
                .entry(r.retain_until)
                .or_default()
                .insert(formation);
        }
        self.note_command_unit_changes(&[unit]);
        if let Some(source) = self.front_line_assignment_by_unit.get(&unit).copied() {
            self.dirty_command_source(source);
        }
    }

    pub(super) fn set_reserve_formation(
        &mut self,
        faction: FactionId,
        owner: FormationId,
        formation: FormationId,
        designated: bool,
    ) -> Result {
        let Some(record) = self.oob.formation(formation) else {
            return Result::Rejected(Rejection::IneligibleFormation(formation));
        };
        if record.faction() != faction
            || self
                .oob
                .formation(owner)
                .is_none_or(|f| f.faction() != faction)
        {
            return Result::Rejected(Rejection::WrongFaction);
        }
        if self
            .oob
            .formation(owner)
            .is_none_or(|f| !f.capabilities().can_execute_operations())
        {
            return Result::Rejected(Rejection::IneligibleFormation(owner));
        }
        if !designated {
            if self
                .command
                .reserves
                .get(&formation)
                .is_some_and(|r| r.owner != owner)
            {
                return Result::Rejected(Rejection::InvalidHierarchy);
            }
            if let Some(cells) = self.command.reserve_coordinates.remove(&formation) {
                for cell in cells {
                    if let Some(ids) = self.command.reserve_watched.get_mut(&cell) {
                        ids.remove(&formation);
                        if ids.is_empty() {
                            self.command.reserve_watched.remove(&cell);
                        }
                    }
                }
            }
            self.command.reserve_pending.remove(&formation);
            if let Some(reserve) = self.command.reserves.remove(&formation) {
                for unit in reserve.participants {
                    self.command.reserve_by_unit.remove(&unit);
                    self.clear_reserve_staging(formation, unit);
                    self.request_operational_reintegration(unit);
                    self.mark_assigned_front_line_pending(unit);
                    if let Some(source) = self.front_line_assignment_by_unit.get(&unit).copied() {
                        self.wake_offensive_source(source);
                    }
                    self.note_command_unit_changes(&[unit]);
                }
            }
            return Result::Removed(formation);
        }
        if !record.is_active()
            || !record.capabilities().is_independently_commandable()
            || self
                .oob
                .effective_parent(formation, self.clock.elapsed())
                .map(FormationRecord::id)
                != Some(owner)
            || (self.is_army(owner) && record.kind() != FormationKind::ArmyCorps)
        {
            return Result::Rejected(Rejection::IneligibleFormation(formation));
        }
        if self.command.reserves.contains_key(&formation) {
            return Result::Updated(formation);
        }
        let participants = self
            .effective_operational_manoeuvre_battalion_ids(formation)
            .into_iter()
            .collect::<BTreeSet<_>>();
        if participants.is_empty()
            || participants
                .iter()
                .any(|u| self.command.reserve_by_unit.contains_key(u))
        {
            return Result::Rejected(Rejection::OperationalConflict(formation));
        }
        // Higher reserve authority cannot seize an executing Corps operation.
        if self.is_army(owner) && self.formation_has_operational_conflict(formation) {
            return Result::Rejected(Rejection::OperationalConflict(formation));
        }
        let staging = self
            .oob
            .command_node_formation(formation)
            .and_then(|f| f.hq_unit())
            .and_then(|id| self.unit(id))
            .map(Unit::position);
        let mut committed = BTreeSet::new();
        for &unit in &participants {
            if self.defensive_manual(unit)
                || self.engagement_for_unit(unit).is_some()
                || self.has_active_destination_intent(unit)
            {
                committed.insert(unit);
            }
        }
        let state = if committed.is_empty() {
            Phase::Staging
        } else {
            Phase::PartiallyCommitted
        };
        for &unit in &participants {
            self.command.reserve_by_unit.insert(unit, formation);
            self.mark_assigned_front_line_pending(unit);
            if let Some(source) = self.front_line_assignment_by_unit.get(&unit).copied() {
                self.wake_offensive_source(source);
            }
        }
        self.command.reserves.insert(
            formation,
            ReserveFormation {
                owner,
                formation,
                participants,
                committed,
                manual_units: BTreeSet::new(),
                staging,
                state,
                retain_until: 0,
                revision: 1,
            },
        );
        self.note_command_unit_changes(
            &self.command.reserves[&formation]
                .participants
                .iter()
                .copied()
                .collect::<Vec<_>>(),
        );
        self.command.reserve_pending.insert(formation);
        Result::Updated(formation)
    }

    pub(super) fn commit_reserve_formation(
        &mut self,
        faction: FactionId,
        owner: FormationId,
        formation: FormationId,
    ) -> Result {
        if self
            .oob
            .formation(owner)
            .is_none_or(|f| f.faction() != faction)
        {
            return Result::Rejected(Rejection::WrongFaction);
        }
        let Some(reserve) = self
            .command
            .reserves
            .get(&formation)
            .filter(|r| r.owner == owner)
            .cloned()
        else {
            return Result::Rejected(Rejection::InvalidHierarchy);
        };
        for unit in reserve.participants {
            self.commit_reserve_unit(owner, unit);
            self.clear_reserve_staging(formation, unit);
            self.mark_assigned_front_line_pending(unit);
            self.request_operational_reintegration(unit);
        }
        if self.is_army(owner) {
            let plan = self
                .command
                .armies
                .values()
                .filter(|d| d.army == owner)
                .find_map(|d| d.child_objectives.get(&formation))
                .copied();
            if let Some(plan) = plan {
                self.reconcile_pending_front_lines();
                self.set_offensive_execution(
                    faction,
                    plan,
                    crate::OffensiveExecutionAction::Execute,
                );
            }
        }
        Result::Updated(formation)
    }

    fn clear_reserve_staging(&mut self, formation: FormationId, unit: UnitId) {
        if self
            .orders
            .get(&unit)
            .is_some_and(|o| o.source() == (MovementPlanSource::OperationalReserve { formation }))
        {
            self.clear_order_for_engagement(unit);
        }
    }

    pub(super) fn process_reserve_formations(&mut self) {
        let now = self.clock.elapsed().value();
        while self
            .command
            .reserve_due
            .first_key_value()
            .is_some_and(|(tick, _)| *tick <= now)
        {
            if let Some((_, ids)) = self.command.reserve_due.pop_first() {
                self.command.reserve_pending.extend(ids);
            }
        }
        for id in std::mem::take(&mut self.command.reserve_pending) {
            let Some(mut r) = self.command.reserves.get(&id).cloned() else {
                continue;
            };
            // Army reserves stay under their Corps; Army never stages their Battalions.
            if self.is_army(r.owner) {
                continue;
            }
            let previous = r.clone();
            let mut all_staged = true;
            for unit in r.participants.iter().copied().collect::<Vec<_>>() {
                let member = self
                    .oob
                    .battalion_formation_for_unit(unit)
                    .is_some_and(|leaf| {
                        self.oob.is_effective_ancestor_of(
                            r.formation,
                            leaf.id(),
                            self.clock.elapsed(),
                        )
                    });
                if !member {
                    r.participants.remove(&unit);
                    r.committed.remove(&unit);
                    self.command.reserve_by_unit.remove(&unit);
                    self.clear_reserve_staging(id, unit);
                    continue;
                }
                if self.defensive_manual(unit) {
                    r.committed.insert(unit);
                    r.manual_units.insert(unit);
                    continue;
                }
                if r.manual_units.remove(&unit) {
                    r.retain_until = now.saturating_add(
                        crate::CommandCohesionRules::default().reserve_retention_ticks,
                    );
                    self.command
                        .reserve_due
                        .entry(r.retain_until)
                        .or_default()
                        .insert(id);
                }
                if self.engagement_for_unit(unit).is_some()
                    || self.has_active_destination_intent(unit)
                {
                    all_staged = false;
                    continue;
                }
                let source = self.front_line_assignment_by_unit.get(&unit).copied();
                let safe = source.is_none_or(|source| {
                    self.coverage_donors_are_safe(source, &BTreeSet::from([unit]))
                });
                if r.committed.contains(&unit) {
                    if now < r.retain_until || !safe {
                        continue;
                    }
                    if source.is_some_and(|s| {
                        self.defensive_operation(s)
                            .is_some_and(|d| d.missions.contains_key(&unit))
                    }) {
                        continue;
                    }
                    r.committed.remove(&unit);
                }
                if !safe {
                    all_staged = false;
                    continue;
                }
                let Some(position) = self.unit(unit).map(Unit::position) else {
                    continue;
                };
                let anchor = r.staging.unwrap_or(position);
                if position.distance_to(anchor) <= 1
                    && !self.has_hostile_adjacent(self.units[&unit].faction(), position)
                {
                    continue;
                }
                all_staged = false;
                if self.orders.get(&unit).is_some_and(|o| {
                    o.status().is_active()
                        && o.source() == (MovementPlanSource::OperationalReserve { formation: id })
                }) {
                    continue;
                }
                let faction = self.units[&unit].faction();
                let mut candidates = super::defensive::local_cells(
                    anchor,
                    crate::CommandCohesionRules::default().staging_radius,
                )
                .into_iter()
                .filter(|c| {
                    self.coverage_friendly_cell(faction, *c)
                        && !self.has_hostile_adjacent(faction, *c)
                        && self.blocking_occupant_for(unit, *c).is_none()
                })
                .collect::<Vec<_>>();
                candidates.sort_by_key(|c| (c.distance_to(anchor), position.distance_to(*c), *c));
                for target in candidates
                    .into_iter()
                    .take(crate::CommandCohesionRules::default().staging_candidates)
                {
                    let Ok(RoutePlan::Found(route)) = crate::movement::plan_friendly_route_from(
                        self,
                        unit,
                        position,
                        target,
                        TravelTicks::new(
                            crate::CommandCohesionRules::default().staging_route_ticks,
                        ),
                    ) else {
                        continue;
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
                            MovementPlanSource::OperationalReserve { formation: id },
                        ),
                    );
                    self.active_movement_order_ids.insert(unit);
                    self.recovery_candidates.remove(&unit);
                    break;
                }
            }
            r.state = if r.committed.len() == r.participants.len() && !r.committed.is_empty() {
                Phase::Committed
            } else if !r.committed.is_empty() {
                Phase::PartiallyCommitted
            } else if all_staged {
                Phase::Coherent
            } else if !previous.committed.is_empty() {
                Phase::Reintegrating
            } else {
                Phase::Staging
            };
            if r != previous {
                r.revision = previous.revision.saturating_add(1);
            }
            self.register_reserve_coordinates(&r);
            if r != previous {
                for unit in &r.participants {
                    if let Some(source) = self.front_line_assignment_by_unit.get(unit).copied() {
                        self.wake_offensive_source(source);
                    }
                }
            }
            self.command.reserves.insert(id, r);
        }
    }
}
