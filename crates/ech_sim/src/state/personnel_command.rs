//! Named officer appointments and narrow physical-HQ command assignments.
mod transfer;
use super::*;
use crate::{
    AppointmentRankPolicy, CommandAssignmentRejection as AssignmentRejection,
    CommandAssignmentResult, CommandPersonnelState, CountryId, IndependentCommandRow,
    IndependentHqAlert, MAX_NAMED_OFFICER_RECORDS, OfficerBillet, OfficerBirthDate, OfficerId,
    OfficerRecord, OfficerStatus, OobStructuralPolicy,
};

impl GameState {
    /// Enables deterministic identities after finite personnel staffing exists.
    /// Names occupy existing local officer slots; this never withdraws reserves.
    pub fn enable_named_commanders(&mut self, seed: u64) -> Result<(), String> {
        self.enable_named_commanders_with_policy(seed, AppointmentRankPolicy::default())
    }

    pub fn enable_named_commanders_with_policy(
        &mut self,
        seed: u64,
        ranks: AppointmentRankPolicy,
    ) -> Result<(), String> {
        if self.command_personnel.enabled {
            return Err("named commanders are already enabled".into());
        }
        if !self.personnel.enabled()
            || self
                .units
                .keys()
                .any(|id| self.unit_personnel_status(*id).is_none())
        {
            return Err("enable personnel staffing before named commanders".into());
        }
        if self.clock.elapsed() != SimTick::ZERO {
            return Err("named commanders must be authored before the first scenario tick".into());
        }
        if ranks.overrides.len() > 128 {
            return Err("too many named officer appointment rank overrides".into());
        }
        self.command_personnel = CommandPersonnelState {
            enabled: true,
            seed,
            next_id: Some(1),
            ranks,
            revision: 1,
            ..Default::default()
        };
        self.refresh_personnel_command_indexes();
        let units = self.units.keys().copied().collect::<Vec<_>>();
        self.reconcile_personnel_commanders(&units);
        self.validate_named_commanders()
    }

    #[must_use]
    pub fn named_commanders_enabled(&self) -> bool {
        self.command_personnel.enabled
    }

    #[must_use]
    pub fn command_personnel_state(&self) -> &CommandPersonnelState {
        &self.command_personnel
    }

    #[must_use]
    pub fn command_personnel_revision(&self) -> u64 {
        self.command_personnel.revision
    }

    /// At most two active appointments for a displayed formation.
    #[must_use]
    pub fn commanders_for_formation(&self, formation: FormationId) -> Vec<&OfficerRecord> {
        let mut officers = self
            .command_personnel
            .indexes
            .by_formation
            .get(&formation)
            .into_iter()
            .flatten()
            .filter_map(|id| self.command_personnel.records.get(id))
            .filter(|record| record.status == OfficerStatus::Active)
            .collect::<Vec<_>>();
        officers.sort_by_key(|record| (record.billet, record.id));
        officers
    }

    #[must_use]
    pub fn commander_for_formation(&self, formation: FormationId) -> Option<&OfficerRecord> {
        self.command_personnel
            .indexes
            .by_formation
            .get(&formation)
            .into_iter()
            .flatten()
            .filter_map(|id| self.command_personnel.records.get(id))
            .find(|record| {
                record.status == OfficerStatus::Active && record.billet == OfficerBillet::Commander
            })
    }

    /// Real accounting container used by logical-formation appointment rows.
    #[must_use]
    pub fn formation_officer_container(&self, formation: FormationId) -> Option<UnitId> {
        self.command_personnel
            .indexes
            .containers
            .get(&formation)
            .copied()
    }

    /// Pure index rebuild: no new identity, appointment, casualty or solver work.
    pub(crate) fn refresh_personnel_command_indexes(&mut self) {
        if !self.command_personnel.enabled {
            return;
        }
        let revision = self.independent_commands_revision().saturating_add(1);
        self.command_personnel.indexes = Default::default();
        self.command_personnel.indexes.independent_revision = revision;
        let mut representatives = BTreeMap::<FormationId, UnitId>::new();
        let mut stack = self
            .oob
            .roots()
            .map(|record| (record.id(), false))
            .collect::<Vec<_>>();
        while let Some((id, visited)) = stack.pop() {
            let Some(record) = self.oob.formation(id) else {
                continue;
            };
            if !visited {
                stack.push((id, true));
                stack.extend(self.oob.children(id).map(|child| (child.id(), false)));
                continue;
            }
            let container = record
                .unit()
                .or(record.hq_unit())
                .or_else(|| {
                    self.oob
                        .command_node_formation(id)
                        .and_then(FormationRecord::hq_unit)
                })
                .or_else(|| {
                    self.oob
                        .children(id)
                        .filter_map(|child| representatives.get(&child.id()).copied())
                        .filter(|unit| self.unit(*unit).is_some_and(Unit::is_on_map))
                        .min()
                });
            if let Some(unit) = container {
                representatives.insert(id, unit);
                self.command_personnel.indexes.containers.insert(id, unit);
                self.command_personnel
                    .indexes
                    .container_formations
                    .entry(unit)
                    .or_default()
                    .push(id);
            }
        }
        // Physical units get their own names before logical groups share their
        // remaining anonymous slots. The bounded order is stable and persisted.
        for formations in self
            .command_personnel
            .indexes
            .container_formations
            .values_mut()
        {
            formations.sort_by_key(|id| {
                let physical = self
                    .oob
                    .formation(*id)
                    .is_some_and(|f| f.unit().is_some() || f.hq_unit().is_some());
                (!physical, *id)
            });
        }
        for record in self.command_personnel.records.values() {
            if record.status == OfficerStatus::Reserve
                && let Some(country) = self.unit_country(record.container)
                && let Some(command) = self.oob.formation(record.last_formation)
            {
                self.command_personnel
                    .indexes
                    .reserve
                    .entry((country, command.kind(), record.billet))
                    .or_default()
                    .insert(record.id);
            }
            if record.status != OfficerStatus::Active {
                continue;
            }
            if let Some(formation) = record.formation {
                self.command_personnel
                    .indexes
                    .by_formation
                    .entry(formation)
                    .or_default()
                    .push(record.id);
                self.command_personnel
                    .indexes
                    .by_container
                    .entry(record.container)
                    .or_default()
                    .push(record.id);
            }
        }
        self.refresh_independent_commands();
    }

