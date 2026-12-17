//! Existing-host roster transactions; no second hierarchy or execution controller.
use super::*;
use crate::battle_groups::*;

impl GameState {
    /// Stable-ID order over active group metadata; never scans physical membership.
    pub fn battle_groups(&self) -> impl Iterator<Item = &BattleGroup> {
        self.battle_groups.records.values()
    }

    /// Constant roster metadata lookup; execution remains owned by the host formation.
    pub fn battle_group(&self, id: BattleGroupId) -> Option<&BattleGroup> {
        self.battle_groups.records.get(&id)
    }

    /// Uses the rebuilt host index; safe for inspector and badge reads.
    pub fn battle_group_for_host(&self, host: FormationId) -> Option<&BattleGroup> {
        self.battle_groups
            .host_index
            .get(&host)
            .and_then(|id| self.battle_group(*id))
    }

    /// Focused name/loan/deadline revision for presentation caches.
    pub fn battle_group_revision(&self) -> u64 {
        self.battle_groups.revision
    }

    /// Disposable bounded-work counters, excluded from authoritative equality.
    pub fn battle_group_work_diagnostics(&self) -> BattleGroupWorkDiagnostics {
        self.battle_groups.diagnostics
    }

    /// Starts a measurement interval without changing future outcomes.
    pub fn reset_battle_group_work_diagnostics(&mut self) {
        self.battle_groups.diagnostics = BattleGroupWorkDiagnostics::default();
    }

    /// Explicit diagnostic estimate of owned data, excluding allocator overhead.
    pub fn battle_group_estimated_bytes(&self) -> usize {
        std::mem::size_of::<BattleGroups>()
            + self
                .battle_groups
                .records
                .values()
                .map(|group| {
                    std::mem::size_of::<BattleGroup>()
                        + group.name.capacity()
                        + group.loans.capacity() * std::mem::size_of::<BattleGroupLoan>()
                })
                .sum::<usize>()
            + self.battle_groups.unit_index.len() * std::mem::size_of::<(UnitId, BattleGroupId)>()
            + self.battle_groups.host_index.len()
                * std::mem::size_of::<(FormationId, BattleGroupId)>()
            + self.battle_groups.due.len() * std::mem::size_of::<(SimTick, BattleGroupId)>()
    }

    fn battle_group_host_valid(&self, host: FormationId, faction: FactionId) -> bool {
        self.oob.formation(host).is_some_and(|record| {
            record.faction() == faction
                && record.is_active()
                && record.capabilities().can_execute_operations()
                && matches!(
                    record.kind(),
                    FormationKind::Regiment | FormationKind::Brigade | FormationKind::Division
                )
                && record
                    .hq_unit()
                    .and_then(|id| self.unit(id))
                    .is_some_and(|hq| {
                        hq.faction() == faction
                            && hq.role() == UnitRole::Headquarters
                            && hq.disposition() != UnitDisposition::Defeated
                            && hq.strength().value() > 0
                            && self.map.get(hq.position()).is_some()
                    })
        })
    }

