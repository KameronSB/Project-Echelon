//! Read-only macro occupancy summaries. The imported grid owns membership;
//! grouping follows current effective command edges, independently of readiness.
use std::{collections::BTreeMap, fmt};

use bevy::prelude::*;
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::{FactionId, FormationId, FormationKind, GameState, UnitId, UnitRole};

use crate::{
    combat::CombatVisibilityPolicy,
    map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz},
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
    pub(crate) battalions: usize,
    pub(crate) headquarters: usize,
    pub(crate) formations: Vec<FormationPresence>,
    /// Local physical occupants for browsing only, not a formation command roster.
    pub(crate) units: Vec<UnitId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CountKey {
    occupancy: u64,
    structure: u64,
    membership: u64,
    assignment_boundary: u64,
    visibility: CombatVisibilityPolicy,
}

/// One bounded rebuild for relevant authoritative changes, shared by all badges.
#[derive(Resource, Default)]
pub(crate) struct MacroUnitCache {
    pub(crate) summaries: BTreeMap<MacroKey, MacroSummary>,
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
    pub(crate) fn refresh(
        &mut self,
        state: &GameState,
        imported: Option<&ImportedMap>,
        visibility: CombatVisibilityPolicy,
    ) -> bool {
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
        self.summaries = aggregate(state, &self.membership, visibility);
        self.count_key = Some(key);
        self.generation = self.generation.saturating_add(1);
        true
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
) {
    if imported.is_changed() {
        cache.map_key = None;
    }
    cache.refresh(simulation.state(), imported.0.as_ref(), *visibility);
}

fn aggregate(
    state: &GameState,
    membership: &BTreeMap<MicroHexCoord, MacroId>,
    visibility: CombatVisibilityPolicy,
) -> BTreeMap<MacroKey, MacroSummary> {
    let mut summaries = BTreeMap::<MacroKey, MacroSummary>::new();
    let mut groups = BTreeMap::<(MacroKey, Option<FormationId>), Vec<UnitId>>::new();
    let mut totals = BTreeMap::<(FactionId, FormationId), usize>::new();
    for unit in state.units() {
        if !visibility.permits(unit.faction())
            || !unit.is_on_map()
            || !state.occupants_at(unit.position()).contains(&unit.id())
        {
            continue;
        }
        let group = (unit.role() == UnitRole::Battalion)
            .then(|| formation_group(state, unit.id()))
            .flatten();
        if let Some(group) = group {
            *totals.entry((unit.faction(), group)).or_default() += 1;
        }
        let Some(&macro_id) = membership.get(&unit.position()) else {
            continue;
        };
        let key = MacroKey {
            macro_id,
            faction: unit.faction(),
        };
        let summary = summaries.entry(key).or_default();
        summary.units.push(unit.id());
        match unit.role() {
            UnitRole::Headquarters => summary.headquarters += 1,
            UnitRole::Battalion => {
                summary.battalions += 1;
                groups.entry((key, group)).or_default().push(unit.id());
            }
        }
    }
    for ((key, formation), units) in groups {
        let Some(summary) = summaries.get_mut(&key) else {
            continue;
        };
        // Current visibility grants a whole faction's roster, as in the OOB.
        // A future contact-only policy must explicitly withhold this denominator.
        let total_battalions = formation.and_then(|id| totals.get(&(key.faction, id)).copied());
        let label = formation
            .and_then(|id| state.oob().formation(id))
            .map_or("Unassigned battalions", |record| record.technical_label())
            .to_owned();
        summary.formations.push(FormationPresence {
            formation,
            label,
            local_battalions: units.len(),
            total_battalions,
            units,
        });
    }
    summaries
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
        assert!(cache.refresh(&state, Some(&imported), CombatVisibilityPolicy::default()));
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
}
