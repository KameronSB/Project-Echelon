//! Structural transactions run only on explicit commands, never during planning.
mod preview;
pub use preview::{CommandCreationFailure, CommandCreationNode, CommandCreationPreview};

use super::*;
use crate::{
    ArmyFormationResult, ArmyGroupFormationResult, CommandHierarchyRejection as Rejection,
};

impl GameState {
    /// Manual and automatically organised Corps share the runtime numbering
    /// convention. Scenario records and older saves may already use an ordinal.
    pub(super) fn next_command_name(&self, faction: FactionId, kind: FormationKind) -> String {
        let mut ordinal = 1u64;
        let mut occupied = BTreeSet::new();
        for formation in self.oob.formations() {
            if formation.faction() == faction
                && formation.kind() == kind
                && formation.is_runtime_created()
            {
                ordinal += 1;
            }
            occupied.insert(formation.technical_label());
        }
        let echelon = if kind == FormationKind::ArmyCorps {
            "Corps"
        } else {
            kind.technical_label()
        };
        // The u32 formation ID space bounds the number of occupied ordinals.
        loop {
            let label = format!("{} {echelon} {ordinal}", faction.technical_label());
            if !occupied.contains(label.as_str()) {
                return label;
            }
            ordinal += 1;
        }
    }

    pub(super) fn is_army(&self, formation: FormationId) -> bool {
        self.oob
            .formation(formation)
            .is_some_and(|f| f.kind() == FormationKind::Army)
    }

    /// Historical scenario grouping guard, for commands using the legacy OOB.
    pub(super) fn command_creation_conflict(&self, formation: FormationId) -> bool {
        (self.command_personnel.enabled
            && (self.branch_handoff_pending(formation)
                || self
                    .oob
                    .active_operational_assignment(formation, self.clock.elapsed())
                    .is_some_and(|a| a.expiry_tick.is_some())
                || self
                    .effective_operational_manoeuvre_battalion_ids(formation)
                    .iter()
                    .any(|&u| {
                        self.engagement_for_unit(u).is_some() || self.relocation_owner(u).is_some()
                    })))
            || self.formation_has_operational_conflict(formation)
            || self.command.armies.values().any(|delegation| {
                self.oob
                    .is_effective_ancestor_of(delegation.army, formation, self.clock.elapsed())
            })
    }

    /// Both transactions reserve only the canonical sources. A descendant
    /// retained inside a selected Corps keeps its own assignment history.
    pub(super) fn future_command_source(&self, selected: &[FormationId]) -> Option<FormationId> {
        self.oob
            .definition()
            .operational_assignments
            .iter()
            .filter(|a| {
                a.effective_tick > self.clock.elapsed()
                    && selected.binary_search(&a.assignee).is_ok()
            })
            .map(|a| a.assignee)
            .min()
    }

    /// Read-only structural-command guard shared by command admission and UI
    /// preflight. Retained operations and related reserve responsibilities block
    /// regrouping even when execution or the simulation clock is paused.
    #[must_use]
    pub fn formation_has_operational_conflict(&self, formation: FormationId) -> bool {
        self.mission_conflicts_with_formation(formation)
            || self.formation_has_operation(formation)
            || self.command.reserves.values().any(|r| {
                formation == r.formation
                    || formation == r.owner
                    || self.oob.is_effective_ancestor_of(
                        formation,
                        r.formation,
                        self.clock.elapsed(),
                    )
                    || self.oob.is_effective_ancestor_of(
                        r.formation,
                        formation,
                        self.clock.elapsed(),
                    )
            })
    }

    pub(super) fn formation_has_operation(&self, formation: FormationId) -> bool {
        let overlaps = |other| {
            formation == other
                || self
                    .oob
                    .is_effective_ancestor_of(formation, other, self.clock.elapsed())
                || self
                    .oob
                    .is_effective_ancestor_of(other, formation, self.clock.elapsed())
        };
        self.offensive_plans().any(|p| overlaps(p.owner))
            || self.defensive.records.values().any(|r| overlaps(r.owner))
            || self
                .fallback_plans()
                .any(|p| overlaps(p.owner) && p.phase.holds_responsibility())
    }

