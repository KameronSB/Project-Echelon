//! Coherent reserve preference, with explicit ownership and retained commitments.
use super::*;
use crate::{
    CommandHierarchyRejection as Rejection, ReserveFormation, ReserveFormationResult as Result,
    ReserveFormationState as Phase,
};

/// A primary responsibility and its admitted members. This is derived only
/// during a reserve review, never during inspector reads or by camera motion.
pub(super) struct RearSector {
    pub formation: FormationId,
    pub units: BTreeSet<UnitId>,
    pub positions: Vec<MicroHexCoord>,
}

impl GameState {
    /// Keep historical encounters and national planners on their established
    /// placement rules. New ordinary Free Play rear duties use local sectors.
    pub(super) fn sector_rear_staging_eligible(&self, faction: FactionId) -> bool {
        self.uses_explicit_countries()
            // The historical pre-production Free Play envelope also has
            // countries and supply. Its newly authored lines still use v2.
            && !self.production.is_empty()
            && self.supply_config().is_some()
            && self.playable_encounter().is_none()
            && self.opponent().is_none_or(|ai| ai.faction != faction)
    }

    pub(super) fn sector_rear_staging(&self, faction: FactionId, source: FrontLineOrderId) -> bool {
        self.sector_rear_staging_eligible(faction)
            && self.front_line_order(source).is_some_and(|line| {
                line.deployment().policy_version()
                    == crate::FrontLineDeploymentPolicyVersion::SECTOR_REAR_STAGING
            })
    }

    fn coherent_sector_staging_enabled(&self, source: FrontLineOrderId) -> bool {
        self.committed_frontage_topology(source)
            .is_some_and(|topology| topology.components.len() == 1)
            && self.fallback_for_source(source).is_none()
            && self
                .objective_for_source(source)
                .is_none_or(|record| record.phase == crate::FrontLineObjectivePhase::Cleared)
            && self
                .defensive_operation(source)
                .is_none_or(|record| record.intent.policy != crate::DefensivePolicy::Hold)
    }

    /// Identify the nearest frontage in the actual axial plane. Hex travel
    /// distance alone produces long equal-distance bands that permit a rear
    /// Battalion to drift several contacts along a straight front. One adjacent
    /// contact of tolerance avoids needless movement at a shared sector edge.
    pub(super) fn rear_sector_affinity(
        cell: MicroHexCoord,
        mut positions: impl Iterator<Item = MicroHexCoord>,
        whole: impl Iterator<Item = MicroHexCoord>,
    ) -> bool {
        whole
            .min_by_key(|front| {
                let q = i128::from(cell.q()) - i128::from(front.q());
                let r = i128::from(cell.r()) - i128::from(front.r());
                (q * q + r * r + q * r, *front)
            })
            .is_some_and(|closest| positions.any(|position| position.distance_to(closest) <= 1))
    }

