use std::{
    collections::{HashMap, hash_map::Entry},
    hash::{BuildHasherDefault, DefaultHasher},
};

use ech_core::MicroHexCoord;

use crate::{FactionId, TravelTicks};

/// Provisional additional delay applied to a movement edge when either endpoint
/// is adjacent to a hostile unit.
///
/// Eight ticks at [`crate::MINUTES_PER_SIMULATION_TICK`] minutes per tick is two
/// in-game hours. Applied once per edge even when both endpoints are contacted.
pub const PROVISIONUAL_CONTACT_FRICTION_TICKS: u64 = 8;

/// Configurable authoritative contact-friction rule.
///
/// The delay is added to a single movement edge's duration when the edge's
/// origin or destination is adjacent to a unit hostile to the moving unit's
/// faction. It is applied once per edge; the rule never forbids movement.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ContactFrictionRule {
    delay: TravelTicks,
}

impl ContactFrictionRule {
    /// Creates a contact-friction rule from its authoritative delay.
    #[must_use]
    pub const fn new(delay: TravelTicks) -> Self {
        Self { delay }
    }

    /// The provisional default rule: eight additional simulation ticks.
    #[must_use]
    pub const fn provisional() -> Self {
        Self::new(TravelTicks::new(PROVISIONUAL_CONTACT_FRICTION_TICKS))
    }

    /// Returns the configured delay.
    #[must_use]
    pub const fn delay(self) -> TravelTicks {
        self.delay
    }
}

impl Default for ContactFrictionRule {
    fn default() -> Self {
        Self::provisional()
    }
}

/// Incremental hostile-adjacency index.
///
/// For every micro hex and every faction, the index counts how many units of
/// the opposing faction currently occupy one of that hex's six neighbours.
/// [`ContactIndex::has_hostile_adjacent`] performs one expected constant-time
/// lookup. Every edge updates up to eight pairs on the ordinary movement
/// path. Only exact keys are queried, so bucket order never affects a decision.
///
/// Counters are maintained incrementally: placing, moving, or removing a unit
/// touches only its old and new neighbouring coordinates. Counters use
/// saturating arithmetic, so a removal can never underflow a counter below
/// zero. Multiple contributors to the same coordinate are counted independently,
/// so removing one of two adjacent units leaves the other's contribution intact.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContactIndex {
    counts: HashMap<(MicroHexCoord, FactionId), u32, BuildHasherDefault<DefaultHasher>>,
}

impl ContactIndex {
    /// Creates an empty contact index.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            counts: HashMap::with_hasher(BuildHasherDefault::new()),
        }
    }

    /// Returns `true` when `coordinate` is adjacent to at least one unit hostile
    /// to `faction` at the moment of the query.
    ///
    /// Hostility is faction-relative: a query for `SideA` considers only `SideB`
    /// occupants, and vice versa. Unrepresentable neighbours at an `i32` boundary
    /// contribute nothing.
    #[must_use]
    pub fn has_hostile_adjacent(&self, faction: FactionId, coordinate: MicroHexCoord) -> bool {
        self.counts
            .get(&(coordinate, faction))
            .is_some_and(|count| *count > 0)
    }

    /// Exact number of adjacent hostile units used by deterministic retreat ranking.
    #[must_use]
    pub fn hostile_adjacency_count(&self, faction: FactionId, coordinate: MicroHexCoord) -> u32 {
        self.counts
            .get(&(coordinate, faction))
            .copied()
            .unwrap_or(0)
    }

    /// Adds one unit's hostile-adjacency contribution to its six neighbours.
    ///
    /// For each of `coordinate`'s representable neighbours, the counter for the
    /// faction hostile to `occupant_faction` is incremented by one. Units beyond
    /// an `i32` boundary are not representable neighbours and are ignored.
    pub(crate) fn add_influence(&mut self, coordinate: MicroHexCoord, occupant_faction: FactionId) {
        let hostile = occupant_faction.opposite();
        for neighbour in representable_neighbours(coordinate) {
            self.increment(neighbour, hostile);
        }
    }

    /// Two neighbours are shared across an ordinary edge. Their counters
    /// cannot change, even when the moving unit is their last contributor.
    pub(crate) fn move_influence(
        &mut self,
        origin: MicroHexCoord,
        destination: MicroHexCoord,
        occupant_faction: FactionId,
    ) {
        let (Some(old), Some(new)) = (
            origin.checked_neighbours(),
            destination.checked_neighbours(),
        ) else {
            // Preserve the index's all-or-none rule at integer boundaries.
            self.remove_influence(origin, occupant_faction);
            self.add_influence(destination, occupant_faction);
            return;
        };
        let hostile = occupant_faction.opposite();
        for cell in old {
            if !new.contains(&cell) {
                self.decrement(cell, hostile);
            }
        }
        for cell in new {
            if !old.contains(&cell) {
                self.increment(cell, hostile);
            }
        }
    }

    fn increment(&mut self, cell: MicroHexCoord, hostile: FactionId) {
        self.counts
            .entry((cell, hostile))
            .and_modify(|count| *count = count.saturating_add(1))
            .or_insert(1);
    }

    /// Removes one unit's hostile-adjacency contribution from its six neighbours.
    ///
    /// Saturating subtraction guarantees a contributor can never drive a counter
    /// below zero. After removal, empty counters are dropped so equality and
    /// iteration stay compact and deterministic.
    pub(crate) fn remove_influence(
        &mut self,
        coordinate: MicroHexCoord,
        occupant_faction: FactionId,
    ) {
        let hostile = occupant_faction.opposite();
        for neighbour in representable_neighbours(coordinate) {
            self.decrement(neighbour, hostile);
        }
    }

    fn decrement(&mut self, cell: MicroHexCoord, hostile: FactionId) {
        if let Entry::Occupied(mut entry) = self.counts.entry((cell, hostile)) {
            let remaining = entry.get().saturating_sub(1);
            if remaining == 0 {
                entry.remove();
            } else {
                *entry.get_mut() = remaining;
            }
        }
    }
}

