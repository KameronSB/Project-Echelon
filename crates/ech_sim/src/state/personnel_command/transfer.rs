//! Operational HQ transfers replace only the selected reporting relationships.
use super::*;
use AssignmentRejection as R;

impl GameState {
    /// Passive preview for one national actor. None means independent, never
    /// removal of an organic parent. Admission repeats this check on live state.
    pub fn preview_command_transfer(
        &self,
        country: CountryId,
        formations: &[FormationId],
        parent: Option<FormationId>,
    ) -> Result<GameCommand, R> {
        let issuing_faction = self
            .country(country)
            .ok_or(R::CountryAuthorityRequired)?
            .faction;
        let formations = self.validate_transfer(country, formations, parent)?;
        Ok(GameCommand::TransferFormations {
            issuing_faction,
            formations,
            parent,
            expected_membership_revision: self.operational_membership_revision(),
        })
    }

    pub(super) fn validate_transfer(
        &self,
        country: CountryId,
        submitted: &[FormationId],
        parent: Option<FormationId>,
    ) -> Result<Vec<FormationId>, R> {
        if !self.command_personnel.enabled {
            return Err(R::FeatureDisabled);
        }
        let faction = self
            .country(country)
            .ok_or(R::CountryAuthorityRequired)?
            .faction;
        let now = self.clock.elapsed();
        let selected = self.oob.canonicalise_formation_selection(submitted, now);
        if selected.is_empty() || submitted.len() != selected.len() {
            return Err(R::InvalidTransferSelection);
        }
        for &id in selected.iter().chain(parent.iter()) {
            let record = self
                .oob
                .formation(id)
                .filter(|f| f.is_active())
                .ok_or(R::UnknownFormation(id))?;
            if record.faction() != faction {
                return Err(R::WrongFaction);
            }
            if self.command_formation_country(id) != Some(country) {
                return Err(R::CountryAuthorityRequired);
            }
        }
        for &id in &selected {
            let prior = self.oob.effective_parent(id, now).map(FormationRecord::id);
            if prior == parent {
                return Err(R::SameSuperior);
            }
            if prior.is_some_and(|old| self.command_formation_country(old) != Some(country)) {
                return Err(R::CountryAuthorityRequired);
            }
            if self
                .battle_groups
                .records
                .values()
                .any(|group| group.loans.iter().any(|loan| loan.formation == id))
            {
                return Err(R::BattleGroupLoan(id));
            }
            if self
                .oob
                .active_operational_assignment(id, now)
                .is_some_and(|a| a.expiry_tick.is_some())
            {
                return Err(R::TimedAssignment(id));
            }
            if let Some(target) = parent {
                self.validate_command_assignment(faction, id, target, true)?;
            } else {
                if let Some(organic) = self.oob.administrative_parent(id) {
                    return Err(R::OrganicSuperior(organic.id()));
                }
                if !self.command_hq_live(id)
                    || self
                        .oob
                        .formation(id)
                        .and_then(FormationRecord::hq_unit)
                        .is_none()
                {
                    return Err(R::NotIndependentHeadquarters);
                }
                if self
                    .command_personnel
                    .indexes
                    .future_assignments
                    .contains(&id)
                {
                    return Err(R::FutureAssignment);
                }
            }
        }
        // A group of individually eligible arrivals can still exceed the
        // destination's direct-child or temporary roster limit.
        if let Some(target) = parent {
            if !self.command_has_capacity(target, selected.len()) {
                return Err(R::CapacityReached);
            }
            for group in self.battle_groups.records.values().filter(|group| {
                group.host == target || self.oob.is_effective_ancestor_of(group.host, target, now)
            }) {
                let total = selected.iter().fold(
                    self.oob
                        .effective_descendant_unit_ids(group.host, now)
                        .len(),
                    |count, &id| {
                        count.saturating_add(self.oob.effective_descendant_unit_ids(id, now).len())
                    },
                );
                if total > crate::MAX_BATTLE_GROUP_ROSTER {
                    return Err(R::BattleGroupConflict);
                }
            }
            let needed = selected
                .iter()
                .filter(|&&id| {
                    self.oob.administrative_parent(id).map(FormationRecord::id) != Some(target)
                })
                .count();
            if allocate_u32_ids(self.next_operational_assignment_id, needed).is_none()
                || allocate_u64_ids(self.next_operational_assignment_sequence, needed).is_none()
            {
                return Err(R::IdentityExhausted);
            }
        }
        for &id in &selected {
            if self.pending_handoff_overlaps_branch(id, None)
                // Artillery can defend itself without qualifying as a
                // manoeuvre Battalion. Its direct engagement still binds.
                || self.oob
                    .effective_descendant_unit_ids(id, now)
                    .iter()
                    .any(|&unit| self.engagement_for_unit(unit).is_some())
            {
                return Err(R::OperationalConflict(id));
            }
            self.validate_idle_branch(id)?;
        }
        if let Some(target) = parent {
            // The idle reporting API must protect the same named and
            // implicit receivers as reviewed reporting changes. Explicit
            // Join/ReportAndJoin and scheduled handoff retries have their
            // own admission paths for operational replacements.
            if self.pending_handoff_overlaps_branch(target, None) {
                return Err(R::OperationalConflict(target));
            }
            if self.snapshot_destination(&selected, target) {
                // No old superior loses a participant. The target's explicit
                // subordinate list and Army delegation stay byte-for-byte intact.
                self.validate_reinforcement_destination(target)?;
            } else {
                self.validate_idle_branch(target)?;
            }
        }
        Ok(selected)
    }