    fn refresh_independent_commands(&mut self) {
        let mut root_counts = BTreeMap::<FormationId, usize>::new();
        for record in self.oob.formations() {
            if let Some(parent) = self.oob.effective_parent(record.id(), self.clock.elapsed()) {
                self.command_personnel
                    .indexes
                    .parents
                    .insert(record.id(), parent.id());
                *self
                    .command_personnel
                    .indexes
                    .child_counts
                    .entry(parent.id())
                    .or_default() += 1;
            }
            if record.kind() != FormationKind::BattalionFormation
                && self.command_hq_live(record.id())
                && let Some(owner) = self.command_formation_country(record.id())
            {
                self.command_personnel
                    .indexes
                    .parent_candidates
                    .entry(owner)
                    .or_default()
                    .entry(record.kind())
                    .or_default()
                    .push(record.id());
            }
            if record
                .unit()
                .and_then(|id| self.unit(id))
                .is_some_and(|unit| unit.role() == UnitRole::Battalion && unit.is_on_map())
                && let Some(root) = self.active_command_root(record.id())
            {
                *root_counts.entry(root).or_default() += 1;
            }
        }
        self.command_personnel.indexes.future_assignments.extend(
            self.oob
                .definition()
                .operational_assignments
                .iter()
                .filter(|assignment| assignment.effective_tick > self.clock.elapsed())
                .map(|assignment| assignment.assignee),
        );
        let policy = self.oob.definition().policy;
        let counts = &self.command_personnel.indexes.child_counts;
        for (owner, kinds) in &mut self.command_personnel.indexes.parent_candidates {
            for (kind, candidates) in kinds {
                let Some(limit) = command_attachment_capacity(*kind, policy) else {
                    continue;
                };
                let prior = candidates.len();
                candidates.retain(|id| counts.get(id).copied().unwrap_or(0) < limit);
                if candidates.len() < prior {
                    self.command_personnel
                        .indexes
                        .full_parent_kinds
                        .insert((*owner, *kind));
                }
            }
        }
        // Intentional high command and explicitly retained autonomy need no action.
        let candidates = self
            .oob
            .formations()
            .filter(|record| {
                (record.capabilities().is_independently_commandable()
                    || self
                        .oob
                        .operationally_independent(record.id(), self.clock.elapsed()))
                    && record.is_active()
                    && !matches!(
                        record.kind(),
                        FormationKind::Force | FormationKind::ArmyGroup | FormationKind::Army
                    )
                    && !self
                        .command_personnel
                        .indexes
                        .parents
                        .contains_key(&record.id())
                    && !self
                        .command_personnel
                        .retained_independent
                        .contains(&record.id())
                    && if record.kind() == FormationKind::BattalionFormation {
                        root_counts.contains_key(&record.id())
                    } else if record.hq_unit().is_some() {
                        self.command_hq_live(record.id())
                    } else {
                        root_counts.contains_key(&record.id()) || self.command_hq_live(record.id())
                    }
            })
            .filter_map(|record| Some((self.command_formation_country(record.id())?, record.id())))
            .collect::<Vec<_>>();
        for (country, formation) in candidates {
            let blocked = self.independent_assignment_block(country, formation);
            let roster = self
                .command_personnel
                .indexes
                .independent
                .entry(country)
                .or_default();
            roster.ready += usize::from(blocked.is_none());
            roster.rows.push(IndependentCommandRow {
                formation,
                battalions: root_counts.get(&formation).copied().unwrap_or(0),
                blocked,
            });
        }
        for roster in self.command_personnel.indexes.independent.values_mut() {
            roster.rows.sort_unstable_by_key(|row| row.formation);
        }
    }

    fn active_command_root(&self, id: FormationId) -> Option<FormationId> {
        let mut node = self.oob.formation(id)?;
        while node.is_active() {
            let Some(parent) = self.oob.effective_parent(node.id(), self.clock.elapsed()) else {
                return Some(node.id());
            };
            node = parent;
        }
        None
    }