    /// Passive proposal only. It performs no projection, route search or planner work.
    pub fn preview_battle_group(
        &self,
        request: &BattleGroupRequest,
    ) -> Result<BattleGroupPreview, BattleGroupRejection> {
        use BattleGroupRejection as R;
        let (host, current, name, additions, removals) = match &request.action {
            BattleGroupAction::Create {
                host,
                name,
                loan_units,
                duration_ticks,
            } => {
                if self.battle_groups.records.len() >= MAX_BATTLE_GROUPS {
                    return Err(R::LimitExceeded);
                }
                if self.battle_group_for_host(*host).is_some() {
                    return Err(R::HostAlreadyGrouped(*host));
                }
                if duration_ticks.is_some_and(|ticks| {
                    ticks == 0 || self.clock.elapsed().value().checked_add(ticks).is_none()
                }) {
                    return Err(R::InvalidDuration);
                }
                (
                    *host,
                    None,
                    Some(name.as_str()),
                    loan_units.as_slice(),
                    &[][..],
                )
            }
            BattleGroupAction::Update {
                group_id,
                name,
                add_units,
                remove_units,
            } => {
                let group = self.battle_group(*group_id).ok_or(R::UnknownGroup)?;
                (
                    group.host,
                    Some(group),
                    name.as_deref(),
                    add_units.as_slice(),
                    remove_units.as_slice(),
                )
            }
            BattleGroupAction::Dissolve { group_id } => {
                let group = self.battle_group(*group_id).ok_or(R::UnknownGroup)?;
                (group.host, Some(group), None, &[][..], &[][..])
            }
        };
        if current.is_some_and(|group| group.faction != request.issuing_faction)
            || self
                .oob
                .formation(host)
                .is_some_and(|record| record.faction() != request.issuing_faction)
        {
            return Err(R::WrongFaction);
        }
        if !matches!(request.action, BattleGroupAction::Dissolve { .. })
            && !self.battle_group_host_valid(host, request.issuing_faction)
        {
            return Err(R::InvalidHost(host));
        }
        if name.is_some_and(|name| !valid_battle_group_name(name)) {
            return Err(R::InvalidName);
        }
        if additions.len() > MAX_BATTLE_GROUP_LOANS || removals.len() > MAX_BATTLE_GROUP_LOANS {
            return Err(R::LimitExceeded);
        }
        let mut selected = BTreeSet::new();
        for id in additions.iter().chain(removals) {
            if !selected.insert(*id) {
                return Err(R::DuplicateUnit(*id));
            }
        }
        for other in self
            .battle_groups
            .records
            .values()
            .filter(|other| other.host != host)
        {
            if self
                .oob
                .is_effective_ancestor_of(host, other.host, self.clock.elapsed())
                || self
                    .oob
                    .is_effective_ancestor_of(other.host, host, self.clock.elapsed())
            {
                return Err(R::NestedGroup(other.host));
            }
        }
        for id in removals {
            if !current.is_some_and(|group| group.loans.iter().any(|loan| loan.unit_id == *id)) {
                return Err(R::NotOwnedLoan(*id));
            }
        }
        let mut roster = self
            .oob
            .effective_descendant_unit_ids(host, self.clock.elapsed())
            .into_iter()
            .filter(|id| !removals.contains(id))
            .filter_map(|unit_id| {
                let unit = self.unit(unit_id)?;
                if unit.role() != UnitRole::Battalion
                    || unit.disposition() == UnitDisposition::Defeated
                {
                    return None;
                }
                let leaf = self.oob.battalion_formation_for_unit(unit_id)?;
                let loan = current.and_then(|group| {
                    group.loans.iter().find(|loan| {
                        loan.unit_id == unit_id && self.battle_group_owns_loan(group, loan)
                    })
                });
                Some(BattleGroupRosterMember {
                    unit_id,
                    source: loan
                        .map(|loan| loan.source_parent)
                        .or_else(|| {
                            self.oob
                                .administrative_parent(leaf.id())
                                .map(FormationRecord::id)
                        })
                        .unwrap_or(leaf.id()),
                    loan: loan.is_some(),
                })
            })
            .collect::<Vec<_>>();
        for &unit_id in additions {
            if self.mission_owns_unit(unit_id) || self.mission_conflicts_with_formation(host) {
                return Err(R::ActiveAssignmentConflict(unit_id));
            }
            let unit = self
                .unit(unit_id)
                .filter(|unit| {
                    unit.faction() == request.issuing_faction
                        && unit.role() == UnitRole::Battalion
                        && unit.disposition() == UnitDisposition::Active
                        && unit.strength().value() > 0
                        && self.map.get(unit.position()).is_some()
                })
                .ok_or(R::UnavailableBattalion(unit_id))?;
            let leaf = self
                .oob
                .battalion_formation_for_unit(unit.id())
                .filter(|leaf| leaf.is_active())
                .ok_or(R::UnavailableBattalion(unit_id))?;
            if self
                .oob
                .active_operational_assignment(leaf.id(), self.clock.elapsed())
                .is_some()
            {
                return Err(R::ActiveAssignmentConflict(unit_id));
            }
            if self
                .oob
                .definition()
                .operational_assignments
                .iter()
                .any(|assignment| {
                    assignment.assignee == leaf.id()
                        && assignment.effective_tick > self.clock.elapsed()
                })
            {
                return Err(R::FutureAssignmentConflict(unit_id));
            }
            if self
                .oob
                .is_effective_ancestor_of(host, leaf.id(), self.clock.elapsed())
            {
                return Err(R::AlreadyHostMember(unit_id));
            }
            // Never draw a member from another group, including that group's organic roster.
            for other in self
                .battle_groups
                .records
                .values()
                .filter(|other| other.host != host)
            {
                if self
                    .oob
                    .is_effective_ancestor_of(other.host, leaf.id(), self.clock.elapsed())
                {
                    return Err(R::NestedGroup(other.host));
                }
            }
            let source = self
                .oob
                .effective_parent(leaf.id(), self.clock.elapsed())
                .ok_or(R::UnavailableBattalion(unit_id))?
                .id();
            roster.push(BattleGroupRosterMember {
                unit_id,
                source,
                loan: true,
            });
        }
        if current
            .map_or(0, |group| group.loans.len())
            .saturating_sub(removals.len())
            + additions.len()
            > MAX_BATTLE_GROUP_LOANS
            || roster.len() > MAX_BATTLE_GROUP_ROSTER
        {
            return Err(R::LimitExceeded);
        }
        roster.sort_by_key(|member| member.unit_id);
        let mut handoffs = BTreeSet::new();
        if !additions.is_empty() {
            let affected = additions
                .iter()
                .filter_map(|id| {
                    self.oob
                        .battalion_formation_for_unit(*id)
                        .map(FormationRecord::id)
                })
                .chain(std::iter::once(host))
                .collect::<Vec<_>>();
            for order in self.front_line_orders.values() {
                let owner = order.commanding_formation();
                if affected.iter().any(|formation| {
                    *formation == owner
                        || self.oob.is_effective_ancestor_of(
                            owner,
                            *formation,
                            self.clock.elapsed(),
                        )
                        || self.oob.is_effective_ancestor_of(
                            *formation,
                            owner,
                            self.clock.elapsed(),
                        )
                }) {
                    // Army sources and their Corps fronts are one lifecycle transaction.
                    // This v1 handoff deliberately supports standalone frontlines only.
                    let army_source = self
                        .command
                        .army_by_child_source
                        .get(&order.id())
                        .copied()
                        .or_else(|| {
                            self.command
                                .armies
                                .contains_key(&order.id())
                                .then_some(order.id())
                        });
                    if let Some(source) = army_source {
                        return Err(R::ArmyDelegationConflict(source));
                    }
                    handoffs.insert(BattleGroupHandoff::FrontLine(order.id()));
                }
            }
            for (&unit, &plan) in &self.relocations.owners {
                if additions.contains(&unit)
                    || self
                        .oob
                        .battalion_formation_for_unit(unit)
                        .is_some_and(|leaf| {
                            self.oob
                                .is_effective_ancestor_of(host, leaf.id(), self.clock.elapsed())
                        })
                {
                    handoffs.insert(BattleGroupHandoff::Relocation(plan));
                }
            }
            for reserve in self.command.reserves.values() {
                if reserve
                    .participants
                    .iter()
                    .any(|unit| additions.contains(unit))
                    || reserve.formation == host
                    || self.oob.is_effective_ancestor_of(
                        host,
                        reserve.formation,
                        self.clock.elapsed(),
                    )
                {
                    handoffs.insert(BattleGroupHandoff::ReserveFormation {
                        owner: reserve.owner,
                        formation: reserve.formation,
                    });
                }
            }
        }
        let mut units = roster
            .iter()
            .map(|member| member.unit_id)
            .chain(removals.iter().copied())
            .chain(
                current
                    .into_iter()
                    .flat_map(|group| group.loans.iter().map(|loan| loan.unit_id)),
            )
            .collect::<BTreeSet<_>>();
        for handoff in &handoffs {
            match *handoff {
                BattleGroupHandoff::FrontLine(source) => {
                    if let Some(line) = self.front_line_order(source) {
                        units.extend(line.deployment().unit_ids().iter().copied());
                    }
                    if let Some(record) = self.defensive_operation(source) {
                        units.extend(record.participants.iter().copied());
                    }
                    if let Some(plan) = self.offensive_plan_for_source(source) {
                        units.extend(
                            plan.execution
                                .participants
                                .iter()
                                .map(|participant| participant.unit_id),
                        );
                    }
                }
                BattleGroupHandoff::Relocation(plan) => {
                    if let Some(plan) = self.relocation_plan(plan) {
                        units.extend(
                            plan.preview
                                .participants
                                .iter()
                                .map(|participant| participant.unit_id),
                        );
                    }
                }
                BattleGroupHandoff::ReserveFormation { formation, .. } => {
                    if let Some(reserve) = self.reserve_formation(formation) {
                        units.extend(reserve.participants.iter().copied());
                    }
                }
            }
        }
        let order_revisions = units
            .iter()
            .map(|id| (*id, self.order(*id).map(MovementOrder::revision)))
            .collect();
        let mut operation_stamp = vec![
            self.oob_structure_revision,
            self.front_line_revision,
            self.offensive.revision,
            self.unit_state_revision,
            self.combat_revision,
        ];
        operation_stamp.extend(
            self.defensive
                .records
                .values()
                .flat_map(|record| [record.source.value(), record.revision]),
        );
        operation_stamp.extend(
            self.fallback
                .records
                .values()
                .flat_map(|record| [record.id.0, record.revision]),
        );
        operation_stamp.extend(
            self.frontline_objectives
                .records
                .values()
                .flat_map(|record| [record.source.value(), record.revision]),
        );
        operation_stamp.extend(
            self.relocations
                .owners
                .iter()
                .flat_map(|(unit, plan)| [u64::from(unit.value()), plan.0]),
        );
        operation_stamp.extend(
            self.command
                .reserves
                .values()
                .flat_map(|record| [u64::from(record.formation.value()), record.revision]),
        );
        operation_stamp.extend(units.iter().flat_map(|id| {
            [
                u64::from(id.value()),
                self.destination_intents
                    .get(id)
                    .map_or(0, DestinationIntent::revision),
            ]
        }));
        Ok(BattleGroupPreview {
            request: request.clone(),
            expected_membership_revision: self.operational_membership_revision,
            expected_group_revision: self.battle_groups.revision,
            host,
            roster,
            affected_units: units.into_iter().collect(),
            required_handoffs: handoffs.into_iter().collect(),
            order_revisions,
            observed_tick: self.clock.elapsed(),
            operation_stamp,
        })
    }