    /// Primary Corps sectors come from exactly the ordinary deployment
    /// partition. Divisions use the actual targets of their organic regiments
    /// to concentrate surplus support without inventing new frontage orders.
    pub(super) fn primary_rear_sectors(&self, source: FrontLineOrderId) -> Vec<RearSector> {
        let Some(line) = self.front_line_order(source) else {
            return Vec::new();
        };
        let Some(effective) = self.committed_effective_front_line_result(source) else {
            return Vec::new();
        };
        if let Some(rosters) = self.front_line_subordinate_roster_signature(source) {
            let Some(key) = self.front_line_sector_partition_cache_key(source, &rosters) else {
                return Vec::new();
            };
            let partition = self
                .front_line_sector_partition_cache
                .get(&source)
                .filter(|cached| cached.key == key)
                .map(|cached| cached.result.clone())
                .or_else(|| {
                    self.usable_front_line_positions(source, effective)
                        .map(|positions| {
                            Self::partition_front_line_subordinate_rosters(&positions, &rosters)
                        })
                });
            let Some(Ok(partition)) = partition else {
                return Vec::new();
            };
            return partition
                .sectors()
                .iter()
                .filter_map(|sector| {
                    let formation = sector.direct_subordinate();
                    let positions = partition.positions_for_sector(*sector)?;
                    if positions.is_empty() {
                        return None;
                    }
                    let units = rosters
                        .iter()
                        .find(|(id, _)| *id == formation)?
                        .1
                        .iter()
                        .copied()
                        .collect();
                    Some(RearSector {
                        formation,
                        units,
                        positions: positions.to_vec(),
                    })
                })
                .collect();
        }
        if self
            .oob
            .formation(line.commanding_formation())
            .is_none_or(|f| f.kind() != FormationKind::Division)
        {
            return Vec::new();
        }
        let Some(topology) = self.committed_frontage_topology(source) else {
            return Vec::new();
        };
        let Some(primary) = topology.primary.and_then(|id| topology.component(id)) else {
            return Vec::new();
        };
        let primary_positions = primary.positions().into_iter().collect::<BTreeSet<_>>();
        let mut groups = BTreeMap::<FormationId, RearSector>::new();
        let mut branch_by_unit = BTreeMap::new();
        for &unit in line.deployment().unit_ids() {
            let Some(formation) = self
                .oob
                .battalion_formation_for_unit(unit)
                .and_then(|leaf| self.oob.effective_parent(leaf.id(), self.clock.elapsed()))
                .map(FormationRecord::id)
            else {
                continue;
            };
            let group = groups.entry(formation).or_insert_with(|| RearSector {
                formation,
                units: BTreeSet::new(),
                positions: Vec::new(),
            });
            group.units.insert(unit);
            branch_by_unit.insert(unit, formation);
        }
        for assignment in line.deployment().assignments() {
            if primary_positions.contains(&assignment.target())
                && let Some(group) = branch_by_unit
                    .get(&assignment.unit_id())
                    .and_then(|id| groups.get_mut(id))
            {
                group.positions.push(assignment.target());
            }
        }
        groups
            .into_values()
            .filter_map(|mut group| {
                group.positions.sort_unstable();
                group.positions.dedup();
                (!group.positions.is_empty()).then_some(group)
            })
            .collect()
    }

    /// Supply source proximity is only a placement preference. Actual supply
    /// remains governed by the existing route, country and cycle rules. Never
    /// rank by the disposable runtime supply field (cold after restoring).
    pub(super) fn rear_supply_distance(&self, faction: FactionId, cell: MicroHexCoord) -> u64 {
        self.supply_config()
            .into_iter()
            .flat_map(|config| &config.sources)
            .filter(|source| {
                source.faction == faction
                    && self.control_at(source.location)
                        == Some(TerritorialControl::Controlled(faction))
            })
            .map(|source| source.location.distance_to(cell))
            .min()
            .unwrap_or(0)
    }

    pub(super) fn rear_hq_position(&self, formation: FormationId) -> Option<MicroHexCoord> {
        self.oob
            .command_node_formation(formation)
            .and_then(FormationRecord::hq_unit)
            .and_then(|hq| self.unit(hq))
            .filter(|unit| unit.is_on_map())
            .map(Unit::position)
    }