    fn overlaps_branch(&self, id: FormationId, other: FormationId) -> bool {
        let now = self.clock.elapsed();
        id == other
            || self.oob.is_effective_ancestor_of(id, other, now)
            || self.oob.is_effective_ancestor_of(other, id, now)
    }

    fn validate_idle_branch(&self, id: FormationId) -> Result<(), R> {
        if let Some(line) = self
            .front_line_orders()
            .find(|line| self.overlaps_branch(id, line.commanding_formation()))
        {
            return Err(R::FrontLineConflict(line.commanding_formation()));
        }
        if self.formation_has_operational_conflict(id) {
            return Err(R::OperationalConflict(id));
        }
        self.validate_no_relocation(id)
    }

    fn validate_no_relocation(&self, id: FormationId) -> Result<(), R> {
        if let Some(plan) = self.relocation_plans().find(|plan| {
            self.overlaps_branch(id, plan.preview.request.formation)
                && plan
                    .participants
                    .iter()
                    .any(|p| self.relocation_owner(p.unit_id) == Some(plan.id))
        }) {
            return Err(R::RelocationConflict(plan.preview.request.formation));
        }
        Ok(())
    }

    /// Corps and Army retain explicit participant snapshots. Army Groups
    /// report through Armies and have no ordinary operation of their own.
    /// A Division's own line takes all effective manoeuvre units.
    fn snapshot_destination(&self, ids: &[FormationId], target: FormationId) -> bool {
        let Some(parent) = self.oob.formation(target) else {
            return false;
        };
        ids.iter().all(|&id| {
            self.oob
                .effective_parent(id, self.clock.elapsed())
                .is_none()
                && self.oob.formation(id).is_some_and(|child| {
                    matches!(
                        (parent.kind(), child.kind()),
                        (
                            FormationKind::ArmyCorps,
                            FormationKind::Division
                                | FormationKind::Brigade
                                | FormationKind::Regiment
                        ) | (FormationKind::Army, FormationKind::ArmyCorps)
                            | (FormationKind::ArmyGroup, FormationKind::Army)
                    )
                })
        })
    }

    fn validate_reinforcement_destination(&self, target: FormationId) -> Result<(), R> {
        // A higher dynamic roster would bypass the Corps participation boundary.
        for line in self.front_line_orders() {
            let owner = line.commanding_formation();
            if owner != target
                && !self
                    .oob
                    .is_effective_ancestor_of(owner, target, self.clock.elapsed())
            {
                continue;
            }
            if self.is_army(owner) {
                if self.army_delegation(line.id()).is_none() {
                    return Err(R::FrontLineConflict(owner));
                }
            } else if owner != target {
                return Err(R::FrontLineConflict(owner));
            }
            if self
                .fallback_for_source(line.id())
                .is_some_and(|plan| plan.phase.holds_responsibility())
            {
                return Err(R::OperationalConflict(owner));
            }
        }
        // Do not expand a coherent reserve group or an active temporary host.
        if self.command.reserves.keys().any(|&group| {
            group == target
                || self
                    .oob
                    .is_effective_ancestor_of(group, target, self.clock.elapsed())
        }) {
            return Err(R::OperationalConflict(target));
        }
        if self.battle_groups.records.values().any(|group| {
            group.host == target
                || self
                    .oob
                    .is_effective_ancestor_of(group.host, target, self.clock.elapsed())
        }) {
            return Err(R::BattleGroupConflict);
        }
        self.validate_no_relocation(target)
    }

    /// A destination with an authored or delegated line accepts membership
    /// independently of that line's current execution snapshot.
    pub fn command_has_retained_orders(&self, formation: FormationId) -> bool {
        self.front_line_order_for_formation(formation).is_some()
    }

    /// Returns the superior's retained line only when the direct subordinate
    /// has no admitted sector. This is also true after explicit removal.
    pub fn reinforcement_front(&self, formation: FormationId) -> Option<FrontLineOrderId> {
        let parent = self.oob.effective_parent(formation, self.clock.elapsed())?;
        let line = self.front_line_order_for_formation(parent.id())?;
        let admitted = match parent.kind() {
            FormationKind::ArmyCorps => line.participating_formations().contains(&formation),
            FormationKind::Army => self
                .army_delegation(line.id())?
                .children
                .contains_key(&formation),
            _ => return None,
        };
        (!admitted).then_some(line.id())
    }