    fn battle_group_owns_loan(&self, group: &BattleGroup, loan: &BattleGroupLoan) -> bool {
        self.oob
            .active_operational_assignment(loan.formation, self.clock.elapsed())
            .is_some_and(|assignment| {
                assignment.assignment_id == loan.assignment_id
                    && assignment.sequence == loan.assignment_sequence
                    && assignment.operational_parent == group.host
            })
    }

    pub(super) fn admit_battle_group(
        &mut self,
        preview: &BattleGroupPreview,
        approved: &[BattleGroupHandoff],
    ) -> BattleGroupCommandResult {
        use BattleGroupCommandResult as Result;
        let fresh = match self.preview_battle_group(&preview.request) {
            Ok(fresh) => fresh,
            Err(reason) => return Result::Rejected(reason),
        };
        if &fresh != preview {
            return Result::Rejected(BattleGroupRejection::StalePreview);
        }
        if approved != fresh.required_handoffs {
            return Result::Rejected(BattleGroupRejection::UnapprovedHandoffs);
        }
        let mut transaction = self.clone();
        match transaction.commit_battle_group(&fresh) {
            Ok(result) => {
                *self = transaction;
                result
            }
            Err(reason) => Result::Rejected(reason),
        }
    }

    fn commit_battle_group(
        &mut self,
        preview: &BattleGroupPreview,
    ) -> Result<BattleGroupCommandResult, BattleGroupRejection> {
        let faction = preview.request.issuing_faction;
        for handoff in &preview.required_handoffs {
            match *handoff {
                BattleGroupHandoff::FrontLine(id) => {
                    self.delete_front_line_order(faction, id);
                }
                BattleGroupHandoff::Relocation(id) => {
                    self.cancel_formation_relocation(faction, id);
                }
                BattleGroupHandoff::ReserveFormation { owner, formation } => {
                    self.set_reserve_formation(faction, owner, formation, false);
                }
            }
        }
        let (id, additions) = match &preview.request.action {
            BattleGroupAction::Create {
                host,
                name,
                loan_units,
                duration_ticks,
            } => {
                let raw = self
                    .battle_groups
                    .next_id
                    .ok_or(BattleGroupRejection::IdentityExhausted)?;
                self.battle_groups.next_id = raw.checked_add(1);
                let id = BattleGroupId::new(raw);
                self.battle_groups.records.insert(
                    id,
                    BattleGroup {
                        id,
                        host: *host,
                        faction,
                        name: name.clone(),
                        revision: 1,
                        created_at: self.clock.elapsed(),
                        expires_at: duration_ticks
                            .map(|ticks| SimTick::new(self.clock.elapsed().value() + ticks)),
                        loans: Vec::new(),
                        return_unresolved: false,
                    },
                );
                (id, loan_units.as_slice())
            }
            BattleGroupAction::Update {
                group_id,
                name,
                add_units,
                remove_units,
            } => {
                self.return_battle_group_loans(*group_id, remove_units)?;
                if let Some(name) = name
                    && let Some(group) = self.battle_groups.records.get_mut(group_id)
                {
                    group.name = name.clone();
                }
                (*group_id, add_units.as_slice())
            }
            BattleGroupAction::Dissolve { group_id } => {
                self.dissolve_battle_group(*group_id)?;
                self.refresh_command_graph();
                self.refresh_operational_summaries();
                return Ok(BattleGroupCommandResult::Dissolved {
                    group_id: *group_id,
                });
            }
        };
        let group = self
            .battle_group(id)
            .cloned()
            .ok_or(BattleGroupRejection::UnknownGroup)?;
        if !additions.is_empty() {
            let mut definition = self.oob.definition().clone();
            let mut loans = Vec::new();
            for unit in additions {
                let leaf = self
                    .oob
                    .battalion_formation_for_unit(*unit)
                    .ok_or(BattleGroupRejection::UnavailableBattalion(*unit))?
                    .id();
                let source_parent = self
                    .oob
                    .effective_parent(leaf, self.clock.elapsed())
                    .ok_or(BattleGroupRejection::UnavailableBattalion(*unit))?
                    .id();
                let assignment_id = self
                    .next_operational_assignment_id
                    .ok_or(BattleGroupRejection::IdentityExhausted)?;
                let sequence = self
                    .next_operational_assignment_sequence
                    .ok_or(BattleGroupRejection::IdentityExhausted)?;
                self.next_operational_assignment_id = assignment_id.checked_add(1);
                self.next_operational_assignment_sequence = sequence.checked_add(1);
                definition
                    .operational_assignments
                    .push(OperationalAssignment {
                        assignment_id,
                        assignee: leaf,
                        operational_parent: group.host,
                        effective_tick: self.clock.elapsed(),
                        expiry_tick: group.expires_at.map(|tick| SimTick::new(tick.value() - 1)),
                        sequence,
                    });
                loans.push(BattleGroupLoan {
                    unit_id: *unit,
                    formation: leaf,
                    source_parent,
                    assignment_id,
                    assignment_sequence: sequence,
                });
            }
            let oob = OrderOfBattle::with_independence(
                definition,
                self.units.values(),
                &self.handoffs.independence,
            )
            .map_err(|_| BattleGroupRejection::InvalidHierarchy)?;
            for unit in additions {
                self.release_battle_group_member_work(*unit);
            }
            self.oob = oob;
            if let Some(record) = self.battle_groups.records.get_mut(&id) {
                record.loans.extend(loans);
                record.loans.sort_by_key(|loan| loan.unit_id);
            }
            self.battle_group_membership_changed(additions);
        }
        self.battle_groups.revision = self.battle_groups.revision.saturating_add(1);
        if let Some(record) = self.battle_groups.records.get_mut(&id) {
            record.revision = self.battle_groups.revision;
        }
        self.battle_groups.rebuild_indexes();
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        self.refresh_personnel_command_indexes();
        self.battle_groups.diagnostics.preview_members += preview.roster.len() as u64;
        Ok(
            if matches!(preview.request.action, BattleGroupAction::Create { .. }) {
                BattleGroupCommandResult::Created { group_id: id }
            } else {
                BattleGroupCommandResult::Updated { group_id: id }
            },
        )
    }

