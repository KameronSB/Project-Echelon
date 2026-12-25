//! Immutable canonical shared-side river environment and versioned crossing proxies.
use ech_core::{
    MicroHexCoord, MicroHexMap,
    imported_rivers::{ImportedRivers, RiverPresence},
};
use serde::{Deserialize, Serialize};

use crate::{GameState, TravelTicks, UnitId};

/// Provisional class proxies, not measured widths or bridge claims. Classes 1..3
/// add ticks and retain this fraction of each across-edge attacker's attack value.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RiverCrossingRules {
    pub version: u32,
    pub movement_extra_ticks: [u16; 3],
    pub attack_remaining_basis_points: [u16; 3],
}

impl RiverCrossingRules {
    #[must_use]
    pub const fn v1() -> Self {
        Self {
            version: 1,
            movement_extra_ticks: [3, 6, 12],
            attack_remaining_basis_points: [8500, 7000, 5500],
        }
    }

    pub fn validate(self) -> Result<(), String> {
        if self.version != 1
            || self.movement_extra_ticks.contains(&0)
            || self
                .attack_remaining_basis_points
                .iter()
                .any(|&v| v == 0 || v > 10_000)
        {
            return Err("unsupported or invalid river crossing rules".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct IndexedRiverSide {
    pair: [MicroHexCoord; 2],
    // Zero retains unknown data explicitly; absence is scoped to validated cells.
    class: u8,
}

/// Built once from validated canonical data. Runtime queries perform binary
/// searches, never inspect rendered lines, JSON, camera state or the whole map.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RiverCrossings {
    rules: Option<RiverCrossingRules>,
    map_fingerprint: String,
    cells: Vec<MicroHexCoord>,
    sides: Vec<IndexedRiverSide>,
    fingerprint: String,
}

impl RiverCrossings {
    #[cfg(test)]
    pub(crate) fn test_environment(map: &MicroHexMap, sides: &[([MicroHexCoord; 2], u8)]) -> Self {
        let mut environment = Self {
            rules: Some(RiverCrossingRules::v1()),
            map_fingerprint: crate::map_fingerprint(map),
            cells: map.iter().map(|tile| tile.coordinate()).collect(),
            sides: sides
                .iter()
                .map(|&(mut pair, class)| {
                    pair.sort_unstable();
                    IndexedRiverSide { pair, class }
                })
                .collect(),
            fingerprint: String::new(),
        };
        environment.sides.sort_unstable_by_key(|side| side.pair);
        environment.fingerprint = environment.calculate_fingerprint();
        environment
    }
    pub fn from_imported(
        layer: &ImportedRivers,
        map: &MicroHexMap,
        rules: RiverCrossingRules,
    ) -> Result<Self, String> {
        rules.validate()?;
        if layer.metadata["format"] != "ECHELON_CANDIDATE_RIVERS_1"
            || layer.metadata["complete_for_selection"] != true
        {
            return Err(
                "river mechanics require validated complete canonical candidate topology".into(),
            );
        }
        let cells: Vec<_> = map.iter().map(|tile| tile.coordinate()).collect();
        if cells.iter().copied().ne(layer.validated_active_cells()) {
            return Err("river mechanics footprint differs from immutable map".into());
        }
        let mut sides = Vec::new();
        for &a in &cells {
            for b in a
                .checked_neighbours()
                .into_iter()
                .flatten()
                .filter(|&b| a < b)
            {
                if cells.binary_search(&b).is_err() {
                    continue;
                }
                let class = match layer.river_between(a, b) {
                    RiverPresence::Present { class } => class,
                    RiverPresence::Unresolved => 0,
                    RiverPresence::Absent => continue,
                };
                sides.push(IndexedRiverSide {
                    pair: [a, b],
                    class,
                });
            }
        }
        sides.sort_unstable_by_key(|side| side.pair);
        let mut result = Self {
            rules: Some(rules),
            map_fingerprint: crate::map_fingerprint(map),
            cells,
            sides,
            fingerprint: String::new(),
        };
        result.fingerprint = result.calculate_fingerprint();
        Ok(result)
    }

    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.rules.is_some()
    }
    #[must_use]
    pub const fn rules(&self) -> Option<RiverCrossingRules> {
        self.rules
    }
    #[must_use]
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
    #[must_use]
    pub fn indexed_sides(&self) -> usize {
        self.sides.len()
    }
    /// Immutable resolved sides for audit/initial scenario discovery only.
    pub fn resolved_sides(&self) -> impl Iterator<Item = ([MicroHexCoord; 2], u8)> + '_ {
        self.sides
            .iter()
            .filter(|side| side.class != 0)
            .map(|side| (side.pair, side.class))
    }
    #[must_use]
    pub fn unresolved_sides(&self) -> usize {
        self.sides.iter().filter(|side| side.class == 0).count()
    }
    #[must_use]
    pub fn indexed_payload_bytes(&self) -> usize {
        self.cells.capacity() * std::mem::size_of::<MicroHexCoord>()
            + self.sides.capacity() * std::mem::size_of::<IndexedRiverSide>()
            + self.map_fingerprint.capacity()
            + self.fingerprint.capacity()
    }

    /// Unknown edges remain unknown and add no proxy effect. Outside validated
    /// coverage is also unknown; disabled mechanics never claim river absence.
    #[must_use]
    pub fn presence(&self, a: MicroHexCoord, b: MicroHexCoord) -> RiverPresence {
        if !self.enabled() || a.distance_to(b) != 1 {
            return RiverPresence::Unresolved;
        }
        let mut pair = [a, b];
        pair.sort_unstable();
        if let Ok(index) = self.sides.binary_search_by_key(&pair, |side| side.pair) {
            let class = self.sides[index].class;
            if class == 0 {
                RiverPresence::Unresolved
            } else {
                RiverPresence::Present { class }
            }
        } else if self.cells.binary_search(&a).is_ok() && self.cells.binary_search(&b).is_ok() {
            RiverPresence::Absent
        } else {
            RiverPresence::Unresolved
        }
    }

    #[must_use]
    pub fn crossing_extra_ticks(&self, a: MicroHexCoord, b: MicroHexCoord) -> TravelTicks {
        match (self.rules, self.presence(a, b)) {
            (Some(rules), RiverPresence::Present { class }) => TravelTicks::new(u64::from(
                rules.movement_extra_ticks[usize::from(class - 1)],
            )),
            _ => TravelTicks::ZERO,
        }
    }

    #[must_use]
    pub fn attack_remaining_basis_points(&self, a: MicroHexCoord, b: MicroHexCoord) -> u16 {
        match (self.rules, self.presence(a, b)) {
            (Some(rules), RiverPresence::Present { class }) => {
                rules.attack_remaining_basis_points[usize::from(class - 1)]
            }
            _ => 10_000,
        }
    }

    pub(crate) fn validate_map(&self, map: &MicroHexMap) -> Result<(), String> {
        if self.enabled() && crate::map_fingerprint(map) != self.map_fingerprint {
            return Err("river environment immutable map fingerprint differs".into());
        }
        Ok(())
    }

    fn calculate_fingerprint(&self) -> String {
        let mut hash = blake3::Hasher::new();
        hash.update(b"ech-river-crossings-v1\0");
        hash.update(self.map_fingerprint.as_bytes());
        if let Some(rules) = self.rules {
            hash.update(&rules.version.to_le_bytes());
            for v in rules
                .movement_extra_ticks
                .into_iter()
                .chain(rules.attack_remaining_basis_points)
            {
                hash.update(&v.to_le_bytes());
            }
        }
        for c in &self.cells {
            hash.update(&c.q().to_le_bytes());
            hash.update(&c.r().to_le_bytes());
        }
        for side in &self.sides {
            for c in side.pair {
                hash.update(&c.q().to_le_bytes());
                hash.update(&c.r().to_le_bytes());
            }
            hash.update(&[side.class]);
        }
        hash.finalize().to_hex().to_string()
    }
}

/// Read-only inspector result from the same helper used by routing/execution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdjacentTravelCost {
    pub terrain_and_elevation: TravelTicks,
    pub contact_friction: TravelTicks,
    /// Net delay after any local crossing assistance.
    pub river_crossing: TravelTicks,
    pub engineering_saving: TravelTicks,
    pub engineer: Option<UnitId>,
    pub river_presence: RiverPresence,
    pub total: TravelTicks,
}