fn representable_neighbours(coordinate: MicroHexCoord) -> impl Iterator<Item = MicroHexCoord> {
    coordinate.checked_neighbours().into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use ech_core::MicroHexCoord;

    use super::{ContactFrictionRule, ContactIndex, PROVISIONUAL_CONTACT_FRICTION_TICKS};
    use crate::{FactionId, TravelTicks};

    fn neighbours_present(
        index: &ContactIndex,
        faction: FactionId,
        coordinate: MicroHexCoord,
    ) -> bool {
        index.has_hostile_adjacent(faction, coordinate)
    }

    #[test]
    fn adjacent_move_preserves_stacked_and_boundary_contact_counts() {
        for side in [FactionId::SideA, FactionId::SideB] {
            for centre in [
                MicroHexCoord::new(-10, -4),
                MicroHexCoord::new(i32::MAX - 1, -1),
                MicroHexCoord::new(2, i32::MIN + 1),
            ] {
                for neighbour in centre.checked_neighbours().unwrap() {
                    let mut moving = ContactIndex::new();
                    moving.add_influence(centre, side);
                    moving.add_influence(centre, side);
                    moving.add_influence(neighbour, side.opposite());
                    let original = moving.clone();
                    let mut expected = moving.clone();
                    expected.remove_influence(centre, side);
                    expected.add_influence(neighbour, side);
                    moving.move_influence(centre, neighbour, side);
                    assert_eq!(moving, expected);
                    moving.move_influence(neighbour, centre, side);
                    assert_eq!(moving, original);
                }
            }
        }
    }

    #[test]
    fn empty_index_reports_no_hostile_adjacency_anywhere() {
        let index = ContactIndex::new();

        for faction in [FactionId::SideA, FactionId::SideB] {
            for coordinate in [
                MicroHexCoord::new(0, 0),
                MicroHexCoord::new(-5, 3),
                MicroHexCoord::new(7, -9),
            ] {
                assert!(!neighbours_present(&index, faction, coordinate));
            }
        }
    }

    #[test]
    fn placing_a_unit_updates_exactly_its_six_neighbours() {
        let mut index = ContactIndex::new();
        let placed = MicroHexCoord::new(0, 0);

        index.add_influence(placed, FactionId::SideA);

        // The placed unit's own hex is not adjacent to itself.
        assert!(!index.has_hostile_adjacent(FactionId::SideB, placed));
        // Placing a SideA unit makes each neighbour hostile-to-SideB: a SideB
        // unit standing on a neighbour would be adjacent to the SideA unit.
        for neighbour in placed.checked_neighbours().unwrap() {
            assert!(index.has_hostile_adjacent(FactionId::SideB, neighbour));
            assert!(!index.has_hostile_adjacent(FactionId::SideA, neighbour));
        }
        // A non-adjacent coordinate is unaffected.
        assert!(!index.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(2, 0)));
    }

    #[test]
    fn removing_a_unit_clears_its_contribution() {
        let mut index = ContactIndex::new();
        let placed = MicroHexCoord::new(-3, 4);

        index.add_influence(placed, FactionId::SideB);
        index.remove_influence(placed, FactionId::SideB);

        for neighbour in placed.checked_neighbours().unwrap() {
            assert!(!index.has_hostile_adjacent(FactionId::SideA, neighbour));
        }
    }

    #[test]
    fn one_removal_updates_only_six_local_counters_with_large_distant_roster() {
        let mut index = ContactIndex::new();
        for q in 0..1_000 {
            index.add_influence(MicroHexCoord::new(q * 4, 100), FactionId::SideA);
            index.add_influence(MicroHexCoord::new(q * 4, -100), FactionId::SideB);
        }
        let removed = MicroHexCoord::new(-5, -9);
        let retained = MicroHexCoord::new(-4, -9);
        index.add_influence(retained, FactionId::SideA);
        index.add_influence(removed, FactionId::SideB);
        let expected = index.clone();
        index.add_influence(removed, FactionId::SideA);
        let count_before = index.counts.clone();

        index.remove_influence(removed, FactionId::SideA);
        assert_eq!(index, expected);
        assert!(index.counts.values().all(|count| *count > 0));
        assert_eq!(
            count_before
                .iter()
                .filter(|&(key, count)| index.counts.get(key) != Some(count))
                .count(),
            6
        );
    }

    #[test]
    fn two_adjacent_contributors_are_counted_independently() {
        let mut index = ContactIndex::new();
        let first = MicroHexCoord::new(0, 0);
        let second = MicroHexCoord::new(1, 0);
        // neighbours of (0,0): (1,0),(0,1),(-1,1),(-1,0),(0,-1),(1,-1)
        // neighbours of (1,0): (2,0),(1,1),(0,1),(0,0),(1,-1),(2,-1)
        // Shared: (0,1) and (1,-1). Each gets two SideB-hostile contributors
        // (because two SideA units are adjacent to them).

        index.add_influence(first, FactionId::SideA);
        index.add_influence(second, FactionId::SideA);

        assert!(index.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(0, 1)));
        assert!(index.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(1, -1)));
    }

    #[test]
    fn removing_one_of_two_contributors_does_not_clear_the_other() {
        let mut index = ContactIndex::new();
        let first = MicroHexCoord::new(0, 0);
        let second = MicroHexCoord::new(1, 0);
        let shared_a = MicroHexCoord::new(0, 1);
        let shared_b = MicroHexCoord::new(1, -1);

        index.add_influence(first, FactionId::SideA);
        index.add_influence(second, FactionId::SideA);
        // Remove only the first contributor.
        index.remove_influence(first, FactionId::SideA);

        // The shared coordinates still report hostile adjacency for SideB
        // because the second SideA contributor remains adjacent to them.
        assert!(index.has_hostile_adjacent(FactionId::SideB, shared_a));
        assert!(index.has_hostile_adjacent(FactionId::SideB, shared_b));
        // A neighbour unique to the first contributor is now clear.
        assert!(!index.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(-1, 0)));

        // Removing the second contributor clears the shared coordinates.
        index.remove_influence(second, FactionId::SideA);
        assert!(!index.has_hostile_adjacent(FactionId::SideB, shared_a));
        assert!(!index.has_hostile_adjacent(FactionId::SideB, shared_b));
    }

    #[test]
    fn hostile_adjacency_queries_are_faction_relative() {
        let mut index = ContactIndex::new();
        let placed = MicroHexCoord::new(2, -1);

        index.add_influence(placed, FactionId::SideA);

        for neighbour in placed.checked_neighbours().unwrap() {
            // A SideA unit at `neighbour` is adjacent to the SideA placed unit
            // -> not hostile. A SideB unit at `neighbour` is adjacent to the
            // SideA placed unit -> hostile.
            assert!(!index.has_hostile_adjacent(FactionId::SideA, neighbour));
            assert!(index.has_hostile_adjacent(FactionId::SideB, neighbour));
        }
    }

    #[test]
    fn negative_coordinates_are_supported() {
        let mut index = ContactIndex::new();
        let placed = MicroHexCoord::new(-4, -7);

        index.add_influence(placed, FactionId::SideB);

        for neighbour in placed.checked_neighbours().unwrap() {
            assert!(index.has_hostile_adjacent(FactionId::SideA, neighbour));
        }
        index.remove_influence(placed, FactionId::SideB);
        for neighbour in placed.checked_neighbours().unwrap() {
            assert!(!index.has_hostile_adjacent(FactionId::SideA, neighbour));
        }
    }

    #[test]
    fn removing_from_an_empty_index_does_not_underflow_or_panic() {
        let mut index = ContactIndex::new();
        let coordinate = MicroHexCoord::new(3, 3);

        // Removing a contribution that was never added must leave all counters
        // at zero rather than wrapping to a huge value.
        index.remove_influence(coordinate, FactionId::SideA);

        assert!(!index.has_hostile_adjacent(FactionId::SideB, coordinate));
        for neighbour in coordinate.checked_neighbours().unwrap() {
            assert!(!index.has_hostile_adjacent(FactionId::SideB, neighbour));
        }
    }

    #[test]
    fn repeated_add_and_remove_is_stable() {
        let mut index = ContactIndex::new();
        let coordinate = MicroHexCoord::new(0, 0);

        for _ in 0..5 {
            index.add_influence(coordinate, FactionId::SideA);
            index.remove_influence(coordinate, FactionId::SideA);
        }

        for neighbour in coordinate.checked_neighbours().unwrap() {
            assert!(!index.has_hostile_adjacent(FactionId::SideB, neighbour));
        }
    }

    #[test]
    fn provisional_contact_friction_rule_is_eight_ticks() {
        assert_eq!(PROVISIONUAL_CONTACT_FRICTION_TICKS, 8);
        assert_eq!(
            ContactFrictionRule::provisional().delay(),
            TravelTicks::new(8)
        );
        assert_eq!(ContactFrictionRule::default().delay(), TravelTicks::new(8));
    }
}
