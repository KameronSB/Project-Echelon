//! Structural transactions run only on explicit commands, never during planning.
mod preview;
pub use preview::{CommandCreationFailure, CommandCreationNode, CommandCreationPreview};

use super::*;
use crate::{ArmyFormationResult, CommandHierarchyRejection as Rejection};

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

    /// Creating a higher command cannot take a Corps away from an existing
    /// Army's delegated contact, even when defence has been switched off.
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
            if self.command_creation_conflict(id) {
                return Err(Rejection::OperationalConflict(id));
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
        self.command_headquarters_owner(faction, &selected)
            .ok_or(Rejection::AmbiguousCountryOwner)?;
        Ok((selected, force))
    }

    fn form_army_transaction(
        &mut self,
        faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<(FormationId, Vec<FormationId>, Vec<FormationId>), Rejection> {
        let (selected, force) = self.army_sources(faction, submitted)?;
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
            let child =
                self.create_command_node(faction, FormationKind::ArmyCorps, Some(army), members)?;
            self.assign_command_children(child, members)?;
            created.push(child);
        }
        self.assign_command_children(army, &corps)?;
        corps.extend(created.iter().copied());
        corps.sort_unstable();
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        Ok((army, corps, created))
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
    ) -> Result<FormationId, Rejection> {
        let id = self.next_formation_id.ok_or(Rejection::IdentityExhausted)?;
        let hq = self.next_unit_id.ok_or(Rejection::IdentityExhausted)?;
        let anchors = members
            .iter()
            .filter_map(|id| self.oob.command_node_formation(*id))
            .filter_map(|f| f.hq_unit())
            .filter_map(|id| self.unit(id))
            .map(Unit::position)
            .collect::<Vec<_>>();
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
                .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
                .with_provenance(FormationProvenance::RuntimeCreated),
        );
        self.install_order_of_battle(definition)
            .map_err(|_| Rejection::InvalidHierarchy)?;
        Ok(id)
    }

    fn assign_command_children(
        &mut self,
        parent: FormationId,
        members: &[FormationId],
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
        self.install_order_of_battle(definition)
            .map_err(|_| Rejection::InvalidHierarchy)
    }
}
