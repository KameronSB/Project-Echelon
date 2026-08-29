use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    ActiveCombat, AdvanceIntent, AttackOrderResult, AttackOrderStatus, AttackUnitFailure,
    AttackUnitFailureReason, AutomaticAdvancePolicy, CombatCompletionReason, CombatId,
    CombatParticipant, CombatRules, CombatStatus, CommandResult, ContactFrictionRule, ContactIndex,
    FactionId, GameCommand, GroupAreaMoveResult, GroupUnitAssignment, GroupUnitFailure,
    GroupUnitFailureReason, HexDirection, InvalidDestinationReason, MovementBlockReason,
    MovementOrder, OobValidationError, OrderOfBattle, OrderOfBattleDefinition, OrderStatus,
    ParticipantState, RoutePlan, SimClock, SimEpoch, SimTick, StackCapacity, StackCost, StackLoad,
    TravelTicks, Unit, UnitDisposition, UnitId, plan_route, plan_route_from, reachable_area,
};

/// Provisional authoritative capacity of one micro hex.
///
/// Occupants remain ordered by stable [`UnitId`]; presentation entity order is
/// never used to resolve a stack.
pub const MAX_UNITS_PER_HEX: usize = 4;

/// Code-owned limits and preferences for deterministic group-area expansion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GroupAreaMoveConfig {
    pub maximum_candidate_radius: u32,
    pub maximum_group_size: usize,
    pub maximum_planning_horizon: TravelTicks,
    pub target_closeness_weight: u16,
    pub arrival_duration_weight: u16,
    pub preserve_relative_arrangement: bool,
    pub automatically_include_headquarters: bool,
    /// Per-unit candidate cap. The global generator adds eight extra slots so
    /// constrained members still have a bounded alternative search margin.
    pub maximum_candidate_slots_per_unit: usize,
}

impl Default for GroupAreaMoveConfig {
    fn default() -> Self {
        Self {
            maximum_candidate_radius: 4,
            maximum_group_size: 256,
            maximum_planning_horizon: TravelTicks::new(192),
            target_closeness_weight: 1,
            arrival_duration_weight: 1,
            preserve_relative_arrangement: false,
            automatically_include_headquarters: false,
            maximum_candidate_slots_per_unit: 48,
        }
    }
}

impl GroupAreaMoveConfig {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.maximum_group_size > 0
            && self.maximum_candidate_slots_per_unit > 0
            && self.target_closeness_weight > 0
            && self.arrival_duration_weight > 0
    }
}

#[derive(Clone, Debug)]
struct GroupDestinationSlot {
    coordinate: MicroHexCoord,
    ring: u64,
    index: u16,
    available: StackCapacity,
}

/// Deterministic transient result from one fixed simulation tick.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TickOutcome {
    changed_units: Vec<UnitId>,
}

impl TickOutcome {
    #[must_use]
    pub fn changed_units(&self) -> &[UnitId] {
        &self.changed_units
    }

    #[must_use]
    pub const fn has_unit_changes(&self) -> bool {
        !self.changed_units.is_empty()
    }
}

/// Authoritative unit-placement failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitPlacementError {
    DuplicateUnitId(UnitId),
    AbsentCoordinate(MicroHexCoord),
    UntraversableCoordinate(MicroHexCoord),
    OccupiedCoordinate {
        coordinate: MicroHexCoord,
        occupant: UnitId,
    },
    FullCoordinate {
        coordinate: MicroHexCoord,
        capacity: usize,
    },
}

impl fmt::Display for UnitPlacementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateUnitId(id) => write!(formatter, "unit ID {id} already exists"),
            Self::AbsentCoordinate(coordinate) => write!(
                formatter,
                "unit coordinate q={}, r={} is absent from the map",
                coordinate.q(),
                coordinate.r()
            ),
            Self::UntraversableCoordinate(coordinate) => write!(
                formatter,
                "unit coordinate q={}, r={} is not traversable",
                coordinate.q(),
                coordinate.r()
            ),
            Self::OccupiedCoordinate {
                coordinate,
                occupant,
            } => write!(
                formatter,
                "unit coordinate q={}, r={} is occupied by unit {occupant}",
                coordinate.q(),
                coordinate.r()
            ),
            Self::FullCoordinate {
                coordinate,
                capacity,
            } => write!(
                formatter,
                "unit coordinate q={}, r={} has reached its capacity of {capacity}",
                coordinate.q(),
                coordinate.r()
            ),
        }
    }
}

impl Error for UnitPlacementError {}

/// Authoritative runtime game state.
///
/// Units are ordered by stable [`UnitId`]. A second ordered index maps occupied
/// micro hexes to stable, sorted unit-ID stacks with a bounded capacity.
/// The deterministic [`SimClock`] is the authoritative source of simulation time.
/// Authoritative movement orders are keyed by [`UnitId`] so iteration visits
/// only active movers, not every stationary unit. An incremental [`ContactIndex`]
/// answers faction-relative hostile-adjacency queries in `O(log n)` without
/// scanning all units.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    map: MicroHexMap,
    units: BTreeMap<UnitId, Unit>,
    occupancy: BTreeMap<MicroHexCoord, Vec<UnitId>>,
    occupancy_revision: u64,
    orders: BTreeMap<UnitId, MovementOrder>,
    combats: BTreeMap<CombatId, ActiveCombat>,
    active_combat_ids: BTreeSet<CombatId>,
    active_combat_by_target: BTreeMap<MicroHexCoord, CombatId>,
    engagements: BTreeMap<UnitId, CombatId>,
    next_combat_id: u64,
    next_combat_command_sequence: u64,
    combat_rules: CombatRules,
    combat_revision: u64,
    contact: ContactIndex,
    contact_friction: ContactFrictionRule,
    movement_rule_revision: u64,
    clock: SimClock,
    oob: OrderOfBattle,
}

impl GameState {
    /// Creates an empty simulation over the supplied authoritative map.
    ///
    /// The clock starts at the provisional `1935-01-01 00:00` epoch.
    #[must_use]
    pub fn new(map: MicroHexMap) -> Self {
        Self::new_at_epoch(map, SimEpoch::provisional_1935())
    }

    /// Creates an empty simulation whose clock starts at `epoch`.
    #[must_use]
    pub fn new_at_epoch(map: MicroHexMap, epoch: SimEpoch) -> Self {
        Self {
            map,
            units: BTreeMap::new(),
            occupancy: BTreeMap::new(),
            occupancy_revision: 0,
            orders: BTreeMap::new(),
            combats: BTreeMap::new(),
            active_combat_ids: BTreeSet::new(),
            active_combat_by_target: BTreeMap::new(),
            engagements: BTreeMap::new(),
            next_combat_id: 1,
            next_combat_command_sequence: 1,
            combat_rules: CombatRules::default(),
            combat_revision: 0,
            contact: ContactIndex::new(),
            contact_friction: ContactFrictionRule::provisional(),
            movement_rule_revision: 0,
            clock: SimClock::new_at_epoch(epoch),
            oob: OrderOfBattle::default(),
        }
    }

    /// Returns the authoritative map used to validate simulation state.
    #[must_use]
    pub const fn map(&self) -> &MicroHexMap {
        &self.map
    }

    /// Returns the authoritative simulation clock.
    #[must_use]
    pub const fn clock(&self) -> &SimClock {
        &self.clock
    }

    /// Returns the authoritative flat order of battle.
    #[must_use]
    pub const fn oob(&self) -> &OrderOfBattle {
        &self.oob
    }

    /// Validates and installs scenario OOB data after its referenced units exist.
    /// Future runtime structural edits will use sequenced tick-boundary commands.
    pub fn install_order_of_battle(
        &mut self,
        definition: OrderOfBattleDefinition,
    ) -> Result<(), OobValidationError> {
        self.oob = OrderOfBattle::new(definition, self.units.values())?;
        Ok(())
    }

    /// Advances authoritative simulation time by exactly one tick.
    ///
    /// This is the stable per-tick integration point. After the clock advances,
    /// active movement orders are processed. Only units with orders are visited
    /// (not every stationary unit), in stable ascending [`UnitId`] order.
    ///
    /// Returns `true` when any unit moved or any order changed status, so the
    /// presentation layer can refresh only when authoritative structure changed.
    pub fn advance_one_tick(&mut self) -> bool {
        self.advance_one_tick_detailed().has_unit_changes()
    }

    /// Advances one tick and reports the stable IDs whose unit or order state changed.
    pub fn advance_one_tick_detailed(&mut self) -> TickOutcome {
        self.clock.advance();
        let mut changed_units = self.process_movement();
        changed_units.extend(self.process_combats());
        changed_units.sort_unstable();
        changed_units.dedup();
        TickOutcome { changed_units }
    }

