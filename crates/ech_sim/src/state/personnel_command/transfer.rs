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

    fn validate_transfer(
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
            let record = self.oob.formation(id).ok_or(R::UnknownFormation(id))?;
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
            let kind = self
                .oob
                .formation(target)
                .ok_or(R::UnknownFormation(target))?
                .kind();
            let count = self
                .command_personnel
                .indexes
                .child_counts
                .get(&target)
                .copied()
                .unwrap_or(0);
            if command_attachment_capacity(kind, self.oob.definition().policy)
                .is_some_and(|limit| count.saturating_add(selected.len()) > limit)
            {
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
        for &id in selected.iter().chain(parent.iter()) {
            let overlaps = |other| {
                id == other
                    || self.oob.is_effective_ancestor_of(id, other, now)
                    || self.oob.is_effective_ancestor_of(other, id, now)
            };
            if let Some(line) = self
                .front_line_orders()
                .find(|line| overlaps(line.commanding_formation()))
            {
                return Err(R::FrontLineConflict(line.commanding_formation()));
            }
            if self.formation_has_operational_conflict(id) {
                return Err(R::OperationalConflict(id));
            }
            if let Some(plan) = self.relocation_plans().find(|plan| {
                overlaps(plan.preview.request.formation)
                    && plan
                        .participants
                        .iter()
                        .any(|p| self.relocation_owner(p.unit_id) == Some(plan.id))
            }) {
                return Err(R::RelocationConflict(plan.preview.request.formation));
            }
        }
        Ok(selected)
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
        let now = self.clock.elapsed();
        let mut definition = self.oob.definition().clone();
        // Inclusive expiry preserves past intervals. An override installed
        // earlier in this tick has no past interval and is removed entirely.
        definition.operational_assignments.retain_mut(|assignment| {
            if formations.binary_search(&assignment.assignee).is_ok()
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
        if let Some(operational_parent) = parent {
            for &assignee in &formations {
                if self
                    .oob
                    .administrative_parent(assignee)
                    .map(FormationRecord::id)
                    == parent
                {
                    continue;
                }
                let (Some(assignment_id), Some(sequence)) = (next_id, next_sequence) else {
                    return CommandAssignmentResult::Rejected(R::IdentityExhausted);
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
        }
        let Ok(oob) = OrderOfBattle::new(definition, self.units.values()) else {
            return CommandAssignmentResult::Rejected(R::InvalidHierarchy);
        };
        // Publish one complete generation, without resetting the allocator on
        // same-tick detach or running unrelated movement and frontline solvers.
        self.oob = oob;
        self.next_operational_assignment_id = next_id;
        self.next_operational_assignment_sequence = next_sequence;
        self.operational_membership_revision =
            self.operational_membership_revision.saturating_add(1);
        self.observed_oob_operational_boundary_revision = self.oob.operational_revision_at(now);
        self.battle_groups
            .pending
            .extend(self.battle_groups.records.keys().copied());
        self.mark_all_front_lines_pending(FrontLineReconcileRequest::membership());
        if parent.is_some() {
            for id in &formations {
                self.command_personnel.retained_independent.remove(id);
            }
        }
        self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        self.refresh_personnel_command_indexes();
        CommandAssignmentResult::Transferred { formations, parent }
    }
}