    /// Ordinary battalion loss only changes its root's row. Losing an HQ
    /// can change the legal superior set and uses the structural rebuild.
    pub(super) fn note_independent_battalion_loss(&mut self, unit: UnitId) {
        if !self.command_personnel.enabled {
            return;
        }
        let Some(root) = self
            .oob
            .battalion_formation_for_unit(unit)
            .and_then(|leaf| self.active_command_root(leaf.id()))
        else {
            return;
        };
        let Some(owner) = self.command_formation_country(root) else {
            return;
        };
        let only_battalions = !self.command_hq_live(root)
            || self
                .oob
                .formation(root)
                .is_some_and(|node| node.kind() == FormationKind::BattalionFormation);
        let indexes = &mut self.command_personnel.indexes;
        let Some(roster) = indexes.independent.get_mut(&owner) else {
            return;
        };
        let Ok(index) = roster.rows.binary_search_by_key(&root, |row| row.formation) else {
            return;
        };
        let row = &mut roster.rows[index];
        row.battalions = row.battalions.saturating_sub(1);
        if row.battalions == 0 && only_battalions {
            roster.ready -= usize::from(row.blocked.is_none());
            roster.rows.remove(index);
        }
        indexes.independent_revision = indexes.independent_revision.saturating_add(1);
    }

    /// Rotating officer-slot losses include named and anonymous personnel equally.
    /// A circular interval of exactly old-new slots is removed; surviving slot
    /// numbers compact without changing identity. No per-person objects exist.
    pub(crate) fn reconcile_officer_losses(&mut self, unit_id: UnitId, old: u32, new: u32) {
        if !self.command_personnel.enabled {
            return;
        }
        if old <= new {
            // An already officer-empty container can still host logical billets.
            if self.unit(unit_id).is_none_or(|unit| !unit.is_on_map()) {
                self.reconcile_personnel_commanders(&[unit_id]);
            }
            return;
        }
        let lost = old - new;
        let cursor = self
            .command_personnel
            .casualty_cursors
            .get(&unit_id)
            .copied()
            .unwrap_or(0);
        let start = (cursor % u64::from(old)) as u32;
        let named = self
            .command_personnel
            .indexes
            .by_container
            .get(&unit_id)
            .cloned()
            .unwrap_or_default();
        for id in named {
            let Some(officer) = self.command_personnel.records.get(&id) else {
                continue;
            };
            let slot = officer.personnel_slot;
            let offset = (u64::from(slot) + u64::from(old) - u64::from(start)) % u64::from(old);
            if slot >= old || offset < u64::from(lost) {
                self.lose_named_officer(id);
            } else {
                let first_len = lost.min(old - start);
                let wrapped_len = lost - first_len;
                let removed_before =
                    slot.min(wrapped_len) + slot.saturating_sub(start).min(first_len);
                if let Some(officer) = self.command_personnel.records.get_mut(&id) {
                    officer.personnel_slot = slot.saturating_sub(removed_before);
                }
            }
        }
        self.command_personnel
            .casualty_cursors
            .insert(unit_id, cursor.saturating_add(u64::from(lost)));
        self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
        self.reconcile_personnel_commanders(&[unit_id]);
    }

    fn lose_named_officer(&mut self, id: OfficerId) {
        let Some(officer) = self.command_personnel.records.get_mut(&id) else {
            return;
        };
        if officer.status != OfficerStatus::Active {
            return;
        }
        officer.status = OfficerStatus::Lost;
        if let Some(formation) = officer.formation.take()
            && let Some(ids) = self
                .command_personnel
                .indexes
                .by_formation
                .get_mut(&formation)
        {
            ids.retain(|candidate| *candidate != id);
        }
        if let Some(ids) = self
            .command_personnel
            .indexes
            .by_container
            .get_mut(&officer.container)
        {
            ids.retain(|candidate| *candidate != id);
        }
        self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
    }

    /// Visits only changed real personnel containers and their bounded billets.
    pub(crate) fn reconcile_personnel_commanders(&mut self, changed_units: &[UnitId]) {
        if !self.command_personnel.enabled {
            return;
        }
        let mut rebound_containers = BTreeSet::new();
        for unit_id in changed_units.iter().copied().collect::<BTreeSet<_>>() {
            let actual = self
                .unit_personnel_status(unit_id)
                .map_or(0, |s| s.actual.officers);
            let live = self.unit(unit_id).is_some_and(Unit::is_on_map);
            let named = self
                .command_personnel
                .indexes
                .by_container
                .get(&unit_id)
                .cloned()
                .unwrap_or_default();
            for id in named {
                let invalid = self
                    .command_personnel
                    .records
                    .get(&id)
                    .is_some_and(|officer| {
                        !live
                            || officer.personnel_slot >= actual
                            || officer.formation.is_none_or(|formation| {
                                self.oob.formation(formation).is_none_or(|f| !f.is_active())
                            })
                    });
                if invalid {
                    self.lose_named_officer(id);
                }
            }
            if !live {
                rebound_containers.extend(self.rebind_vacant_logical_commands(unit_id));
                continue;
            }
            let formations = self
                .command_personnel
                .indexes
                .container_formations
                .get(&unit_id)
                .cloned()
                .unwrap_or_default();
            for formation in formations {
                let Some(record) = self.oob.formation(formation).filter(|r| r.is_active()) else {
                    continue;
                };
                let faction = record.faction();
                let kind = record.kind();
                let current = self.commanders_for_formation(formation);
                let has_commander = current.iter().any(|o| o.billet == OfficerBillet::Commander);
                let acting = (!has_commander)
                    .then(|| {
                        current
                            .iter()
                            .find(|o| {
                                matches!(
                                    o.billet,
                                    OfficerBillet::Deputy | OfficerBillet::ChiefOfStaff
                                )
                            })
                            .map(|o| o.id)
                    })
                    .flatten();
                if let Some(id) = acting
                    && let Some(officer) = self.command_personnel.records.get_mut(&id)
                {
                    officer.billet = OfficerBillet::Commander;
                    self.command_personnel.revision =
                        self.command_personnel.revision.saturating_add(1);
                }
                for billet in AppointmentRankPolicy::billets(kind) {
                    if self
                        .commanders_for_formation(formation)
                        .iter()
                        .any(|o| o.billet == billet)
                    {
                        continue;
                    }
                    let used = self
                        .command_personnel
                        .indexes
                        .by_container
                        .get(&unit_id)
                        .into_iter()
                        .flatten()
                        .filter_map(|id| self.command_personnel.records.get(id))
                        .map(|o| o.personnel_slot)
                        .collect::<BTreeSet<_>>();
                    // Search at most the number of occupied named slots + one,
                    // never iterate the whole anonymous officer establishment.
                    let free =
                        (0..=used.len() as u32).find(|slot| *slot < actual && !used.contains(slot));
                    let Some(slot) = free else {
                        continue;
                    };
                    self.appoint_named_officer(faction, formation, unit_id, kind, billet, slot);
                }
            }
        }
        if !rebound_containers.is_empty() {
            self.reconcile_personnel_commanders(
                &rebound_containers.into_iter().collect::<Vec<_>>(),
            );
        }
    }