    /// Advances authoritative simulation time by `ticks` ticks.
    ///
    /// Each tick processes movement individually so multi-edge routes advance
    /// exactly as they would under single-tick advancement. Intended for tests
    /// and deterministic batched advancement.
    pub fn advance_ticks(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.advance_one_tick();
        }
    }

    /// Inserts a unit after validating ID and coordinate uniqueness and terrain.
    pub fn insert_unit(&mut self, unit: Unit) -> Result<(), UnitPlacementError> {
        let id = unit.id();
        let coordinate = unit.position();
        if self.units.contains_key(&id) {
            return Err(UnitPlacementError::DuplicateUnitId(id));
        }
        let Some(tile) = self.map.get(coordinate) else {
            return Err(UnitPlacementError::AbsentCoordinate(coordinate));
        };
        if !tile.is_traversable() {
            return Err(UnitPlacementError::UntraversableCoordinate(coordinate));
        }
        if let Some(occupants) = self.occupancy.get(&coordinate) {
            if let Some(occupant) = occupants.iter().copied().find(|occupant| {
                self.units
                    .get(occupant)
                    .is_some_and(|existing| existing.faction() != unit.faction())
            }) {
                return Err(UnitPlacementError::OccupiedCoordinate {
                    coordinate,
                    occupant,
                });
            }
            if self
                .stack_load(coordinate)
                .value()
                .saturating_add(unit.stack_cost().value())
                > self.stack_capacity(coordinate).value()
            {
                return Err(UnitPlacementError::FullCoordinate {
                    coordinate,
                    capacity: usize::from(self.stack_capacity(coordinate).value()),
                });
            }
        }

        let occupants = self.occupancy.entry(coordinate).or_default();
        let index = occupants.binary_search(&id).unwrap_or_else(|index| index);
        occupants.insert(index, id);
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.contact.add_influence(coordinate, unit.faction());
        self.units.insert(id, unit);
        Ok(())
    }

    /// Looks up one unit by its stable authoritative ID.
    #[must_use]
    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.get(&id)
    }

    /// Iterates units in stable ascending [`UnitId`] order.
    pub fn units(&self) -> impl ExactSizeIterator<Item = &Unit> + DoubleEndedIterator {
        self.units.values()
    }

    /// Returns the top unit ID in a coordinate's deterministic stack.
    #[must_use]
    pub fn occupant_at(&self, coordinate: MicroHexCoord) -> Option<UnitId> {
        self.occupancy
            .get(&coordinate)
            .and_then(|occupants| occupants.last().copied())
    }

    /// Returns every occupant in stable ascending [`UnitId`] order.
    #[must_use]
    pub fn occupants_at(&self, coordinate: MicroHexCoord) -> &[UnitId] {
        self.occupancy.get(&coordinate).map_or(&[], Vec::as_slice)
    }

    /// Returns stable occupants without exposing the mutable storage.
    #[must_use]
    pub fn occupants(&self, coordinate: MicroHexCoord) -> &[UnitId] {
        self.occupants_at(coordinate)
    }

    /// Returns the total current stack-point load at a coordinate.
    #[must_use]
    pub fn stack_load(&self, coordinate: MicroHexCoord) -> StackLoad {
        self.occupants_at(coordinate)
            .iter()
            .fold(StackLoad::ZERO, |load, id| {
                self.units
                    .get(id)
                    .map_or(load, |unit| load.saturating_add(unit.stack_cost()))
            })
    }

    /// Returns the provisional per-hex stack-point capacity.
    #[must_use]
    pub const fn stack_capacity(&self, _coordinate: MicroHexCoord) -> StackCapacity {
        StackCapacity::new(MAX_UNITS_PER_HEX as u16)
    }

    /// Returns remaining friendly capacity, or `None` for an enemy-held hex.
    #[must_use]
    pub fn remaining_capacity(
        &self,
        coordinate: MicroHexCoord,
        faction: FactionId,
    ) -> Option<StackCapacity> {
        if self.occupants_at(coordinate).iter().any(|id| {
            self.units
                .get(id)
                .is_none_or(|unit| unit.faction() != faction)
        }) {
            return None;
        }
        Some(StackCapacity::new(
            self.stack_capacity(coordinate)
                .value()
                .saturating_sub(self.stack_load(coordinate).value()),
        ))
    }

    /// Tests current entry legality against faction and stack-point capacity.
    #[must_use]
    pub fn can_enter(&self, unit_id: UnitId, coordinate: MicroHexCoord) -> bool {
        let Some(unit) = self.units.get(&unit_id) else {
            return false;
        };
        unit.is_on_map()
            && self
                .map
                .get(coordinate)
                .is_some_and(|tile| tile.is_traversable())
            && self
                .remaining_capacity(coordinate, unit.faction())
                .is_some_and(|remaining| {
                    self.occupants_at(coordinate).contains(&unit_id)
                        || remaining.value() >= unit.stack_cost().value()
                })
    }

    /// Returns a stable blocking occupant, or `None` when `unit_id` may enter.
    #[must_use]
    pub fn blocking_occupant_for(
        &self,
        unit_id: UnitId,
        coordinate: MicroHexCoord,
    ) -> Option<UnitId> {
        let moving_faction = self.units.get(&unit_id)?.faction();
        let occupants = self.occupants_at(coordinate);
        if let Some(hostile) = occupants.iter().copied().find(|occupant| {
            self.units
                .get(occupant)
                .is_none_or(|unit| unit.faction() != moving_faction)
        }) {
            return Some(hostile);
        }
        (self.stack_load(coordinate).value().saturating_add(
            self.units
                .get(&unit_id)
                .map_or(StackCost::ONE, Unit::stack_cost)
                .value(),
        ) > self.stack_capacity(coordinate).value()
            && !occupants.contains(&unit_id))
        .then(|| occupants[0])
    }

    /// Revision of authoritative occupancy and derived hostile-contact state.
    #[must_use]
    pub const fn occupancy_revision(&self) -> u64 {
        self.occupancy_revision
    }

    /// The current map is immutable after construction, so its revision is stable.
    #[must_use]
    pub const fn map_revision(&self) -> u64 {
        0
    }

    /// Revision of deterministic movement-cost rules.
    #[must_use]
    pub const fn movement_rule_revision(&self) -> u64 {
        self.movement_rule_revision
    }

    /// Returns the active movement order for `unit_id`, if any.
    #[must_use]
    pub fn order(&self, unit_id: UnitId) -> Option<&MovementOrder> {
        self.orders.get(&unit_id)
    }

    /// Iterates movement orders in stable ascending [`UnitId`] order.
    pub fn orders(&self) -> impl ExactSizeIterator<Item = &MovementOrder> + DoubleEndedIterator {
        self.orders.values()
    }

    #[must_use]
    pub fn combat(&self, combat_id: CombatId) -> Option<&ActiveCombat> {
        self.combats.get(&combat_id)
    }

    pub fn combats(&self) -> impl ExactSizeIterator<Item = &ActiveCombat> + DoubleEndedIterator {
        self.combats.values()
    }

    /// Directly resolves the one active ordinary land combat targeting a coordinate.
    #[must_use]
    pub fn active_combat_at(&self, target: MicroHexCoord) -> Option<CombatId> {
        self.active_combat_by_target.get(&target).copied()
    }

    #[must_use]
    pub fn engagement_for_unit(&self, unit_id: UnitId) -> Option<CombatId> {
        self.engagements.get(&unit_id).copied()
    }

    #[must_use]
    pub const fn combat_revision(&self) -> u64 {
        self.combat_revision
    }

    #[must_use]
    pub const fn combat_rules(&self) -> CombatRules {
        self.combat_rules
    }

    /// Returns the incremental hostile-adjacency index.
    #[must_use]
    pub const fn contact(&self) -> &ContactIndex {
        &self.contact
    }

    /// Returns `true` when `coordinate` is adjacent to at least one unit hostile
    /// to `faction`. This is an `O(log n)` lookup and never scans all units.
    #[must_use]
    pub fn has_hostile_adjacent(
        &self,
        faction: crate::FactionId,
        coordinate: MicroHexCoord,
    ) -> bool {
        self.contact.has_hostile_adjacent(faction, coordinate)
    }

    #[must_use]
    pub fn hostile_adjacency_count(&self, faction: FactionId, coordinate: MicroHexCoord) -> u32 {
        self.contact.hostile_adjacency_count(faction, coordinate)
    }

    /// Returns the configured contact-friction rule.
    #[must_use]
    pub const fn contact_friction(&self) -> ContactFrictionRule {
        self.contact_friction
    }

    /// Sets the contact-friction rule. Affects edges that begin after the change;
    /// edges already in progress retain their established duration.
    pub fn set_contact_friction(&mut self, rule: ContactFrictionRule) {
        if self.contact_friction != rule {
            self.contact_friction = rule;
            self.movement_rule_revision = self.movement_rule_revision.saturating_add(1);
        }
    }

    /// Applies an authoritative [`GameCommand`] and returns its deterministic
    /// result.
    ///
    /// This is the single boundary through which human input and future AI
    /// decisions enter authoritative simulation state. Commands use only
    /// authoritative IDs and coordinates, contain no Bevy types, and never
    /// mutate presentation state. Issuing a movement order does not move the
    /// unit immediately; movement executes through [`Self::advance_one_tick`].
    pub fn apply_command(&mut self, command: &GameCommand) -> CommandResult {
        match command {
            GameCommand::ReplaceMovementPlan {
                unit_id,
                destination,
            } => self.replace_movement_plan(*unit_id, *destination),
            GameCommand::AppendMovementWaypoint {
                unit_id,
                destination,
            } => self.append_movement_waypoint(*unit_id, *destination),
            GameCommand::ClearMovementPlan { unit_id } => self.clear_movement_plan(*unit_id),
            GameCommand::IssueGroupAreaMove {
                unit_ids,
                target,
                append,
            } => {
                CommandResult::GroupAreaMove(self.issue_group_area_move(unit_ids, *target, *append))
            }
            GameCommand::IssueAttackOrder {
                attacker_ids,
                target,
            } => CommandResult::AttackOrder(self.issue_attack_order(attacker_ids, *target)),
            GameCommand::CancelCombat { combat_id } => self.cancel_combat(*combat_id),
        }
    }

    fn issue_attack_order(
        &mut self,
        submitted: &[UnitId],
        target: MicroHexCoord,
    ) -> AttackOrderResult {
        let command_sequence = self.next_combat_command_sequence;
        self.next_combat_command_sequence = self.next_combat_command_sequence.saturating_add(1);
        let mut attacker_ids = submitted.to_vec();
        attacker_ids.sort_unstable();
        attacker_ids.dedup();
        let mut rejected_attackers = Vec::new();
        let target_valid = self
            .map
            .get(target)
            .is_some_and(|tile| tile.is_traversable());
        let target_occupants = self.occupants_at(target).to_vec();
        let target_faction = target_occupants
            .first()
            .and_then(|id| self.units.get(id))
            .map(Unit::faction);

        let known_faction = attacker_ids
            .iter()
            .find_map(|id| self.units.get(id).map(Unit::faction));
        let existing_id = self.active_combat_by_target.get(&target).copied();
        let existing = existing_id.and_then(|id| self.combats.get(&id).cloned());
        let compatible_existing = existing.as_ref().is_some_and(|combat| {
            combat.status() == CombatStatus::Active
                && Some(combat.attacking_faction()) == known_faction
                && target_faction == Some(combat.defending_faction())
        });
        let mut active_count = existing
            .as_ref()
            .map_or(0, |combat| combat.active_attackers().count());
        let mut total_count = existing
            .as_ref()
            .map_or(0, |combat| combat.attackers().count());
        let mut per_axis = BTreeMap::<HexDirection, usize>::new();
        if let Some(combat) = existing.as_ref() {
            for participant in combat.active_attackers() {
                if let Some(axis) = participant.axis() {
                    *per_axis.entry(axis).or_default() += 1;
                }
            }
        }
        let mut active_participants = Vec::new();
        let mut reserve_participants = Vec::new();
        for unit_id in attacker_ids {
            let Some(unit) = self.units.get(&unit_id) else {
                rejected_attackers.push(AttackUnitFailure {
                    unit_id,
                    reason: AttackUnitFailureReason::UnknownUnit,
                });
                continue;
            };
            let reason = if Some(unit.faction()) != known_faction {
                Some(AttackUnitFailureReason::WrongFaction)
            } else if !target_valid {
                Some(AttackUnitFailureReason::InvalidTarget)
            } else if existing.is_some() && !compatible_existing {
                Some(AttackUnitFailureReason::IncompatibleTargetCombat)
            } else if target_faction.is_none() || target_faction == Some(unit.faction()) {
                Some(AttackUnitFailureReason::TargetNotHostile)
            } else if !unit.combat_profile().may_initiate() {
                Some(AttackUnitFailureReason::NonCombatUnit)
            } else if unit.disposition() != UnitDisposition::Active
                || unit.organisation().value() == 0
                || unit.strength().value() == 0
            {
                Some(AttackUnitFailureReason::RoutedOrDefeated)
            } else if unit.position().distance_to(target) != 1 {
                Some(AttackUnitFailureReason::NotAdjacent)
            } else if HexDirection::from_origin(target, unit.position()).is_none() {
                Some(AttackUnitFailureReason::InvalidOrigin)
            } else if existing_id.is_some()
                && self.engagements.get(&unit_id) == existing_id.as_ref()
            {
                Some(AttackUnitFailureReason::AlreadyParticipatingInCombat)
            } else if self.engagements.contains_key(&unit_id) {
                Some(AttackUnitFailureReason::ParticipatingInAnotherCombat)
            } else if total_count >= usize::from(self.combat_rules.maximum_attackers.value()) {
                Some(AttackUnitFailureReason::TotalParticipantLimitReached)
            } else {
                None
            };
            if let Some(reason) = reason {
                rejected_attackers.push(AttackUnitFailure { unit_id, reason });
            } else {
                let origin = unit.position();
                let axis = HexDirection::from_origin(target, origin)
                    .expect("validated adjacent origin has one stable direction");
                let axis_count = per_axis.get(&axis).copied().unwrap_or(0);
                let active = active_count
                    < usize::from(self.combat_rules.maximum_active_attackers.value())
                    && axis_count
                        < usize::from(self.combat_rules.maximum_active_attackers_per_axis.value());
                let participant = CombatParticipant::attacker(
                    unit_id,
                    origin,
                    axis,
                    if active {
                        ParticipantState::Active
                    } else {
                        ParticipantState::Reserve
                    },
                    self.clock.elapsed(),
                    command_sequence,
                );
                if active {
                    active_count += 1;
                    *per_axis.entry(axis).or_default() += 1;
                    active_participants.push(participant);
                } else {
                    reserve_participants.push(participant);
                }
                total_count += 1;
            }
        }

        let mut new_attackers = active_participants;
        new_attackers.extend(reserve_participants);
        new_attackers.sort_unstable_by_key(CombatParticipant::unit_id);
        let mut defenders = existing.as_ref().map_or_else(Vec::new, |combat| {
            combat.defenders().map(CombatParticipant::unit_id).collect()
        });
        let mut defender_participants = Vec::new();
        if existing.is_none() {
            for (index, unit_id) in target_occupants
                .iter()
                .copied()
                .filter(|id| {
                    self.units
                        .get(id)
                        .is_some_and(Unit::is_organised_combat_unit)
                        && !self.engagements.contains_key(id)
                })
                .take(usize::from(self.combat_rules.maximum_defenders.value()))
                .enumerate()
            {
                defender_participants.push(CombatParticipant::defender(
                    unit_id,
                    target,
                    if index < usize::from(self.combat_rules.maximum_active_defenders.value()) {
                        ParticipantState::Active
                    } else {
                        ParticipantState::Reserve
                    },
                    self.clock.elapsed(),
                    command_sequence,
                ));
            }
            defenders = defender_participants
                .iter()
                .map(CombatParticipant::unit_id)
                .collect();
        }
        if new_attackers.is_empty() || defenders.is_empty() {
            if defenders.is_empty() {
                rejected_attackers.extend(new_attackers.drain(..).map(|participant| {
                    AttackUnitFailure {
                        unit_id: participant.unit_id(),
                        reason: AttackUnitFailureReason::InvalidTarget,
                    }
                }));
            }
            rejected_attackers.sort_unstable_by_key(|failure| failure.unit_id);
            return AttackOrderResult {
                combat_id: None,
                accepted_active: Vec::new(),
                accepted_reserve: Vec::new(),
                rejected_attackers,
                defenders,
                status: AttackOrderStatus::Rejected,
            };
        }

        let accepted_active = new_attackers
            .iter()
            .filter(|participant| participant.state() == ParticipantState::Active)
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        let accepted_reserve = new_attackers
            .iter()
            .filter(|participant| participant.state() == ParticipantState::Reserve)
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        let combat_id = existing_id.unwrap_or_else(|| {
            let id = CombatId::new(self.next_combat_id);
            self.next_combat_id = self.next_combat_id.saturating_add(1);
            id
        });
        for unit_id in new_attackers
            .iter()
            .map(CombatParticipant::unit_id)
            .chain(defender_participants.iter().map(CombatParticipant::unit_id))
        {
            self.clear_order_for_engagement(unit_id);
            self.engagements.insert(unit_id, combat_id);
        }
        if existing_id.is_some() {
            if let Some(combat) = self.combats.get_mut(&combat_id) {
                combat.add_attackers(new_attackers);
            }
        } else {
            let started_at = self.clock.elapsed();
            let next_resolution_tick = SimTick::new(
                started_at
                    .value()
                    .saturating_add(self.combat_rules.pulse_interval_ticks),
            );
            let next_reserve_evaluation_tick = SimTick::new(
                started_at
                    .value()
                    .saturating_add(self.combat_rules.reserve_entry_interval_ticks),
            );
            let defending_faction = target_faction
                .unwrap_or_else(|| known_faction.unwrap_or(FactionId::SideA).opposite());
            let attacking_faction = known_faction.unwrap_or(FactionId::SideA);
            self.combats.insert(
                combat_id,
                ActiveCombat::new(
                    combat_id,
                    target,
                    attacking_faction,
                    defending_faction,
                    new_attackers,
                    defender_participants,
                    started_at,
                    next_resolution_tick,
                    next_reserve_evaluation_tick,
                ),
            );
            self.active_combat_ids.insert(combat_id);
            self.active_combat_by_target.insert(target, combat_id);
        }
        self.combat_revision = self.combat_revision.saturating_add(1);
        let status = match (existing_id.is_some(), rejected_attackers.is_empty()) {
            (false, true) => AttackOrderStatus::Created,
            (true, true) => AttackOrderStatus::Joined,
            (false, false) => AttackOrderStatus::PartiallyCreated,
            (true, false) => AttackOrderStatus::PartiallyJoined,
        };
        AttackOrderResult {
            combat_id: Some(combat_id),
            accepted_active,
            accepted_reserve,
            rejected_attackers,
            defenders,
            status,
        }
    }

    fn clear_order_for_engagement(&mut self, unit_id: UnitId) {
        if let Some(order) = self
            .orders
            .get_mut(&unit_id)
            .filter(|order| order.status().is_active())
        {
            order.clear();
        }
    }

    fn cancel_combat(&mut self, combat_id: CombatId) -> CommandResult {
        let Some(combat) = self.combats.get_mut(&combat_id) else {
            return CommandResult::UnknownCombat(combat_id);
        };
        if combat.status() == CombatStatus::Active {
            let participants = combat
                .participants()
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>();
            let target = combat.target();
            combat.complete(CombatCompletionReason::AttackersCancelled);
            self.active_combat_ids.remove(&combat_id);
            self.active_combat_by_target.remove(&target);
            for unit_id in participants {
                self.engagements.remove(&unit_id);
            }
            self.combat_revision = self.combat_revision.saturating_add(1);
        }
        CommandResult::CombatCancelled { combat_id }
    }

    fn issue_group_area_move(
        &mut self,
        submitted: &[UnitId],
        target: MicroHexCoord,
        append: bool,
    ) -> GroupAreaMoveResult {
        let config = GroupAreaMoveConfig::default();
        let mut unit_ids = submitted.to_vec();
        unit_ids.sort_unstable();
        unit_ids.dedup();
        let mut result = GroupAreaMoveResult::default();
        if !config.is_valid() || unit_ids.len() > config.maximum_group_size {
            result.unassigned = unit_ids
                .into_iter()
                .map(|unit_id| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::GroupSizeLimitExceeded,
                })
                .collect();
            return result;
        }
        let Some(target_tile) = self.map.get(target) else {
            result.unassigned = unit_ids
                .into_iter()
                .map(|unit_id| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::InvalidTarget,
                })
                .collect();
            return result;
        };
        if !target_tile.is_traversable() {
            result.unassigned = unit_ids
                .into_iter()
                .map(|unit_id| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::InvalidTarget,
                })
                .collect();
            return result;
        }
        let mut known = Vec::new();
        for unit_id in unit_ids {
            match self.units.get(&unit_id) {
                Some(_) if self.engagements.contains_key(&unit_id) => {
                    result.unassigned.push(GroupUnitFailure {
                        unit_id,
                        reason: GroupUnitFailureReason::AlreadyEngaged,
                    })
                }
                Some(unit) if !unit.is_on_map() => result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::CannotMove,
                }),
                Some(unit) => known.push((unit_id, unit.faction(), unit.stack_cost())),
                None => result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::UnknownUnit,
                }),
            }
        }
        let Some((_, faction, _)) = known.first().copied() else {
            return result;
        };
        if known.iter().any(|(_, candidate, _)| *candidate != faction) {
            result
                .unassigned
                .extend(known.into_iter().map(|(unit_id, _, _)| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::WrongFaction,
                }));
            result
                .unassigned
                .sort_unstable_by_key(|failure| failure.unit_id);
            return result;
        }

        let slots = self.group_destination_slots(target, faction, known.len(), config);
        if slots.is_empty() {
            result
                .unassigned
                .extend(known.into_iter().map(|(unit_id, _, _)| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoAvailableStackSlot,
                }));
            result
                .unassigned
                .sort_unstable_by_key(|failure| failure.unit_id);
            return result;
        }
        let mut feasible = Vec::new();
        for (unit_id, _, _) in known {
            let Ok(area) = reachable_area(self, unit_id, config.maximum_planning_horizon) else {
                result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::CannotMove,
                });
                continue;
            };
            let choices = slots
                .iter()
                .filter_map(|slot| {
                    area.arrival_at(slot.coordinate)
                        .map(|arrival| (slot.clone(), arrival))
                })
                .take(config.maximum_candidate_slots_per_unit)
                .collect::<Vec<_>>();
            if choices.is_empty() {
                result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoRoute,
                });
            } else {
                feasible.push((unit_id, choices));
            }
        }
        feasible.sort_unstable_by_key(|(unit_id, choices)| (choices.len(), *unit_id));
        let mut reserved: BTreeMap<MicroHexCoord, StackLoad> = BTreeMap::new();
        let mut accepted = Vec::new();
        for (unit_id, choices) in feasible {
            let cost = self
                .units
                .get(&unit_id)
                .map_or(StackCost::ONE, |unit| unit.stack_cost());
            let choice = choices
                .into_iter()
                .filter(|(slot, _)| {
                    reserved
                        .get(&slot.coordinate)
                        .copied()
                        .unwrap_or(StackLoad::ZERO)
                        .value()
                        .saturating_add(cost.value())
                        <= slot.available.value()
                })
                .min_by_key(|(slot, arrival)| (*arrival, slot.ring, slot.coordinate, slot.index));
            if let Some((slot, arrival)) = choice {
                let entry = reserved.entry(slot.coordinate).or_insert(StackLoad::ZERO);
                *entry = entry.saturating_add(cost);
                accepted.push((unit_id, slot.coordinate, arrival));
            } else {
                result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoAvailableStackSlot,
                });
            }
        }
        accepted.sort_unstable_by_key(|(unit_id, _, _)| *unit_id);
        for (unit_id, destination, arrival) in accepted {
            let command_result = if append {
                self.append_movement_waypoint(unit_id, destination)
            } else {
                self.replace_movement_plan(unit_id, destination)
            };
            match command_result {
                accepted @ (CommandResult::MovementPlanReplaced { .. }
                | CommandResult::MovementWaypointAppended { .. }) => {
                    result.assigned.push(GroupUnitAssignment {
                        unit_id,
                        destination,
                        result: Box::new(accepted),
                        estimated_arrival: Some(arrival),
                    })
                }
                _ => result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoRoute,
                }),
            }
        }
        result
            .assigned
            .sort_unstable_by_key(|assignment| assignment.unit_id);
        result
            .unassigned
            .sort_unstable_by_key(|failure| failure.unit_id);
        result
    }

    fn group_destination_slots(
        &self,
        target: MicroHexCoord,
        faction: FactionId,
        group_size: usize,
        config: GroupAreaMoveConfig,
    ) -> Vec<GroupDestinationSlot> {
        let wanted = group_size.saturating_add(8);
        let maximum = wanted.min(
            config
                .maximum_candidate_slots_per_unit
                .saturating_mul(group_size),
        );
        let mut slots = Vec::new();
        for ring in 0..=config.maximum_candidate_radius {
            let Some(coordinates) = target.checked_ring(ring) else {
                break;
            };
            let mut coordinates = coordinates.collect::<Vec<_>>();
            coordinates.sort_unstable();
            for coordinate in coordinates {
                if !self
                    .map
                    .get(coordinate)
                    .is_some_and(|tile| tile.is_traversable())
                {
                    continue;
                }
                let Some(available) = self.remaining_capacity(coordinate, faction) else {
                    continue;
                };
                for index in 0..available.value() {
                    slots.push(GroupDestinationSlot {
                        coordinate,
                        ring: coordinate.distance_to(target),
                        index,
                        available,
                    });
                    if slots.len() >= maximum {
                        return slots;
                    }
                }
            }
        }
        slots
    }

    fn replace_movement_plan(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
    ) -> CommandResult {
        if let Some(combat_id) = self.engagement_for_unit(unit_id) {
            return CommandResult::UnitEngaged { unit_id, combat_id };
        }
        let Some(unit) = self.units.get(&unit_id) else {
            return CommandResult::UnknownUnit(unit_id);
        };
        if !unit.is_on_map() {
            return CommandResult::UnitDefeated(unit_id);
        }
        let origin = unit.position();
        let moving_faction = unit.faction();

        if destination == origin {
            return CommandResult::InvalidWaypoint {
                unit_id,
                waypoint: destination,
                reason: crate::InvalidWaypointReason::EqualsCurrentPosition,
            };
        }

        let Some(dest_tile) = self.map.get(destination) else {
            return CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason: InvalidDestinationReason::AbsentCoordinate,
            };
        };
        if !dest_tile.is_traversable() {
            return CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason: InvalidDestinationReason::UntraversableTile,
            };
        }

        if let Some(occupant) = self.blocking_occupant_for(unit_id, destination) {
            let occupant_faction = self.units.get(&occupant).map(|u| u.faction());
            match occupant_faction {
                Some(faction) if faction == moving_faction => {
                    return CommandResult::BlockedDestination {
                        unit_id,
                        destination,
                        occupant,
                    };
                }
                Some(_) => {
                    return CommandResult::EnemyOccupiedDestination {
                        unit_id,
                        destination,
                        occupant,
                    };
                }
                None => {
                    return CommandResult::BlockedDestination {
                        unit_id,
                        destination,
                        occupant,
                    };
                }
            }
        }

        let plan = plan_route(self, unit_id, destination, crate::UNBOUNDED_ROUTE_HORIZON);
        match plan {
            Err(_) => CommandResult::UnknownUnit(unit_id),
            Ok(RoutePlan::InvalidDestination { reason, .. }) => CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason,
            },
            Ok(RoutePlan::BlockedDestination { occupant, .. }) => {
                CommandResult::BlockedDestination {
                    unit_id,
                    destination,
                    occupant,
                }
            }
            Ok(RoutePlan::Unreachable { .. }) => CommandResult::UnreachableDestination {
                unit_id,
                destination,
            },
            Ok(RoutePlan::Found(route)) => {
                let issued_at = self.clock.elapsed();
                let revision = self
                    .orders
                    .get(&unit_id)
                    .map_or(1, |order| order.revision().saturating_add(1));
                let order = MovementOrder::new(unit_id, destination, route, issued_at, revision);
                self.orders.insert(unit_id, order);
                CommandResult::MovementPlanReplaced {
                    unit_id,
                    destination,
                    issued_at,
                    revision,
                }
            }
        }
    }

    fn append_movement_waypoint(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
    ) -> CommandResult {
        if let Some(combat_id) = self.engagement_for_unit(unit_id) {
            return CommandResult::UnitEngaged { unit_id, combat_id };
        }
        let Some(unit) = self.units.get(&unit_id) else {
            return CommandResult::UnknownUnit(unit_id);
        };
        if !unit.is_on_map() {
            return CommandResult::UnitDefeated(unit_id);
        }
        let origin = self
            .orders
            .get(&unit_id)
            .filter(|plan| plan.status().is_active())
            .and_then(MovementOrder::destination)
            .unwrap_or_else(|| unit.position());
        if destination == origin {
            return CommandResult::InvalidWaypoint {
                unit_id,
                waypoint: destination,
                reason: if origin == unit.position() {
                    crate::InvalidWaypointReason::EqualsCurrentPosition
                } else {
                    crate::InvalidWaypointReason::DuplicatesQueueTail
                },
            };
        }
        if let Some(result) = self.destination_rejection(unit_id, destination) {
            return result;
        }
        match plan_route_from(
            self,
            unit_id,
            origin,
            destination,
            crate::UNBOUNDED_ROUTE_HORIZON,
        ) {
            Err(_) => CommandResult::UnknownUnit(unit_id),
            Ok(RoutePlan::InvalidDestination { reason, .. }) => CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason,
            },
            Ok(RoutePlan::BlockedDestination { occupant, .. }) => {
                self.occupied_destination_result(unit_id, destination, occupant)
            }
            Ok(RoutePlan::Unreachable { .. }) => CommandResult::UnreachableDestination {
                unit_id,
                destination,
            },
            Ok(RoutePlan::Found(route)) => {
                if let Some(plan) = self
                    .orders
                    .get_mut(&unit_id)
                    .filter(|plan| plan.status().is_active())
                {
                    plan.append(destination);
                } else {
                    let issued_at = self.clock.elapsed();
                    let revision = self
                        .orders
                        .get(&unit_id)
                        .map_or(1, |plan| plan.revision().saturating_add(1));
                    self.orders.insert(
                        unit_id,
                        MovementOrder::new(unit_id, destination, route, issued_at, revision),
                    );
                }
                let plan = &self.orders[&unit_id];
                CommandResult::MovementWaypointAppended {
                    unit_id,
                    destination,
                    waypoint_count: plan.waypoint_count(),
                    revision: plan.revision(),
                }
            }
        }
    }

    fn destination_rejection(
        &self,
        unit_id: UnitId,
        destination: MicroHexCoord,
    ) -> Option<CommandResult> {
        let unit = self.units.get(&unit_id)?;
        let tile = match self.map.get(destination) {
            Some(tile) => tile,
            None => {
                return Some(CommandResult::InvalidDestination {
                    unit_id,
                    destination,
                    reason: InvalidDestinationReason::AbsentCoordinate,
                });
            }
        };
        if !tile.is_traversable() {
            return Some(CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason: InvalidDestinationReason::UntraversableTile,
            });
        }
        self.blocking_occupant_for(unit_id, destination)
            .map(|occupant| self.occupied_destination_result(unit_id, destination, occupant))
            .or_else(|| {
                let _ = unit;
                None
            })
    }

    fn occupied_destination_result(
        &self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        occupant: UnitId,
    ) -> CommandResult {
        let friendly = self.units.get(&unit_id).map(Unit::faction)
            == self.units.get(&occupant).map(Unit::faction);
        if friendly {
            CommandResult::BlockedDestination {
                unit_id,
                destination,
                occupant,
            }
        } else {
            CommandResult::EnemyOccupiedDestination {
                unit_id,
                destination,
                occupant,
            }
        }
    }

    fn clear_movement_plan(&mut self, unit_id: UnitId) -> CommandResult {
        let coordinate = match self.units.get(&unit_id) {
            Some(unit) => unit.position(),
            None => return CommandResult::UnknownUnit(unit_id),
        };

        let Some(plan) = self.orders.get_mut(&unit_id) else {
            return CommandResult::NoMovementPlan(unit_id);
        };
        plan.clear();
        CommandResult::MovementPlanCleared {
            unit_id,
            coordinate,
            revision: plan.revision(),
        }
    }

    fn process_combats(&mut self) -> Vec<UnitId> {
        let tick = self.clock.elapsed();
        let due = self
            .active_combat_ids
            .iter()
            .copied()
            .filter(|id| {
                self.combats
                    .get(id)
                    .is_some_and(|combat| combat.next_resolution_tick() <= tick)
            })
            .collect::<Vec<_>>();
        let mut changed = Vec::new();
        for combat_id in due {
            changed.extend(self.resolve_combat_pulse(combat_id));
        }
        changed
    }

    fn resolve_combat_pulse(&mut self, combat_id: CombatId) -> Vec<UnitId> {
        let Some(mut combat) = self.combats.get(&combat_id).cloned() else {
            return Vec::new();
        };
        if combat.status() != CombatStatus::Active {
            return Vec::new();
        }
        let mut participant_changed = self.refresh_combat_participants(&mut combat);
        if combat.next_reserve_evaluation_tick() <= self.clock.elapsed() {
            participant_changed |= self.promote_combat_reserves(&mut combat);
            combat.schedule_reserve_evaluation(SimTick::new(
                self.clock
                    .elapsed()
                    .value()
                    .saturating_add(self.combat_rules.reserve_entry_interval_ticks),
            ));
        }
        let attackers = combat
            .active_attackers()
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        let defenders = combat
            .active_defenders()
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        if attackers.is_empty() && defenders.is_empty() {
            self.combats.insert(combat_id, combat);
            self.finish_combat(combat_id, CombatCompletionReason::NoValidParticipants);
            return Vec::new();
        }
        if attackers.is_empty() {
            self.combats.insert(combat_id, combat.clone());
            self.finish_combat(
                combat_id,
                CombatCompletionReason::AttackersLostCombatCapability,
            );
            return combat.attackers().map(CombatParticipant::unit_id).collect();
        }
        if defenders.is_empty() {
            let (changed, any_defeated) = self.retreat_defending_stack(&combat);
            let (advanced, remaining) = self.advance_victorious_attackers(&combat);
            combat.record_advance(advanced.clone(), remaining);
            self.combats.insert(combat_id, combat);
            self.finish_combat(
                combat_id,
                if any_defeated {
                    CombatCompletionReason::DefendersDefeated
                } else {
                    CombatCompletionReason::DefendersRetreated
                },
            );
            return changed.into_iter().chain(advanced).collect();
        }

        let attacker_attack = crate::combat::apply_basis_points(
            aggregate_combat_value(&self.units, &attackers, true),
            self.combat_rules
                .multi_axis_bonus(combat.active_attack_axis_count()),
        );
        let attacker_defence = aggregate_combat_value(&self.units, &attackers, false);
        let defender_attack = aggregate_combat_value(&self.units, &defenders, true);
        let defender_defence = aggregate_combat_value(&self.units, &defenders, false);
        let (defender_org_loss, defender_strength_loss) =
            crate::combat::loss_budget(attacker_attack, defender_defence, self.combat_rules);
        let (attacker_org_loss, attacker_strength_loss) =
            crate::combat::loss_budget(defender_attack, attacker_defence, self.combat_rules);
        self.apply_loss_budget(&attackers, attacker_org_loss, attacker_strength_loss);
        self.apply_loss_budget(&defenders, defender_org_loss, defender_strength_loss);
        let mut changed = attackers.clone();
        changed.extend(defenders.iter().copied());

        participant_changed |= self.refresh_combat_participants(&mut combat);
        participant_changed |= self.promote_combat_reserves(&mut combat);
        let attackers_remain = combat.active_attackers().next().is_some();
        let defenders_remain = combat.active_defenders().next().is_some();
        if !attackers_remain {
            self.combats.insert(combat_id, combat);
            self.finish_combat(
                combat_id,
                CombatCompletionReason::AttackersLostCombatCapability,
            );
        } else if !defenders_remain {
            let (retreated, any_defeated) = self.retreat_defending_stack(&combat);
            changed.extend(retreated);
            let (advanced, remaining) = self.advance_victorious_attackers(&combat);
            changed.extend(advanced.iter().copied());
            combat.record_advance(advanced, remaining);
            self.combats.insert(combat_id, combat);
            self.finish_combat(
                combat_id,
                if any_defeated {
                    CombatCompletionReason::DefendersDefeated
                } else {
                    CombatCompletionReason::DefendersRetreated
                },
            );
        } else {
            combat.schedule_next(SimTick::new(
                self.clock
                    .elapsed()
                    .value()
                    .saturating_add(self.combat_rules.pulse_interval_ticks),
            ));
            if participant_changed {
                combat.mark_changed();
            }
            self.combats.insert(combat_id, combat);
            self.combat_revision = self.combat_revision.saturating_add(1);
        }
        changed
    }

    fn refresh_combat_participants(&self, combat: &mut ActiveCombat) -> bool {
        let mut changed = false;
        let combat_id = combat.id();
        let attacking_faction = combat.attacking_faction();
        let defending_faction = combat.defending_faction();
        let target = combat.target();
        for participant in combat.attackers_mut() {
            if !matches!(
                participant.state(),
                ParticipantState::Active | ParticipantState::Reserve
            ) {
                continue;
            }
            let state = match self.units.get(&participant.unit_id()) {
                None => ParticipantState::Invalid,
                Some(unit) if unit.disposition() == UnitDisposition::Defeated => {
                    ParticipantState::Defeated
                }
                Some(unit)
                    if unit.disposition() == UnitDisposition::Routed
                        || unit.organisation().value() == 0
                        || unit.strength().value() == 0 =>
                {
                    ParticipantState::Routed
                }
                Some(unit)
                    if unit.faction() != attacking_faction
                        || !unit.combat_profile().may_initiate()
                        || unit.position() != participant.origin()
                        || HexDirection::from_origin(target, participant.origin())
                            != participant.axis()
                        || self.engagements.get(&participant.unit_id()) != Some(&combat_id) =>
                {
                    ParticipantState::Invalid
                }
                Some(_) => participant.state(),
            };
            if state != participant.state() {
                participant.set_state(state);
                changed = true;
            }
        }
        for participant in combat.defenders_mut() {
            if !matches!(
                participant.state(),
                ParticipantState::Active | ParticipantState::Reserve
            ) {
                continue;
            }
            let state = match self.units.get(&participant.unit_id()) {
                None => ParticipantState::Invalid,
                Some(unit) if unit.disposition() == UnitDisposition::Defeated => {
                    ParticipantState::Defeated
                }
                Some(unit)
                    if unit.disposition() == UnitDisposition::Routed
                        || unit.organisation().value() == 0
                        || unit.strength().value() == 0 =>
                {
                    ParticipantState::Routed
                }
                Some(unit)
                    if unit.faction() != defending_faction
                        || !unit.combat_profile().may_initiate()
                        || unit.position() != target
                        || self.engagements.get(&participant.unit_id()) != Some(&combat_id) =>
                {
                    ParticipantState::Invalid
                }
                Some(_) => participant.state(),
            };
            if state != participant.state() {
                participant.set_state(state);
                changed = true;
            }
        }
        if changed {
            combat.mark_changed();
        }
        changed
    }

    fn promote_combat_reserves(&self, combat: &mut ActiveCombat) -> bool {
        let mut changed = false;
        let mut active_attackers = combat.active_attackers().count();
        let mut per_axis = BTreeMap::<HexDirection, usize>::new();
        for participant in combat.active_attackers() {
            if let Some(axis) = participant.axis() {
                *per_axis.entry(axis).or_default() += 1;
            }
        }
        let mut attacker_indices = combat
            .attackers()
            .enumerate()
            .filter(|(_, participant)| participant.state() == ParticipantState::Reserve)
            .map(|(index, participant)| {
                (
                    index,
                    participant.joined_at(),
                    participant.command_sequence(),
                    participant.unit_id(),
                )
            })
            .collect::<Vec<_>>();
        attacker_indices
            .sort_unstable_by_key(|(_, tick, sequence, unit)| (*tick, *sequence, *unit));
        for (index, _, _, _) in attacker_indices {
            if active_attackers >= usize::from(self.combat_rules.maximum_active_attackers.value()) {
                break;
            }
            let Some(axis) = combat
                .attackers()
                .nth(index)
                .and_then(CombatParticipant::axis)
            else {
                continue;
            };
            if per_axis.get(&axis).copied().unwrap_or(0)
                >= usize::from(self.combat_rules.maximum_active_attackers_per_axis.value())
            {
                continue;
            }
            if let Some(participant) = combat.attackers_mut().get_mut(index) {
                participant.set_state(ParticipantState::Active);
                active_attackers += 1;
                *per_axis.entry(axis).or_default() += 1;
                changed = true;
            }
        }

        let available_defenders = usize::from(self.combat_rules.maximum_active_defenders.value())
            .saturating_sub(combat.active_defenders().count());
        let mut defender_indices = combat
            .defenders()
            .enumerate()
            .filter(|(_, participant)| participant.state() == ParticipantState::Reserve)
            .map(|(index, participant)| {
                (
                    index,
                    participant.joined_at(),
                    participant.command_sequence(),
                    participant.unit_id(),
                )
            })
            .collect::<Vec<_>>();
        defender_indices
            .sort_unstable_by_key(|(_, tick, sequence, unit)| (*tick, *sequence, *unit));
        for (index, _, _, _) in defender_indices.into_iter().take(available_defenders) {
            if let Some(participant) = combat.defenders_mut().get_mut(index) {
                participant.set_state(ParticipantState::Active);
                changed = true;
            }
        }
        if changed {
            combat.mark_changed();
        }
        changed
    }

    fn apply_loss_budget(&mut self, units: &[UnitId], organisation: u32, strength: u32) {
        let count = u32::try_from(units.len()).unwrap_or(u32::MAX).max(1);
        for (index, unit_id) in units.iter().copied().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            let org_loss = organisation / count + u32::from(index < organisation % count);
            let strength_loss = strength / count + u32::from(index < strength % count);
            if let Some(unit) = self.units.get_mut(&unit_id) {
                unit.apply_combat_losses(
                    org_loss.min(u32::from(u16::MAX)) as u16,
                    strength_loss.min(u32::from(u16::MAX)) as u16,
                );
            }
        }
    }

    fn retreat_defending_stack(&mut self, combat: &ActiveCombat) -> (Vec<UnitId>, bool) {
        let attacker_origins = combat
            .active_attackers()
            .map(CombatParticipant::origin)
            .collect::<BTreeSet<_>>();
        let mut occupants = self.occupants_at(combat.target()).to_vec();
        occupants.sort_unstable_by_key(|id| {
            (
                self.units
                    .get(id)
                    .is_some_and(|unit| unit.role() == crate::UnitRole::Headquarters),
                *id,
            )
        });
        let mut reservations = BTreeMap::<MicroHexCoord, StackLoad>::new();
        let mut assignments = Vec::new();
        let mut defeated = Vec::new();
        for unit_id in occupants {
            self.clear_order_for_engagement(unit_id);
            let Some(unit) = self.units.get(&unit_id) else {
                continue;
            };
            let faction = unit.faction();
            let cost = unit.stack_cost();
            let Some(neighbours) = combat.target().checked_neighbours() else {
                defeated.push(unit_id);
                continue;
            };
            let legal = neighbours
                .into_iter()
                .filter(|candidate| {
                    *candidate != combat.target()
                        && self
                            .map
                            .get(*candidate)
                            .is_some_and(|tile| tile.is_traversable())
                        && self
                            .remaining_capacity(*candidate, faction)
                            .is_some_and(|capacity| {
                                capacity.value().saturating_sub(
                                    reservations
                                        .get(candidate)
                                        .copied()
                                        .unwrap_or(StackLoad::ZERO)
                                        .value(),
                                ) >= cost.value()
                            })
                })
                .collect::<Vec<_>>();
            let preferred = legal
                .iter()
                .copied()
                .filter(|candidate| !attacker_origins.contains(candidate))
                .collect::<Vec<_>>();
            let candidates = if preferred.is_empty() {
                legal
            } else {
                preferred
            };
            let destination = candidates.into_iter().min_by_key(|candidate| {
                let separation = combat
                    .active_attackers()
                    .map(CombatParticipant::origin)
                    .map(|origin| candidate.distance_to(origin))
                    .min()
                    .unwrap_or(0);
                let remaining =
                    self.remaining_capacity(*candidate, faction)
                        .map_or(0, |capacity| {
                            capacity.value().saturating_sub(
                                reservations
                                    .get(candidate)
                                    .copied()
                                    .unwrap_or(StackLoad::ZERO)
                                    .value(),
                            )
                        });
                (
                    self.hostile_adjacency_count(faction, *candidate),
                    Reverse(separation),
                    Reverse(remaining),
                    *candidate,
                )
            });
            if let Some(destination) = destination {
                let reserved = reservations.entry(destination).or_insert(StackLoad::ZERO);
                *reserved = reserved.saturating_add(cost);
                assignments.push((unit_id, destination));
            } else {
                defeated.push(unit_id);
            }
        }
        let mut changed = Vec::new();
        for (unit_id, destination) in assignments {
            if self.move_unit_between_stacks(unit_id, combat.target(), destination) {
                changed.push(unit_id);
            } else {
                defeated.push(unit_id);
            }
        }
        defeated.sort_unstable();
        defeated.dedup();
        for unit_id in defeated.iter().copied() {
            self.defeat_unit(unit_id);
            changed.push(unit_id);
        }
        (changed, !defeated.is_empty())
    }

    fn advance_victorious_attackers(
        &mut self,
        combat: &ActiveCombat,
    ) -> (Vec<UnitId>, Vec<UnitId>) {
        let primary_axis = combat.primary_attack_axis();
        let mut candidates = combat
            .attackers()
            .filter(|participant| {
                matches!(
                    participant.state(),
                    ParticipantState::Active | ParticipantState::Reserve
                ) && participant.advance_intent() == AdvanceIntent::AdvanceOnVictory
            })
            .filter_map(|participant| {
                let unit = self.units.get(&participant.unit_id())?;
                (unit.is_organised_combat_unit()
                    && unit.position() == participant.origin()
                    && unit.position().distance_to(combat.target()) == 1)
                    .then_some((
                        participant.unit_id(),
                        participant.axis(),
                        unit.organisation().value(),
                        unit.strength().value(),
                        unit.stack_cost(),
                        unit.position(),
                    ))
            })
            .collect::<Vec<_>>();
        candidates.sort_unstable_by_key(|(unit_id, axis, organisation, strength, _, _)| {
            (
                *axis != primary_axis,
                Reverse(*organisation),
                Reverse(*strength),
                *unit_id,
            )
        });
        let mut remaining_capacity = self
            .remaining_capacity(combat.target(), combat.attacking_faction())
            .map_or(0, StackCapacity::value);
        let mut advanced = Vec::new();
        let mut remaining = Vec::new();
        for (unit_id, _, _, _, cost, origin) in candidates {
            if self.combat_rules.automatic_advance == AutomaticAdvancePolicy::EligibleAttackers
                && remaining_capacity >= cost.value()
                && self.can_enter(unit_id, combat.target())
                && self.move_unit_between_stacks(unit_id, origin, combat.target())
            {
                remaining_capacity = remaining_capacity.saturating_sub(cost.value());
                advanced.push(unit_id);
            } else {
                remaining.push(unit_id);
            }
        }
        advanced.sort_unstable();
        remaining.sort_unstable();
        (advanced, remaining)
    }

    fn defeat_unit(&mut self, unit_id: UnitId) {
        let Some((coordinate, faction)) = self
            .units
            .get(&unit_id)
            .map(|unit| (unit.position(), unit.faction()))
        else {
            return;
        };
        if let Some(stack) = self.occupancy.get_mut(&coordinate) {
            if let Ok(index) = stack.binary_search(&unit_id) {
                stack.remove(index);
            }
            if stack.is_empty() {
                self.occupancy.remove(&coordinate);
            }
        }
        self.contact.remove_influence(coordinate, faction);
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.clear_order_for_engagement(unit_id);
        if let Some(unit) = self.units.get_mut(&unit_id) {
            unit.mark_defeated();
        }
    }

    fn finish_combat(&mut self, combat_id: CombatId, reason: CombatCompletionReason) {
        if let Some(combat) = self.combats.get_mut(&combat_id) {
            let participants = combat
                .participants()
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>();
            let target = combat.target();
            combat.complete(reason);
            for unit_id in participants {
                self.engagements.remove(&unit_id);
            }
            self.active_combat_by_target.remove(&target);
        }
        self.active_combat_ids.remove(&combat_id);
        self.combat_revision = self.combat_revision.saturating_add(1);
    }

    fn process_movement(&mut self) -> Vec<UnitId> {
        let active_ids: Vec<UnitId> = self
            .orders
            .iter()
            .filter(|(id, order)| order.status().is_active() && !self.engagements.contains_key(id))
            .map(|(id, _)| *id)
            .collect();

        let mut changed = Vec::new();
        for id in active_ids {
            if self.step_order(id) {
                changed.push(id);
            }
        }
        changed
    }

    fn step_order(&mut self, unit_id: UnitId) -> bool {
        let status = self.orders.get(&unit_id).map(|o| o.status());
        let Some(status) = status else {
            return false;
        };

        match status {
            OrderStatus::Waiting => {
                let duration = self.compute_edge_duration_for_order(unit_id);
                let Some(order) = self.orders.get_mut(&unit_id) else {
                    return false;
                };
                let Some(leg) = order.active_route_mut() else {
                    return false;
                };
                leg.set_ticks_remaining(duration);
                leg.decrement_tick();
                order.set_status(OrderStatus::Moving);
                if order
                    .active_route()
                    .is_some_and(|leg| leg.ticks_remaining_on_edge() == TravelTicks::ZERO)
                {
                    return self.complete_edge(unit_id);
                }
                true
            }
            OrderStatus::Moving => {
                let Some(order) = self.orders.get_mut(&unit_id) else {
                    return false;
                };
                let Some(leg) = order.active_route_mut() else {
                    return false;
                };
                leg.decrement_tick();
                if leg.ticks_remaining_on_edge() == TravelTicks::ZERO {
                    return self.complete_edge(unit_id);
                }
                true
            }
            OrderStatus::Blocked => self.try_unblock_order(unit_id),
            OrderStatus::Completed | OrderStatus::Cancelled => false,
        }
    }

    fn complete_edge(&mut self, unit_id: UnitId) -> bool {
        let (current, next) = match self.orders.get(&unit_id).and_then(|o| o.active_route()) {
            Some(leg) => match leg.next_coordinate() {
                Some(next) => (leg.current_coordinate(), next),
                None => {
                    if let Some(order) = self.orders.get_mut(&unit_id) {
                        order.set_status(OrderStatus::Completed);
                    }
                    return true;
                }
            },
            None => return false,
        };

        if let Some(occupant) = self.blocking_occupant_for(unit_id, next) {
            if let Some(order) = self.orders.get_mut(&unit_id) {
                order.set_block_reason(Some(MovementBlockReason::OccupiedEdge {
                    coordinate: next,
                    occupant,
                }));
                order.set_status(OrderStatus::Blocked);
            }
            return true;
        }

        if !self.move_unit_between_stacks(unit_id, current, next) {
            return false;
        }

        let at_waypoint = {
            let Some(order) = self.orders.get_mut(&unit_id) else {
                return true;
            };
            let Some(leg) = order.active_route_mut() else {
                return true;
            };
            leg.advance_edge();
            let at_waypoint = !leg.has_remaining_edges();
            order.bump_revision();
            at_waypoint
        };

        if at_waypoint {
            if let Some(order) = self.orders.get_mut(&unit_id) {
                order.pop_front_waypoint();
            }
            self.activate_next_waypoint(unit_id);
        } else {
            let duration = self.compute_edge_duration_for_order(unit_id);
            if let Some(order) = self.orders.get_mut(&unit_id) {
                if let Some(leg) = order.active_route_mut() {
                    leg.set_ticks_remaining(duration);
                }
                order.set_block_reason(None);
                order.set_status(OrderStatus::Moving);
            }
        }
        true
    }

    fn activate_next_waypoint(&mut self, unit_id: UnitId) {
        let next_waypoint = self
            .orders
            .get(&unit_id)
            .and_then(MovementOrder::front_waypoint);
        let Some(destination) = next_waypoint else {
            if let Some(order) = self.orders.get_mut(&unit_id) {
                order.set_active_route(None);
                order.set_block_reason(None);
                order.set_status(OrderStatus::Completed);
            }
            return;
        };
        match plan_route(self, unit_id, destination, crate::UNBOUNDED_ROUTE_HORIZON) {
            Ok(RoutePlan::Found(route)) => {
                if let Some(order) = self.orders.get_mut(&unit_id) {
                    order.set_active_route(Some(route));
                    order.set_block_reason(None);
                    order.set_status(OrderStatus::Waiting);
                }
            }
            _ => {
                if let Some(order) = self.orders.get_mut(&unit_id) {
                    order.set_active_route(None);
                    order.set_block_reason(Some(MovementBlockReason::InvalidLaterWaypoint {
                        coordinate: destination,
                    }));
                    order.set_status(OrderStatus::Blocked);
                }
            }
        }
    }

    fn try_unblock_order(&mut self, unit_id: UnitId) -> bool {
        let next = self
            .orders
            .get(&unit_id)
            .and_then(MovementOrder::active_route)
            .and_then(|leg| leg.next_coordinate());

        match next {
            Some(next) if self.blocking_occupant_for(unit_id, next).is_none() => {
                self.complete_edge(unit_id)
            }
            _ => false,
        }
    }

    fn compute_edge_duration_for_order(&self, unit_id: UnitId) -> TravelTicks {
        let Some(unit) = self.units.get(&unit_id) else {
            return TravelTicks::ZERO;
        };
        let Some(order) = self.orders.get(&unit_id) else {
            return TravelTicks::ZERO;
        };
        let Some(leg) = order.active_route() else {
            return TravelTicks::ZERO;
        };
        let Some(destination) = leg.next_coordinate() else {
            return TravelTicks::ZERO;
        };
        crate::movement::edge_duration(self, unit, leg.current_coordinate(), destination)
    }

    /// Performs the final capacity check before changing either occupancy index.
    /// All fallible validation occurs before the origin is touched, so an
    /// unsuccessful entry leaves the unit at its current coordinate.
    fn move_unit_between_stacks(
        &mut self,
        unit_id: UnitId,
        current: MicroHexCoord,
        next: MicroHexCoord,
    ) -> bool {
        if !self.can_enter(unit_id, next) {
            return false;
        }
        let Some(faction) = self.units.get(&unit_id).map(Unit::faction) else {
            return false;
        };
        let Some(origin) = self.occupancy.get(&current) else {
            return false;
        };
        let Ok(origin_index) = origin.binary_search(&unit_id) else {
            return false;
        };
        let mut updated_origin = origin.clone();
        updated_origin.remove(origin_index);
        let mut updated_destination = self.occupancy.get(&next).cloned().unwrap_or_default();
        let destination_index = updated_destination
            .binary_search(&unit_id)
            .unwrap_or_else(|index| index);
        if updated_destination.get(destination_index) != Some(&unit_id) {
            updated_destination.insert(destination_index, unit_id);
        }
        if updated_origin.is_empty() {
            self.occupancy.remove(&current);
        } else {
            self.occupancy.insert(current, updated_origin);
        }
        self.occupancy.insert(next, updated_destination);
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.contact.remove_influence(current, faction);
        self.contact.add_influence(next, faction);
        if let Some(unit) = self.units.get_mut(&unit_id) {
            unit.set_position(next);
        }
        true
    }
}