impl GameState {
    #[must_use]
    pub fn river_crossings(&self) -> &RiverCrossings {
        &self.river_crossings
    }

    #[must_use]
    pub fn adjacent_travel_cost(
        &self,
        unit: UnitId,
        source: MicroHexCoord,
        destination: MicroHexCoord,
    ) -> Option<AdjacentTravelCost> {
        self.adjacent_travel_cost_for(unit, source, destination, true)
    }

    pub(crate) fn adjacent_travel_cost_for(
        &self,
        unit: UnitId,
        source: MicroHexCoord,
        destination: MicroHexCoord,
        individual: bool,
    ) -> Option<AdjacentTravelCost> {
        let unit = self.unit(unit)?;
        if source.distance_to(destination) != 1 {
            return None;
        }
        let source_tile = self.map().get(source)?;
        let destination_tile = self.map().get(destination)?;
        if !source_tile.is_traversable() || !destination_tile.is_traversable() {
            return None;
        }
        let terrain_and_elevation = unit
            .movement_profile()
            .adjacent_entry_duration(source_tile, destination_tile);
        let contact_friction = if self.has_hostile_adjacent(unit.faction(), source)
            || self.has_hostile_adjacent(unit.faction(), destination)
        {
            self.contact_friction().delay()
        } else {
            TravelTicks::ZERO
        };
        let surcharge = self
            .river_crossings
            .crossing_extra_ticks(source, destination);
        let assistance = individual
            .then(|| self.crossing_assistance(unit.id(), source, surcharge))
            .flatten();
        let engineering_saving = assistance.map_or(TravelTicks::ZERO, |(ticks, _)| ticks);
        let river_crossing =
            TravelTicks::new(surcharge.value().saturating_sub(engineering_saving.value()));
        Some(AdjacentTravelCost {
            terrain_and_elevation,
            contact_friction,
            river_crossing,
            engineering_saving,
            engineer: assistance.map(|(_, provider)| provider),
            river_presence: self.river_crossings.presence(source, destination),
            total: TravelTicks::new(
                terrain_and_elevation
                    .value()
                    .saturating_add(contact_friction.value())
                    .saturating_add(river_crossing.value()),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CommandResult, FactionId, FrozenSimulation, GameCommand, MovementProfile, RoutePlan,
        SaveError, SaveMetadata, Unit, decode_save, encode_save, plan_route,
    };
    use ech_core::{Elevation, MicroHexTile, TerrainClass};

    fn map(coordinates: &[MicroHexCoord]) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for &c in coordinates {
            map.insert(MicroHexTile::new(
                c,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        map
    }

    fn environment(map: &MicroHexMap, sides: &[([MicroHexCoord; 2], u8)]) -> RiverCrossings {
        let mut env = RiverCrossings {
            rules: Some(RiverCrossingRules::v1()),
            map_fingerprint: crate::map_fingerprint(map),
            cells: map.iter().map(|t| t.coordinate()).collect(),
            sides: sides
                .iter()
                .map(|&(mut pair, class)| {
                    pair.sort_unstable();
                    IndexedRiverSide { pair, class }
                })
                .collect(),
            fingerprint: String::new(),
        };
        env.sides.sort_unstable_by_key(|side| side.pair);
        env.fingerprint = env.calculate_fingerprint();
        env
    }

    fn state(coordinates: &[MicroHexCoord], sides: &[([MicroHexCoord; 2], u8)]) -> GameState {
        let map = map(coordinates);
        let env = environment(&map, sides);
        let mut state = GameState::new(map);
        state.set_river_crossings(env).unwrap();
        state
    }

    fn unit(state: &mut GameState, id: u32, faction: FactionId, coordinate: MicroHexCoord) {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                faction,
                "river witness",
                coordinate,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }

    #[test]
    fn canonical_river_edges_are_symmetric_unknown_and_same_bank_are_distinct() {
        let a = MicroHexCoord::new(-1, 0);
        let b = MicroHexCoord::new(0, 0);
        let c = MicroHexCoord::new(0, -1);
        let state = state(&[a, b, c], &[([a, b], 3), ([b, c], 0)]);
        let env = state.river_crossings();
        assert_eq!(env.presence(a, b), RiverPresence::Present { class: 3 });
        assert_eq!(env.presence(b, a), env.presence(a, b));
        assert_eq!(
            env.crossing_extra_ticks(a, b),
            env.crossing_extra_ticks(b, a)
        );
        assert_eq!(env.presence(b, c), RiverPresence::Unresolved);
        assert_eq!(env.presence(a, c), RiverPresence::Absent);
        assert_eq!(
            env.presence(a, MicroHexCoord::new(-2, 0)),
            RiverPresence::Unresolved
        );
        assert_eq!(env.crossing_extra_ticks(b, c), TravelTicks::ZERO);
        assert_eq!(env.attack_remaining_basis_points(b, c), 10_000);
        assert_eq!(env.attack_remaining_basis_points(a, c), 10_000);
    }

    #[test]
    fn river_proxy_cost_chooses_cheaper_detour_and_retains_open_crossings() {
        let a = MicroHexCoord::new(0, 0);
        let b = MicroHexCoord::new(1, 0);
        let detour = MicroHexCoord::new(0, 1);
        let mut state = state(&[a, b, detour], &[([a, b], 3)]);
        unit(&mut state, 1, FactionId::SideA, a);
        let RoutePlan::Found(route) =
            plan_route(&state, UnitId::new(1), b, TravelTicks::new(96)).unwrap()
        else {
            panic!("crossing stays legal")
        };
        assert_eq!(route.path(), &[a, detour, b]);
        assert_eq!(route.total_duration(), TravelTicks::new(12));
        let direct = state.adjacent_travel_cost(UnitId::new(1), a, b).unwrap();
        assert_eq!(direct.terrain_and_elevation, TravelTicks::new(6));
        assert_eq!(direct.river_crossing, TravelTicks::new(12));
        assert_eq!(direct.total, TravelTicks::new(18));
        assert_eq!(state.work_diagnostics().movement_searches, 1);
        assert!(state.work_diagnostics().movement_nodes_visited <= 3);
    }

    #[test]
    fn crossing_execution_estimate_and_mid_crossing_save_continue_exactly() {
        let a = MicroHexCoord::new(-1, 0);
        let b = MicroHexCoord::new(0, 0);
        let mut state = state(&[a, b], &[([a, b], 3)]);
        unit(&mut state, 1, FactionId::SideA, a);
        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: b,
        });
        assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
        state.advance_ticks(5);
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), a);
        assert_eq!(
            state
                .order(UnitId::new(1))
                .unwrap()
                .estimated_remaining(&state),
            TravelTicks::new(13)
        );
        let env = state.river_crossings().clone();
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let metadata = SaveMetadata {
            name: "crossing".into(),
            scenario: "river-test".into(),
            map_fingerprint: crate::map_fingerprint(state.map()),
            content_fingerprint: env.fingerprint().to_owned(),
            player_faction: Some(FactionId::SideA),
            objective_demo: None,
        };
        let bytes = encode_save(&metadata, &snapshot).unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            crate::RIVER_SAVE_FORMAT_VERSION
        );
        let (_, decoded) = decode_save(&bytes).unwrap();
        assert_eq!(decoded, snapshot);
        assert_eq!(
            decoded.clone().restore(state.map().clone()),
            Err(SaveError::RiverMismatch)
        );
        let mut different = env.clone();
        different.rules.as_mut().unwrap().movement_extra_ticks[2] = 13;
        different.fingerprint = different.calculate_fingerprint();
        assert_eq!(
            decoded
                .clone()
                .restore_with_rivers(state.map().clone(), different),
            Err(SaveError::RiverMismatch)
        );
        let mut resumed = decoded
            .restore_with_rivers(state.map().clone(), env)
            .unwrap();
        assert_eq!(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
            FrozenSimulation::capture(&resumed)
                .unwrap()
                .canonical_digest()
                .unwrap()
        );
        for _ in 0..20 {
            state.advance_one_tick();
            resumed.advance_one_tick();
            assert_eq!(state, resumed);
        }
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), b);
    }

    #[test]
    fn mixed_axis_combat_scales_only_crossing_attackers_once_and_estimator_matches() {
        let a = MicroHexCoord::new(-1, 0);
        let b = MicroHexCoord::new(0, 0);
        let same = MicroHexCoord::new(0, -1);
        let mut river = state(&[a, b, same], &[([a, b], 3)]);
        unit(&mut river, 1, FactionId::SideA, a);
        unit(&mut river, 2, FactionId::SideA, same);
        unit(&mut river, 3, FactionId::SideB, b);
        let mut legacy = river.clone();
        legacy.river_crossings = Default::default();
        let ids = [UnitId::new(1), UnitId::new(2)];
        let ordinary = legacy.estimate_friendly_attack(&[ids[0]], b).attack_power;
        let same_bank = river.estimate_friendly_attack(&[ids[1]], b).attack_power;
        assert_eq!(same_bank, ordinary);
        assert_eq!(
            river.estimate_friendly_attack(&[ids[0]], b).attack_power,
            crate::combat::scale_attack_remaining(ordinary, 5500)
        );
        let expected = crate::combat::apply_basis_points(
            ordinary + crate::combat::scale_attack_remaining(ordinary, 5500),
            river.combat_rules().multi_axis_bonus(2),
        );
        assert_eq!(
            river.estimate_friendly_attack(&ids, b).attack_power,
            expected
        );
        for state in [&mut river, &mut legacy] {
            let result = state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: ids.to_vec(),
                target: b,
            });
            assert!(matches!(result, CommandResult::AttackOrder(_)));
            assert!(state.active_combat_at(b).is_some());
            state.validate_combat_indexes().unwrap();
        }
        assert_eq!(
            river.estimate_friendly_attack(&[], b).attack_power,
            expected
        );
        river.advance_ticks(4);
        legacy.advance_ticks(4);
        assert!(
            river.unit(UnitId::new(3)).unwrap().organisation().value()
                > legacy.unit(UnitId::new(3)).unwrap().organisation().value()
        );
        // The proxy changes outgoing attack only; no tile-wide defensive bonus.
        assert_eq!(
            river.unit(ids[0]).unwrap().organisation(),
            legacy.unit(ids[0]).unwrap().organisation()
        );
    }

    #[test]
    fn legacy_save_remains_v1_and_cannot_acquire_river_rules() {
        let a = MicroHexCoord::new(0, 0);
        let b = MicroHexCoord::new(1, 0);
        let map = map(&[a, b]);
        let state = GameState::new(map.clone());
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let metadata = SaveMetadata {
            name: "legacy".into(),
            scenario: "legacy".into(),
            map_fingerprint: crate::map_fingerprint(&map),
            content_fingerprint: "0".repeat(64),
            player_faction: None,
            objective_demo: None,
        };
        let bytes = encode_save(&metadata, &snapshot).unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            crate::SAVE_FORMAT_VERSION
        );
        let (_, decoded) = decode_save(&bytes).unwrap();
        assert!(decoded.clone().restore(map.clone()).is_ok());
        assert_eq!(
            decoded.restore_with_rivers(map.clone(), environment(&map, &[([a, b], 3)])),
            Err(SaveError::RiverMismatch)
        );
    }

    #[test]
    fn natural_combat_retreat_uses_shared_river_cost_after_safety_and_preserves_legacy_order() {
        let target = MicroHexCoord::new(0, 0);
        let origins = [MicroHexCoord::new(-1, 0), MicroHexCoord::new(-1, 1)];
        let river_rear = MicroHexCoord::new(1, -1);
        let dry_rear = MicroHexCoord::new(1, 0);
        let mut on = state(
            &[target, origins[0], origins[1], river_rear, dry_rear],
            &[([target, river_rear], 3)],
        );
        for coordinate in [target, river_rear, dry_rear] {
            on.set_control(
                coordinate,
                crate::TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        }
        unit(&mut on, 1, FactionId::SideA, origins[0]);
        unit(&mut on, 2, FactionId::SideA, origins[1]);
        unit(&mut on, 3, FactionId::SideB, target);
        let river_cost = on
            .adjacent_travel_cost(UnitId::new(3), target, river_rear)
            .unwrap();
        let dry_cost = on
            .adjacent_travel_cost(UnitId::new(3), target, dry_rear)
            .unwrap();
        assert_eq!(river_cost.total.value(), dry_cost.total.value() + 12);
        for candidate in [river_rear, dry_rear] {
            assert_eq!(on.hostile_adjacency_count(FactionId::SideB, candidate), 0);
            assert_eq!(
                origins
                    .into_iter()
                    .map(|origin| candidate.distance_to(origin))
                    .min(),
                Some(2)
            );
        }
        let mut off = on.clone();
        off.river_crossings = Default::default();
        for current in [&mut on, &mut off] {
            current.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: vec![UnitId::new(1), UnitId::new(2)],
                target,
            });
            assert!(current.active_combat_at(target).is_some());
            for _ in 0..300 {
                if current.active_combat_at(target).is_none() {
                    break;
                }
                current.advance_one_tick();
            }
            assert!(
                current.active_combat_at(target).is_none(),
                "natural two-to-one combat must complete"
            );
            current.validate_combat_indexes().unwrap();
            assert_eq!(
                current.unit(UnitId::new(3)).unwrap().disposition(),
                crate::UnitDisposition::Routed
            );
        }
        assert_eq!(
            off.unit(UnitId::new(3)).unwrap().position(),
            river_rear,
            "legacy coordinate tie-break stays unchanged"
        );
        assert_eq!(
            on.unit(UnitId::new(3)).unwrap().position(),
            dry_rear,
            "river-enabled shared edge cost resolves equal-safety choices"
        );
        assert_eq!(on.occupants_at(dry_rear), &[UnitId::new(3)]);
        assert!(on.occupants_at(river_rear).is_empty());
        assert_eq!(
            on.control_at(dry_rear),
            Some(crate::TerritorialControl::Controlled(FactionId::SideB))
        );
        assert!(on.remaining_capacity(dry_rear, FactionId::SideB).is_some());
    }

    #[test]
    fn river_save_exit_fresh_process_continuation() {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/river-crossing-v1/process")
            .join(std::process::id().to_string());
        std::fs::create_dir_all(&directory).unwrap();
        for phase in ["write", "read", "read"] {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "rivers::tests::river_process_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ECH_RIVER_PROCESS_DIR", &directory)
                .env("ECH_RIVER_PROCESS_PHASE", phase)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{phase}: {} {}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }

    #[test]
    #[ignore = "fresh-process river save worker"]
    fn river_process_worker() {
        let Ok(phase) = std::env::var("ECH_RIVER_PROCESS_PHASE") else {
            return;
        };
        let directory =
            std::path::PathBuf::from(std::env::var_os("ECH_RIVER_PROCESS_DIR").unwrap());
        let a = MicroHexCoord::new(-1, 0);
        let b = MicroHexCoord::new(0, 0);
        let map = map(&[a, b]);
        let env = environment(&map, &[([a, b], 3)]);
        let mut current = if phase == "write" {
            let mut current = GameState::new(map.clone());
            current.set_river_crossings(env.clone()).unwrap();
            unit(&mut current, 1, FactionId::SideA, a);
            current.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: b,
            });
            current.advance_ticks(5);
            assert_eq!(current.unit(UnitId::new(1)).unwrap().position(), a);
            let snapshot = FrozenSimulation::capture(&current).unwrap();
            let metadata = SaveMetadata {
                name: "fresh crossing".into(),
                scenario: "river-test".into(),
                map_fingerprint: crate::map_fingerprint(&map),
                content_fingerprint: env.fingerprint().to_owned(),
                player_faction: Some(FactionId::SideA),
                objective_demo: None,
            };
            std::fs::write(
                directory.join("crossing.echsave"),
                encode_save(&metadata, &snapshot).unwrap(),
            )
            .unwrap();
            current
        } else {
            let (_, snapshot) =
                decode_save(&std::fs::read(directory.join("crossing.echsave")).unwrap()).unwrap();
            snapshot.restore_with_rivers(map, env).unwrap()
        };
        let mut trace = Vec::new();
        for _ in 0..32 {
            current.advance_one_tick();
            trace.push(
                FrozenSimulation::capture(&current)
                    .unwrap()
                    .canonical_digest()
                    .unwrap(),
            );
        }
        let encoded = trace.join("\n");
        if phase == "write" {
            std::fs::write(directory.join("expected-digests.txt"), encoded).unwrap();
        } else {
            assert_eq!(
                encoded,
                std::fs::read_to_string(directory.join("expected-digests.txt")).unwrap()
            );
        }
        assert_eq!(current.unit(UnitId::new(1)).unwrap().position(), b);
    }
}