    fn battle_group_membership_changed(&mut self, units: &[UnitId]) {
        self.operational_membership_revision =
            self.operational_membership_revision.saturating_add(1);
        self.observed_oob_operational_boundary_revision =
            self.oob.operational_revision_at(self.clock.elapsed());
        self.mark_all_front_lines_pending(FrontLineReconcileRequest::membership());
        self.note_command_unit_changes(units);
        self.battle_groups.diagnostics.changed_members += units.len() as u64;
        // Defer solver work to ordinary ticks; attachment admission itself never moves a unit.
    }

    /// Releases only currently owned automatic work. Manual queues and newer assignments survive.
    fn release_battle_group_member_work(&mut self, unit: UnitId) {
        if let Some(formation) = self.command.reserve_by_unit.remove(&unit) {
            if self.order(unit).is_some_and(|order| {
                order.source() == (MovementPlanSource::OperationalReserve { formation })
            }) {
                self.clear_order_for_engagement(unit);
            }
            if let Some(record) = self.command.reserves.get_mut(&formation) {
                record.participants.remove(&unit);
                record.committed.remove(&unit);
                record.manual_units.remove(&unit);
                record.withdrawing.remove(&unit);
                record.destinations.remove(&unit);
                record.revision = record.revision.saturating_add(1);
            }
            self.command.reserve_pending.insert(formation);
        }
        if let Some(plan) = self.offensive.controllers.get(&unit).copied() {
            self.release_offensive_participant(plan, unit);
            if let Some(record) = self.offensive.records.get_mut(&plan)
                && let Some(participant) = record
                    .execution
                    .participants
                    .iter_mut()
                    .find(|p| p.unit_id == unit)
            {
                participant.status = crate::OffensiveParticipantStatus::Removed;
            }
        }
        if let Some(source) = self.front_line_assignment_by_unit.get(&unit).copied() {
            self.remove_unit_from_front_line(source, unit);
        }
        let sources = self
            .frontline_objectives
            .records
            .values()
            .filter(|record| record.participants.contains(&unit))
            .map(|record| record.source)
            .collect::<Vec<_>>();
        for source in sources {
            self.release_frontline_objective_participant(source, unit);
        }
        let sources = self
            .defensive
            .records
            .values()
            .filter(|record| record.participants.contains(&unit))
            .map(|record| record.source)
            .collect::<Vec<_>>();
        for source in sources {
            self.clear_defensive_movement(source, unit);
            if let Some(record) = self.defensive.records.get_mut(&source) {
                record.participants.remove(&unit);
                record.reserves.remove(&unit);
                record.surplus.remove(&unit);
                record.rear_holds.remove(&unit);
                record.manual_units.remove(&unit);
                record.retained_until.remove(&unit);
            }
            self.defensive.pending.insert(source);
        }
        self.release_relocation_unit(
            unit,
            crate::RelocationReleaseReason::MembershipChanged,
            true,
        );
        for plan in self.fallback.records.values_mut().filter(|plan| {
            plan.segments
                .iter()
                .any(|segment| segment.participants.contains(&unit))
        }) {
            plan.released.insert(unit);
        }
        if self
            .order(unit)
            .is_some_and(|order| matches!(order.source(), MovementPlanSource::Fallback { .. }))
        {
            self.clear_movement_plan(unit);
        }
    }