    /// Rebind only logical commands hosted by the destroyed container. Physical
    /// owners stay vacant; surviving named people keep their existing identity.
    fn rebind_vacant_logical_commands(&mut self, lost_container: UnitId) -> BTreeSet<UnitId> {
        let formations = self
            .command_personnel
            .indexes
            .container_formations
            .get(&lost_container)
            .cloned()
            .unwrap_or_default();
        let mut changed = BTreeSet::new();
        for formation in formations {
            let Some(record) = self.oob.formation(formation) else {
                continue;
            };
            if record.unit().is_some()
                || record.hq_unit().is_some()
                || record.command_host().is_some()
                || self
                    .commanders_for_formation(formation)
                    .iter()
                    .any(|officer| self.unit(officer.container).is_some_and(Unit::is_on_map))
            {
                continue;
            }
            // Walk only this organic subtree, stopping at real containers. This
            // matches structural indexing without rebuilding the whole world.
            let mut stack = vec![formation];
            let mut replacement = None;
            while let Some(id) = stack.pop() {
                let Some(node) = self.oob.formation(id) else {
                    continue;
                };
                let physical = node.unit().or(node.hq_unit()).or_else(|| {
                    self.oob
                        .command_node_formation(id)
                        .and_then(FormationRecord::hq_unit)
                });
                if let Some(unit) = physical {
                    if self.unit(unit).is_some_and(Unit::is_on_map) {
                        replacement =
                            Some(replacement.map_or(unit, |previous: UnitId| previous.min(unit)));
                    }
                } else {
                    stack.extend(self.oob.children(id).map(FormationRecord::id));
                }
            }
            if let Some(owners) = self
                .command_personnel
                .indexes
                .container_formations
                .get_mut(&lost_container)
            {
                owners.retain(|id| *id != formation);
            }
            if let Some(unit) = replacement {
                self.command_personnel
                    .indexes
                    .containers
                    .insert(formation, unit);
                let owners = self
                    .command_personnel
                    .indexes
                    .container_formations
                    .entry(unit)
                    .or_default();
                owners.push(formation);
                owners.sort_by_key(|id| {
                    let physical = self.oob.formation(*id).is_some_and(|record| {
                        record.unit().is_some() || record.hq_unit().is_some()
                    });
                    (!physical, *id)
                });
                owners.dedup();
                changed.insert(unit);
            } else {
                self.command_personnel.indexes.containers.remove(&formation);
            }
        }
        changed
    }

    fn appoint_named_officer(
        &mut self,
        faction: FactionId,
        formation: FormationId,
        container: UnitId,
        kind: FormationKind,
        billet: OfficerBillet,
        slot: u32,
    ) {
        // Only a funded, vacant slot can recall a previously released name.
        // Resolve by the national owner, echelon and billet, then stable ID.
        if let Some(country) = self.unit_country(container)
            && let Some(id) = self
                .command_personnel
                .indexes
                .reserve
                .get_mut(&(country, kind, billet))
                .and_then(BTreeSet::pop_first)
            && let Some(record) = self.command_personnel.records.get_mut(&id)
        {
            record.formation = Some(formation);
            record.last_formation = formation;
            record.container = container;
            record.status = OfficerStatus::Active;
            record.personnel_slot = slot;
            self.index_appointment(formation, container, id);
            return;
        }
        let Some(next_id) = self.command_personnel.next_id else {
            return;
        };
        if self.command_personnel.records.len() >= MAX_NAMED_OFFICER_RECORDS {
            return;
        }
        let id = OfficerId::new(next_id);
        let mixed = mix_identity(self.command_personnel.seed ^ next_id ^ ((faction as u64) << 48));
        let first = [
            "Adrian", "Benedict", "Conrad", "Daniel", "Edmund", "Felix", "Gabriel", "Henry",
            "Isaac", "Julian", "Leon", "Martin", "Nicolas", "Oscar", "Philip", "Victor",
        ];
        let last_a = [
            "Arden", "Bennett", "Carter", "Dawson", "Ellis", "Fletcher", "Grant", "Hartley",
            "Irving", "Keller", "Langley", "Mercer", "Norton", "Palmer", "Reed", "Ward",
        ];
        let last_b = [
            "Alberti",
            "Bellandi",
            "Conti",
            "Donati",
            "Ferri",
            "Galli",
            "Leone",
            "Marini",
            "Neri",
            "Orsini",
            "Pellegrini",
            "Ricci",
            "Serra",
            "Taddei",
            "Valenti",
            "Zanetti",
        ];
        let surnames = if faction == FactionId::SideA {
            &last_a
        } else {
            &last_b
        };
        let rank = self.command_personnel.ranks.rank(faction, kind, billet);
        let age = 30 + ((mixed >> 16) % 20) as i64;
        let birth_date = OfficerBirthDate {
            year: self.clock.calendar().year().saturating_sub(age),
            month: 1 + ((mixed >> 24) % 12) as u8,
            day: 1 + ((mixed >> 32) % 28) as u8,
        };
        self.command_personnel.records.insert(
            id,
            OfficerRecord {
                id,
                faction,
                name: format!(
                    "{} {}",
                    first[(mixed & 15) as usize],
                    surnames[((mixed >> 8) & 15) as usize]
                ),
                rank,
                birth_date,
                status: OfficerStatus::Active,
                formation: Some(formation),
                last_formation: formation,
                container,
                billet,
                personnel_slot: slot,
            },
        );
        self.command_personnel.next_id = next_id.checked_add(1);
        self.index_appointment(formation, container, id);
    }