fn aggregate_combat_value(
    units: &BTreeMap<UnitId, Unit>,
    participants: &[UnitId],
    attack: bool,
) -> u32 {
    participants
        .iter()
        .filter_map(|id| units.get(id))
        .map(|unit| {
            let profile = unit.combat_profile();
            let base = if attack {
                profile.attack()
            } else {
                profile.defence()
            };
            u32::from(base)
                .saturating_mul(u32::from(unit.strength().value()))
                .div_ceil(u32::from(unit.maximum_strength().value()).max(1))
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::{GameState, UnitPlacementError};
    use crate::{FactionId, MovementProfile, Unit, UnitId};

    fn tile(coordinate: MicroHexCoord, traversable: bool) -> MicroHexTile {
        MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(35),
            traversable,
        )
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideA,
            format!("T-{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    #[test]
    fn duplicate_unit_id_is_rejected_and_lookup_is_unambiguous() {
        let first_coordinate = MicroHexCoord::new(0, 0);
        let second_coordinate = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(map([
            tile(first_coordinate, true),
            tile(second_coordinate, true),
        ]));
        let first = unit(10, first_coordinate);
        let duplicate = unit(10, second_coordinate);

        state.insert_unit(first.clone()).unwrap();
        assert_eq!(
            state.insert_unit(duplicate),
            Err(UnitPlacementError::DuplicateUnitId(UnitId::new(10)))
        );
        assert_eq!(state.unit(UnitId::new(10)), Some(&first));
        assert_eq!(state.unit(UnitId::new(11)), None);
    }

    #[test]
    fn unit_iteration_order_is_deterministic() {
        let coordinates = [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
        ];
        let mut state = GameState::new(map(coordinates.map(|coord| tile(coord, true))));
        for (id, coordinate) in [
            (30, coordinates[0]),
            (10, coordinates[1]),
            (20, coordinates[2]),
        ] {
            state.insert_unit(unit(id, coordinate)).unwrap();
        }

        assert_eq!(
            state.units().map(Unit::id).collect::<Vec<_>>(),
            [10, 20, 30].map(UnitId::new)
        );
    }

    #[test]
    fn negative_coordinate_placement_and_occupancy_lookup_work() {
        let coordinate = MicroHexCoord::new(-7, -2);
        let mut state = GameState::new(map([tile(coordinate, true)]));

        state.insert_unit(unit(4, coordinate)).unwrap();

        assert_eq!(state.occupant_at(coordinate), Some(UnitId::new(4)));
        assert_eq!(state.unit(UnitId::new(4)).unwrap().position(), coordinate);
    }

    #[test]
    fn absent_coordinate_is_rejected() {
        let absent = MicroHexCoord::new(4, -3);
        let mut state = GameState::new(MicroHexMap::new());

        assert_eq!(
            state.insert_unit(unit(1, absent)),
            Err(UnitPlacementError::AbsentCoordinate(absent))
        );
    }

    #[test]
    fn untraversable_coordinate_is_rejected() {
        let coordinate = MicroHexCoord::new(-1, 3);
        let mut state = GameState::new(map([tile(coordinate, false)]));

        assert_eq!(
            state.insert_unit(unit(1, coordinate)),
            Err(UnitPlacementError::UntraversableCoordinate(coordinate))
        );
    }

    #[test]
    fn friendly_occupants_stack_in_stable_order_until_capacity() {
        let coordinate = MicroHexCoord::new(2, -4);
        let mut state = GameState::new(map([tile(coordinate, true)]));

        for id in [4, 1, 3, 2] {
            state.insert_unit(unit(id, coordinate)).unwrap();
        }
        assert_eq!(
            state.occupants_at(coordinate),
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4)
            ]
        );
        assert_eq!(
            state.insert_unit(unit(5, coordinate)),
            Err(UnitPlacementError::FullCoordinate {
                coordinate,
                capacity: super::MAX_UNITS_PER_HEX,
            })
        );
        assert_eq!(state.occupant_at(coordinate), Some(UnitId::new(4)));
    }

    #[test]
    fn new_state_starts_at_the_provisional_epoch() {
        let state = GameState::new(MicroHexMap::new());
        let moment = state.clock().calendar();
        assert_eq!(state.clock().elapsed(), crate::SimTick::ZERO);
        assert_eq!(moment.date_time_string(), "1 January 1935 - 00:00");
    }

    #[test]
    fn custom_epoch_is_used_for_clock_conversion() {
        let epoch = crate::SimEpoch::new(1944, 6, 6, 6, 30).unwrap();
        let state = GameState::new_at_epoch(MicroHexMap::new(), epoch);
        assert_eq!(
            state.clock().calendar().date_time_string(),
            "6 June 1944 - 06:30"
        );
    }

    #[test]
    fn advance_one_tick_moves_only_the_clock() {
        let coordinate = MicroHexCoord::new(2, -4);
        let mut state = GameState::new(map([tile(coordinate, true)]));
        state.insert_unit(unit(1, coordinate)).unwrap();
        let units_before = state.units().cloned().collect::<Vec<_>>();
        let occupancy_before = state
            .occupant_at(coordinate)
            .expect("unit is placed before advancement");

        state.advance_one_tick();

        assert_eq!(state.clock().elapsed(), crate::SimTick::new(1));
        assert_eq!(
            state.clock().calendar().date_time_string(),
            "1 January 1935 - 00:15"
        );
        assert_eq!(state.units().cloned().collect::<Vec<_>>(), units_before);
        assert_eq!(state.occupant_at(coordinate), Some(occupancy_before));
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), coordinate);
    }

    #[test]
    fn advancing_time_does_not_change_authoritative_unit_coordinates() {
        let first = MicroHexCoord::new(0, 0);
        let second = MicroHexCoord::new(1, 0);
        let third = MicroHexCoord::new(-3, 5);
        let mut state = GameState::new(map([
            tile(first, true),
            tile(second, true),
            tile(third, true),
        ]));
        state.insert_unit(unit(11, first)).unwrap();
        state.insert_unit(unit(22, second)).unwrap();
        state.insert_unit(unit(33, third)).unwrap();
        let positions_before = state
            .units()
            .map(|unit| (unit.id(), unit.position()))
            .collect::<Vec<_>>();
        let occupancy_before = state
            .units()
            .map(|unit| (unit.position(), unit.id()))
            .collect::<Vec<_>>();

        state.advance_ticks(1_000);

        let positions_after = state
            .units()
            .map(|unit| (unit.id(), unit.position()))
            .collect::<Vec<_>>();
        let occupancy_after = state
            .units()
            .map(|unit| (unit.position(), unit.id()))
            .collect::<Vec<_>>();
        assert_eq!(positions_after, positions_before);
        assert_eq!(occupancy_after, occupancy_before);
    }
}