    fn return_battle_group_loans(
        &mut self,
        id: BattleGroupId,
        units: &[UnitId],
    ) -> Result<(), BattleGroupRejection> {
        let group = self
            .battle_group(id)
            .cloned()
            .ok_or(BattleGroupRejection::UnknownGroup)?;
        let loans = group
            .loans
            .iter()
            .filter(|loan| units.contains(&loan.unit_id))
            .cloned()
            .collect::<Vec<_>>();
        let mut definition = self.oob.definition().clone();
        let mut changed = Vec::new();
        for loan in &loans {
            // Due expiry occurs at the first tick after the assignment's inclusive end.
            let matching_record = definition.operational_assignments.iter().any(|assignment| {
                assignment.assignment_id == loan.assignment_id
                    && assignment.sequence == loan.assignment_sequence
                    && assignment.assignee == loan.formation
                    && assignment.operational_parent == group.host
            });
            let newer = self
                .oob
                .active_operational_assignment(loan.formation, self.clock.elapsed())
                .is_some_and(|assignment| {
                    assignment.assignment_id != loan.assignment_id
                        || assignment.sequence != loan.assignment_sequence
                });
            if matching_record {
                definition.operational_assignments.retain(|assignment| {
                    !(assignment.assignment_id == loan.assignment_id
                        && assignment.sequence == loan.assignment_sequence)
                });
                if !newer {
                    changed.push(loan.unit_id);
                }
            }
        }
        let oob = OrderOfBattle::with_independence(
            definition,
            self.units.values(),
            &self.handoffs.independence,
        )
        .map_err(|_| BattleGroupRejection::InvalidHierarchy)?;
        for unit in &changed {
            self.release_battle_group_member_work(*unit);
        }
        self.oob = oob;
        if let Some(record) = self.battle_groups.records.get_mut(&id) {
            record.loans.retain(|loan| !units.contains(&loan.unit_id));
        }
        if !loans.is_empty() {
            self.battle_group_membership_changed(&changed);
        }
        Ok(())
    }