    pub(super) fn form_army(
        &mut self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> ArmyFormationResult {
        let mut transaction = self.clone();
        match transaction.form_army_transaction(faction, submitted) {
            Ok((army, corps, created_corps)) => {
                *self = transaction;
                ArmyFormationResult::Created {
                    army,
                    corps,
                    created_corps,
                }
            }
            Err(reason) => ArmyFormationResult::Rejected(reason),
        }
    }

    /// Validate Army candidates without allocating HQs or planning placement.
    /// The full preview also checks the actor, identities and map capacity.
    pub fn validate_army_sources(
        &self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<Vec<FormationId>, Rejection> {
        self.army_sources(faction, submitted)
            .map(|(sources, _)| sources)
    }

    fn army_sources(
        &self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<(Vec<FormationId>, Option<FormationId>), Rejection> {
        let selected = self
            .oob
            .canonicalise_formation_selection(submitted, self.clock.elapsed());
        let first = selected.first().ok_or(Rejection::EmptySelection)?;
        for &id in submitted {
            let record = self
                .oob
                .formation(id)
                .ok_or(Rejection::IneligibleFormation(id))?;
            if record.faction() != faction {
                return Err(Rejection::WrongFaction);
            }
            if !record.is_active()
                || !record.capabilities().is_independently_commandable()
                || matches!(
                    record.kind(),
                    FormationKind::Force
                        | FormationKind::ArmyGroup
                        | FormationKind::Army
                        | FormationKind::BattalionFormation
                )
                || self
                    .effective_operational_manoeuvre_battalion_ids(id)
                    .is_empty()
            {
                return Err(Rejection::IneligibleFormation(id));
            }
        }
        // Structural selection also considers administrative ancestry. If that
        // would discard a separately operating command, require the player to
        // resolve the selection instead of silently leaving its troops behind.
        if selected
            != self
                .oob
                .canonicalise_operational_selection(submitted, self.clock.elapsed())
        {
            return Err(Rejection::InvalidHierarchy);
        }
        let retaining_corps = selected.iter().any(|&id| {
            self.oob
                .formation(id)
                .is_some_and(|f| f.kind() == FormationKind::ArmyCorps)
        });
        for &id in submitted {
            let record = self
                .oob
                .formation(id)
                .ok_or(Rejection::IneligibleFormation(id))?;
            let retained_by_corps = selected.iter().any(|&root| {
                root != id
                    && self
                        .oob
                        .formation(root)
                        .is_some_and(|f| f.kind() == FormationKind::ArmyCorps)
                    && self
                        .oob
                        .is_effective_ancestor_of(root, id, self.clock.elapsed())
            });
            if retained_by_corps {
                continue;
            }
            if record.kind() == FormationKind::ArmyCorps {
                self.review_retained_creation_source(id)?;
            } else {
                if self.command_personnel.enabled {
                    // The current sandbox can add a new parent around a whole
                    // independent executing branch. Its internal duties persist.
                    if self.future_command_source(&[id]).is_some() {
                        return Err(Rejection::InvalidHierarchy);
                    }
                    self.review_retained_creation_source(id)?;
                } else if self.command_creation_conflict(id) {
                    return Err(Rejection::OperationalConflict(id));
                }
                // A mixed selection must not change the reporting authority of an
                // attached branch while preserving the incumbent Corps' duties.
                if retaining_corps
                    && selected.binary_search(&id).is_ok()
                    && self.army_source_has_parent_conflict(id)
                {
                    return Err(Rejection::RequiresReviewedHandoff(id));
                }
            }
        }
        let force = self
            .oob
            .nearest_administrative_ancestor_of_kind(*first, FormationKind::Force)
            .map(FormationRecord::id);
        if selected.iter().any(|id| {
            self.oob
                .nearest_administrative_ancestor_of_kind(*id, FormationKind::Force)
                .map(FormationRecord::id)
                != force
        }) || self.future_command_source(&selected).is_some()
        {
            return Err(Rejection::InvalidHierarchy);
        }
        let country = self
            .command_headquarters_owner(faction, &selected)
            .ok_or(Rejection::AmbiguousCountryOwner)?;
        if self.countries.explicit
            && submitted
                .iter()
                .any(|&id| self.command_formation_country(id) != Some(country))
        {
            return Err(Rejection::AmbiguousCountryOwner);
        }
        Ok((selected, force))
    }

    /// Retain the Corps' complete effective subtree and every duty it owns.
    /// A superior with incumbent authority needs an ordinary reviewed handoff.
    pub(super) fn review_retained_creation_source(&self, id: FormationId) -> Result<(), Rejection> {
        let now = self.clock.elapsed();
        if !self.command_hq_live(id) {
            return Err(Rejection::MissingHeadquarters(id));
        }
        if self
            .oob
            .active_operational_assignment(id, now)
            .is_some_and(|a| a.expiry_tick.is_some())
            || self.future_command_source(&[id]).is_some()
        {
            return Err(Rejection::TimedReporting(id));
        }
        if self.pending_handoff_overlaps_branch(id, None) {
            return Err(Rejection::PendingHandoff(id));
        }
        // Standalone containment has a stricter independence contract than
        // ordinary Corps-owned operations and cannot continue below an Army.
        if self.mission_conflicts_with_formation(id) {
            return Err(Rejection::IndependentMission(id));
        }
        // A timed direct loan cannot acquire a permanent superior. Internal
        // loans and subordinate plans remain under their originating commands.
        if self
            .battle_groups()
            .any(|g| g.loans.iter().any(|l| l.formation == id))
        {
            return Err(Rejection::TimedReporting(id));
        }
        if self.army_source_has_parent_conflict(id) {
            return Err(Rejection::RequiresReviewedHandoff(id));
        }
        Ok(())
    }

    fn army_source_has_parent_conflict(&self, id: FormationId) -> bool {
        self.oob
            .effective_parent(id, self.clock.elapsed())
            .is_some_and(|parent| {
                // A container Force still commands the same branch through the new
                // Army. Other parents would lose reporting authority and need review.
                parent.kind() != FormationKind::Force
                    || parent.capabilities().can_execute_operations()
                    || self
                        .oob
                        .nearest_administrative_ancestor_of_kind(id, FormationKind::Force)
                        .map(FormationRecord::id)
                        != Some(parent.id())
            })
    }

    fn form_army_transaction(
        &mut self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<(FormationId, Vec<FormationId>, Vec<FormationId>), Rejection> {
        let (selected, force) = self.army_sources(faction, submitted)?;
        // Adding reporting edges above independent roots changes no existing
        // participant roster. Retain active plans exactly and avoid solving
        // unrelated frontlines while the player is paused.
        let membership_only = self.command_personnel.enabled
            || selected.iter().any(|&id| {
                self.oob
                    .formation(id)
                    .is_some_and(|f| f.kind() == FormationKind::ArmyCorps)
            });
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        let mut corps = Vec::new();
        let mut loose = Vec::new();
        for id in selected {
            if self
                .oob
                .formation(id)
                .is_some_and(|f| f.kind() == FormationKind::ArmyCorps)
            {
                corps.push(id);
            } else {
                loose.push(id);
            }
        }
        // One-time locality order followed by contiguous power-balanced grouping.
        // Existing Corps are never dissolved or filled merely to improve balance.
        loose.sort_by_key(|id| (self.command.summaries.get(id).and_then(|s| s.anchor), *id));
        let army = self.create_command_node(
            faction,
            FormationKind::Army,
            force,
            &corps.iter().chain(&loose).copied().collect::<Vec<_>>(),
            membership_only,
        )?;
        let groups = loose
            .len()
            .div_ceil(crate::CommandCohesionRules::default().formations_per_new_corps);
        let mut created = Vec::new();
        let mut cursor = 0;
        for group in 0..groups {
            let remaining_groups = groups - group;
            let remaining_power: u64 = loose[cursor..]
                .iter()
                .map(|id| self.command.summaries.get(id).map_or(1, |s| s.power.max(1)))
                .sum();
            let target = remaining_power.div_ceil(remaining_groups as u64);
            let start = cursor;
            let mut power = 0u64;
            while cursor < loose.len() {
                let next = self
                    .command
                    .summaries
                    .get(&loose[cursor])
                    .map_or(1, |s| s.power.max(1));
                if cursor > start
                    && (loose.len() - cursor == remaining_groups - 1
                        || power.abs_diff(target) <= power.saturating_add(next).abs_diff(target))
                {
                    break;
                }
                power = power.saturating_add(next);
                cursor += 1;
                if remaining_groups == 1 {
                    continue;
                }
            }
            if group + 1 == groups {
                cursor = loose.len();
            }
            let members = &loose[start..cursor];
            let child = self.create_command_node(
                faction,
                FormationKind::ArmyCorps,
                Some(army),
                members,
                membership_only,
            )?;
            self.assign_command_children(child, members, membership_only)?;
            created.push(child);
        }
        self.assign_command_children(army, &corps, membership_only)?;
        corps.extend(created.iter().copied());
        corps.sort_unstable();
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        Ok((army, corps, created))
    }

    /// Existing Armies keep their complete reporting and execution subtrees.
    pub fn validate_army_group_sources(
        &self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<Vec<FormationId>, Rejection> {
        self.army_group_sources(faction, submitted)
            .map(|(sources, _)| sources)
    }

    fn army_group_sources(
        &self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<(Vec<FormationId>, Option<FormationId>), Rejection> {
        let mut selected = submitted.to_vec();
        selected.sort_unstable();
        selected.dedup();
        let first = *selected.first().ok_or(Rejection::EmptySelection)?;
        for &id in &selected {
            let formation = self
                .oob
                .formation(id)
                .ok_or(Rejection::IneligibleFormation(id))?;
            if formation.faction() != faction {
                return Err(Rejection::WrongFaction);
            }
            if formation.kind() != FormationKind::Army
                || !formation.is_active()
                || !formation.capabilities().is_independently_commandable()
                || self
                    .effective_operational_manoeuvre_battalion_ids(id)
                    .is_empty()
                || formation.hq_unit().is_none()
            {
                return Err(Rejection::IneligibleFormation(id));
            }
            self.review_retained_creation_source(id)?;
        }
        let administrative_force = |id| {
            self.oob
                .nearest_administrative_ancestor_of_kind(id, FormationKind::Force)
                .map(FormationRecord::id)
        };
        let force = administrative_force(first);
        if selected.iter().any(|&id| administrative_force(id) != force)
            || self
                .oob
                .canonicalise_formation_selection(&selected, self.clock.elapsed())
                != selected
        {
            return Err(Rejection::InvalidHierarchy);
        }
        let country = self
            .command_headquarters_owner(faction, &selected)
            .ok_or(Rejection::AmbiguousCountryOwner)?;
        if self.countries.explicit
            && selected
                .iter()
                .any(|&id| self.command_formation_country(id) != Some(country))
        {
            return Err(Rejection::AmbiguousCountryOwner);
        }
        Ok((selected, force))
    }

    pub(super) fn form_army_group(
        &mut self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> ArmyGroupFormationResult {
        let mut transaction = self.clone();
        let result = (|| {
            let (armies, force) = transaction.army_group_sources(faction, submitted)?;
            let army_group = transaction.create_command_node(
                faction,
                FormationKind::ArmyGroup,
                force,
                &armies,
                true,
            )?;
            transaction.assign_command_children(army_group, &armies, true)?;
            Ok((army_group, armies))
        })();
        match result {
            Ok((army_group, armies)) => {
                *self = transaction;
                ArmyGroupFormationResult::Created { army_group, armies }
            }
            Err(reason) => ArmyGroupFormationResult::Rejected(reason),
        }
    }

    /// Command hierarchy changes cannot choose a funder from allied countries
    /// sharing a tactical side. A new HQ follows the common member HQ owner.
    pub(crate) fn command_headquarters_owner(
        &self,
        faction: FactionId,
        members: &[FormationId],
    ) -> Option<crate::CountryId> {
        if let Some(country) = self.unique_country_for_faction(faction) {
            return Some(country);
        }
        let mut owners = members.iter().map(|id| {
            self.oob
                .command_node_formation(*id)?
                .hq_unit()
                .and_then(|unit| self.unit_country(unit))
        });
        let first = owners.next()??;
        owners
            .all(|candidate| candidate == Some(first))
            .then_some(first)
    }

    fn create_command_node(
        &mut self,
        faction: FactionId,
        kind: FormationKind,
        parent: Option<FormationId>,
        members: &[FormationId],
        membership_only: bool,
    ) -> Result<FormationId, Rejection> {
        let id = self.next_formation_id.ok_or(Rejection::IdentityExhausted)?;
        let hq = self.next_unit_id.ok_or(Rejection::IdentityExhausted)?;
        let anchors = members
            .iter()
            .filter_map(|id| self.oob.command_node_formation(*id))
            .filter_map(|f| f.hq_unit())
            .filter_map(|id| self.unit(id))
            .filter(|unit| unit.is_on_map())
            .map(Unit::position)
            .collect::<Vec<_>>();
        if anchors.is_empty()
            && members
                .iter()
                .filter_map(|id| self.oob.command_node_formation(*id))
                .filter_map(|f| f.hq_unit())
                .any(|id| self.unit(id).is_some_and(Unit::is_in_rail_transit))
        {
            return Err(Rejection::NoHeadquartersPlacement);
        }
        let position = self
            .control()
            .filter(|(c, control)| {
                *control == TerritorialControl::Controlled(faction)
                    && self.map.get(*c).is_some_and(|t| t.is_traversable())
                    && self
                        .remaining_capacity(*c, faction)
                        .is_some_and(|n| n.value() > 0)
            })
            .min_by_key(|(c, _)| {
                (
                    self.has_hostile_adjacent(faction, *c),
                    anchors.iter().map(|a| c.distance_to(*a)).sum::<u64>(),
                    *c,
                )
            })
            .map(|(c, _)| c)
            .ok_or(Rejection::NoHeadquartersPlacement)?;
        let occupied = self
            .oob
            .formations()
            .filter(|f| f.faction() == faction && f.administrative_parent() == parent)
            .map(FormationRecord::display_slot)
            .collect::<BTreeSet<_>>();
        let slot = (0..=u16::MAX)
            .find(|s| !occupied.contains(s))
            .ok_or(Rejection::IdentityExhausted)?;
        let label = self.next_command_name(faction, kind);
        let headquarters = Unit::new_with_role(
            hq,
            faction,
            format!("{label} HQ"),
            position,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        );
        let owner = self
            .command_headquarters_owner(faction, members)
            .ok_or(Rejection::AmbiguousCountryOwner)?;
        self.insert_unit_for_country(owner, headquarters)
            .map_err(|_| Rejection::NoHeadquartersPlacement)?;
        let mut definition = self.oob.definition().clone();
        definition.formations.push(
            FormationRecord::new(id, kind, faction, label, parent, slot, None, Some(hq), true)
                .with_capabilities(if kind == FormationKind::ArmyGroup {
                    FormationCapabilities::COMMAND_CONTAINER
                } else {
                    FormationCapabilities::INDEPENDENTLY_COMMANDABLE
                })
                .with_provenance(FormationProvenance::RuntimeCreated),
        );
        self.publish_army_oob(definition, membership_only)?;
        Ok(id)
    }

    fn assign_command_children(
        &mut self,
        parent: FormationId,
        members: &[FormationId],
        membership_only: bool,
    ) -> Result<(), Rejection> {
        if members.is_empty() {
            return Ok(());
        }
        let now = self.clock.elapsed();
        let mut definition = self.oob.definition().clone();
        definition.operational_assignments.retain_mut(|a| {
            if members.contains(&a.assignee)
                && a.effective_tick <= now
                && a.expiry_tick.is_none_or(|t| t >= now)
            {
                if a.effective_tick == now {
                    return false;
                }
                a.expiry_tick = Some(SimTick::new(now.value().saturating_sub(1)));
            }
            true
        });
        let (ids, _) = allocate_u32_ids(self.next_operational_assignment_id, members.len())
            .ok_or(Rejection::IdentityExhausted)?;
        let (sequences, _) =
            allocate_u64_ids(self.next_operational_assignment_sequence, members.len())
                .ok_or(Rejection::IdentityExhausted)?;
        for ((&assignee, assignment_id), sequence) in members.iter().zip(ids).zip(sequences) {
            definition
                .operational_assignments
                .push(OperationalAssignment {
                    assignment_id,
                    assignee,
                    operational_parent: parent,
                    effective_tick: now,
                    expiry_tick: None,
                    sequence,
                });
        }
        if membership_only {
            let mut independence_changed = false;
            for &id in members {
                self.handoffs.independence.set(id, now, false);
                independence_changed |= self.command_personnel.retained_independent.remove(&id);
            }
            if independence_changed {
                self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
            }
        }
        self.publish_army_oob(definition, membership_only)
    }

    fn publish_army_oob(
        &mut self,
        definition: OrderOfBattleDefinition,
        membership_only: bool,
    ) -> Result<(), Rejection> {
        if !membership_only {
            return self
                .install_order_of_battle(definition)
                .map_err(|_| Rejection::InvalidHierarchy);
        }
        if !self.handoffs.independence.within_budget()
            || definition.operational_assignments.len() > 65_536
        {
            return Err(Rejection::IdentityExhausted);
        }
        let oob = OrderOfBattle::with_independence(
            definition,
            self.units.values(),
            &self.handoffs.independence,
        )
        .map_err(|_| Rejection::InvalidHierarchy)?;
        let structure_changed = self.oob.definition().formations != oob.definition().formations;
        self.oob = oob;
        // A completed same-tick detach can remove the latest assignment from the
        // definition. The allocators remain monotonic and exhausted IDs stay exhausted.
        let assignment_id = self.next_operational_assignment_id;
        let sequence = self.next_operational_assignment_sequence;
        self.reset_oob_allocators();
        self.next_operational_assignment_id = self
            .next_operational_assignment_id
            .zip(assignment_id)
            .map(|(next, previous)| next.max(previous));
        self.next_operational_assignment_sequence = self
            .next_operational_assignment_sequence
            .zip(sequence)
            .map(|(next, previous)| next.max(previous));
        if structure_changed {
            self.oob_structure_revision = self.oob_structure_revision.saturating_add(1);
        }
        self.operational_membership_revision =
            self.operational_membership_revision.saturating_add(1);
        self.observed_oob_operational_boundary_revision =
            self.oob.operational_revision_at(self.clock.elapsed());
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        self.refresh_personnel_command_indexes();
        self.refresh_intelligence_hierarchy();
        self.force_policy.retain_commands(&self.oob);
        Ok(())
    }
}