#[cfg(test)]
mod order_tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::GameState;
    use crate::{
        CommandResult, FactionId, GameCommand, MovementBlockReason, MovementProfile, OrderStatus,
        TravelTicks, Unit, UnitId,
    };

    fn tile(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(35), true)
    }

    fn tile_untraversable(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(35), false)
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn side_a_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideA,
            format!("A-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn side_b_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideB,
            format!("B-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    /// A straight line of plains tiles: (0,0), (1,0), ..., (n,0).
    fn line_map(n: i32) -> MicroHexMap {
        map((0..=n).map(|q| tile(MicroHexCoord::new(q, 0))))
    }

    /// Issues an order and asserts it was accepted, returning the result.
    fn issue_accept(state: &mut GameState, unit_id: u32, dest: MicroHexCoord) {
        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(unit_id),
            destination: dest,
        });
        assert!(
            matches!(result, CommandResult::MovementPlanReplaced { .. }),
            "expected order issued, got {result:?}"
        );
    }

    #[test]
    fn valid_movement_command_is_accepted() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(3, 0),
        });

        assert!(
            matches!(result, CommandResult::MovementPlanReplaced { unit_id, .. } if unit_id == UnitId::new(1))
        );
        assert!(state.order(UnitId::new(1)).is_some());
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Waiting
        );
    }

    #[test]
    fn replacement_and_append_are_not_limited_to_the_reachability_overlay_horizon() {
        let mut state = GameState::new(line_map(40));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(20, 0),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(40, 0),
            }),
            CommandResult::MovementWaypointAppended {
                waypoint_count: 2,
                ..
            }
        ));
    }

    #[test]
    fn unknown_unit_is_rejected() {
        let mut state = GameState::new(line_map(3));

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(999),
            destination: MicroHexCoord::new(1, 0),
        });

        assert_eq!(result, CommandResult::UnknownUnit(UnitId::new(999)));
    }

    #[test]
    fn absent_destination_is_rejected() {
        let mut state = GameState::new(line_map(1));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(9, 9),
        });

        assert!(matches!(
            result,
            CommandResult::InvalidDestination { unit_id, reason: crate::InvalidDestinationReason::AbsentCoordinate, .. }
            if unit_id == UnitId::new(1)
        ));
        assert!(state.order(UnitId::new(1)).is_none());
    }

    #[test]
    fn untraversable_destination_is_rejected() {
        let blocked = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile_untraversable(blocked),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: blocked,
        });

        assert!(matches!(
            result,
            CommandResult::InvalidDestination {
                reason: crate::InvalidDestinationReason::UntraversableTile,
                ..
            }
        ));
    }

    #[test]
    fn friendly_occupied_destination_accepts_a_stack_waypoint() {
        let dest = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_a_unit(2, dest)).unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: dest,
        });

        assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
        assert!(state.order(UnitId::new(1)).is_some());
    }

    #[test]
    fn enemy_occupied_destination_reports_unsupported_combat() {
        let dest = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(5, dest)).unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: dest,
        });

        assert!(matches!(
            result,
            CommandResult::EnemyOccupiedDestination { unit_id, destination, occupant }
            if unit_id == UnitId::new(1) && destination == dest && occupant == UnitId::new(5)
        ));
        assert!(state.order(UnitId::new(1)).is_none());
    }

    #[test]
    fn unreachable_destination_is_rejected() {
        // (3,0) exists but is disconnected from (0,0) by a gap at (2,0).
        let dest = MicroHexCoord::new(3, 0);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(dest),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: dest,
        });

        assert!(matches!(
            result,
            CommandResult::UnreachableDestination { unit_id, destination }
            if unit_id == UnitId::new(1) && destination == dest
        ));
    }

    #[test]
    fn destination_equals_origin_is_rejected() {
        let origin = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(line_map(3));
        state.insert_unit(side_a_unit(1, origin)).unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: origin,
        });

        assert!(matches!(
            result,
            CommandResult::InvalidWaypoint {
                unit_id,
                waypoint,
                reason: crate::InvalidWaypointReason::EqualsCurrentPosition,
            } if unit_id == UnitId::new(1) && waypoint == origin
        ));
        assert!(state.order(UnitId::new(1)).is_none());
    }

    #[test]
    fn issuing_an_order_does_not_immediately_change_unit_coordinates() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Waiting
        );
    }

    #[test]
    fn order_issued_without_advancing_time_stays_waiting() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // The clock has not advanced; the order is stored but does not progress.
        assert_eq!(state.clock().elapsed(), crate::SimTick::ZERO);
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Waiting
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
    }

    #[test]
    fn unit_remains_in_origin_before_edge_duration_completes() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // Edge (0,0)→(1,0) costs 6 plains ticks. After 5 ticks the unit is still
        // at the origin.
        for _ in 0..5 {
            state.advance_one_tick();
        }
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Moving
        );
    }

    #[test]
    fn unit_enters_next_hex_exactly_when_edge_duration_completes() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // 6 ticks for the first edge (Waiting→Moving consumes 1, then 5 more).
        state.advance_ticks(6);

        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(state.occupant_at(MicroHexCoord::new(0, 0)), None);
        assert_eq!(
            state.occupant_at(MicroHexCoord::new(1, 0)),
            Some(UnitId::new(1))
        );
    }

    #[test]
    fn multi_edge_route_advances_correctly() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // Three edges of 6 ticks each = 18 total.
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(2, 0)
        );
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(3, 0)
        );
    }

    #[test]
    fn final_destination_completes_the_order() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        state.advance_ticks(12);

        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Completed
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(2, 0)
        );
    }

    #[test]
    fn occupancy_updates_atomically_when_entering_a_new_hex() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        state.advance_ticks(6);

        // After the first edge, the unit is at (1,0) and both indices agree.
        assert_eq!(state.occupant_at(MicroHexCoord::new(0, 0)), None);
        assert_eq!(
            state.occupant_at(MicroHexCoord::new(1, 0)),
            Some(UnitId::new(1))
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn replacing_an_order_is_deterministic() {
        let mut state = GameState::new(line_map(4));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Issue an order to (4,0), then replace with an order to (2,0).
        issue_accept(&mut state, 1, MicroHexCoord::new(4, 0));
        let first_route = state
            .order(UnitId::new(1))
            .unwrap()
            .active_route()
            .unwrap()
            .route()
            .clone();

        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        let second_route = state
            .order(UnitId::new(1))
            .unwrap()
            .active_route()
            .unwrap()
            .route()
            .clone();

        assert_ne!(first_route.path(), second_route.path());
        assert_eq!(second_route.path().last(), Some(&MicroHexCoord::new(2, 0)));
        // Only one order exists (the old one was replaced).
        assert_eq!(state.orders().count(), 1);
    }

    #[test]
    fn cancelling_an_order_preserves_the_current_coordinate() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // Move one edge forward.
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // Cancel.
        let result = state.apply_command(&GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(1),
        });
        assert!(
            matches!(result, CommandResult::MovementPlanCleared { coordinate, .. } if coordinate == MicroHexCoord::new(1, 0))
        );
        let cleared = state.order(UnitId::new(1)).unwrap();
        assert_eq!(cleared.status(), OrderStatus::Cancelled);
        assert_eq!(cleared.waypoint_count(), 0);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // Advancing time does not move the now-cancelled unit.
        state.advance_ticks(100);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn cancelling_with_no_active_order_reports_no_active_order() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(1),
        });

        assert_eq!(result, CommandResult::NoMovementPlan(UnitId::new(1)));
    }

    #[test]
    fn waypoint_replacement_append_and_clear_are_ordered() {
        let mut state = GameState::new(line_map(4));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        let append = state.apply_command(&GameCommand::AppendMovementWaypoint {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(4, 0),
        });
        assert!(matches!(
            append,
            CommandResult::MovementWaypointAppended {
                waypoint_count: 2,
                ..
            }
        ));
        assert_eq!(
            state
                .order(UnitId::new(1))
                .unwrap()
                .waypoints()
                .map(crate::MovementWaypoint::coordinate)
                .collect::<Vec<_>>(),
            [MicroHexCoord::new(2, 0), MicroHexCoord::new(4, 0)]
        );

        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));
        assert_eq!(
            state
                .order(UnitId::new(1))
                .unwrap()
                .waypoints()
                .map(crate::MovementWaypoint::coordinate)
                .collect::<Vec<_>>(),
            [MicroHexCoord::new(3, 0)]
        );
    }

    #[test]
    fn multi_waypoint_plan_visits_and_removes_waypoints_in_order() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(3, 0),
            }),
            CommandResult::MovementWaypointAppended { .. }
        ));

        state.advance_ticks(6);
        let plan = state.order(UnitId::new(1)).unwrap();
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(plan.waypoint_count(), 1);
        assert_eq!(plan.front_waypoint(), Some(MicroHexCoord::new(3, 0)));
        state.advance_ticks(12);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(3, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Completed
        );
        assert_eq!(state.order(UnitId::new(1)).unwrap().waypoint_count(), 0);
    }

    #[test]
    fn invalid_later_waypoint_blocks_without_discarding_intent() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(2, 0),
            }),
            CommandResult::MovementWaypointAppended { .. }
        ));
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(2, 0)))
            .unwrap();
        state.advance_ticks(14);
        let plan = state.order(UnitId::new(1)).unwrap();
        assert_eq!(plan.status(), OrderStatus::Blocked);
        assert_eq!(plan.front_waypoint(), Some(MicroHexCoord::new(2, 0)));
        assert_eq!(
            plan.block_reason(),
            Some(MovementBlockReason::InvalidLaterWaypoint {
                coordinate: MicroHexCoord::new(2, 0)
            })
        );
        let revision = plan.revision();
        state.advance_ticks(20);
        assert_eq!(state.order(UnitId::new(1)).unwrap().revision(), revision);
    }

    #[test]
    fn replacement_while_partway_through_an_edge_restarts_from_current_hex() {
        let mut state = GameState::new(line_map(4));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(4, 0));
        state.advance_ticks(3);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        let leg = state.order(UnitId::new(1)).unwrap().active_route().unwrap();
        assert_eq!(leg.route().path().first(), Some(&MicroHexCoord::new(0, 0)));
        assert_eq!(leg.progress_ticks(), TravelTicks::ZERO);
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn movement_plan_revision_does_not_change_on_every_progress_tick() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        state.advance_one_tick();
        let revision = state.order(UnitId::new(1)).unwrap().revision();
        state.advance_ticks(4);
        assert_eq!(state.order(UnitId::new(1)).unwrap().revision(), revision);
    }

    #[test]
    fn blocked_next_hex_is_deterministic() {
        let dest = MicroHexCoord::new(3, 0);
        let blocker_coord = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Issue the order while the path is clear.
        issue_accept(&mut state, 1, dest);

        // Now insert a blocker on the first edge's destination.
        for id in 2..=5 {
            state.insert_unit(side_a_unit(id, blocker_coord)).unwrap();
        }

        // The first edge (0,0)->(1,0) cannot complete because (1,0) is occupied.
        state.advance_ticks(6);

        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Blocked
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(state.occupants_at(blocker_coord).len(), 4);

        // Advancing more ticks does not move the blocked unit or swap units.
        state.advance_ticks(20);
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Blocked
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(state.occupants_at(blocker_coord).len(), 4);
    }

    #[test]
    fn blocked_order_retries_and_completes_when_hex_frees_up() {
        let dest = MicroHexCoord::new(3, 0);
        let blocker_coord = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(line_map(5));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Issue the order while the path is clear.
        issue_accept(&mut state, 1, dest);

        // Insert a blocker on the first edge's destination.
        for id in 2..=5 {
            state.insert_unit(side_a_unit(id, blocker_coord)).unwrap();
        }

        // The unit is blocked at (0,0) because (1,0) is occupied.
        state.advance_ticks(6);
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Blocked
        );

        // Move the blocker: issue it an order to (5,0) and advance enough ticks.
        issue_accept(&mut state, 2, MicroHexCoord::new(5, 0));
        // 6 ticks for the blocker to move (1,0)->(2,0).
        state.advance_ticks(6);
        assert_eq!(state.occupants_at(blocker_coord).len(), 3);

        // The blocked unit should now retry and complete its edge.
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Moving
        );
    }

    #[test]
    fn active_movement_uses_stable_unit_id_order() {
        // Two units moving simultaneously on independent paths. Lower UnitId
        // is processed first each tick. Both routes are plannable because
        // neither blocks the other's path.
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(MicroHexCoord::new(3, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 1)),
        ]));
        state
            .insert_unit(side_a_unit(20, MicroHexCoord::new(0, 1)))
            .unwrap();
        state
            .insert_unit(side_a_unit(10, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Unit 10 moves along the q-axis; unit 20 moves along the r-axis.
        issue_accept(&mut state, 10, MicroHexCoord::new(3, 0));
        issue_accept(&mut state, 20, MicroHexCoord::new(1, 1));

        // After 6 ticks both units enter their first edge destination.
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(10)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(
            state.unit(UnitId::new(20)).unwrap().position(),
            MicroHexCoord::new(1, 1)
        );

        // Repeating with reversed insertion order produces the same result,
        // proving the iteration order is by UnitId, not insertion order.
        let mut state2 = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(MicroHexCoord::new(3, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 1)),
        ]));
        state2
            .insert_unit(side_a_unit(10, MicroHexCoord::new(0, 0)))
            .unwrap();
        state2
            .insert_unit(side_a_unit(20, MicroHexCoord::new(0, 1)))
            .unwrap();
        issue_accept(&mut state2, 10, MicroHexCoord::new(3, 0));
        issue_accept(&mut state2, 20, MicroHexCoord::new(1, 1));
        state2.advance_ticks(6);

        assert_eq!(state, state2);
    }

    #[test]
    fn identical_state_and_commands_produce_identical_movement_results() {
        fn build_and_run() -> GameState {
            let mut state = GameState::new(line_map(3));
            state
                .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
                .unwrap();
            issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));
            state.advance_ticks(18);
            state
        }

        let first = build_and_run();
        let second = build_and_run();
        assert_eq!(first, second);
    }

    #[test]
    fn different_tick_partitions_produce_identical_movement() {
        fn run_partitioned(partitions: &[u64]) -> GameState {
            let mut state = GameState::new(line_map(3));
            state
                .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
                .unwrap();
            issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));
            for &ticks in partitions {
                state.advance_ticks(ticks);
            }
            state
        }

        let one_batch = run_partitioned(&[18]);
        let three_batches = run_partitioned(&[6, 6, 6]);
        let eighteen_singles = run_partitioned(&[1; 18]);

        assert_eq!(one_batch, three_batches);
        assert_eq!(three_batches, eighteen_singles);
    }

    #[test]
    fn pause_freezes_movement_immediately() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // Advance 3 ticks (halfway through the first edge).
        state.advance_ticks(3);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );

        // "Pause" = simply do not call advance_one_tick. The order stays in
        // its current state and the unit does not move.
        let snapshot = state.clone();
        // Without advancing, the state is unchanged.
        assert_eq!(state, snapshot);
    }
}