    fn dissolve_battle_group(&mut self, id: BattleGroupId) -> Result<(), BattleGroupRejection> {
        let units = self
            .battle_group(id)
            .ok_or(BattleGroupRejection::UnknownGroup)?
            .loans
            .iter()
            .map(|loan| loan.unit_id)
            .collect::<Vec<_>>();
        self.return_battle_group_loans(id, &units)?;
        self.battle_groups.records.remove(&id);
        self.battle_groups.pending.remove(&id);
        self.battle_groups.revision = self.battle_groups.revision.saturating_add(1);
        self.battle_groups.rebuild_indexes();
        self.refresh_personnel_command_indexes();
        Ok(())
    }

    pub(super) fn note_battle_group_unit_loss(&mut self, unit: UnitId) {
        if let Some(id) = self.battle_groups.unit_index.get(&unit) {
            self.battle_groups.pending.insert(*id);
        }
        if let Some(host) = self
            .oob
            .hq_formation_for_unit(unit)
            .map(FormationRecord::id)
            && let Some(id) = self.battle_groups.host_index.get(&host)
        {
            self.battle_groups.pending.insert(*id);
        }
    }

    pub(super) fn process_battle_groups(&mut self) -> Vec<UnitId> {
        let mut changed = Vec::new();
        // Snapshot due IDs once: a failed cleanup must not retry in this same tick.
        let due = self
            .battle_groups
            .due
            .iter()
            .take_while(|(deadline, _)| *deadline <= self.clock.elapsed())
            .copied()
            .collect::<Vec<_>>();
        let mut pending = std::mem::take(&mut self.battle_groups.pending);
        for (deadline, id) in due {
            self.battle_groups.due.remove(&(deadline, id));
            pending.remove(&id);
            self.battle_groups.diagnostics.expiry_visits += 1;
            if let Some(group) = self.battle_group(id) {
                changed.extend(group.loans.iter().map(|loan| loan.unit_id));
            }
            if self.dissolve_battle_group(id).is_err() {
                self.retain_unresolved_battle_group(id);
            }
        }
        for id in pending {
            self.battle_groups.diagnostics.loss_visits += 1;
            let Some(group) = self.battle_group(id).cloned() else {
                continue;
            };
            let nested = self.battle_groups.records.values().any(|other| {
                other.id != id
                    && self.oob.is_effective_ancestor_of(
                        other.host,
                        group.host,
                        self.clock.elapsed(),
                    )
            });
            if !self.battle_group_host_valid(group.host, group.faction)
                || nested
                || group.return_unresolved
            {
                changed.extend(group.loans.iter().map(|loan| loan.unit_id));
                if self.dissolve_battle_group(id).is_err() {
                    self.retain_unresolved_battle_group(id);
                }
            } else {
                let removed = group
                    .loans
                    .iter()
                    .filter(|loan| {
                        !self.battle_group_owns_loan(&group, loan)
                            || self
                                .unit(loan.unit_id)
                                .is_none_or(|unit| unit.disposition() == UnitDisposition::Defeated)
                    })
                    .map(|loan| loan.unit_id)
                    .collect::<Vec<_>>();
                if !removed.is_empty() {
                    if self.return_battle_group_loans(id, &removed).is_err() {
                        self.retain_unresolved_battle_group(id);
                    } else {
                        changed.extend(removed);
                        self.battle_groups.revision = self.battle_groups.revision.saturating_add(1);
                        if let Some(record) = self.battle_groups.records.get_mut(&id) {
                            record.revision = self.battle_groups.revision;
                        }
                        self.battle_groups.rebuild_indexes();
                    }
                }
            }
        }
        changed
    }

