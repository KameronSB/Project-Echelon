//! Coherent reserve preference, with explicit ownership and retained commitments.
use super::*;
use crate::{
    CommandHierarchyRejection as Rejection, ReserveFormation, ReserveFormationResult as Result,
    ReserveFormationState as Phase,
};

impl GameState {
    pub(super) fn rear_inbound_load(&self, unit: UnitId, cell: MicroHexCoord) -> u16 {
        self.occupants_at(cell)
            .iter()
            .copied()
            .chain(self.active_movement_order_ids.iter().copied().filter(|id| {
                self.unit(*id).is_some_and(|u| u.position() != cell)
                    && self
                        .order(*id)
                        .is_some_and(|o| o.destination() == Some(cell))
            }))
            .filter(|id| *id != unit)
            .filter_map(|id| self.unit(id))
            .map(|u| u.stack_cost().value())
            .fold(0, u16::saturating_add)
    }
    /// Prefer intact effective subformations before frontage consumes the roster.
    /// This extends defensive selection and uses the existing reserve admission,
    /// ownership, commitment and staging records; no hierarchy is changed.
    pub(super) fn select_defensive_reserve_formations(
        &mut self,
        record: &mut crate::DefensiveOperation,
    ) {
        let percent = record
            .intent
            .reserve_policy
            .percentage(record.intent.posture.offensive_posture());
        let total: u64 = record
            .participants
            .iter()
            .filter(|id| self.unit(**id).is_some_and(Unit::is_organised_combat_unit))
            .map(|id| u64::from(aggregate_combat_value(&self.units, &[*id], false)))
            .sum();
        record.reserve_target_power = total * u64::from(percent) / 100;
        if percent == 0 {
            let groups = self
                .command
                .reserves
                .values()
                .filter(|r| r.automatic_source == Some(record.source))
                .map(|r| r.formation)
                .collect::<Vec<_>>();
            for group in groups {
                self.set_reserve_formation(record.faction, record.owner, group, false);
            }
            return;
        }
        if record.suspended
            || self.player_offensive_reserves(record.source)
            || self.fallback_for_source(record.source).is_some()
        {
            return;
        }
        let Some(topology) = self.committed_frontage_topology(record.source).cloned() else {
            return;
        };
        if topology.unresolved.is_some() {
            return;
        }
        let required = topology
            .components
            .iter()
            .flat_map(|c| c.positions())
            .collect::<BTreeSet<_>>()
            .len();
        let usable = record
            .participants
            .iter()
            .filter(|id| self.defensive_available(record, **id))
            .count();
        let mut selected = self
            .command
            .reserves
            .values()
            .filter(|r| r.owner == record.owner)
            .flat_map(|r| r.participants.iter().copied())
            .filter(|id| record.participants.contains(id))
            .collect::<BTreeSet<_>>();
        selected.extend(record.reserves.keys().copied());
        let mut power: u64 = selected
            .iter()
            .map(|id| u64::from(aggregate_combat_value(&self.units, &[*id], false)))
            .sum();
        let mut candidates = Vec::new();
        let mut pending = self
            .oob
            .effective_children(record.owner, self.clock.elapsed())
            .iter()
            .map(|f| (0_u32, f.id()))
            .collect::<Vec<_>>();
        while let Some((depth, formation)) = pending.pop() {
            pending.extend(
                self.oob
                    .effective_children(formation, self.clock.elapsed())
                    .iter()
                    .map(|f| (depth + 1, f.id())),
            );
            let members = self
                .effective_operational_manoeuvre_battalion_ids(formation)
                .into_iter()
                .collect::<BTreeSet<_>>();
            if members.len() < 2
                || members.iter().any(|id| {
                    !self.defensive_available(record, *id)
                        || record.coverage_assignments.contains_key(id)
                        || selected.contains(id)
                        || self.command.reserve_by_unit.contains_key(id)
                })
            {
                continue;
            }
            let amount: u64 = members
                .iter()
                .map(|id| u64::from(aggregate_combat_value(&self.units, &[*id], false)))
                .sum();
            candidates.push((depth, Reverse(amount), formation, members));
        }
        candidates.sort();
        for (_, Reverse(amount), formation, members) in candidates {
            if amount == 0
                || power + amount > record.reserve_target_power
                || selected.len() + members.len() > usable.saturating_sub(required)
                || !selected.is_disjoint(&members)
            {
                continue;
            }
            if topology.components.iter().any(|component| {
                record
                    .participants
                    .iter()
                    .filter(|id| {
                        !members.contains(id)
                            && !selected.contains(id)
                            && self.defensive_available(record, **id)
                            && topology.responsibilities.get(id) == Some(&component.id)
                    })
                    .count()
                    < component.positions().len()
            }) {
                continue;
            }
            // Potential coverage admits a choice; staging still requires actual
            // replacement arrival and the existing strict donor-safety audit.
            self.admit_reserve_formation(
                record.owner,
                formation,
                members.clone(),
                Some(record.source),
            );
            selected.extend(members);
            power += amount;
        }
    }
    pub(super) fn schedule_reserves_for_responsibility(&mut self, source: FrontLineOrderId) {
        let Some(line) = self.front_line_order(source) else {
            return;
        };
        let affected = self
            .command
            .reserves
            .values()
            .filter(|reserve| {
                reserve.owner == line.commanding_formation()
                    || line.participating_formations().contains(&reserve.owner)
            })
            .map(|reserve| reserve.formation)
            .collect::<Vec<_>>();
        self.command.reserve_pending.extend(affected);
    }