    fn index_appointment(&mut self, formation: FormationId, container: UnitId, id: OfficerId) {
        self.command_personnel
            .indexes
            .by_formation
            .entry(formation)
            .or_default()
            .push(id);
        self.command_personnel
            .indexes
            .by_container
            .entry(container)
            .or_default()
            .push(id);
        self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
    }

    #[must_use]
    pub fn independent_hq_alert(&self, faction: FactionId) -> IndependentHqAlert {
        let Some(owner) = self.unique_country_for_faction(faction) else {
            return IndependentHqAlert::default();
        };
        let mut alert = IndependentHqAlert::default();
        for row in self.independent_commands(owner) {
            if row.blocked.is_some() {
                alert.no_legal_parent.push(row.formation);
            } else {
                alert.ready.push(row.formation);
            }
        }
        alert
    }

    /// Constant-time top-bar counts; a closed panel need not copy its roster.
    #[must_use]
    pub fn independent_hq_counts(&self, faction: FactionId) -> (usize, usize) {
        self.unique_country_for_faction(faction)
            .and_then(|owner| self.command_personnel.indexes.independent.get(&owner))
            .map_or((0, 0), |roster| {
                (roster.ready, roster.rows.len() - roster.ready)
            })
    }

    /// Stable, borrowed national roster. This read never traverses the OOB.
    pub fn independent_commands(&self, country: CountryId) -> &[IndependentCommandRow] {
        self.command_personnel
            .indexes
            .independent
            .get(&country)
            .map_or(&[], |roster| roster.rows.as_slice())
    }

    /// Change token for disposable country rosters and legal superior previews.
    pub fn independent_commands_revision(&self) -> u64 {
        self.command_personnel.indexes.independent_revision
    }

    /// Physical command ownership stays with the country which owns the HQ
    /// or Battalion. A shared host never transfers an allied unit's authority.
    #[must_use]
    pub fn command_formation_country(&self, formation: FormationId) -> Option<CountryId> {
        Self::formation_owner_in(
            &self.oob,
            formation,
            |unit| self.unit_country(unit),
            |side| self.unique_country_for_faction(side),
        )
    }

    /// Live command checks and frozen equipment priorities use the same
    /// physical owner rule, even before the live roster is installed.
    pub(super) fn formation_owner_in(
        oob: &crate::OrderOfBattle,
        formation: FormationId,
        owner: impl Fn(UnitId) -> Option<CountryId>,
        unique: impl Fn(crate::FactionId) -> Option<CountryId>,
    ) -> Option<CountryId> {
        let record = oob.formation(formation)?;
        let hq_owner = oob
            .command_node_formation(formation)
            .and_then(FormationRecord::hq_unit)
            .and_then(&owner);
        let unit_owner = record.unit().and_then(owner);
        match (unit_owner, hq_owner) {
            (Some(unit), Some(hq)) if unit != hq => None,
            (Some(unit), _) => Some(unit),
            (_, Some(hq)) => Some(hq),
            _ => unique(record.faction()),
        }
    }

    #[must_use]
    pub fn formation_kept_independent(&self, formation: FormationId) -> bool {
        self.command_personnel
            .retained_independent
            .contains(&formation)
    }