    fn retain_unresolved_battle_group(&mut self, id: BattleGroupId) {
        // Structural failure cannot leave this group's old automation executing.
        // Keep current graph/ownership metadata for retry, preserving newer authority and manual work.
        let owned = self
            .battle_group(id)
            .map(|group| {
                group
                    .loans
                    .iter()
                    .filter(|loan| {
                        self.oob
                            .definition()
                            .operational_assignments
                            .iter()
                            .any(|assignment| {
                                assignment.assignment_id == loan.assignment_id
                                    && assignment.sequence == loan.assignment_sequence
                                    && assignment.assignee == loan.formation
                                    && assignment.operational_parent == group.host
                            })
                            && self
                                .oob
                                .active_operational_assignment(loan.formation, self.clock.elapsed())
                                .is_none_or(|assignment| {
                                    assignment.assignment_id == loan.assignment_id
                                        && assignment.sequence == loan.assignment_sequence
                                })
                    })
                    .map(|loan| loan.unit_id)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for unit in owned {
            self.release_battle_group_member_work(unit);
        }
        self.battle_groups.pending.insert(id);
        if let Some(record) = self.battle_groups.records.get_mut(&id)
            && !record.return_unresolved
        {
            if let Some(deadline) = record.expires_at {
                self.battle_groups.due.remove(&(deadline, id));
            }
            record.return_unresolved = true;
            self.battle_groups.revision = self.battle_groups.revision.saturating_add(1);
            record.revision = self.battle_groups.revision;
        }
    }

    pub(crate) fn validate_battle_groups(&self) -> Result<(), String> {
        self.battle_groups.validate_bounds(self.clock.elapsed())?;
        for group in self.battle_groups.records.values() {
            let pending = self.battle_groups.pending.contains(&group.id);
            let host = self.oob.formation(group.host);
            if host.is_some_and(|host| host.faction() != group.faction) {
                return Err("battle group host faction mismatch".into());
            }
            if !self.battle_group_host_valid(group.host, group.faction) && !pending {
                return Err(
                    "battle group host unavailable without retained loss notification".into(),
                );
            }
            if !pending
                && self.battle_groups.records.values().any(|other| {
                    other.id != group.id
                        && self.oob.is_effective_ancestor_of(
                            other.host,
                            group.host,
                            self.clock.elapsed(),
                        )
                })
            {
                return Err("nested battle group hosts".into());
            }
            for loan in &group.loans {
                let Some(leaf) = self.oob.battalion_formation_for_unit(loan.unit_id) else {
                    if pending {
                        continue;
                    }
                    return Err("battle group member missing".into());
                };
                if leaf.id() != loan.formation || leaf.faction() != group.faction {
                    return Err("battle group loan member mismatch".into());
                }
                // Missing/superseded records are safe only when a retained membership notification awaits processing.
                let matches =
                    self.oob
                        .definition()
                        .operational_assignments
                        .iter()
                        .any(|assignment| {
                            assignment.assignment_id == loan.assignment_id
                                && assignment.sequence == loan.assignment_sequence
                                && assignment.assignee == loan.formation
                                && assignment.operational_parent == group.host
                                && assignment.effective_tick >= group.created_at
                                && assignment.effective_tick <= self.clock.elapsed()
                                && assignment.expiry_tick
                                    == group
                                        .expires_at
                                        .map(|deadline| SimTick::new(deadline.value() - 1))
                        });
                if !matches && !self.battle_groups.pending.contains(&group.id) {
                    return Err("battle group loan assignment ownership mismatch".into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