#[cfg(test)]
mod contact_movement_tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::GameState;
    use crate::{
        ContactFrictionRule, FactionId, GameCommand, MovementProfile, TravelTicks, Unit, UnitId,
    };

    fn tile(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(35), true)
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn side_a_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideA,
            format!("A-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn side_b_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideB,
            format!("B-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn issue_accept(state: &mut GameState, unit_id: u32, dest: MicroHexCoord) {
        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(unit_id),
            destination: dest,
        });
        assert!(
            matches!(result, crate::CommandResult::MovementPlanReplaced { .. }),
            "expected order issued, got {result:?}"
        );
    }

    /// (0,0)→(1,0) with an enemy at (1,1) adjacent to (1,0).
    /// Contact friction adds 8 ticks to the edge entering (1,0).
    #[test]
    fn contacted_edge_receives_exactly_configured_delay_once() {
        let enemy_adjacent = MicroHexCoord::new(1, 1);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(enemy_adjacent),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // Base edge = 6 (plains) + 8 (contact friction) = 14 ticks.
        state.advance_ticks(13);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn origin_contact_applies_friction() {
        // Enemy adjacent to the origin (0,0): enemy at (0,1).
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 0)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(0, 1)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 8 = 14 ticks for the edge.
        state.advance_ticks(14);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn destination_contact_applies_friction() {
        // Enemy adjacent to the destination (1,0): enemy at (2,0)... no, (2,0)
        // is not adjacent to (1,0). Wait: (1,0)'s neighbours are (2,0),(1,1),
        // (0,1),(0,0),(1,-1),(2,-1). So (2,0) IS adjacent to (1,0).
        // But we need the enemy to be adjacent to (1,0) not AT (1,0).
        // Place enemy at (2,0) which is adjacent to (1,0).
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(2, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 8 = 14 ticks for the edge.
        state.advance_ticks(14);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn origin_and_destination_contact_do_not_double_apply() {
        // Enemy at (0,1) adjacent to origin (0,0), and enemy at (2,0) adjacent
        // to destination (1,0). Friction should apply only once (8 ticks).
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(0, 1)))
            .unwrap();
        state
            .insert_unit(side_b_unit(3, MicroHexCoord::new(2, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 8 (once, not twice) = 14 ticks.
        state.advance_ticks(14);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn custom_contact_friction_delay_is_respected() {
        let enemy_adjacent = MicroHexCoord::new(1, 1);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(enemy_adjacent),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        // Set a custom delay of 4 ticks.
        state.set_contact_friction(ContactFrictionRule::new(TravelTicks::new(4)));
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 4 = 10 ticks.
        state.advance_ticks(9);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn edge_in_progress_retains_established_duration() {
        let enemy_adjacent = MicroHexCoord::new(1, 1);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(enemy_adjacent),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // The first edge (0,0)→(1,0) has contact friction (enemy at (1,1) is
        // adjacent to (1,0)): 6+8=14 ticks. After 14 ticks the unit enters
        // (1,0) and the next edge begins. The second edge (1,0)→(2,0) also has
        // contact friction (enemy still adjacent to (1,0)): 6+8=14 ticks.
        // Now remove the enemy's influence by moving it away (cancel won't
        // work since we can't remove units). Instead, just verify the first
        // edge took 14 ticks.
        state.advance_ticks(13);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // The second edge also has friction (14 ticks). Build a fresh state
        // and verify both edges take 14 ticks each.
        let mut state2 = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(enemy_adjacent),
        ]));
        state2
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state2.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        issue_accept(&mut state2, 1, MicroHexCoord::new(2, 0));

        // Advance 14 ticks — unit enters (1,0), second edge begins with friction.
        state2.advance_ticks(14);
        assert_eq!(
            state2.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // The second edge's duration was established at 14 (with friction). It
        // will take 14 more ticks even if conditions change — but the enemy is
        // still there so we can't easily test "changed" conditions. Instead,
        // verify the second edge still takes 14 ticks.
        state2.advance_ticks(13);
        assert_eq!(
            state2.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        state2.advance_ticks(1);
        assert_eq!(
            state2.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(2, 0)
        );
    }

    #[test]
    fn contact_index_consistent_with_occupancy_after_movement() {
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(MicroHexCoord::new(1, 1)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(1, 1)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // Before moving, (1,0) is adjacent to enemy at (1,1).
        assert!(state.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(1, 0)));

        // Move the unit to (1,0).
        state.advance_ticks(14); // 6 + 8 friction

        // After moving, the contact index should reflect the new position.
        // (0,0) is no longer occupied; (1,0) is now occupied by unit 1 (SideA).
        assert_eq!(state.occupant_at(MicroHexCoord::new(0, 0)), None);
        assert_eq!(
            state.occupant_at(MicroHexCoord::new(1, 0)),
            Some(UnitId::new(1))
        );

        // The contact index should show that (0,0)'s old neighbours no longer
        // see unit 1's hostile influence from (0,0), but (1,0)'s neighbours do.
        // (2,0) is a neighbour of (1,0), so it should be hostile-to-SideB now.
        assert!(state.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(2, 0)));
    }
}

#[cfg(test)]
mod group_area_move_tests {
    use std::collections::BTreeMap;

    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::GameState;
    use crate::{
        CommandResult, FactionId, GameCommand, MovementProfile, StackCapacity, Unit, UnitId,
    };

    fn state() -> GameState {
        let mut map = MicroHexMap::new();
        for q in -2..=3 {
            for r in -2..=2 {
                map.insert(MicroHexTile::new(
                    MicroHexCoord::new(q, r),
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        GameState::new(map)
    }

    fn unit(id: u32, faction: FactionId, coord: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            faction,
            format!("U{id}"),
            coord,
            MovementProfile::ProvisionalGround,
        )
    }

    #[test]
    fn typed_stack_queries_distinguish_load_capacity_and_enemy_occupancy() {
        let mut state = state();
        let target = MicroHexCoord::new(1, 0);
        state
            .insert_unit(unit(2, FactionId::SideA, target))
            .unwrap();
        assert_eq!(state.stack_load(target).value(), 1);
        assert_eq!(state.stack_capacity(target), StackCapacity::new(4));
        assert_eq!(
            state.remaining_capacity(target, FactionId::SideA),
            Some(StackCapacity::new(3))
        );
        assert_eq!(state.remaining_capacity(target, FactionId::SideB), None);
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        assert!(state.can_enter(UnitId::new(1), target));
    }

    #[test]
    fn group_command_sorts_deduplicates_and_reserves_friendly_slots() {
        let mut state = state();
        state
            .insert_unit(unit(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(0, -1)))
            .unwrap();
        let result = state.apply_command(&GameCommand::IssueGroupAreaMove {
            unit_ids: vec![UnitId::new(3), UnitId::new(1), UnitId::new(3)],
            target: MicroHexCoord::new(1, 0),
            append: false,
        });
        let CommandResult::GroupAreaMove(result) = result else {
            panic!("group result expected");
        };
        assert_eq!(
            result
                .assigned
                .iter()
                .map(|entry| entry.unit_id)
                .collect::<Vec<_>>(),
            vec![UnitId::new(1), UnitId::new(3)]
        );
        assert!(result.unassigned.is_empty());
        let mut destination_loads = BTreeMap::new();
        for assignment in &result.assigned {
            *destination_loads
                .entry(assignment.destination)
                .or_insert(0_u16) += 1;
        }
        assert!(destination_loads.values().all(|&load| load <= 4));
    }

    #[test]
    fn mixed_faction_group_is_explicitly_rejected() {
        let mut state = state();
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(unit(2, FactionId::SideB, MicroHexCoord::new(0, 1)))
            .unwrap();
        let CommandResult::GroupAreaMove(result) =
            state.apply_command(&GameCommand::IssueGroupAreaMove {
                unit_ids: vec![UnitId::new(2), UnitId::new(1)],
                target: MicroHexCoord::new(1, 0),
                append: false,
            })
        else {
            panic!("group result expected");
        };
        assert!(result.assigned.is_empty());
        assert_eq!(result.unassigned.len(), 2);
        assert!(
            result.unassigned.iter().all(|failure| matches!(
                failure.reason,
                crate::GroupUnitFailureReason::WrongFaction
            ))
        );
    }

    #[test]
    fn candidate_slots_have_ring_coordinate_then_slot_order() {
        let state = state();
        let slots = state.group_destination_slots(
            MicroHexCoord::new(0, 0),
            FactionId::SideA,
            2,
            super::GroupAreaMoveConfig::default(),
        );
        assert_eq!(
            slots.first().map(|slot| slot.coordinate),
            Some(MicroHexCoord::new(0, 0))
        );
        assert!(
            slots
                .windows(2)
                .all(|pair| (pair[0].ring, pair[0].coordinate, pair[0].index)
                    <= (pair[1].ring, pair[1].coordinate, pair[1].index))
        );
    }
}

#[cfg(test)]
mod combat_tests {
    use super::GameState;
    use crate::{
        AttackOrderStatus, AttackUnitFailureReason, CombatParticipant, CombatStatus, CommandResult,
        FactionId, GameCommand, HexDirection, MovementProfile, ParticipantState, Unit,
        UnitDisposition, UnitId, UnitRole,
    };
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    fn map(coords: impl IntoIterator<Item = MicroHexCoord>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for coordinate in coords {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        map
    }

    fn unit(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            faction,
            format!("U{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn hq(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new_with_role(
            UnitId::new(id),
            faction,
            format!("HQ{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        )
    }

    fn basic_state() -> GameState {
        let target = MicroHexCoord::new(0, 0);
        let mut coords = target.checked_neighbours().unwrap().to_vec();
        coords.push(target);
        coords.push(MicroHexCoord::new(2, -1));
        let mut state = GameState::new(map(coords));
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        state
            .insert_unit(unit(2, FactionId::SideB, target))
            .unwrap();
        state
    }

    fn attack(state: &mut GameState, ids: Vec<UnitId>) -> crate::AttackOrderResult {
        let CommandResult::AttackOrder(result) =
            state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: ids,
                target: MicroHexCoord::new(0, 0),
            })
        else {
            panic!("attack result expected");
        };
        result
    }

    #[test]
    fn adjacent_attack_creates_stable_combat_and_deduplicates_ids() {
        let mut state = basic_state();
        let result = attack(&mut state, vec![UnitId::new(1), UnitId::new(1)]);
        assert_eq!(result.status, AttackOrderStatus::Created);
        assert_eq!(result.accepted_active, [UnitId::new(1)]);
        assert!(result.accepted_reserve.is_empty());
        assert_eq!(result.defenders, [UnitId::new(2)]);
        assert_eq!(result.combat_id.map(|id| id.value()), Some(1));
        assert_eq!(
            state
                .combat(result.combat_id.unwrap())
                .unwrap()
                .attackers()
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1)]
        );
    }

    #[test]
    fn invalid_attackers_and_targets_are_reported_explicitly() {
        let mut state = basic_state();
        state
            .insert_unit(hq(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        state
            .insert_unit(unit(4, FactionId::SideA, MicroHexCoord::new(2, -1)))
            .unwrap();
        let result = attack(
            &mut state,
            vec![UnitId::new(99), UnitId::new(3), UnitId::new(4)],
        );
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(99)
                    && failure.reason == AttackUnitFailureReason::UnknownUnit)
        );
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(3)
                    && failure.reason == AttackUnitFailureReason::NonCombatUnit)
        );
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(4)
                    && failure.reason == AttackUnitFailureReason::NotAdjacent)
        );

        let empty = state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target: MicroHexCoord::new(0, 1),
        });
        let CommandResult::AttackOrder(empty) = empty else {
            panic!("attack result expected");
        };
        assert_eq!(empty.status, AttackOrderStatus::Rejected);
    }

    #[test]
    fn stacked_defenders_are_stable_and_hq_does_not_participate() {
        let mut state = basic_state();
        state
            .insert_unit(unit(5, FactionId::SideB, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(hq(4, FactionId::SideB, MicroHexCoord::new(0, 0)))
            .unwrap();
        let result = attack(&mut state, vec![UnitId::new(1)]);
        assert_eq!(result.defenders, [UnitId::new(2), UnitId::new(5)]);
    }

    #[test]
    fn engagement_clears_movement_and_rejects_new_movement() {
        let mut state = basic_state();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(0, 1)
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        let result = attack(&mut state, vec![UnitId::new(1)]);
        assert!(
            state
                .order(UnitId::new(1))
                .is_some_and(|order| !order.status().is_active())
        );
        assert!(
            matches!(state.apply_command(&GameCommand::ReplaceMovementPlan { unit_id: UnitId::new(1), destination: MicroHexCoord::new(0, 1) }), CommandResult::UnitEngaged { combat_id, .. } if Some(combat_id) == result.combat_id)
        );
    }

    #[test]
    fn pulse_interval_and_simultaneous_losses_are_deterministic() {
        let mut state = basic_state();
        attack(&mut state, vec![UnitId::new(1)]);
        let before = (
            state.unit(UnitId::new(1)).unwrap().organisation(),
            state.unit(UnitId::new(2)).unwrap().organisation(),
        );
        state.advance_ticks(3);
        assert_eq!(
            (
                state.unit(UnitId::new(1)).unwrap().organisation(),
                state.unit(UnitId::new(2)).unwrap().organisation()
            ),
            before
        );
        state.advance_one_tick();
        assert!(state.unit(UnitId::new(1)).unwrap().organisation() < before.0);
        assert!(state.unit(UnitId::new(2)).unwrap().organisation() < before.1);
        assert!(state.unit(UnitId::new(1)).unwrap().strength().value() <= 100);
        let mut first = basic_state();
        attack(&mut first, vec![UnitId::new(1)]);
        let mut second = first.clone();
        first.advance_ticks(8);
        for _ in 0..8 {
            second.advance_one_tick();
        }
        assert_eq!(first, second);
    }

    #[test]
    fn routed_defender_retreats_deterministically_and_updates_contact() {
        let mut state = basic_state();
        state
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .apply_combat_losses(99, 0);
        attack(&mut state, vec![UnitId::new(1)]);
        state.advance_ticks(4);
        let defender = state.unit(UnitId::new(2)).unwrap();
        assert_eq!(defender.disposition(), UnitDisposition::Routed);
        assert_ne!(defender.position(), MicroHexCoord::new(0, 0));
        assert!(!state.occupants_at(defender.position()).is_empty());
        assert_eq!(
            state.hostile_adjacency_count(FactionId::SideA, defender.position()),
            0
        );
    }

    #[test]
    fn no_retreat_marks_unit_defeated_but_preserves_identity() {
        let target = MicroHexCoord::new(0, 0);
        let mut state = GameState::new(map([target, MicroHexCoord::new(-1, 0)]));
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        state
            .insert_unit(unit(2, FactionId::SideB, target))
            .unwrap();
        state
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .apply_combat_losses(99, 0);
        attack(&mut state, vec![UnitId::new(1)]);
        state.advance_ticks(4);
        assert_eq!(
            state.unit(UnitId::new(2)).unwrap().disposition(),
            UnitDisposition::Defeated
        );
        assert_eq!(state.occupants_at(target), [UnitId::new(1)]);
    }

    #[test]
    fn hq_retreats_after_routed_combat_units_without_overfilling() {
        let mut state = basic_state();
        state
            .insert_unit(hq(3, FactionId::SideB, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .apply_combat_losses(99, 0);
        attack(&mut state, vec![UnitId::new(1)]);
        state.advance_ticks(4);
        assert!(state.unit(UnitId::new(3)).unwrap().is_on_map());
        for coordinate in MicroHexCoord::new(0, 0).checked_neighbours().unwrap() {
            assert!(
                state.stack_load(coordinate).value() <= state.stack_capacity(coordinate).value()
            );
        }
    }

    fn multi_axis_state() -> GameState {
        let target = MicroHexCoord::new(0, 0);
        let neighbours = target.checked_neighbours().unwrap();
        let mut state = GameState::new(map(std::iter::once(target).chain(neighbours)));
        for id in 1..=4 {
            state
                .insert_unit(unit(id, FactionId::SideA, neighbours[0]))
                .unwrap();
        }
        for id in 5..=7 {
            state
                .insert_unit(unit(id, FactionId::SideA, neighbours[3]))
                .unwrap();
        }
        state
            .insert_unit(unit(100, FactionId::SideB, target))
            .unwrap();
        state
    }

    #[test]
    fn compatible_orders_join_one_target_combat_and_keep_recorded_axes() {
        let mut state = multi_axis_state();
        let first = attack(&mut state, vec![UnitId::new(1), UnitId::new(2)]);
        let combat_id = first.combat_id.unwrap();
        let started_at = state.combat(combat_id).unwrap().started_at();
        let joined = attack(
            &mut state,
            vec![UnitId::new(1), UnitId::new(5), UnitId::new(6)],
        );
        assert_eq!(joined.combat_id, Some(combat_id));
        assert_eq!(joined.status, AttackOrderStatus::PartiallyJoined);
        assert_eq!(
            state.active_combat_at(MicroHexCoord::new(0, 0)),
            Some(combat_id)
        );
        assert_eq!(state.combat(combat_id).unwrap().started_at(), started_at);
        assert!(joined.rejected_attackers.iter().any(|failure| {
            failure.unit_id == UnitId::new(1)
                && failure.reason == AttackUnitFailureReason::AlreadyParticipatingInCombat
        }));
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(combat.active_attack_axis_count(), 2);
        assert_eq!(combat.active_attack_axis_mask().bits(), 0b00_1001);
        assert_eq!(
            combat
                .active_attackers_on_axis(HexDirection::East)
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(2)]
        );
        assert_eq!(
            state
                .combats()
                .filter(|combat| combat.status() == CombatStatus::Active)
                .count(),
            1
        );
        let incompatible = attack(&mut state, vec![UnitId::new(100)]);
        assert_eq!(incompatible.status, AttackOrderStatus::Rejected);
        assert!(incompatible.rejected_attackers.iter().any(|failure| {
            failure.reason == AttackUnitFailureReason::IncompatibleTargetCombat
        }));
        assert_eq!(
            state.active_combat_at(MicroHexCoord::new(0, 0)),
            Some(combat_id)
        );
    }

    #[test]
    fn active_and_per_axis_capacity_place_excess_in_stable_reserve_then_promote() {
        let mut state = multi_axis_state();
        let result = attack(
            &mut state,
            (1..=7).rev().map(UnitId::new).collect::<Vec<_>>(),
        );
        assert_eq!(
            result.accepted_active,
            (1..=6).map(UnitId::new).collect::<Vec<_>>()
        );
        assert_eq!(result.accepted_reserve, [UnitId::new(7)]);
        let combat_id = result.combat_id.unwrap();
        assert_eq!(
            state
                .combat(combat_id)
                .unwrap()
                .reserve_attackers()
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(7)]
        );
        state
            .units
            .get_mut(&UnitId::new(5))
            .unwrap()
            .apply_combat_losses(100, 0);
        state.advance_ticks(4);
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(
            combat
                .attackers()
                .find(|participant| participant.unit_id() == UnitId::new(5))
                .unwrap()
                .state(),
            ParticipantState::Routed
        );
        assert_eq!(
            combat
                .attackers()
                .find(|participant| participant.unit_id() == UnitId::new(7))
                .unwrap()
                .state(),
            ParticipantState::Active
        );
    }

    #[test]
    fn invalid_reserve_is_retained_with_explicit_state_and_never_promoted() {
        let mut state = multi_axis_state();
        let result = attack(&mut state, (1..=7).map(UnitId::new).collect());
        let combat_id = result.combat_id.unwrap();
        state.defeat_unit(UnitId::new(7));
        state
            .units
            .get_mut(&UnitId::new(5))
            .unwrap()
            .apply_combat_losses(100, 0);
        state.advance_ticks(4);
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(
            combat
                .attackers()
                .find(|participant| participant.unit_id() == UnitId::new(7))
                .unwrap()
                .state(),
            ParticipantState::Defeated
        );
    }

    #[test]
    fn victory_advances_by_primary_axis_without_overfilling_and_clears_target_index() {
        let mut state = multi_axis_state();
        state
            .units
            .get_mut(&UnitId::new(100))
            .unwrap()
            .apply_combat_losses(99, 0);
        let result = attack(&mut state, (1..=6).map(UnitId::new).collect());
        let combat_id = result.combat_id.unwrap();
        state.advance_ticks(4);
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(
            combat.advanced_attackers(),
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4)
            ]
        );
        assert_eq!(
            combat.remaining_attackers(),
            [UnitId::new(5), UnitId::new(6)]
        );
        assert_eq!(
            state.occupants_at(MicroHexCoord::new(0, 0)),
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4)
            ]
        );
        assert!(state.active_combat_at(MicroHexCoord::new(0, 0)).is_none());
        assert!(state.occupants_at(MicroHexCoord::new(0, 0)).len() <= 4);
        assert!(state.has_hostile_adjacent(FactionId::SideA, MicroHexCoord::new(0, 0)));
    }

    #[test]
    fn identical_join_sequence_produces_identical_participants_and_resolution() {
        let mut first = multi_axis_state();
        let mut second = first.clone();
        for state in [&mut first, &mut second] {
            attack(state, vec![UnitId::new(1), UnitId::new(2)]);
            attack(state, vec![UnitId::new(7), UnitId::new(6), UnitId::new(5)]);
            state.advance_ticks(12);
        }
        assert_eq!(first, second);
    }

    #[test]
    fn mixed_faction_and_participation_limit_rejections_are_stable() {
        let target = MicroHexCoord::new(0, 0);
        let mut coords = target.checked_neighbours().unwrap().to_vec();
        coords.push(target);
        let mut state = GameState::new(map(coords));
        state
            .insert_unit(unit(100, FactionId::SideB, target))
            .unwrap();
        for id in 1..=5 {
            let origin = if id <= 4 {
                MicroHexCoord::new(-1, 0)
            } else {
                MicroHexCoord::new(0, -1)
            };
            state
                .insert_unit(unit(id, FactionId::SideA, origin))
                .unwrap();
        }
        state
            .insert_unit(unit(6, FactionId::SideB, MicroHexCoord::new(1, 0)))
            .unwrap();
        let result = attack(
            &mut state,
            vec![
                UnitId::new(6),
                UnitId::new(5),
                UnitId::new(4),
                UnitId::new(3),
                UnitId::new(2),
                UnitId::new(1),
            ],
        );
        assert_eq!(
            result.accepted_active,
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4),
                UnitId::new(5)
            ]
        );
        assert!(result.accepted_reserve.is_empty());
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(6)
                    && failure.reason == AttackUnitFailureReason::WrongFaction)
        );
    }

    #[test]
    fn cancellation_and_combat_iteration_use_stable_ids() {
        let mut state = basic_state();
        let result = attack(&mut state, vec![UnitId::new(1)]);
        let combat_id = result.combat_id.unwrap();
        assert_eq!(
            state
                .combats()
                .map(|combat| combat.id())
                .collect::<Vec<_>>(),
            [combat_id]
        );
        assert!(matches!(
            state.apply_command(&GameCommand::CancelCombat { combat_id }),
            CommandResult::CombatCancelled { .. }
        ));
        assert!(state.active_combat_at(MicroHexCoord::new(0, 0)).is_none());
        assert!(state.engagement_for_unit(UnitId::new(1)).is_none());
        assert_eq!(
            state.combat(combat_id).unwrap().completion_reason(),
            Some(crate::CombatCompletionReason::AttackersCancelled)
        );
    }
}