    /// Reserve space for timed returns and scheduled arrivals. A loan which
    /// currently hides an organic subordinate must not create a permanent slot.
    pub(super) fn command_has_capacity(&self, parent: FormationId, arrivals: usize) -> bool {
        let Some(kind) = self.oob.formation(parent).map(FormationRecord::kind) else {
            return false;
        };
        let Some(limit) = command_attachment_capacity(kind, self.oob.definition().policy) else {
            return true;
        };
        let current = self
            .command_personnel
            .indexes
            .child_counts
            .get(&parent)
            .copied()
            .unwrap_or_default();
        let reserved = self
            .battle_groups()
            .flat_map(|g| &g.loans)
            .filter(|loan| loan.source_parent == parent)
            .count();
        if current.saturating_add(arrivals).saturating_add(reserved) > limit {
            return false;
        }
        let now = self.clock.elapsed();
        let mut boundaries = BTreeSet::new();
        for assignment in &self.oob.definition().operational_assignments {
            if assignment.operational_parent == parent && assignment.effective_tick > now {
                boundaries.insert(assignment.effective_tick);
            }
            if let Some(end) = assignment.expiry_tick.filter(|&t| t >= now)
                && let Some(t) = end.value().checked_add(1)
                && self
                    .oob
                    .administrative_parent(assignment.assignee)
                    .is_some_and(|f| f.id() == parent)
            {
                boundaries.insert(SimTick::new(t));
            }
        }
        boundaries.into_iter().all(|tick| {
            let returning = self
                .battle_groups()
                .flat_map(|g| &g.loans)
                .filter(|loan| {
                    loan.source_parent == parent
                        && self
                            .oob
                            .effective_parent(loan.formation, tick)
                            .is_none_or(|f| f.id() != parent)
                })
                .count();
            self.oob
                .effective_children(parent, tick)
                .len()
                .saturating_add(arrivals)
                .saturating_add(returning)
                <= limit
        })
    }

    pub(super) fn command_hq_live(&self, formation: FormationId) -> bool {
        self.oob.formation(formation).is_some_and(|record| {
            record.is_active()
                && record.capabilities().is_independently_commandable()
                && record.unit().is_none_or(|id| {
                    self.unit(id)
                        .is_some_and(|unit| unit.role() == UnitRole::Battalion && unit.is_on_map())
                })
                && self
                    .oob
                    .command_node_formation(formation)
                    .and_then(FormationRecord::hq_unit)
                    .and_then(|id| self.unit(id))
                    .is_some_and(|unit| unit.role() == UnitRole::Headquarters && unit.is_on_map())
        })
    }

