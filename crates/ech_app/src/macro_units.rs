//! Read-only macro occupancy summaries. The imported grid owns membership;
//! grouping follows current effective command edges, independently of readiness.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use bevy::prelude::*;
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::{
    CombatProfileId, FactionId, FormationId, FormationKind, GameState, UnitId, UnitRole,
};

use crate::{
    combat::CombatVisibilityPolicy,
    map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz},
    overview::ZoomTier,
    session::ImportedTerrain,
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};

/// Imported IDs are the current asset's stored membership, never old lattice IDs.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum MacroId {
    Imported(u32),
    Synthetic { q: i32, r: i32 },
}

impl fmt::Display for MacroId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Imported(id) => write!(formatter, "{id}"),
            Self::Synthetic { q, r } => write!(formatter, "{q},{r}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct MacroKey {
    pub(crate) macro_id: MacroId,
    pub(crate) faction: FactionId,
}

/// Bounds and anchor include only actual map members, including clipped macros.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MacroGeometry {
    pub(crate) center: Vec3,
    pub(crate) minimum: Vec2,
    pub(crate) maximum: Vec2,
    pub(crate) member_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FormationPresence {
    pub(crate) formation: Option<FormationId>,
    pub(crate) label: String,
    pub(crate) local_battalions: usize,
    /// A roster count, never strength/readiness. None means the total is unknown.
    pub(crate) total_battalions: Option<usize>,
    pub(crate) units: Vec<UnitId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct MacroSummary {
    pub(crate) profile_counts: BTreeMap<CombatProfileId, usize>,
    pub(crate) battalions: usize,
    pub(crate) headquarters: usize,
    /// Exact local combat IDs behind the map total. Physical HQs never enter it.
    pub(crate) combat_units: Vec<UnitId>,
    pub(crate) formations: Vec<FormationPresence>,
    /// A disjoint roll-up of the local formation rows. An Army includes its
    /// Corps, while a Corps outside an Army remains a separate command.
    pub(crate) commands: BTreeMap<FormationId, RegionalCommand>,
    /// Local physical occupants for browsing only, not a formation command roster.
    pub(crate) units: Vec<UnitId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RegionalCommand {
    pub(crate) total_battalions: usize,
    pub(crate) label: String,
    pub(crate) kind: FormationKind,
    pub(crate) battalions: usize,
}

/// Identity of one bounded local presence. Components never depend on viewport.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct LocalFormationKey {
    pub(crate) tier: ZoomTier,
    pub(crate) faction: FactionId,
    pub(crate) formation: Option<FormationId>,
    pub(crate) component: UnitId,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LocalFormationPresence {
    pub(crate) units: Vec<UnitId>,
    pub(crate) label: String,
    pub(crate) anchor: MicroHexCoord,
    pub(crate) world_anchor: Vec3,
    pub(crate) total_battalions: Option<usize>,
    pub(crate) echelon: Option<&'static str>,
    pub(crate) profile_counts: BTreeMap<CombatProfileId, usize>,
}

/// Compact profile composition, counting only actual Battalion-role units.
/// The exhaustive match intentionally follows the simulation's existing profiles.
pub(crate) fn profile_composition(counts: &BTreeMap<CombatProfileId, usize>) -> String {
    counts
        .iter()
        .map(|(profile, count)| {
            let label = match profile {
                CombatProfileId::InfantryBattalion => "INF",
                CombatProfileId::Headquarters => "OTHER",
            };
            format!("{label}{count}")
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CountKey {
    occupancy: u64,
    structure: u64,
    membership: u64,
    assignment_boundary: u64,
    visibility: CombatVisibilityPolicy,
}

/// A Battalion contributes to one local row per tier. A physical HQ only
/// contributes to its actual region. The slot does not depend on the camera.
#[derive(Clone, Copy, Debug)]
struct Occupant {
    coordinate: MicroHexCoord,
    region: MacroKey,
    battalion: Option<Battalion>,
}

#[derive(Clone, Copy, Debug)]
struct Battalion {
    profile: CombatProfileId,
    regiment: Option<FormationId>,
    division: Option<FormationId>,
    corps: Option<FormationId>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Partition {
    Regiment(FactionId, Option<FormationId>),
    Region(MacroKey),
}

impl Occupant {
    fn note_denominator_change(self, state: &GameState, owners: &mut BTreeSet<FormationId>) {
        if let Some(bn) = self.battalion {
            let command = bn
                .division
                .and_then(|id| strategic_command(state, id, self.region.faction))
                .map(|f| f.id());
            owners.extend(
                [command, bn.corps, bn.division, bn.regiment]
                    .into_iter()
                    .flatten(),
            );
        }
    }

    fn partitions(self) -> impl Iterator<Item = Partition> {
        std::iter::once(Partition::Region(self.region)).chain(
            self.battalion
                .map(|bn| Partition::Regiment(self.region.faction, bn.regiment)),
        )
    }
}

#[derive(Default)]
struct PartitionRows {
    members: BTreeSet<UnitId>,
    published: Vec<LocalFormationKey>,
}

/// Index authoritative observations once. The derived partitions retain no
/// gameplay authority and can be discarded and reproduced from the same save.
#[derive(Default)]
struct PresenceIndex {
    occupants: BTreeMap<UnitId, Occupant>,
    totals: BTreeMap<(FactionId, FormationId), usize>,
    partitions: BTreeMap<Partition, PartitionRows>,
    higher: BTreeMap<LocalFormationKey, LocalFormationPresence>,
}

type Anchors = BTreeMap<(ZoomTier, MicroHexCoord), BTreeSet<LocalFormationKey>>;

#[derive(Resource, Default)]
pub(crate) struct MacroUnitCache {
    pub(crate) summaries: BTreeMap<MacroKey, MacroSummary>,
    pub(crate) local_formations: BTreeMap<LocalFormationKey, LocalFormationPresence>,
    index: PresenceIndex,
    pub(crate) anchors: Anchors,
    /// Source visits count physical simulation observations, not cached rows.
    pub(crate) source_visits: u64,
    pub(crate) last_update_micros: u128,
    pub(crate) geometry: BTreeMap<MacroId, MacroGeometry>,
    pub(crate) generation: u64,
    membership: BTreeMap<MicroHexCoord, MacroId>,
    map_key: Option<(u64, bool)>,
    count_key: Option<CountKey>,
}

impl MacroUnitCache {
    /// Refreshes cached counts without mutating simulation or running any solver.
    /// Imported geometry is immutable for a session; its resource-change hook
    /// invalidates the map key if an asset is explicitly replaced.
    #[cfg(test)]
    pub(crate) fn refresh(
        &mut self,
        state: &GameState,
        imported: Option<&ImportedMap>,
        visibility: CombatVisibilityPolicy,
    ) -> bool {
        self.refresh_changed(state, imported, visibility, None)
    }

    fn refresh_changed(
        &mut self,
        state: &GameState,
        imported: Option<&ImportedMap>,
        visibility: CombatVisibilityPolicy,
        changed: Option<&BTreeSet<UnitId>>,
    ) -> bool {
        self.last_update_micros = 0;
        let started = std::time::Instant::now();
        let map_key = (state.map_revision(), imported.is_some());
        if self.map_key != Some(map_key) {
            self.rebuild_geometry(state, imported);
            self.map_key = Some(map_key);
            self.count_key = None;
        }
        let key = CountKey {
            occupancy: state.occupancy_revision(),
            structure: state.oob_structure_revision(),
            membership: state.operational_membership_revision(),
            assignment_boundary: state.oob().operational_revision_at(state.clock().elapsed()),
            visibility,
        };
        if self.count_key == Some(key) {
            return false;
        }
        let focused = self.count_key.is_some_and(|old| {
            CountKey {
                occupancy: key.occupancy,
                ..old
            } == key
        }) && changed
            .is_some_and(|ids| !ids.is_empty() && self.refresh_moves(state, visibility, ids));
        if !focused {
            self.rebuild_sources(state, visibility);
        }
        self.count_key = Some(key);
        self.generation = self.generation.saturating_add(1);
        self.last_update_micros = started.elapsed().as_micros();
        true
    }

    /// Count visible physical units per loaded cell around the camera target.
    /// Sample the actual stored footprint, including clipped and negative cells.
    pub(crate) fn density_at(&self, target: Vec2) -> f32 {
        let Some(axial) = crate::map_layout::world_xz_to_fractional_axial(target) else {
            return 0.;
        };
        let coordinate = MicroHexCoord::new(axial.x.round() as i32, axial.y.round() as i32);
        let Some(&macro_id) = self.membership.get(&coordinate) else {
            return 0.;
        };
        let Some(area) = self.geometry.get(&macro_id) else {
            return 0.;
        };
        let count = [FactionId::SideA, FactionId::SideB]
            .into_iter()
            .filter_map(|faction| self.summaries.get(&MacroKey { macro_id, faction }))
            .map(|summary| summary.units.len())
            .sum::<usize>();
        (count as f32 / area.member_count.max(1) as f32).min(1.)
    }

    pub(crate) fn local_presence(
        &self,
        key: &LocalFormationKey,
    ) -> Option<&LocalFormationPresence> {
        match key.tier {
            ZoomTier::Regiment => self.local_formations.get(key),
            _ => self.index.higher.get(key),
        }
    }

    fn rebuild_sources(&mut self, state: &GameState, visibility: CombatVisibilityPolicy) {
        self.index = PresenceIndex::default();
        self.summaries.clear();
        self.local_formations.clear();
        self.anchors.clear();
        for unit in state.units() {
            self.source_visits += 1;
            if !visibility.permits(unit.faction())
                || !unit.is_on_map()
                || !state.occupants_at(unit.position()).contains(&unit.id())
            {
                continue;
            }
            let Some(&macro_id) = self.membership.get(&unit.position()) else {
                continue;
            };
            let occupant = self.index_occupant(state, unit, macro_id, true);
            self.index.occupants.insert(unit.id(), occupant);
            for key in occupant.partitions() {
                self.index
                    .partitions
                    .entry(key)
                    .or_default()
                    .members
                    .insert(unit.id());
            }
        }
        let partitions = self.index.partitions.keys().copied().collect::<Vec<_>>();
        for key in partitions {
            self.rebuild_partition(state, key);
        }
    }

    /// Update totals along exactly the same effective chain for full builds,
    /// physical departures and returns. Membership changes require a full build.
    fn index_occupant(
        &mut self,
        state: &GameState,
        unit: &ech_sim::Unit,
        macro_id: MacroId,
        adding: bool,
    ) -> Occupant {
        let oob = state.oob();
        let faction = unit.faction();
        let battalion = (unit.role() == UnitRole::Battalion).then(|| {
            let mut cursor = oob.battalion_formation_for_unit(unit.id());
            let mut corps = None;
            for _ in 0..oob.formations().len() {
                let Some(record) = cursor else {
                    break;
                };
                if !record.is_active() || record.faction() != faction {
                    break;
                }
                if record.kind() == FormationKind::ArmyCorps {
                    corps = Some(record.id());
                }
                let key = (faction, record.id());
                if adding {
                    *self.index.totals.entry(key).or_default() += 1;
                } else if let Some(total) = self.index.totals.get_mut(&key) {
                    *total -= 1;
                    if *total == 0 {
                        self.index.totals.remove(&key);
                    }
                }
                cursor = oob.effective_parent(record.id(), state.clock().elapsed());
            }
            let division = formation_group(state, unit.id());
            Battalion {
                profile: unit.combat_profile_id(),
                regiment: local_formation_group(state, unit.id()),
                division,
                corps: corps.or(division),
            }
        });
        Occupant {
            coordinate: unit.position(),
            region: MacroKey { macro_id, faction },
            battalion,
        }
    }

    /// Only an occupancy change with a focused change set can use this path.
    fn refresh_moves(
        &mut self,
        state: &GameState,
        visibility: CombatVisibilityPolicy,
        changed: &BTreeSet<UnitId>,
    ) -> bool {
        let mut dirty = BTreeSet::new();
        let mut denominators = BTreeSet::new();
        for &id in changed {
            self.source_visits += 1;
            let current = state.unit(id).filter(|u| {
                u.is_on_map()
                    && visibility.permits(u.faction())
                    && state.occupants_at(u.position()).contains(&id)
            });
            let cached = self.index.occupants.get_mut(&id);
            let (unit, old) = match (current, cached) {
                (None, None) => continue,
                (None, Some(old)) => {
                    let Some(unit) = state.unit(id).filter(|u| u.is_in_rail_transit()) else {
                        return false;
                    };
                    let prior = *old;
                    self.index_occupant(state, unit, prior.region.macro_id, false);
                    self.index.occupants.remove(&id);
                    for key in prior.partitions() {
                        let Some(rows) = self.index.partitions.get_mut(&key) else {
                            return false;
                        };
                        rows.members.remove(&id);
                        dirty.insert(key);
                    }
                    prior.note_denominator_change(state, &mut denominators);
                    continue;
                }
                (Some(unit), None) if !state.railway().is_empty() => {
                    let Some(&macro_id) = self.membership.get(&unit.position()) else {
                        return false;
                    };
                    let occupant = self.index_occupant(state, unit, macro_id, true);
                    self.index.occupants.insert(id, occupant);
                    for key in occupant.partitions() {
                        self.index
                            .partitions
                            .entry(key)
                            .or_default()
                            .members
                            .insert(id);
                        dirty.insert(key);
                    }
                    occupant.note_denominator_change(state, &mut denominators);
                    continue;
                }
                (Some(unit), Some(old)) if old.region.faction == unit.faction() => (unit, old),
                _ => return false,
            };
            if unit.position() == old.coordinate {
                continue;
            }
            let Some(&macro_id) = self.membership.get(&unit.position()) else {
                return false;
            };
            let next = Occupant {
                coordinate: unit.position(),
                region: MacroKey {
                    macro_id,
                    ..old.region
                },
                ..*old
            };
            for (from, to) in old.partitions().zip(next.partitions()) {
                if from != to {
                    if let Some(rows) = self.index.partitions.get_mut(&from) {
                        rows.members.remove(&id);
                    }
                    self.index
                        .partitions
                        .entry(to)
                        .or_default()
                        .members
                        .insert(id);
                    dirty.insert(from);
                }
                dirty.insert(to);
            }
            *old = next;
        }
        // A split formation can also publish fractions away from the station.
        // Visit each affected command once, independent of camera or batch size.
        for formation in denominators {
            for id in state.player_order_units(formation) {
                if let Some(member) = self.index.occupants.get(&id) {
                    dirty.extend(member.partitions());
                }
            }
        }
        // The first stable member of a presence may move into a partition
        // that sorts before its old one. Retract all old rows before publishing.
        for &key in &dirty {
            self.retract_partition(key);
        }
        for key in dirty {
            self.rebuild_partition(state, key);
        }
        true
    }

    fn retract_partition(&mut self, partition: Partition) {
        let Some(rows) = self.index.partitions.get_mut(&partition) else {
            return;
        };
        for key in rows.published.drain(..) {
            let removed = if key.tier == ZoomTier::Regiment {
                self.local_formations.remove(&key)
            } else {
                self.index.higher.remove(&key)
            };
            if let Some(presence) = removed {
                let at = (key.tier, presence.anchor);
                if let Some(keys) = self.anchors.get_mut(&at) {
                    keys.remove(&key);
                    if keys.is_empty() {
                        self.anchors.remove(&at);
                    }
                }
            }
        }
    }

    fn rebuild_partition(&mut self, state: &GameState, partition: Partition) {
        let Some(mut rows) = self.index.partitions.remove(&partition) else {
            return;
        };
        if rows.members.is_empty() {
            if let Partition::Region(region) = partition {
                self.summaries.remove(&region);
            }
            return;
        }
        match partition {
            Partition::Regiment(faction, formation) => {
                let mut cells = BTreeMap::<_, Vec<_>>::new();
                for &id in &rows.members {
                    if let Some(unit) = self.index.occupants.get(&id) {
                        cells.entry(unit.coordinate).or_default().push(id);
                    }
                }
                for group in bounded_local_presences(&cells) {
                    if let Some(key) =
                        self.publish_presence(state, ZoomTier::Regiment, faction, formation, group)
                    {
                        rows.published.push(key);
                    }
                }
            }
            Partition::Region(region) => {
                self.publish_region(state, region, &mut rows);
            }
        }
        self.index.partitions.insert(partition, rows);
    }

    fn publish_region(&mut self, state: &GameState, region: MacroKey, rows: &mut PartitionRows) {
        let mut summary = MacroSummary::default();
        let mut groups =
            BTreeMap::<(ZoomTier, Option<FormationId>), BTreeMap<MicroHexCoord, Vec<UnitId>>>::new(
            );
        for &id in &rows.members {
            let Some(unit) = self.index.occupants.get(&id) else {
                continue;
            };
            summary.units.push(id);
            let Some(bn) = unit.battalion else {
                summary.headquarters += 1;
                continue;
            };
            summary.battalions += 1;
            *summary.profile_counts.entry(bn.profile).or_default() += 1;
            summary.combat_units.push(id);
            for owner in [
                (ZoomTier::Division, bn.division),
                (ZoomTier::Corps, bn.corps),
            ] {
                groups
                    .entry(owner)
                    .or_default()
                    .entry(unit.coordinate)
                    .or_default()
                    .push(id);
            }
        }
        for ((tier, formation), cells) in groups {
            let Some(key) = self.publish_presence(state, tier, region.faction, formation, cells)
            else {
                continue;
            };
            rows.published.push(key);
            if tier != ZoomTier::Division {
                continue;
            }
            let Some(local) = self.local_presence(&key) else {
                continue;
            };
            if let Some(command) =
                formation.and_then(|id| strategic_command(state, id, region.faction))
            {
                summary
                    .commands
                    .entry(command.id())
                    .or_insert_with(|| RegionalCommand {
                        label: command.technical_label().to_owned(),
                        kind: command.kind(),
                        battalions: 0,
                        total_battalions: self
                            .index
                            .totals
                            .get(&(region.faction, command.id()))
                            .copied()
                            .unwrap_or_default(),
                    })
                    .battalions += local.units.len();
            }
            summary.formations.push(FormationPresence {
                formation,
                label: local.label.clone(),
                local_battalions: local.units.len(),
                total_battalions: local.total_battalions,
                units: local.units.clone(),
            });
        }
        self.summaries.insert(region, summary);
    }

    fn publish_presence(
        &mut self,
        state: &GameState,
        tier: ZoomTier,
        faction: FactionId,
        formation: Option<FormationId>,
        cells: BTreeMap<MicroHexCoord, Vec<UnitId>>,
    ) -> Option<LocalFormationKey> {
        let anchor = occupied_anchor(&cells)?;
        let mut units = cells.into_values().flatten().collect::<Vec<_>>();
        units.sort_unstable();
        let key = LocalFormationKey {
            tier,
            faction,
            formation,
            component: *units.first()?,
        };
        let mut profile_counts = BTreeMap::new();
        for id in &units {
            let profile = self.index.occupants.get(id)?.battalion?.profile;
            *profile_counts.entry(profile).or_default() += 1;
        }
        let record = formation.and_then(|id| state.oob().formation(id));
        let point = micro_hex_center_xz(anchor);
        let height = elevation_to_world_height(state.map().get(anchor)?.elevation());
        let presence = LocalFormationPresence {
            units,
            label: record
                .map_or("Unassigned battalions", |r| r.technical_label())
                .to_owned(),
            anchor,
            world_anchor: Vec3::new(point.x, height, point.y),
            total_battalions: formation
                .and_then(|id| self.index.totals.get(&(faction, id)).copied()),
            echelon: record.map(|r| crate::military::symbol(r.kind())),
            profile_counts,
        };
        self.anchors.entry((tier, anchor)).or_default().insert(key);
        if tier == ZoomTier::Regiment {
            self.local_formations.insert(key, presence);
        } else {
            self.index.higher.insert(key, presence);
        }
        Some(key)
    }

    fn rebuild_geometry(&mut self, state: &GameState, imported: Option<&ImportedMap>) {
        self.membership.clear();
        self.geometry.clear();
        let extent = Vec2::new(HEX_SIDE, HEX_SIDE * SQRT_3 * 0.5);
        for tile in state.map().iter() {
            let coord = tile.coordinate();
            let macro_id = if let Some(imported) = imported {
                let Some(cell) = imported.cells.get(&coord) else {
                    continue;
                };
                MacroId::Imported(cell.macro_id)
            } else {
                let parent = coord.macro_parent();
                MacroId::Synthetic {
                    q: parent.q(),
                    r: parent.r(),
                }
            };
            self.membership.insert(coord, macro_id);
            let point = micro_hex_center_xz(coord);
            let height = elevation_to_world_height(tile.elevation());
            let geometry = self.geometry.entry(macro_id).or_insert(MacroGeometry {
                center: Vec3::ZERO,
                minimum: point - extent,
                maximum: point + extent,
                member_count: 0,
            });
            geometry.center.x += point.x;
            geometry.center.z += point.y;
            geometry.center.y = geometry.center.y.max(height);
            geometry.minimum = geometry.minimum.min(point - extent);
            geometry.maximum = geometry.maximum.max(point + extent);
            geometry.member_count += 1;
        }
        for geometry in self.geometry.values_mut() {
            let count = geometry.member_count as f32;
            geometry.center.x /= count;
            geometry.center.z /= count;
            geometry.center.y += 0.8;
        }
    }
}

pub(crate) fn update_macro_cache(
    simulation: Res<SimulationResource>,
    imported: Res<ImportedTerrain>,
    visibility: Res<CombatVisibilityPolicy>,
    mut cache: ResMut<MacroUnitCache>,
    changes: Option<Res<crate::simulation::PresentationInvalidations>>,
) {
    if imported.is_changed() {
        cache.map_key = None;
    }
    cache.refresh_changed(
        simulation.state(),
        imported.0.as_ref(),
        *visibility,
        changes.as_deref().map(|changes| changes.changed_units()),
    );
}

/// Resolve only the already grouped local row, at the same tick as its
/// effective roster. Independent lower commands stay in the regional total.
fn strategic_command(
    state: &GameState,
    formation: FormationId,
    faction: FactionId,
) -> Option<&ech_sim::FormationRecord> {
    let oob = state.oob();
    let mut current = oob.formation(formation)?;
    let mut corps = None;
    for _ in 0..oob.formations().len() {
        if !current.is_active() || current.faction() != faction {
            break;
        }
        match current.kind() {
            FormationKind::Army => return Some(current),
            FormationKind::ArmyCorps => corps = Some(current),
            _ => {}
        }
        let Some(parent) = oob.effective_parent(current.id(), state.clock().elapsed()) else {
            break;
        };
        current = parent;
    }
    corps
}

/// Assigns each battalion to exactly one display group. Effective Division
/// ownership takes precedence; independent lower formations retain their group.
fn formation_group(state: &GameState, unit: UnitId) -> Option<FormationId> {
    let oob = state.oob();
    let leaf = oob.battalion_formation_for_unit(unit)?;
    let mut cursor = leaf;
    let mut fallback = leaf.id();
    let mut lower_group = None;
    for _ in 0..oob.formations().len() {
        if !cursor.is_active() {
            return None;
        }
        match cursor.kind() {
            FormationKind::Division => return Some(cursor.id()),
            FormationKind::Brigade | FormationKind::Regiment | FormationKind::AdHocGroup => {
                lower_group = Some(cursor.id());
            }
            _ if cursor.capabilities().can_execute_operations() => fallback = cursor.id(),
            _ => {}
        }
        let Some(parent) = oob.effective_parent(cursor.id(), state.clock().elapsed()) else {
            break;
        };
        cursor = parent;
    }
    lower_group.or(Some(fallback))
}

/// The nearest effective Regiment, Brigade or ad hoc owner supplies the middle
/// level. A directly attached Battalion falls back to its actual effective owner.
/// Administrative ancestry and fixed batches never participate.
fn local_formation_group(state: &GameState, unit: UnitId) -> Option<FormationId> {
    let oob = state.oob();
    let leaf = oob.battalion_formation_for_unit(unit)?;
    let mut cursor = leaf;
    let mut fallback = leaf.id();
    for _ in 0..oob.formations().len() {
        if !cursor.is_active() {
            return None;
        }
        if matches!(
            cursor.kind(),
            FormationKind::Regiment | FormationKind::Brigade | FormationKind::AdHocGroup
        ) {
            return Some(cursor.id());
        }
        if cursor.kind() != FormationKind::BattalionFormation
            && cursor.capabilities().can_execute_operations()
        {
            fallback = cursor.id();
            break;
        }
        let Some(parent) = oob.effective_parent(cursor.id(), state.clock().elapsed()) else {
            break;
        };
        cursor = parent;
    }
    Some(fallback)
}

/// Select an occupied cell closest to the integer world centroid. Choosing an
/// actual member avoids a misleading marker in an empty gap or at a distant HQ.
fn occupied_anchor(cells: &BTreeMap<MicroHexCoord, Vec<UnitId>>) -> Option<MicroHexCoord> {
    let count = cells.len() as i128;
    let sum_q = cells.keys().map(|c| i128::from(c.q())).sum::<i128>();
    let sum_r = cells.keys().map(|c| i128::from(c.r())).sum::<i128>();
    cells.keys().copied().min_by_key(|c| {
        let q = i128::from(c.q()) * count - sum_q;
        let r = i128::from(c.r()) * count - sum_r;
        (q * q + q * r + r * r, *c)
    })
}

/// A local presence fits within radius two of one occupied seed, so its maximum
/// diameter is four microhexes. Empty neighbouring cells do not split a nearby
/// regiment, while a chain cannot pull a distant wing into the same marker.
/// Prefer the seed covering most remaining actual members, then coordinate order.
/// Membership and all tie-breaks use world facts; camera state is absent.
fn bounded_local_presences(
    cells: &BTreeMap<MicroHexCoord, Vec<UnitId>>,
) -> Vec<BTreeMap<MicroHexCoord, Vec<UnitId>>> {
    // The compact path avoids maintaining two indexes for ordinary small rosters.
    if cells.len() <= 32 {
        return small_local_presences(cells);
    }
    use std::cmp::Reverse;
    let mut scores: BTreeMap<_, usize> = cells
        .keys()
        .map(|&seed| {
            let score = radius_two(seed)
                .filter_map(|coord| cells.get(&coord))
                .map(Vec::len)
                .sum();
            (seed, score)
        })
        .collect();
    // Largest member count first, then ascending coordinate, exactly as before.
    let mut candidates: BTreeSet<_> = scores
        .iter()
        .map(|(&seed, &score)| (Reverse(score), seed))
        .collect();
    let mut result = Vec::new();
    while let Some((_, seed)) = candidates.pop_first() {
        let mut component = BTreeMap::new();
        for coordinate in radius_two(seed) {
            if let Some(score) = scores.remove(&coordinate) {
                candidates.remove(&(Reverse(score), coordinate));
                if let Some(ids) = cells.get(&coordinate) {
                    component.insert(coordinate, ids.clone());
                }
            }
        }
        // Removed coordinates affect only the surviving seeds within their own
        // radius-two disks. Each occupied cell leaves the indexes once.
        for (&coordinate, ids) in &component {
            for neighbour in radius_two(coordinate) {
                if let Some(score) = scores.get_mut(&neighbour) {
                    candidates.remove(&(Reverse(*score), neighbour));
                    *score -= ids.len();
                    candidates.insert((Reverse(*score), neighbour));
                }
            }
        }
        result.push(component);
    }
    result
}

/// Exactly the representable portion of a radius-two axial disk. The partial
/// disk at an integer coordinate boundary still includes any valid present cells.
fn radius_two(seed: MicroHexCoord) -> impl Iterator<Item = MicroHexCoord> {
    (-2i32..=2).flat_map(move |q| {
        ((-2).max(-q - 2)..=2.min(2 - q)).filter_map(move |r| {
            Some(MicroHexCoord::new(
                seed.q().checked_add(q)?,
                seed.r().checked_add(r)?,
            ))
        })
    })
}

fn small_local_presences(
    cells: &BTreeMap<MicroHexCoord, Vec<UnitId>>,
) -> Vec<BTreeMap<MicroHexCoord, Vec<UnitId>>> {
    let mut remaining = cells.keys().copied().collect::<BTreeSet<_>>();
    let mut result = Vec::new();
    while !remaining.is_empty() {
        let seed = remaining.iter().copied().min_by_key(|seed| {
            let members = remaining
                .iter()
                .filter(|c| seed.distance_to(**c) <= 2)
                .filter_map(|c| cells.get(c))
                .map(Vec::len)
                .sum::<usize>();
            (std::cmp::Reverse(members), *seed)
        });
        let Some(seed) = seed else {
            break;
        };
        let coordinates = remaining
            .iter()
            .copied()
            .filter(|c| seed.distance_to(*c) <= 2)
            .collect::<Vec<_>>();
        let mut component = BTreeMap::new();
        for coord in coordinates {
            remaining.remove(&coord);
            if let Some(ids) = cells.get(&coord) {
                component.insert(coord, ids.clone());
            }
        }
        result.push(component);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::imported_map::ImportedCell;
    use ech_sim::{GameCommand, OperationalAssignment, SimTick};

    fn fixture() -> (GameState, ImportedMap) {
        let state = SimulationResource::provisional().state().clone();
        let mut cells = BTreeMap::new();
        let mut macros = BTreeMap::<u32, Vec<MicroHexCoord>>::new();
        for tile in state.map().iter() {
            let coord = tile.coordinate();
            let ids = state.occupants_at(coord);
            let macro_id = if ids.iter().any(|id| (1001..=1006).contains(&id.value())) {
                71
            } else if ids.iter().any(|id| (1007..=1009).contains(&id.value())) {
                93
            } else {
                888
            };
            cells.insert(
                coord,
                ImportedCell {
                    global_id: cells.len() as u32,
                    macro_id,
                    mean_m: 0,
                    min_m: 0,
                    max_m: 0,
                    relief_m: 0,
                    cover: [0; 8],
                    road: 0,
                    rail: 0,
                    river: 0,
                    flags: 0,
                    hybrid: None,
                },
            );
            macros.entry(macro_id).or_default().push(coord);
        }
        let imported = ImportedMap {
            map: state.map().clone(),
            cells,
            macros,
            macro_details: BTreeMap::new(),
            metadata: Default::default(),
            candidate_data: None,
            rivers: Default::default(),
            origin_row: 0,
            origin_col: 0,
        };
        (state, imported)
    }

    fn key(macro_id: u32, faction: FactionId) -> MacroKey {
        MacroKey {
            macro_id: MacroId::Imported(macro_id),
            faction,
        }
    }

    #[test]
    fn macro_battle_group_loans_reconcile_exact_physical_rosters_and_expiry() {
        use ech_sim::{
            BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, CommandResult,
        };

        let (mut state, imported) = fixture();
        let host = FormationId::new(112);
        let loans = [UnitId::new(1001), UnitId::new(1020)];
        let original = state.effective_operational_manoeuvre_battalion_ids(host);
        let physical = state.units().cloned().collect::<Vec<_>>();
        let request = BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Create {
                host,
                name: "Two-parent group".into(),
                loan_units: loans.to_vec(),
                duration_ticks: Some(2),
            },
        };
        let preview = state.preview_battle_group(&request).unwrap();
        let approved_handoffs = preview.required_handoffs.clone();
        let result = state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ApplyBattleGroup {
                    preview: Box::new(preview),
                    approved_handoffs,
                },
            )
            .unwrap();
        assert!(matches!(
            result,
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ));
        assert_eq!(state.units().cloned().collect::<Vec<_>>(), physical);
        let expected = original
            .iter()
            .chain(loans.iter())
            .copied()
            .collect::<BTreeSet<_>>();
        let mut cache = MacroUnitCache::default();
        let before_reads = state.clone();
        assert!(cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        let mut seen = BTreeSet::new();
        let mut hosted = BTreeSet::new();
        for summary in cache.summaries.values() {
            for id in &summary.units {
                assert!(seen.insert(*id), "physical UnitId counted twice");
            }
            assert_eq!(
                summary.battalions + summary.headquarters,
                summary.units.len()
            );
            for presence in &summary.formations {
                if presence.formation == Some(host) {
                    assert_eq!(presence.total_battalions, Some(expected.len()));
                    assert_eq!(presence.local_battalions, presence.units.len());
                    hosted.extend(presence.units.iter().copied());
                }
            }
        }
        assert_eq!(hosted, expected);
        assert_eq!(seen.len(), physical.len());
        for _ in 0..100 {
            assert!(!cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        }
        assert_eq!(
            state, before_reads,
            "overview reads may not execute or debit supply"
        );
        state.advance_ticks(2);
        assert!(cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        assert_eq!(
            state.effective_operational_manoeuvre_battalion_ids(host),
            original
        );
        assert_eq!(state.battle_groups().count(), 0);
    }

    #[test]
    fn macro_force_totals_partition_every_physical_occupant_and_reconcile_with_formations() {
        let (state, imported) = fixture();
        let before = state.clone();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let mut seen = std::collections::BTreeSet::new();
        for (key, summary) in &cache.summaries {
            assert_eq!(summary.battalions, summary.combat_units.len());
            assert_eq!(
                summary.units.len(),
                summary.battalions + summary.headquarters
            );
            assert_eq!(
                summary.battalions,
                summary
                    .formations
                    .iter()
                    .map(|presence| presence.local_battalions)
                    .sum::<usize>()
            );
            let formation_members = summary
                .formations
                .iter()
                .flat_map(|presence| presence.units.iter().copied())
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(
                formation_members,
                summary.combat_units.iter().copied().collect()
            );
            for id in &summary.units {
                assert!(
                    seen.insert(*id),
                    "a travelling occupant must appear only once"
                );
                let unit = state.unit(*id).unwrap();
                assert_eq!(unit.faction(), key.faction);
                assert_eq!(
                    summary.combat_units.contains(id),
                    unit.role() == UnitRole::Battalion
                );
            }
        }
        let actual = state
            .units()
            .filter(|unit| {
                unit.is_on_map() && state.occupants_at(unit.position()).contains(&unit.id())
            })
            .map(|unit| unit.id())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(seen, actual);
        assert_eq!(state, before);
    }

    #[test]
    fn macro_strategic_totals_roll_up_effective_armies_or_corps_once_per_region() {
        for army in [false, true] {
            let (mut state, imported) = fixture();
            let mut cache = MacroUnitCache::default();
            let side = FactionId::SideA;
            cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
            let initial = cache.summaries[&key(71, side)].clone();
            assert!(initial.commands.is_empty());
            let command = if army {
                let result = state.apply_command(&GameCommand::FormArmy {
                    issuing_faction: side,
                    subordinate_formations: [110, 130, 140, 112, 115]
                        .map(FormationId::new)
                        .to_vec(),
                });
                let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
                    army,
                    ..
                }) = result
                else {
                    panic!("fixture Army creation failed {result:?}");
                };
                army
            } else {
                crate::simulation::create_test_corps(&mut state, side)
            };
            let before = state.clone();
            assert!(cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
            let expected_kind = if army {
                FormationKind::Army
            } else {
                FormationKind::ArmyCorps
            };
            for (region, count) in [(71, 6), (93, 3)] {
                let summary = &cache.summaries[&key(region, side)];
                assert_eq!(summary.commands.len(), 1);
                assert_eq!(summary.commands[&command].kind, expected_kind);
                assert_eq!(summary.commands[&command].battalions, count);
                assert_eq!(summary.battalions, count);
                let content = crate::macro_overview_ui::total_content(key(region, side), summary);
                assert_eq!(content.supplement, if army { "Army 1" } else { "Corps 1" });
            }
            assert_eq!(
                cache.summaries[&key(71, side)].formations,
                initial.formations
            );
            assert!(
                cache.summaries[&key(888, FactionId::SideB)]
                    .commands
                    .is_empty()
            );
            assert!(!cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
            assert_eq!(state, before);
        }
    }

    #[test]
    fn macro_hierarchy_partitions_real_occupants_by_tier_and_command() {
        let (mut state, imported) = fixture();
        let side = FactionId::SideA;
        let corps = crate::simulation::create_test_corps(&mut state, side);
        let mut cache = MacroUnitCache::default();
        let before = state.clone();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let battalions = state
            .units()
            .filter(|u| u.is_on_map() && u.role() == UnitRole::Battalion)
            .map(|u| u.id())
            .collect::<BTreeSet<_>>();
        for tier in [ZoomTier::Regiment, ZoomTier::Division, ZoomTier::Corps] {
            let mut seen = BTreeSet::new();
            for (&(level, anchor), keys) in &cache.anchors {
                if level != tier {
                    continue;
                }
                for key in keys {
                    let presence = cache.local_presence(key).unwrap();
                    assert_eq!(presence.anchor, anchor);
                    assert!(
                        presence
                            .units
                            .iter()
                            .any(|id| state.unit(*id).unwrap().position() == anchor)
                    );
                    for &id in &presence.units {
                        assert!(seen.insert(id), "duplicate {tier:?} member");
                        let unit = state.unit(id).unwrap();
                        assert_eq!(unit.faction(), key.faction);
                        if tier != ZoomTier::Regiment {
                            assert_eq!(
                                cache.membership[&unit.position()],
                                cache.membership[&anchor]
                            );
                        }
                        if (1001..=1009).contains(&id.value()) && tier != ZoomTier::Regiment {
                            let expected = if tier == ZoomTier::Division {
                                FormationId::new(110)
                            } else {
                                corps
                            };
                            assert_eq!(key.formation, Some(expected));
                            assert_eq!(
                                presence.total_battalions,
                                Some(
                                    state
                                        .effective_operational_manoeuvre_battalion_ids(expected)
                                        .len()
                                )
                            );
                        }
                    }
                }
            }
            assert_eq!(seen, battalions);
        }
        assert_eq!(
            cache.summaries[&key(71, side)].commands[&corps].total_battalions,
            state
                .effective_operational_manoeuvre_battalion_ids(corps)
                .len()
        );
        assert_eq!(state, before);
    }

    #[test]
    fn macro_force_totals_retain_hq_only_areas_and_never_make_hqs_combat_members() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let mut state = GameState::new(map);
        let position = MicroHexCoord::new(-2, -3);
        state
            .insert_unit(ech_sim::Unit::new_with_role(
                UnitId::new(7),
                FactionId::SideB,
                "Physical HQ",
                position,
                ech_sim::MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, None, CombatVisibilityPolicy::default());
        let summary = cache.summaries.values().next().unwrap();
        assert_eq!((summary.battalions, summary.headquarters), (0, 1));
        assert_eq!(summary.units, vec![UnitId::new(7)]);
        assert!(summary.combat_units.is_empty());
        assert!(summary.formations.is_empty());
    }

    fn presence(cache: &MacroUnitCache, macro_id: u32, formation: u32) -> &FormationPresence {
        cache.summaries[&key(macro_id, FactionId::SideA)]
            .formations
            .iter()
            .find(|group| group.formation == Some(FormationId::new(formation)))
            .expect("fixture formation is present")
    }

    #[test]
    fn split_division_is_six_of_nine_and_three_of_nine_without_hqs_or_ancestor_duplicates() {
        let (state, imported) = fixture();
        let before = state.clone();
        let mut cache = MacroUnitCache::default();
        assert!(cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        assert_eq!(
            (
                presence(&cache, 71, 110).local_battalions,
                presence(&cache, 71, 110).total_battalions
            ),
            (6, Some(9))
        );
        assert_eq!(
            (
                presence(&cache, 93, 110).local_battalions,
                presence(&cache, 93, 110).total_battalions
            ),
            (3, Some(9))
        );
        assert_eq!(
            cache.summaries[&key(71, FactionId::SideA)].formations.len(),
            1
        );
        let total = cache
            .summaries
            .values()
            .map(|summary| summary.battalions)
            .sum::<usize>();
        assert_eq!(
            total,
            state
                .units()
                .filter(|unit| unit.role() == UnitRole::Battalion)
                .count()
        );
        assert_eq!(
            cache
                .summaries
                .values()
                .map(|summary| summary.headquarters)
                .sum::<usize>(),
            state
                .units()
                .filter(|unit| unit.role() == UnitRole::Headquarters)
                .count()
        );
        assert_eq!(state, before);
    }

    #[test]
    fn independent_formations_and_opposing_sides_remain_separate() {
        let (state, imported) = fixture();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let independent = state
            .oob()
            .battalion_formation_for_unit(UnitId::new(1010))
            .unwrap();
        let group = state
            .oob()
            .effective_parent(independent.id(), state.clock().elapsed())
            .unwrap()
            .id();
        assert_eq!(
            presence(&cache, 888, group.value()).total_battalions,
            Some(3)
        );
        assert!(cache.summaries.contains_key(&key(888, FactionId::SideA)));
        assert!(cache.summaries.contains_key(&key(888, FactionId::SideB)));
        assert!(
            cache.summaries[&key(888, FactionId::SideA)]
                .units
                .iter()
                .all(|id| state.unit(*id).unwrap().faction() == FactionId::SideA)
        );
        cache.refresh(
            &state,
            Some(&imported),
            CombatVisibilityPolicy::for_factions(true, false),
        );
        assert!(
            cache
                .summaries
                .keys()
                .all(|key| key.faction == FactionId::SideA)
        );
        assert_eq!(presence(&cache, 71, 110).total_battalions, Some(9));
    }

    #[test]
    fn ad_hoc_effective_parent_has_its_own_local_presence_without_a_fictional_division_or_hq() {
        let (mut state, imported) = fixture();
        let group = FormationId::new(90000);
        let regiment = state
            .oob()
            .effective_parent(
                state
                    .oob()
                    .battalion_formation_for_unit(UnitId::new(1010))
                    .unwrap()
                    .id(),
                state.clock().elapsed(),
            )
            .unwrap()
            .id();
        let hqs = state
            .units()
            .filter(|unit| unit.role() == UnitRole::Headquarters)
            .count();
        let mut definition = state.oob().definition().clone();
        definition.formations.push(
            ech_sim::FormationRecord::new(
                group,
                FormationKind::AdHocGroup,
                FactionId::SideA,
                "Test independent task force",
                None,
                99,
                None,
                None,
                true,
            )
            .with_capabilities(ech_sim::FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
            .with_command_host(FormationId::new(110)),
        );
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 90000,
                assignee: regiment,
                operational_parent: group,
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 90000,
            });
        state.install_order_of_battle(definition).unwrap();
        let before = state.clone();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let presence = presence(&cache, 888, group.value());
        assert_eq!(presence.local_battalions, 3);
        assert_eq!(presence.total_battalions, Some(3));
        assert_eq!(
            presence.units,
            vec![UnitId::new(1010), UnitId::new(1011), UnitId::new(1012)]
        );
        assert_eq!(
            cache
                .summaries
                .values()
                .map(|summary| summary.headquarters)
                .sum::<usize>(),
            hqs
        );
        assert_eq!(state, before);
    }

    #[test]
    fn current_effective_reassignment_and_expiry_rebuild_denominators() {
        let (mut state, imported) = fixture();
        let leaf = state
            .oob()
            .battalion_formation_for_unit(UnitId::new(1001))
            .unwrap();
        let regiment = state
            .oob()
            .effective_parent(leaf.id(), state.clock().elapsed())
            .unwrap()
            .id();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let mut definition = state.oob().definition().clone();
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 999,
                assignee: regiment,
                operational_parent: FormationId::new(130),
                effective_tick: SimTick::new(1),
                expiry_tick: Some(SimTick::new(2)),
                sequence: 999,
            });
        state.install_order_of_battle(definition).unwrap();
        state.advance_ticks(1);
        assert!(cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        assert_eq!(presence(&cache, 71, 110).total_battalions, Some(6));
        assert_eq!(presence(&cache, 71, 130).local_battalions, 3);
        assert_eq!(presence(&cache, 71, 130).total_battalions, Some(12));
        state.advance_ticks(2);
        assert!(cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        assert_eq!(presence(&cache, 71, 110).total_battalions, Some(9));
    }

    #[test]
    fn reserve_designation_preserves_presence_and_idle_refresh_does_no_rebuild() {
        let (mut state, imported) = fixture();
        let regiment = FormationId::new(112);
        let mut definition = state.oob().definition().clone();
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 999,
                assignee: regiment,
                operational_parent: FormationId::new(110),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 999,
            });
        state.install_order_of_battle(definition).unwrap();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let counts = cache.summaries.clone();
        let revision = cache.generation;
        let result = state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner: FormationId::new(110),
            formation: regiment,
            designated: true,
        });
        assert!(
            matches!(
                result,
                ech_sim::CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(
                    _
                ))
            ),
            "{result:?}"
        );
        assert!(state.reserve_formation(regiment).is_some());
        assert_eq!(presence(&cache, 888, 110).local_battalions, 3);
        assert_eq!(presence(&cache, 888, 110).total_battalions, Some(12));
        assert!(!cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        assert_eq!(cache.summaries, counts);
        assert_eq!(cache.generation, revision);
        let before = state.clone();
        for _ in 0..20 {
            assert!(!cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
        }
        assert_eq!(state, before);
    }

    #[test]
    fn removed_member_is_not_counted_in_any_macro_or_denominator() {
        let (state, imported) = fixture();
        let removed = UnitId::new(1001);
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let mut remaining = GameState::new(state.map().clone());
        for unit in state.units().filter(|unit| unit.id() != removed) {
            remaining.insert_unit(unit.clone()).unwrap();
        }
        let mut definition = state.oob().definition().clone();
        definition
            .formations
            .retain(|formation| formation.unit() != Some(removed));
        remaining.install_order_of_battle(definition).unwrap();
        assert!(cache.refresh(
            &remaining,
            Some(&imported),
            CombatVisibilityPolicy::default()
        ));
        assert_eq!(presence(&cache, 71, 110).local_battalions, 5);
        assert_eq!(presence(&cache, 71, 110).total_battalions, Some(8));
        assert!(
            cache
                .summaries
                .values()
                .all(|summary| !summary.units.contains(&removed))
        );
    }

    #[test]
    fn clipped_macro_geometry_uses_exact_stored_negative_coordinate_members() {
        let (state, imported) = fixture();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        let geometry = &cache.geometry[&MacroId::Imported(71)];
        assert_eq!(geometry.member_count, 6);
        assert!(imported.macros[&71].iter().all(|coord| coord.q() < 0));
        let average = imported.macros[&71]
            .iter()
            .map(|coord| micro_hex_center_xz(*coord))
            .sum::<Vec2>()
            / 6.0;
        assert!(Vec2::new(geometry.center.x, geometry.center.z).distance(average) < 0.0001);
        assert!(
            cache
                .membership
                .values()
                .all(|id| matches!(id, MacroId::Imported(_)))
        );
        assert_eq!(
            cache
                .geometry
                .values()
                .map(|geometry| geometry.member_count)
                .sum::<usize>(),
            state.map().len()
        );
    }

    #[test]
    fn macro_rail_boarding_and_return_reconcile_with_all_zoom_tiers() {
        let (mut state, imported) = fixture();
        state.install_free_play_railway().unwrap();
        let id = UnitId::new(1001);
        let mut cache = MacroUnitCache::default();
        let visibility = CombatVisibilityPolicy::default();
        cache.refresh(&state, Some(&imported), visibility);
        let command = GameCommand::RailRedeploy {
            unit_ids: vec![id],
            target: MicroHexCoord::new(-4, 8),
        };
        let result = state.apply_command(&command);
        assert!(state.rail_transport(id).is_some(), "{result:?}");
        let mut previous = true;
        let mut transitions = 0;
        for _ in 0..160 {
            let tick = state.advance_one_tick_detailed();
            let ids = tick
                .changed_units()
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();
            let visits = cache.source_visits;
            cache.refresh_changed(&state, Some(&imported), visibility, Some(&ids));
            let present = state.unit(id).unwrap().is_on_map();
            if previous == present {
                continue;
            }
            transitions += 1;
            previous = present;
            assert!(ids.contains(&id));
            eprintln!(
                "Rail presence={present} source visits={} touched={}",
                cache.source_visits - visits,
                ids.len()
            );
            assert_eq!(cache.source_visits - visits, ids.len() as u64);
            let mut fresh = MacroUnitCache::default();
            fresh.refresh(&state, Some(&imported), visibility);
            assert_eq!(cache.index.totals, fresh.index.totals);
            assert_eq!(cache.index.higher, fresh.index.higher);
            assert_eq!(cache.anchors, fresh.anchors);
            assert_eq!(cache.summaries, fresh.summaries);
            assert_eq!(cache.local_formations, fresh.local_formations);
            if transitions == 2 {
                break;
            }
        }
        assert_eq!(transitions, 2);
    }

    #[test]
    fn authoritative_movement_refreshes_local_presence_without_changing_the_denominator() {
        let (mut state, imported) = fixture();
        let unit = UnitId::new(1001);
        let start = state.unit(unit).unwrap().position();
        let destination = start
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|coord| {
                state
                    .map()
                    .get(*coord)
                    .is_some_and(|tile| tile.is_traversable())
                    && state.occupants_at(*coord).is_empty()
                    && imported
                        .cells
                        .get(coord)
                        .is_some_and(|cell| cell.macro_id == 888)
            })
            .expect("fixture has an empty adjacent member of another macro");
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: unit,
            destination,
        });
        for _ in 0..1000 {
            if state.unit(unit).unwrap().position() == destination {
                break;
            }
            state.advance_ticks(1);
        }
        assert_eq!(state.unit(unit).unwrap().position(), destination);
        let before = state.clone();
        let visits = cache.source_visits;
        assert!(cache.refresh_changed(
            &state,
            Some(&imported),
            CombatVisibilityPolicy::default(),
            Some(&BTreeSet::from([unit]))
        ));
        assert_eq!(cache.source_visits - visits, 1);
        let mut fresh = MacroUnitCache::default();
        fresh.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        assert_eq!(cache.summaries, fresh.summaries);
        assert_eq!(cache.local_formations, fresh.local_formations);
        assert_eq!(cache.index.higher, fresh.index.higher);
        assert_eq!(cache.anchors, fresh.anchors);
        assert_eq!(presence(&cache, 71, 110).local_battalions, 5);
        assert_eq!(presence(&cache, 888, 110).local_battalions, 1);
        assert_eq!(presence(&cache, 888, 110).total_battalions, Some(9));
        assert_eq!(state, before);
    }

    #[test]
    fn current_v2_asset_uses_217_member_and_clipped_stored_macros() {
        let imported = ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .expect("checked-in Northern Italy V2 asset must load");
        let state = ech_sim::build_northern_italy_scenario(imported.map.clone()).unwrap();
        let before = state.clone();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        assert!(
            cache
                .geometry
                .values()
                .any(|geometry| geometry.member_count == 217)
        );
        assert!(
            cache
                .geometry
                .values()
                .any(|geometry| geometry.member_count < 217)
        );
        assert_eq!(cache.geometry.len(), imported.macros.len());
        for (&macro_id, members) in &imported.macros {
            assert_eq!(
                cache.geometry[&MacroId::Imported(macro_id)].member_count,
                members.len()
            );
            for coord in members {
                assert_eq!(
                    cache.membership.get(coord),
                    Some(&MacroId::Imported(macro_id))
                );
            }
        }
        for (key, summary) in &cache.summaries {
            for unit in &summary.units {
                let unit = state.unit(*unit).unwrap();
                assert_eq!(key.faction, unit.faction());
                assert_eq!(
                    key.macro_id,
                    MacroId::Imported(imported.cells[&unit.position()].macro_id)
                );
                assert!(state.occupants_at(unit.position()).contains(&unit.id()));
            }
        }
        assert_eq!(state, before);
    }
    #[test]
    fn formation_overview_shared_hex_and_split_regiment_have_exact_local_members() {
        let (original, _) = fixture();
        let first = original.unit(UnitId::new(1001)).unwrap().position();
        let distant = original
            .map()
            .iter()
            .map(|t| t.coordinate())
            .find(|c| original.occupants_at(*c).is_empty() && c.distance_to(first) > 5)
            .unwrap();
        let mut state = GameState::new(original.map().clone());
        for unit in original.units() {
            let position = match unit.id().value() {
                1002 => first,
                1003 => distant,
                _ => unit.position(),
            };
            state
                .insert_unit(ech_sim::Unit::new_with_role(
                    unit.id(),
                    unit.faction(),
                    unit.technical_label(),
                    position,
                    unit.movement_profile(),
                    unit.role(),
                ))
                .unwrap();
        }
        state
            .install_order_of_battle(original.oob().definition().clone())
            .unwrap();
        let formation = local_formation_group(&state, UnitId::new(1001)).unwrap();
        let before = state.clone();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, None, CombatVisibilityPolicy::default());
        let pieces = cache
            .local_formations
            .iter()
            .filter(|(k, _)| k.formation == Some(formation))
            .collect::<Vec<_>>();
        assert_eq!(pieces.len(), 2);
        let nearby = pieces
            .iter()
            .find(|(_, p)| p.units.contains(&UnitId::new(1001)))
            .unwrap()
            .1;
        assert_eq!(nearby.units, vec![UnitId::new(1001), UnitId::new(1002)]);
        assert_eq!(nearby.anchor, first);
        assert_eq!(nearby.total_battalions, Some(3));
        let away = pieces
            .iter()
            .find(|(_, p)| p.units.contains(&UnitId::new(1003)))
            .unwrap()
            .1;
        assert_eq!(away.anchor, distant);
        assert_eq!(away.units, vec![UnitId::new(1003)]);
        assert_eq!(away.total_battalions, Some(3));
        let all = cache
            .local_formations
            .values()
            .flat_map(|p| p.units.iter().copied())
            .collect::<Vec<_>>();
        let expected = state
            .units()
            .filter(|u| u.role() == UnitRole::Battalion && u.is_on_map())
            .map(|u| u.id())
            .collect::<BTreeSet<_>>();
        assert_eq!(all.len(), expected.len());
        assert_eq!(all.into_iter().collect::<BTreeSet<_>>(), expected);
        for presence in cache.local_formations.values() {
            assert!(
                presence
                    .units
                    .iter()
                    .any(|id| state.unit(*id).unwrap().position() == presence.anchor)
            );
            assert_eq!(
                presence.profile_counts.values().sum::<usize>(),
                presence.units.len()
            );
        }
        let retained = cache.local_formations.clone();
        let visits = cache.source_visits;
        for _ in 0..60 {
            assert!(!cache.refresh(&state, None, CombatVisibilityPolicy::default()));
        }
        assert_eq!(
            cache.source_visits, visits,
            "camera/idle frames never rescan membership"
        );
        assert_eq!(cache.local_formations, retained);
        assert_eq!(state, before);
    }

    #[test]
    fn formation_overview_effective_battalion_attachment_and_expiry_change_real_roster() {
        let (mut state, _) = fixture();
        let id = UnitId::new(1001);
        let source = local_formation_group(&state, id).unwrap();
        let independent = local_formation_group(&state, UnitId::new(1010)).unwrap();
        assert_ne!(source, independent);
        let leaf = state.oob().battalion_formation_for_unit(id).unwrap().id();
        let mut definition = state.oob().definition().clone();
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 9876,
                assignee: leaf,
                operational_parent: independent,
                effective_tick: SimTick::new(1),
                expiry_tick: Some(SimTick::new(3)),
                sequence: 9876,
            });
        state.install_order_of_battle(definition).unwrap();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, None, CombatVisibilityPolicy::default());
        state.advance_ticks(1);
        assert!(cache.refresh(&state, None, CombatVisibilityPolicy::default()));
        assert_eq!(local_formation_group(&state, id), Some(independent));
        for (key, p) in &cache.local_formations {
            if key.formation == Some(source) {
                assert_eq!(p.total_battalions, Some(2));
                assert!(!p.units.contains(&id));
            }
            if key.formation == Some(independent) {
                assert_eq!(p.total_battalions, Some(4));
            }
        }
        let attached = cache
            .local_formations
            .iter()
            .find(|(_, p)| p.units.contains(&id))
            .unwrap();
        assert_eq!(attached.0.formation, Some(independent));
        state.advance_ticks(2);
        assert!(!cache.refresh(&state, None, CombatVisibilityPolicy::default()));
        assert_eq!(
            local_formation_group(&state, id),
            Some(independent),
            "expiry tick remains included"
        );
        state.advance_ticks(1);
        assert!(cache.refresh(&state, None, CombatVisibilityPolicy::default()));
        assert_eq!(local_formation_group(&state, id), Some(source));
        assert!(
            cache
                .local_formations
                .iter()
                .filter(|(k, _)| k.formation == Some(source))
                .all(|(_, p)| p.total_battalions == Some(3))
        );
        cache.refresh(
            &state,
            None,
            CombatVisibilityPolicy::for_factions(false, true),
        );
        assert!(
            cache
                .local_formations
                .keys()
                .all(|k| k.faction == FactionId::SideB)
        );
    }

    #[test]
    fn macro_profiles_reconcile_battalions_and_exclude_physical_hq_profiles() {
        let (state, imported) = fixture();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default());
        for summary in cache.summaries.values() {
            assert_eq!(
                summary.profile_counts.values().sum::<usize>(),
                summary.battalions
            );
            assert!(
                !summary
                    .profile_counts
                    .contains_key(&CombatProfileId::Headquarters)
            );
        }
        assert_eq!(
            profile_composition(&BTreeMap::from([(CombatProfileId::InfantryBattalion, 9)])),
            "INF9"
        );
    }

    #[test]
    fn formation_overview_occupied_anchor_handles_negative_coordinates_and_ties() {
        let a = MicroHexCoord::new(-8, -4);
        let b = MicroHexCoord::new(-7, -4);
        let cells = BTreeMap::from([(b, vec![UnitId::new(2)]), (a, vec![UnitId::new(1)])]);
        assert_eq!(occupied_anchor(&cells), Some(a));
        assert_eq!(occupied_anchor(&BTreeMap::new()), None);
    }
    #[test]
    fn formation_overview_direct_ad_hoc_attachment_keeps_effective_owner_without_new_hq() {
        let (mut state, _) = fixture();
        let id = UnitId::new(1001);
        let leaf = state.oob().battalion_formation_for_unit(id).unwrap().id();
        let group = FormationId::new(90001);
        let hqs = state
            .units()
            .filter(|u| u.role() == UnitRole::Headquarters)
            .map(|u| u.id())
            .collect::<BTreeSet<_>>();
        let mut definition = state.oob().definition().clone();
        definition.formations.push(
            ech_sim::FormationRecord::new(
                group,
                FormationKind::AdHocGroup,
                FactionId::SideA,
                "Attached local force",
                None,
                99,
                None,
                None,
                true,
            )
            .with_capabilities(ech_sim::FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
            .with_command_host(FormationId::new(110)),
        );
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 90001,
                assignee: leaf,
                operational_parent: group,
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 90001,
            });
        state.install_order_of_battle(definition).unwrap();
        let before = state.clone();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, None, CombatVisibilityPolicy::default());
        let (key, presence) = cache
            .local_formations
            .iter()
            .find(|(_, p)| p.units.contains(&id))
            .unwrap();
        assert_eq!(key.formation, Some(group));
        assert_eq!(presence.total_battalions, Some(1));
        assert_eq!(presence.units, vec![id]);
        assert_eq!(
            state
                .units()
                .filter(|u| u.role() == UnitRole::Headquarters)
                .map(|u| u.id())
                .collect::<BTreeSet<_>>(),
            hqs
        );
        assert_eq!(state, before);
    }
    // Reference preserves the former all-pairs scoring and stable coordinate tie-break.
    fn reference_local_presences(
        cells: &BTreeMap<MicroHexCoord, Vec<UnitId>>,
    ) -> Vec<BTreeMap<MicroHexCoord, Vec<UnitId>>> {
        let mut remaining = cells.clone();
        let mut components = Vec::new();
        while let Some(seed) = remaining.keys().copied().min_by_key(|seed| {
            let score: usize = remaining
                .iter()
                .filter(|(c, _)| seed.distance_to(**c) <= 2)
                .map(|(_, ids)| ids.len())
                .sum();
            (std::cmp::Reverse(score), *seed)
        }) {
            let coordinates: Vec<_> = remaining
                .keys()
                .copied()
                .filter(|c| seed.distance_to(*c) <= 2)
                .collect();
            let mut component = BTreeMap::new();
            for coord in coordinates {
                if let Some(ids) = remaining.remove(&coord) {
                    component.insert(coord, ids);
                }
            }
            components.push(component);
        }
        components
    }

    #[test]
    fn formation_overview_local_presence_matches_reference_tie_breaks_and_edges() {
        let mut random = 17u64;
        for case in 0..64 {
            let mut cells = BTreeMap::<_, Vec<_>>::new();
            for id in 1..=100 {
                random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
                let q = ((random >> 32) % 19) as i32 - 9;
                random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
                let r = ((random >> 32) % 19) as i32 - 9;
                let coordinate = match case % 4 {
                    1 => MicroHexCoord::new(i32::MAX - (q + 9), r),
                    2 => MicroHexCoord::new(q, i32::MIN + (r + 9)),
                    3 => MicroHexCoord::new(i32::MIN + (q + 9), i32::MAX - (r + 9)),
                    _ => MicroHexCoord::new(q, r),
                };
                cells.entry(coordinate).or_default().push(UnitId::new(id));
            }
            assert_eq!(
                bounded_local_presences(&cells),
                reference_local_presences(&cells)
            );
        }
    }

    #[test]
    fn formation_overview_nearby_gaps_merge_but_world_neighbourhoods_stay_bounded() {
        let cells = [-6, -4, -2, 0, 2]
            .into_iter()
            .enumerate()
            .map(|(i, q)| (MicroHexCoord::new(q, -2), vec![UnitId::new(i as u32 + 1)]))
            .collect::<BTreeMap<_, _>>();
        let groups = bounded_local_presences(&cells);
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups[0].values().flatten().copied().collect::<Vec<_>>(),
            vec![UnitId::new(1), UnitId::new(2), UnitId::new(3)]
        );
        assert_eq!(
            groups[1].values().flatten().copied().collect::<Vec<_>>(),
            vec![UnitId::new(4), UnitId::new(5)]
        );
        for group in &groups {
            assert!(
                group
                    .keys()
                    .any(|seed| group.keys().all(|c| seed.distance_to(*c) <= 2))
            );
            for a in group.keys() {
                for b in group.keys() {
                    assert!(a.distance_to(*b) <= 4);
                }
            }
        }
        let members = groups
            .iter()
            .flat_map(|g| g.values().flatten().copied())
            .collect::<Vec<_>>();
        assert_eq!(members.len(), 5);
        assert_eq!(
            members.into_iter().collect::<BTreeSet<_>>(),
            cells.values().flatten().copied().collect()
        );
        assert_eq!(bounded_local_presences(&cells), groups);
    }

    #[test]
    fn formation_overview_v2_world_neighbourhood_audit_reconciles_all_battalions() {
        let imported = ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .expect("checked-in Northern Italy V2 asset must load");
        let state = ech_sim::build_northern_italy_scenario(imported.map.clone()).unwrap();
        let before = state.clone();
        let mut old_groups =
            BTreeMap::<(FactionId, Option<FormationId>), BTreeSet<MicroHexCoord>>::new();
        let mut expected = BTreeSet::new();
        for unit in state
            .units()
            .filter(|u| u.role() == UnitRole::Battalion && u.is_on_map())
        {
            expected.insert(unit.id());
            old_groups
                .entry((unit.faction(), local_formation_group(&state, unit.id())))
                .or_default()
                .insert(unit.position());
        }
        let mut adjacent_count = 0;
        for mut cells in old_groups.into_values() {
            while let Some(start) = cells.pop_first() {
                adjacent_count += 1;
                let mut pending = BTreeSet::from([start]);
                while let Some(coord) = pending.pop_first() {
                    if let Some(neighbours) = coord.checked_neighbours() {
                        for neighbour in neighbours {
                            if cells.remove(&neighbour) {
                                pending.insert(neighbour);
                            }
                        }
                    }
                }
            }
        }
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, None, CombatVisibilityPolicy::default());
        let groups = cache.local_formations;
        let actual = groups
            .values()
            .flat_map(|p| p.units.iter().copied())
            .collect::<Vec<_>>();
        assert_eq!(actual.len(), expected.len());
        assert_eq!(actual.into_iter().collect::<BTreeSet<_>>(), expected);
        assert!(
            groups.len() < adjacent_count,
            "nearby V2 members should group across small empty gaps"
        );
        for p in groups.values() {
            let cells = p
                .units
                .iter()
                .map(|id| state.unit(*id).unwrap().position())
                .collect::<BTreeSet<_>>();
            assert!(
                cells
                    .iter()
                    .any(|seed| cells.iter().all(|c| seed.distance_to(*c) <= 2))
            );
            assert!(cells.contains(&p.anchor));
            for a in &cells {
                for b in &cells {
                    assert!(a.distance_to(*b) <= 4);
                }
            }
        }
        eprintln!(
            "V2 formation presentation audit: {} physical units; {} BN; adjacent-only {} presences; bounded-radius2 {} presences",
            state.units().len(),
            expected.len(),
            adjacent_count,
            groups.len()
        );
        assert_eq!(state, before);
    }
    #[test]
    fn formation_overview_parent_denominator_includes_child_regiments_without_duplicate_markers() {
        let (mut state, _) = fixture();
        let direct = UnitId::new(1001);
        let direct_leaf = state
            .oob()
            .battalion_formation_for_unit(direct)
            .unwrap()
            .id();
        let regiment = local_formation_group(&state, UnitId::new(1010)).unwrap();
        let group = FormationId::new(90002);
        let mut definition = state.oob().definition().clone();
        definition.formations.push(
            ech_sim::FormationRecord::new(
                group,
                FormationKind::AdHocGroup,
                FactionId::SideA,
                "Mixed-level attachments",
                None,
                99,
                None,
                None,
                true,
            )
            .with_capabilities(ech_sim::FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
            .with_command_host(FormationId::new(110)),
        );
        for (i, assignee) in [direct_leaf, regiment].into_iter().enumerate() {
            definition
                .operational_assignments
                .push(OperationalAssignment {
                    assignment_id: 90002 + i as u32,
                    assignee,
                    operational_parent: group,
                    effective_tick: SimTick::ZERO,
                    expiry_tick: None,
                    sequence: 90002 + i as u64,
                });
        }
        state.install_order_of_battle(definition).unwrap();
        let before = state.clone();
        let mut cache = MacroUnitCache::default();
        cache.refresh(&state, None, CombatVisibilityPolicy::default());
        let parent = cache
            .local_formations
            .iter()
            .find(|(key, _)| key.formation == Some(group))
            .unwrap()
            .1;
        assert_eq!(parent.units, vec![direct]);
        assert_eq!(parent.total_battalions, Some(4));
        assert_eq!(parent.echelon, Some("Grp"));
        let child = cache
            .local_formations
            .iter()
            .filter(|(key, _)| key.formation == Some(regiment))
            .map(|(_, p)| p)
            .collect::<Vec<_>>();
        assert!(child.iter().all(|p| p.total_battalions == Some(3)));
        assert!(child.iter().all(|p| p.echelon == Some("III")));
        assert_eq!(
            child
                .iter()
                .flat_map(|p| p.units.iter().copied())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([UnitId::new(1010), UnitId::new(1011), UnitId::new(1012)])
        );
        let all = cache
            .local_formations
            .values()
            .flat_map(|p| p.units.iter().copied())
            .collect::<Vec<_>>();
        let expected = state
            .units()
            .filter(|u| u.is_on_map() && u.role() == UnitRole::Battalion)
            .map(|u| u.id())
            .collect::<BTreeSet<_>>();
        assert_eq!(all.len(), expected.len());
        assert_eq!(all.into_iter().collect::<BTreeSet<_>>(), expected);
        assert_eq!(state, before);
        let mut remaining = GameState::new(state.map().clone());
        for unit in state.units().filter(|u| u.id() != UnitId::new(1012)) {
            remaining.insert_unit(unit.clone()).unwrap();
        }
        let mut definition = state.oob().definition().clone();
        definition
            .formations
            .retain(|record| record.unit() != Some(UnitId::new(1012)));
        remaining.install_order_of_battle(definition).unwrap();
        cache.refresh(&remaining, None, CombatVisibilityPolicy::default());
        assert!(
            cache
                .local_formations
                .iter()
                .filter(|(key, _)| key.formation == Some(group))
                .all(|(_, p)| p.total_battalions == Some(3))
        );
        assert!(
            cache
                .local_formations
                .iter()
                .filter(|(key, _)| key.formation == Some(regiment))
                .all(|(_, p)| p.total_battalions == Some(2))
        );
        cache.refresh(
            &remaining,
            None,
            CombatVisibilityPolicy::for_factions(false, true),
        );
        assert!(
            cache
                .local_formations
                .keys()
                .all(|key| key.faction == FactionId::SideB)
        );
    }
}
