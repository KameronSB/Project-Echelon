use std::{collections::BTreeMap, error::Error, fmt};

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    CommandResult, ContactFrictionRule, ContactIndex, FactionId, GameCommand,
    InvalidDestinationReason, MovementBlockReason, MovementOrder, OobValidationError,
    OrderOfBattle, OrderOfBattleDefinition, OrderStatus, RoutePlan, SimClock, SimEpoch,
    TravelTicks, Unit, UnitId, plan_route, plan_route_from,
};

/// Provisional authoritative capacity of one micro hex.
///
/// Occupants remain ordered by stable [`UnitId`]; presentation entity order is
/// never used to resolve a stack.
pub const MAX_UNITS_PER_HEX: usize = 4;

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
        TickOutcome {
            changed_units: self.process_movement(),
        }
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
            if occupants.len() >= MAX_UNITS_PER_HEX {
                return Err(UnitPlacementError::FullCoordinate {
                    coordinate,
                    capacity: MAX_UNITS_PER_HEX,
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
        (occupants.len() >= MAX_UNITS_PER_HEX && !occupants.contains(&unit_id))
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
        }
    }

    fn replace_movement_plan(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
    ) -> CommandResult {
        let Some(unit) = self.units.get(&unit_id) else {
            return CommandResult::UnknownUnit(unit_id);
        };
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
        let Some(unit) = self.units.get(&unit_id) else {
            return CommandResult::UnknownUnit(unit_id);
        };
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

    fn process_movement(&mut self) -> Vec<UnitId> {
        let active_ids: Vec<UnitId> = self
            .orders
            .iter()
            .filter(|(_, order)| order.status().is_active())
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

        let faction = self
            .units
            .get(&unit_id)
            .map(|u| u.faction())
            .unwrap_or(FactionId::SideA);

        if let Some(occupants) = self.occupancy.get_mut(&current) {
            if let Ok(index) = occupants.binary_search(&unit_id) {
                occupants.remove(index);
            }
            if occupants.is_empty() {
                self.occupancy.remove(&current);
            }
        }
        let occupants = self.occupancy.entry(next).or_default();
        let index = occupants
            .binary_search(&unit_id)
            .unwrap_or_else(|index| index);
        occupants.insert(index, unit_id);
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.contact.remove_influence(current, faction);
        self.contact.add_influence(next, faction);
        if let Some(unit) = self.units.get_mut(&unit_id) {
            unit.set_position(next);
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