    fn command_parent_candidates(
        &self,
        country: CountryId,
        child_kind: FormationKind,
    ) -> impl Iterator<Item = FormationId> + '_ {
        self.command_personnel
            .indexes
            .parent_candidates
            .get(&country)
            .into_iter()
            .flatten()
            .filter(move |(kind, _)| legal_command_attachment(**kind, child_kind))
            .flat_map(|(_, ids)| ids.iter().copied())
    }

    /// Coalesce a delegated Army command or a batch of relocation releases.
    /// Only the existing country root lists need refreshing, never the map.
    pub(super) fn invalidate_command_destinations(&mut self) {
        self.command_personnel.indexes.destinations_dirty = self.command_personnel.enabled;
    }

    pub(super) fn publish_command_destinations(&mut self) {
        if !std::mem::take(&mut self.command_personnel.indexes.destinations_dirty) {
            return;
        }
        let mut countries = std::mem::take(&mut self.command_personnel.indexes.independent);
        for (&country, roster) in &mut countries {
            roster.ready = 0;
            for row in &mut roster.rows {
                row.blocked = self.independent_assignment_block(country, row.formation);
                roster.ready += usize::from(row.blocked.is_none());
            }
        }
        let indexes = &mut self.command_personnel.indexes;
        indexes.independent = countries;
        indexes.independent_revision = indexes.independent_revision.saturating_add(1);
    }

    fn independent_assignment_block(
        &self,
        country: CountryId,
        child: FormationId,
    ) -> Option<AssignmentRejection> {
        let record = self.oob.formation(child)?;
        if record.kind() == FormationKind::BattalionFormation
            && self
                .oob
                .operationally_independent(child, self.clock.elapsed())
        {
            return self
                .country_command_parents(country, child)
                .is_empty()
                .then_some(AssignmentRejection::NoLegalSuperior);
        }
        if record.hq_unit().is_none() || !self.command_hq_live(child) {
            return Some(AssignmentRejection::NotIndependentHeadquarters);
        }
        if self
            .command_personnel
            .indexes
            .future_assignments
            .contains(&child)
        {
            return Some(AssignmentRejection::FutureAssignment);
        }
        if self.next_operational_assignment_id.is_none()
            || self.next_operational_assignment_sequence.is_none()
        {
            return Some(AssignmentRejection::IdentityExhausted);
        }
        let mut blocked = AssignmentRejection::NoLegalSuperior;
        for parent in self.command_parent_candidates(country, record.kind()) {
            match self.validate_transfer(country, &[child], Some(parent)) {
                Ok(_) => return None,
                Err(reason) => blocked = reason,
            }
        }
        if blocked == AssignmentRejection::NoLegalSuperior
            && self
                .command_personnel
                .indexes
                .full_parent_kinds
                .iter()
                .any(|(owner, kind)| {
                    *owner == country && legal_command_attachment(*kind, record.kind())
                })
        {
            return Some(AssignmentRejection::CapacityReached);
        }
        Some(blocked)
    }

    /// Uses faction/echelon indexes; detailed admission rechecks live state.
    #[must_use]
    pub fn eligible_command_parents(
        &self,
        faction: FactionId,
        formation: FormationId,
    ) -> Vec<FormationId> {
        self.unique_country_for_faction(faction)
            .map_or_else(Vec::new, |owner| {
                self.country_command_parents(owner, formation)
            })
    }

    /// Detailed choices are evaluated for the selected national root only.
    pub fn country_command_parents(
        &self,
        country: CountryId,
        formation: FormationId,
    ) -> Vec<FormationId> {
        let Some(record) = self.oob.formation(formation) else {
            return Vec::new();
        };
        if self.command_formation_country(formation) != Some(country)
            || self.next_operational_assignment_id.is_none()
            || self.next_operational_assignment_sequence.is_none()
        {
            return Vec::new();
        }
        if self
            .oob
            .effective_parent(formation, self.clock.elapsed())
            .is_some()
        {
            return Vec::new();
        }
        let mut parents = self
            .command_parent_candidates(country, record.kind())
            .filter(|parent| {
                if record.kind() == FormationKind::BattalionFormation
                    && self
                        .oob
                        .operationally_independent(formation, self.clock.elapsed())
                {
                    self.preview_handoff(
                        country,
                        &[formation],
                        crate::HandoffAction::ReportTo(*parent),
                    )
                    .is_ok()
                } else {
                    self.validate_transfer(country, &[formation], Some(*parent))
                        .is_ok()
                }
            })
            .collect::<Vec<_>>();
        parents.sort_unstable();
        parents
    }

    fn validate_command_assignment(
        &self,
        faction: FactionId,
        child: FormationId,
        parent: FormationId,
        allow_existing_parent: bool,
    ) -> Result<(), AssignmentRejection> {
        use AssignmentRejection as R;
        if !self.command_personnel.enabled {
            return Err(R::FeatureDisabled);
        }
        let child_record = self
            .oob
            .formation(child)
            .ok_or(R::UnknownFormation(child))?;
        let parent_record = self
            .oob
            .formation(parent)
            .ok_or(R::UnknownFormation(parent))?;
        if child_record.faction() != faction || parent_record.faction() != faction {
            return Err(R::WrongFaction);
        }
        if child == parent {
            return Err(R::SelfParent);
        }
        if !self.command_hq_live(child) || child_record.hq_unit().is_none() {
            return Err(R::NotIndependentHeadquarters);
        }
        if !self.command_hq_live(parent) {
            return Err(R::UnavailableHeadquarters(parent));
        }
        if self
            .oob
            .permanent_attachment_creates_cycle(child, parent, self.clock.elapsed())
        {
            return Err(R::Cycle);
        }
        if !allow_existing_parent
            && self
                .oob
                .effective_parent(child, self.clock.elapsed())
                .is_some()
        {
            return Err(R::AlreadyAssigned);
        }
        if !legal_command_attachment(parent_record.kind(), child_record.kind()) {
            return Err(R::InvalidEchelon);
        }
        let max = command_attachment_capacity(parent_record.kind(), self.oob.definition().policy);
        if max.is_some_and(|limit| {
            self.command_personnel
                .indexes
                .child_counts
                .get(&parent)
                .copied()
                .unwrap_or(0)
                >= limit
        }) {
            return Err(R::CapacityReached);
        }
        if self
            .command_personnel
            .indexes
            .future_assignments
            .contains(&child)
        {
            return Err(R::FutureAssignment);
        }
        if self.command_assignment_conflicts_with_battle_group(child, parent) {
            return Err(R::BattleGroupConflict);
        }
        Ok(())
    }

    fn command_assignment_conflicts_with_battle_group(
        &self,
        child: FormationId,
        parent: FormationId,
    ) -> bool {
        let tick = self.clock.elapsed();
        let child_contains_group = self.battle_groups.records.values().any(|group| {
            group.host == child || self.oob.is_effective_ancestor_of(child, group.host, tick)
        });
        for group in self.battle_groups.records.values().filter(|group| {
            group.host == parent || self.oob.is_effective_ancestor_of(group.host, parent, tick)
        }) {
            if child_contains_group {
                return true;
            }
            let current = self
                .oob
                .effective_descendant_unit_ids(group.host, tick)
                .len();
            let additional = self.oob.effective_descendant_unit_ids(child, tick).len();
            if current.saturating_add(additional) > crate::MAX_BATTLE_GROUP_ROSTER {
                return true;
            }
        }
        false
    }

    pub(super) fn assign_personnel_command_formation(
        &mut self,
        faction: FactionId,
        formation: FormationId,
        parent: FormationId,
        expected_membership_revision: u64,
    ) -> CommandAssignmentResult {
        let admission = if expected_membership_revision != self.operational_membership_revision {
            Err(AssignmentRejection::StaleMembership)
        } else {
            self.validate_command_assignment(faction, formation, parent, false)
        };
        if let Err(reason) = admission {
            return CommandAssignmentResult::Rejected(reason);
        }
        // The original single-HQ action has narrower source eligibility, but
        // must pass the same operational checks and publish the same changes.
        match self.transfer_formations(
            faction,
            &[formation],
            Some(parent),
            expected_membership_revision,
        ) {
            CommandAssignmentResult::Transferred { .. } => {
                CommandAssignmentResult::Assigned { formation, parent }
            }
            other => other,
        }
    }

    /// Country-scoped preview of the explicit decision to retain this command's independence.
    pub fn can_keep_independent(&self, country: CountryId, formation: FormationId) -> bool {
        self.command_formation_country(formation) == Some(country)
            && self.country(country).is_some_and(|owner| {
                self.validate_keep_independent(owner.faction, formation)
                    .is_ok()
            })
    }

    fn validate_keep_independent(
        &self,
        faction: FactionId,
        formation: FormationId,
    ) -> Result<(), AssignmentRejection> {
        use AssignmentRejection as R;
        if !self.command_personnel.enabled {
            return Err(R::FeatureDisabled);
        }
        let record = self
            .oob
            .formation(formation)
            .ok_or(R::UnknownFormation(formation))?;
        if record.faction() != faction {
            return Err(R::WrongFaction);
        }
        if !self.command_hq_live(formation) || record.hq_unit().is_none() {
            return Err(R::NotIndependentHeadquarters);
        }
        if self
            .oob
            .effective_parent(formation, self.clock.elapsed())
            .is_some()
        {
            return Err(R::AlreadyAssigned);
        }
        Ok(())
    }

    pub(super) fn keep_personnel_command_independent(
        &mut self,
        faction: FactionId,
        formation: FormationId,
        keep: bool,
    ) -> CommandAssignmentResult {
        if let Err(reason) = self.validate_keep_independent(faction, formation) {
            return CommandAssignmentResult::Rejected(reason);
        }
        let changed = if keep {
            self.command_personnel
                .retained_independent
                .insert(formation)
        } else {
            self.command_personnel
                .retained_independent
                .remove(&formation)
        };
        if changed {
            self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
            self.refresh_personnel_command_indexes();
        }
        CommandAssignmentResult::IndependenceRetained { formation, keep }
    }

    /// Full reference validation after both personnel and OOB have been restored.
    pub(crate) fn validate_named_commanders(&self) -> Result<(), String> {
        self.command_personnel.validate_bounds()?;
        if !self.command_personnel.enabled {
            return Ok(());
        }
        let mut occupied = BTreeSet::new();
        let mut billets = BTreeSet::new();
        for officer in self.command_personnel.records.values() {
            if officer.status == OfficerStatus::Reserve
                && (self.oob.formation(officer.last_formation).is_none_or(|r| {
                    r.is_active()
                        || r.hq_unit() != Some(officer.container)
                        || r.faction() != officer.faction
                }) || self
                    .unit(officer.container)
                    .is_none_or(|u| u.disposition() != UnitDisposition::Disbanded))
            {
                return Err("reserve officer has no retired headquarters".into());
            }
            if officer.status != OfficerStatus::Active {
                continue;
            }
            let formation = officer.formation.ok_or("active officer has no formation")?;
            let record = self
                .oob
                .formation(formation)
                .ok_or("active officer formation is missing")?;
            let unit = self
                .unit(officer.container)
                .ok_or("named officer personnel container is missing")?;
            let actual = self
                .unit_personnel_status(officer.container)
                .ok_or("named officer has no personnel accounting")?
                .actual
                .officers;
            if !record.is_active()
                || !unit.is_on_map()
                || record.faction() != officer.faction
                || unit.faction() != officer.faction
                || !AppointmentRankPolicy::billets(record.kind()).contains(&officer.billet)
                || officer.personnel_slot >= actual
                || self.formation_officer_container(formation) != Some(officer.container)
                || !occupied.insert((officer.container, officer.personnel_slot))
                || !billets.insert((formation, officer.billet))
            {
                return Err("invalid or duplicate named officer staffing/billet".into());
            }
            if (
                officer.birth_date.year,
                officer.birth_date.month,
                officer.birth_date.day,
            ) > (
                self.clock.calendar().year(),
                self.clock.calendar().month(),
                self.clock.calendar().day(),
            ) {
                return Err("named officer birth date follows scenario date".into());
            }
        }
        if self
            .command_personnel
            .retained_independent
            .iter()
            .any(|id| self.oob.formation(*id).is_none())
            || self
                .command_personnel
                .casualty_cursors
                .keys()
                .any(|id| self.unit(*id).is_none())
        {
            return Err("named officer command metadata references missing records".into());
        }
        Ok(())
    }

    /// Restoring never fills vacancies or generates replacement names.
    pub(crate) fn restore_named_commanders(
        &mut self,
        binding: CommandPersonnelState,
    ) -> Result<(), String> {
        binding.validate_bounds()?;
        let old = std::mem::replace(&mut self.command_personnel, binding);
        self.refresh_personnel_command_indexes();
        if let Err(error) = self.validate_named_commanders() {
            self.command_personnel = old;
            return Err(error);
        }
        Ok(())
    }
}