    pub(super) fn rear_inbound_load(&self, unit: UnitId, cell: MicroHexCoord) -> u16 {
        self.occupants_at(cell)
            .iter()
            .copied()
            .chain(
                self.inbound_movement_order_ids_at(cell)
                    .filter(|id| self.unit(*id).is_some_and(|u| u.position() != cell)),
            )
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

    fn reserve_sector_cell(
        &self,
        faction: FactionId,
        cell: MicroHexCoord,
        edges: &[crate::FrontLineEdge],
        broader: Option<&[crate::FrontLineEdge]>,
    ) -> bool {
        self.reserve_rear_cell(faction, cell, edges)
            && broader.is_none_or(|whole| {
                Self::rear_sector_affinity(
                    cell,
                    edges.iter().map(|edge| edge.friendly()),
                    whole.iter().map(|edge| edge.friendly()),
                )
            })
    }

    /// Prefer the cheap sampled search on ordinary wide fronts. If every sample
    /// is obstructed, examine the remaining owned contact before concluding
    /// that no rear region exists. Failed regions retain local control watches.
    pub(super) fn reserve_anchor_candidates(
        &self,
        faction: FactionId,
        edges: &[crate::FrontLineEdge],
        broader: Option<&[crate::FrontLineEdge]>,
        sector_aware: bool,
    ) -> (BTreeSet<MicroHexCoord>, BTreeSet<MicroHexCoord>) {
        let radius = crate::CommandCohesionRules::default().staging_front_radius;
        let candidates = |sampled: bool| {
            edges
                .iter()
                .enumerate()
                .filter(|(index, _)| {
                    !sampled
                        || *index == 0
                        || *index + 1 == edges.len()
                        || *index == edges.len() / 4
                        || *index == edges.len() / 2
                        || *index == edges.len() * 3 / 4
                })
                .flat_map(|(_, edge)| super::defensive::local_cells(edge.friendly(), radius))
                .filter(|cell| self.reserve_sector_cell(faction, *cell, edges, broader))
                .collect::<BTreeSet<_>>()
        };
        let sampled = candidates(sector_aware);
        if !sector_aware || !sampled.is_empty() {
            return (sampled, BTreeSet::new());
        }
        let full = candidates(false);
        let watched = if full.is_empty() {
            // A candidate's own cell and its adjacent control/occupancy affect
            // rear eligibility. No anchor exists yet to provide normal watches.
            edges
                .iter()
                .flat_map(|edge| super::defensive::local_cells(edge.friendly(), radius + 1))
                .filter(|cell| self.map.get(*cell).is_some())
                .collect()
        } else {
            BTreeSet::new()
        };
        (full, watched)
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
    fn register_reserve_coordinates(
        &mut self,
        reserve: &ReserveFormation,
        missing_anchor_watch: BTreeSet<MicroHexCoord>,
    ) {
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
        cells.extend(missing_anchor_watch);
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

    /// Whether any reserve formation can produce independent deployment changes.
    #[must_use]
    pub fn has_formation_reserves(&self) -> bool {
        !self.command.reserves.is_empty()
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
        let staging = if automatic_source.is_some_and(|source| {
            self.oob
                .formation(owner)
                .is_some_and(|record| self.sector_rear_staging(record.faction(), source))
                && self.coherent_sector_staging_enabled(source)
        }) {
            // A newly designated whole group must first find a responsible
            // staging region, even if its original HQ is somewhere in the rear.
            None
        } else {
            self.oob
                .command_node_formation(formation)
                .and_then(|f| f.hq_unit())
                .and_then(|id| self.unit(id))
                .map(Unit::position)
        };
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
                self.publish_reserve_formation(previous, r, BTreeSet::new());
                continue;
            }
            let whole_edges = responsibility.map_or_else(Vec::new, |(_, edges)| edges);
            let source = self
                .sector_rear_staging_eligible(faction)
                .then(|| {
                    self.headquarters_responsibility_source(r.owner)
                        .map(|(id, _)| id)
                })
                .flatten();
            let sector_aware = source.is_some_and(|source| {
                self.sector_rear_staging(faction, source)
                    && self.coherent_sector_staging_enabled(source)
            });
            let sectors = if sector_aware {
                source.map_or_else(Vec::new, |source| self.primary_rear_sectors(source))
            } else {
                Vec::new()
            };
            // Army reserves remain owned by the Army as mobile support across
            // its delegated Corps. A nested coherent reserve can instead
            // support the particular subordinate responsibility containing it.
            let local_edges = (!self.is_army(r.owner))
                .then(|| {
                    sectors
                        .iter()
                        .find(|sector| r.participants.is_subset(&sector.units))
                        .map(|sector| {
                            whole_edges
                                .iter()
                                .copied()
                                .filter(|edge| sector.positions.contains(&edge.friendly()))
                                .collect::<Vec<_>>()
                        })
                })
                .flatten()
                .filter(|edges| !edges.is_empty());
            let edges = local_edges.as_deref().unwrap_or(&whole_edges);
            let broader = local_edges.as_ref().map(|_| whole_edges.as_slice());
            let mut missing_anchor_watch = BTreeSet::new();
            if edges.is_empty() {
                r.staging = self
                    .oob
                    .command_node_formation(r.formation)
                    .and_then(FormationRecord::hq_unit)
                    .and_then(|unit| self.unit(unit))
                    .map(Unit::position);
            } else if r
                .staging
                .is_none_or(|cell| !self.reserve_sector_cell(faction, cell, edges, broader))
            {
                let (candidates, watched) =
                    self.reserve_anchor_candidates(faction, edges, broader, sector_aware);
                missing_anchor_watch = watched;
                if sector_aware {
                    let hq = self
                        .rear_hq_position(r.formation)
                        .or_else(|| self.rear_hq_position(r.owner));
                    let center = edges[edges.len() / 2].friendly();
                    let depth = if self.is_army(r.owner) {
                        3
                    } else {
                        crate::CommandCohesionRules::default().staging_desired_distance
                    };
                    r.staging = candidates.into_iter().min_by_key(|cell| {
                        let distance = edges
                            .iter()
                            .map(|edge| cell.distance_to(edge.friendly()))
                            .min()
                            .unwrap_or(0);
                        (
                            distance.abs_diff(depth),
                            cell.distance_to(center),
                            hq.map_or(0, |hq| hq.distance_to(*cell)),
                            self.rear_supply_distance(faction, *cell),
                            *cell,
                        )
                    });
                } else {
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
                    self.reserve_sector_cell(faction, cell, edges, broader)
                        && cell.distance_to(anchor)
                            <= u64::from(crate::CommandCohesionRules::default().staging_radius)
                };
                if let Some(destination) = r.destinations.get(&unit).copied() {
                    if position == destination && suitable(destination) {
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
                            && (suitable(destination)
                                || (sector_aware
                                    && self.reserve_rear_cell(faction, destination, &[])
                                    && order
                                        .active_route()
                                        .and_then(|leg| leg.route().path().first())
                                        .is_some_and(|origin| {
                                            destination.distance_to(anchor)
                                                < origin.distance_to(anchor)
                                        })))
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
                    self.reserve_sector_cell(faction, *c, edges, broader)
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
                                        && (!sector_aware
                                            || self
                                                .rear_inbound_load(unit.id(), *c)
                                                .saturating_add(unit.stack_cost().value())
                                                <= self.stack_capacity(*c).value())
                                })
                            })
                })
                .collect::<Vec<_>>();
                if sector_aware {
                    let Ok(reachable) = crate::movement::reachable_friendly_area_from(
                        self,
                        unit,
                        position,
                        TravelTicks::new(
                            crate::CommandCohesionRules::default().staging_route_ticks,
                        ),
                    ) else {
                        continue;
                    };
                    candidates.retain(|cell| reachable.arrival_at(*cell).is_some());
                    candidates.sort_by_key(|c| {
                        (
                            self.rear_inbound_load(unit, *c),
                            c.distance_to(anchor),
                            reachable.arrival_at(*c),
                            self.rear_supply_distance(faction, *c),
                            *c,
                        )
                    });
                    if candidates.is_empty() {
                        let Some(stack_cost) = self.unit(unit).map(|u| u.stack_cost().value())
                        else {
                            continue;
                        };
                        let from = position.distance_to(anchor);
                        let next = reachable
                            .iter()
                            .filter(|(cell, _)| {
                                cell.distance_to(anchor) < from
                                    && self.reserve_rear_cell(faction, *cell, &[])
                                    && self
                                        .rear_inbound_load(unit, *cell)
                                        .saturating_add(stack_cost)
                                        <= self.stack_capacity(*cell).value()
                            })
                            .min_by_key(|(cell, arrival)| {
                                (
                                    cell.distance_to(anchor),
                                    self.rear_inbound_load(unit, *cell),
                                    *arrival,
                                    *cell,
                                )
                            });
                        if let Some((cell, _)) = next {
                            candidates.push(cell);
                        }
                    }
                } else {
                    candidates.sort_by_key(|c| {
                        (
                            self.rear_inbound_load(unit, *c),
                            c.distance_to(anchor),
                            position.distance_to(*c),
                            *c,
                        )
                    });
                }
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
                    self.synchronize_movement_order_index(unit);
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
            self.publish_reserve_formation(previous, r, missing_anchor_watch);
        }
    }

    fn publish_reserve_formation(
        &mut self,
        previous: ReserveFormation,
        mut r: ReserveFormation,
        missing_anchor_watch: BTreeSet<MicroHexCoord>,
    ) {
        if r != previous {
            self.pending_headquarters_positioning.insert(r.formation);
            r.revision = previous.revision.saturating_add(1);
        }
        self.register_reserve_coordinates(&r, missing_anchor_watch);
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