    fn reserve_rear_cell(
        &self,
        faction: FactionId,
        cell: MicroHexCoord,
        edges: &[crate::FrontLineEdge],
    ) -> bool {
        if !self.coverage_friendly_cell(faction, cell)
            || self.has_hostile_adjacent(faction, cell)
            || super::defensive::local_cells(cell, 1)
                .iter()
                .any(|neighbor| {
                    self.control_at(*neighbor)
                        .is_some_and(|control| control != TerritorialControl::Controlled(faction))
                })
        {
            return false;
        }
        if edges.is_empty() {
            return true;
        }
        let distance = edges
            .iter()
            .map(|edge| cell.distance_to(edge.friendly()))
            .min()
            .unwrap_or(u64::MAX);
        (1..=crate::CommandCohesionRules::default().staging_acceptable_distance).contains(&distance)
            && edges
                .iter()
                .map(|edge| cell.distance_to(edge.opposing()))
                .min()
                .is_some_and(|opposing| distance < opposing)
    }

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
                // A failed route has no remaining path to watch. Retain the
                // bounded local corridor so reopening an intermediate cell can
                // wake staging even when neither endpoint changed.
                if !reserve.destinations.contains_key(unit)
                    && !reserve.committed.contains(unit)
                    && let Some(anchor) = reserve.staging
                {
                    let radius = u
                        .position()
                        .distance_to(anchor)
                        .saturating_add(u64::from(
                            crate::CommandCohesionRules::default().staging_radius,
                        ))
                        .min(crate::CommandCohesionRules::default().staging_route_ticks)
                        as u32;
                    cells.extend(
                        super::defensive::local_cells(u.position(), radius)
                            .into_iter()
                            .filter(|cell| self.map.get(*cell).is_some()),
                    );
                }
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
            .is_some_and(|r| !r.committed.contains(&unit) && !r.withdrawing.contains_key(&unit))
    }

    pub(super) fn commit_reserve_unit(&mut self, owner: FormationId, unit: UnitId) {
        let Some(formation) = self.command.reserve_by_unit.get(&unit).copied() else {
            return;
        };
        if let Some(r) = self.command.reserves.get_mut(&formation)
            && r.owner == owner
        {
            r.withdrawing.remove(&unit);
            r.destinations.remove(&unit);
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

    /// Check an explicit designation or release without running placement or
    /// changing the snapshot. Admission uses this same participant check.
    pub fn check_reserve_designation(
        &self,
        faction: FactionId,
        owner: FormationId,
        formation: FormationId,
        designated: bool,
    ) -> std::result::Result<(), Rejection> {
        self.reserve_designation_roster(faction, owner, formation, designated)
            .map(|_| ())
    }

    fn reserve_designation_roster(
        &self,
        faction: FactionId,
        owner: FormationId,
        formation: FormationId,
        designated: bool,
    ) -> std::result::Result<BTreeSet<UnitId>, Rejection> {
        let Some(record) = self.oob.formation(formation) else {
            return Err(Rejection::IneligibleFormation(formation));
        };
        if record.faction() != faction
            || self
                .oob
                .formation(owner)
                .is_none_or(|f| f.faction() != faction)
        {
            return Err(Rejection::WrongFaction);
        }
        if self
            .oob
            .formation(owner)
            .is_none_or(|f| !f.capabilities().can_execute_operations())
        {
            return Err(Rejection::IneligibleFormation(owner));
        }
        if !designated {
            if self
                .command
                .reserves
                .get(&formation)
                .is_some_and(|r| r.owner != owner)
            {
                return Err(Rejection::InvalidHierarchy);
            }
            return Ok(BTreeSet::new());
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
            return Err(Rejection::IneligibleFormation(formation));
        }
        if let Some(existing) = self.command.reserves.get(&formation) {
            if existing.owner != owner {
                return Err(Rejection::InvalidHierarchy);
            }
            return Ok(BTreeSet::new());
        }
        let participants = self
            .effective_operational_manoeuvre_battalion_ids(formation)
            .into_iter()
            .collect::<BTreeSet<_>>();
        if participants.is_empty()
            || participants
                .iter()
                .any(|u| self.command.reserve_by_unit.contains_key(u) || self.mission_owns_unit(*u))
        {
            return Err(Rejection::OperationalConflict(formation));
        }
        // Higher reserve authority cannot seize an executing Corps operation.
        if self.is_army(owner) && self.formation_has_operational_conflict(formation) {
            return Err(Rejection::OperationalConflict(formation));
        }
        Ok(participants)
    }

    pub(super) fn set_reserve_formation(
        &mut self,
        faction: FactionId,
        owner: FormationId,
        formation: FormationId,
        designated: bool,
    ) -> Result {
        let participants =
            match self.reserve_designation_roster(faction, owner, formation, designated) {
                Ok(participants) => participants,
                Err(reason) => return Result::Rejected(reason),
            };
        if !designated {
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
            self.command.reserve_due.retain(|_, formations| {
                formations.remove(&formation);
                !formations.is_empty()
            });
            if let Some(reserve) = self.command.reserves.remove(&formation) {
                self.invalidate_command_destinations();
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
        if let Some(existing) = self.command.reserves.get_mut(&formation) {
            if existing.automatic_source.take().is_some() {
                existing.revision = existing.revision.saturating_add(1);
            }
            return Result::Updated(formation);
        }
        self.admit_reserve_formation(owner, formation, participants, None)
    }

    /// Shared admission after explicit-command or automatic-source validation.
    fn admit_reserve_formation(
        &mut self,
        owner: FormationId,
        formation: FormationId,
        participants: BTreeSet<UnitId>,
        automatic_source: Option<FrontLineOrderId>,
    ) -> Result {
        let mut withdrawing = BTreeMap::new();
        if let Some(source) = automatic_source {
            for id in &participants {
                if let Some(unit) = self.unit(*id)
                    && self.physical_component_contains(source, *id, unit.position())
                {
                    withdrawing.insert(*id, unit.position());
                }
            }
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
        self.invalidate_command_destinations();
        self.command.reserves.insert(
            formation,
            ReserveFormation {
                automatic_source,
                withdrawing,
                owner,
                formation,
                participants,
                committed,
                manual_units: BTreeSet::new(),
                staging,
                destinations: BTreeMap::new(),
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
        self.pending_headquarters_positioning.insert(formation);
        Result::Updated(formation)
    }

    /// Read the exact committed source snapshot used by the Commit command.
    pub fn check_reserve_commit(
        &self,
        faction: FactionId,
        owner: FormationId,
        formation: FormationId,
    ) -> std::result::Result<&ReserveFormation, Rejection> {
        if self
            .oob
            .formation(owner)
            .is_none_or(|f| f.faction() != faction)
        {
            return Err(Rejection::WrongFaction);
        }
        let Some(reserve) = self
            .command
            .reserves
            .get(&formation)
            .filter(|r| r.owner == owner)
        else {
            return Err(Rejection::InvalidHierarchy);
        };
        Ok(reserve)
    }

    pub(super) fn commit_reserve_formation(
        &mut self,
        faction: FactionId,
        owner: FormationId,
        formation: FormationId,
    ) -> Result {
        use crate::OffensiveExecutionPhase as Execution;
        let participants = match self.check_reserve_commit(faction, owner, formation) {
            Err(reason) => return Result::Rejected(reason),
            Ok(reserve) => reserve.participants.clone(),
        };
        // Only an Army already executing this delegation authorised the
        // deferred start. A release during planning or pause changes the
        // reserve duty alone. The next Army Execute/Resume admits that Corps.
        let deferred = self
            .front_line_order_for_formation(owner)
            .and_then(|line| self.army_delegation(line.id()))
            .filter(|d| {
                d.army == owner
                    && d.offensive
                        .and_then(|id| self.offensive_plan(id))
                        .is_some_and(|p| p.execution.phase == Execution::Active)
            })
            .and_then(|d| {
                d.overrides
                    .get(&formation)
                    .or_else(|| d.child_objectives.get(&formation))
            })
            .and_then(|&id| self.offensive_plan(id))
            .filter(|p| p.owner == formation && p.execution.phase == Execution::Planned)
            .map(|p| p.id);
        if let Some(plan) = deferred {
            // Publish both actions together. Failed admission must not consume
            // the reserve or silently report a successful combined command.
            let mut next = self.clone();
            next.release_formation_to_duty(owner, formation, participants);
            next.reconcile_pending_front_lines();
            if next.set_offensive_execution(faction, plan, crate::OffensiveExecutionAction::Execute)
                != crate::OffensivePlanCommandResult::ExecutionChanged(plan)
            {
                return Result::Rejected(Rejection::ChildOperationRejected);
            }
            *self = next;
        } else {
            self.release_formation_to_duty(owner, formation, participants);
        }
        Result::Updated(formation)
    }

    fn release_formation_to_duty(
        &mut self,
        owner: FormationId,
        formation: FormationId,
        participants: BTreeSet<UnitId>,
    ) {
        for unit in participants {
            self.commit_reserve_unit(owner, unit);
            self.clear_reserve_staging(formation, unit);
            self.mark_assigned_front_line_pending(unit);
            self.request_operational_reintegration(unit);
        }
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
            // An Army-owned reserve keeps its Corps as the staging execution
            // authority (OperationalReserve::formation); designation does not
            // grant the Army a Battalion controller or commit the reserve.
            let previous = r.clone();
            let faction = self.oob.formation(r.owner).map(FormationRecord::faction);
            let Some(faction) = faction else {
                continue;
            };
            let responsibility = self.headquarters_responsibility(r.owner);
            // Pending/unresolved responsibility never grants a speculative rear area.
            if responsibility.is_none()
                && self.headquarters_responsibility_source(r.owner).is_some()
            {
                for unit in &r.participants {
                    self.clear_reserve_staging(id, *unit);
                }
                r.destinations.clear();
                r.staging = None;
                r.state = if r.committed.len() == r.participants.len() && !r.committed.is_empty() {
                    Phase::Committed
                } else if !r.committed.is_empty() {
                    Phase::PartiallyCommitted
                } else {
                    Phase::Staging
                };
                self.publish_reserve_formation(previous, r);
                continue;
            }
            let edges = responsibility.map_or_else(Vec::new, |(_, edges)| edges);
            if edges.is_empty() {
                r.staging = self
                    .oob
                    .command_node_formation(r.formation)
                    .and_then(FormationRecord::hq_unit)
                    .and_then(|unit| self.unit(unit))
                    .map(Unit::position);
            } else if r
                .staging
                .is_none_or(|cell| !self.reserve_rear_cell(faction, cell, &edges))
            {
                let candidates = edges
                    .iter()
                    .flat_map(|edge| {
                        super::defensive::local_cells(
                            edge.friendly(),
                            crate::CommandCohesionRules::default().staging_front_radius,
                        )
                    })
                    .filter(|cell| self.reserve_rear_cell(faction, *cell, &edges))
                    .collect::<BTreeSet<_>>();
                r.staging = candidates.into_iter().min_by_key(|cell| {
                    let distance = edges
                        .iter()
                        .map(|edge| cell.distance_to(edge.friendly()))
                        .min()
                        .unwrap_or(0);
                    (
                        distance.abs_diff(
                            crate::CommandCohesionRules::default().staging_desired_distance,
                        ),
                        edges
                            .iter()
                            .map(|edge| cell.distance_to(edge.friendly()))
                            .sum::<u64>(),
                        *cell,
                    )
                });
            }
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
                    r.withdrawing.remove(&unit);
                    r.destinations.remove(&unit);
                    self.command.reserve_by_unit.remove(&unit);
                    self.clear_reserve_staging(id, unit);
                    continue;
                }
                if self.defensive_manual(unit) {
                    r.destinations.remove(&unit);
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
                    || self.offensive.controllers.contains_key(&unit)
                    || !self.unit(unit).is_some_and(Unit::is_organised_combat_unit)
                    || self
                        .front_line_assignment_by_unit
                        .get(&unit)
                        .is_some_and(|source| self.fallback_holds_unit(*source, unit))
                {
                    all_staged = false;
                    continue;
                }
                let source = self.front_line_assignment_by_unit.get(&unit).copied();
                if let Some(position) = r.withdrawing.get(&unit).copied() {
                    let replaced = self.occupants_at(position).iter().any(|other| {
                        !r.participants.contains(other)
                            && self
                                .unit(*other)
                                .is_some_and(Unit::is_organised_combat_unit)
                            && self.front_line_assignment_by_unit.get(other).copied() == source
                            && !self.defensive_manual(*other)
                            && self.order(*other).is_none_or(|o| {
                                !o.status().is_active() || o.destination() == Some(position)
                            })
                    });
                    if !replaced {
                        all_staged = false;
                        continue;
                    }
                    r.withdrawing.remove(&unit);
                }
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
                let Some(anchor) = r.staging else {
                    r.destinations.remove(&unit);
                    self.clear_reserve_staging(id, unit);
                    all_staged = false;
                    continue;
                };
                let suitable = |cell| {
                    self.reserve_rear_cell(faction, cell, &edges)
                        && cell.distance_to(anchor)
                            <= u64::from(crate::CommandCohesionRules::default().staging_radius)
                };
                if let Some(destination) = r
                    .destinations
                    .get(&unit)
                    .copied()
                    .filter(|cell| suitable(*cell))
                {
                    if position == destination {
                        continue;
                    }
                    if self.order(unit).is_some_and(|order| {
                        order.status().is_active()
                            && order.status() != OrderStatus::Blocked
                            && order
                                .remaining_path()
                                .iter()
                                .all(|c| self.coverage_friendly_cell(faction, *c))
                            && order.source()
                                == (MovementPlanSource::OperationalReserve { formation: id })
                            && order.destination() == Some(destination)
                    }) {
                        all_staged = false;
                        continue;
                    }
                }
                if suitable(position) {
                    self.clear_reserve_staging(id, unit);
                    r.destinations.insert(unit, position);
                    continue;
                }
                all_staged = false;
                r.destinations.remove(&unit);
                self.clear_reserve_staging(id, unit);
                let mut candidates = super::defensive::local_cells(
                    anchor,
                    crate::CommandCohesionRules::default().staging_radius,
                )
                .into_iter()
                .filter(|c| {
                    self.reserve_rear_cell(faction, *c, &edges)
                        && self.blocking_occupant_for(unit, *c).is_none()
                        && self
                            .remaining_capacity(*c, faction)
                            .is_some_and(|capacity| {
                                let incoming = r
                                    .destinations
                                    .iter()
                                    .filter(|(other, target)| **other != unit && **target == *c)
                                    .filter_map(|(other, _)| {
                                        self.unit(*other).filter(|other| other.position() != *c)
                                    })
                                    .map(|other| other.stack_cost().value())
                                    .sum::<u16>();
                                self.unit(unit).is_some_and(|unit| {
                                    capacity.value()
                                        >= unit.stack_cost().value().saturating_add(incoming)
                                })
                            })
                })
                .collect::<Vec<_>>();
                candidates.sort_by_key(|c| {
                    (
                        self.rear_inbound_load(unit, *c),
                        c.distance_to(anchor),
                        position.distance_to(*c),
                        *c,
                    )
                });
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
                    r.destinations.insert(unit, target);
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
            self.publish_reserve_formation(previous, r);
        }
    }

    fn publish_reserve_formation(&mut self, previous: ReserveFormation, mut r: ReserveFormation) {
        if r != previous {
            self.pending_headquarters_positioning.insert(r.formation);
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
        self.command.reserves.insert(r.formation, r);
    }
}