/// Preserve Army delegation and the repository's existing skipped-echelon
/// independent Corps attachments. No mandatory all-echelon chain is introduced.
pub(super) fn legal_command_attachment(parent: FormationKind, child: FormationKind) -> bool {
    use FormationKind as F;
    match parent {
        F::Force => matches!(
            child,
            F::ArmyGroup
                | F::Army
                | F::ArmyCorps
                | F::Division
                | F::Brigade
                | F::Regiment
                | F::AdHocGroup
        ),
        F::ArmyGroup => child == F::Army,
        F::Army => child == F::ArmyCorps,
        F::ArmyCorps => matches!(
            child,
            F::Division | F::Brigade | F::Regiment | F::BattalionFormation | F::AdHocGroup
        ),
        F::Division => matches!(child, F::Brigade | F::Regiment),
        F::Brigade => child == F::Regiment,
        F::Regiment => child == F::BattalionFormation,
        F::AdHocGroup => matches!(child, F::Regiment | F::BattalionFormation),
        F::BattalionFormation => false,
    }
}

pub(super) fn command_attachment_capacity(
    kind: FormationKind,
    policy: OobStructuralPolicy,
) -> Option<usize> {
    match kind {
        FormationKind::Regiment => Some(usize::from(policy.regiment_max_battalions)),
        FormationKind::Brigade => Some(usize::from(policy.brigade_max_regiments)),
        FormationKind::Division => Some(usize::from(policy.division_max_manoeuvre_formations)),
        _ => None,
    }
}

fn mix_identity(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests;