    pub(in crate::state) fn transfer_formations(
        &mut self,
        faction: FactionId,
        submitted: &[FormationId],
        parent: Option<FormationId>,
        expected_membership_revision: u64,
    ) -> CommandAssignmentResult {
        if self.operational_membership_revision != expected_membership_revision {
            return CommandAssignmentResult::Rejected(R::StaleMembership);
        }
        let Some(country) = submitted
            .first()
            .and_then(|&id| self.command_formation_country(id))
        else {
            return CommandAssignmentResult::Rejected(R::InvalidTransferSelection);
        };
        if self
            .country(country)
            .is_none_or(|owner| owner.faction != faction)
        {
            return CommandAssignmentResult::Rejected(R::WrongFaction);
        }
        let formations = match self.validate_transfer(country, submitted, parent) {
            Ok(ids) => ids,
            Err(error) => return CommandAssignmentResult::Rejected(error),
        };
        self.publish_transfer(formations, parent)
    }

    /// Publish already reviewed, canonical reporting edges as one OOB generation.
    pub(in crate::state) fn publish_transfer(
        &mut self,
        formations: Vec<FormationId>,
        parent: Option<FormationId>,
    ) -> CommandAssignmentResult {
        let edges: Vec<_> = formations.iter().map(|&id| (id, parent)).collect();
        let sources = formations
            .iter()
            .filter_map(|&id| {
                self.oob
                    .effective_parent(id, self.clock.elapsed())
                    .map(FormationRecord::id)
            })
            .collect::<BTreeSet<_>>();
        match self.publish_transfer_edges(&edges) {
            Ok(()) => {
                if parent.is_some() {
                    self.retire_empty_sources(sources);
                }
                CommandAssignmentResult::Transferred { formations, parent }
            }
            Err(reason) => CommandAssignmentResult::Rejected(reason),
        }
    }

    /// Publish all reviewed reporting edges together. The sorted, distinct roots
    /// are guaranteed by the ordinary transfer or handoff review.
    pub(in crate::state) fn publish_transfer_edges(
        &mut self,
        edges: &[(FormationId, Option<FormationId>)],
    ) -> Result<(), R> {
        let membership_only = edges.iter().all(|&(id, parent)| {
            parent.is_some_and(|target| self.snapshot_destination(&[id], target))
        });
        let now = self.clock.elapsed();
        let mut definition = self.oob.definition().clone();
        // Inclusive expiry preserves past intervals. An override installed
        // earlier in this tick has no past interval and is removed entirely.
        definition.operational_assignments.retain_mut(|assignment| {
            if edges
                .binary_search_by_key(&assignment.assignee, |&(id, _)| id)
                .is_ok()
                && assignment.effective_tick <= now
                && assignment.expiry_tick.is_none()
            {
                if assignment.effective_tick == now {
                    return false;
                }
                assignment.expiry_tick = Some(SimTick::new(now.value().saturating_sub(1)));
            }
            true
        });
        let mut next_id = self.next_operational_assignment_id;
        let mut next_sequence = self.next_operational_assignment_sequence;
        for &(assignee, parent) in edges {
            let Some(operational_parent) = parent else {
                continue;
            };
            if self
                .oob
                .administrative_parent(assignee)
                .map(FormationRecord::id)
                == parent
            {
                continue;
            }
            let (Some(assignment_id), Some(sequence)) = (next_id, next_sequence) else {
                return Err(R::IdentityExhausted);
            };
            definition
                .operational_assignments
                .push(OperationalAssignment {
                    assignment_id,
                    assignee,
                    operational_parent,
                    effective_tick: now,
                    expiry_tick: None,
                    sequence,
                });
            next_id = assignment_id.checked_add(1);
            next_sequence = sequence.checked_add(1);
        }
        let mut independence = self.handoffs.independence.clone();
        for &(id, parent) in edges {
            independence.set(
                id,
                now,
                parent.is_none() && self.oob.administrative_parent(id).is_some(),
            );
        }
        if !independence.within_budget() || definition.operational_assignments.len() > 65_536 {
            return Err(R::IdentityExhausted);
        }
        let Ok(oob) =
            OrderOfBattle::with_independence(definition, self.units.values(), &independence)
        else {
            return Err(R::InvalidHierarchy);
        };
        // Publish one complete generation, without resetting the allocator on
        // same-tick detach or running unrelated movement and frontline solvers.
        self.handoffs.independence = independence;
        self.oob = oob;
        self.next_operational_assignment_id = next_id;
        self.next_operational_assignment_sequence = next_sequence;
        self.operational_membership_revision =
            self.operational_membership_revision.saturating_add(1);
        self.observed_oob_operational_boundary_revision = self.oob.operational_revision_at(now);
        if !membership_only {
            self.battle_groups
                .pending
                .extend(self.battle_groups.records.keys().copied());
        }
        // Validation proved the changed roots had no incumbent duties. Corps
        // lines and Army delegation use their persisted admission lists. A
        // global membership retry here would disturb unrelated pending work.
        for &(id, parent) in edges {
            if parent.is_some() {
                self.command_personnel.retained_independent.remove(&id);
            }
        }
        self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        self.refresh_personnel_command_indexes();
        Ok(())
    }
}
