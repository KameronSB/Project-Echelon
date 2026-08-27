use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{InvalidDestinationReason, PlannedRoute, SimTick, UnitId};

/// Authoritative command issued by a human or future AI caller.
///
/// Commands use only authoritative IDs and coordinates and contain no Bevy
/// types. The same command API serves both human input and future AI
/// decision-making, so neither caller needs a second movement implementation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameCommand {
    /// Orders `unit_id` to move along a freshly planned route to `destination`.
    ///
    /// Issuing a new valid order to a unit that already has one replaces the
    /// old order deterministically. The command does not move the unit
    /// immediately; movement executes through authoritative tick advancement.
    IssueMovementOrder {
        unit_id: UnitId,
        destination: MicroHexCoord,
    },
    /// Cancels `unit_id`'s active movement order, leaving the unit in its
    /// current authoritative hex.
    CancelMovementOrder { unit_id: UnitId },
}

/// Explicit deterministic outcome of applying a [`GameCommand`].
///
/// Commands never fail silently. Every failure carries enough information for
/// a human or AI caller to understand why the order was rejected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CommandResult {
    /// A movement order was accepted and stored. The unit has not moved yet.
    MovementOrderIssued {
        unit_id: UnitId,
        route: PlannedRoute,
        issued_at: SimTick,
    },
    /// A movement order was cancelled. The unit remains at `coordinate`.
    MovementOrderCancelled {
        unit_id: UnitId,
        coordinate: MicroHexCoord,
    },
    /// A cancel command targeted a unit with no active order.
    NoActiveOrder(UnitId),
    /// The command referenced a unit that does not exist.
    UnknownUnit(UnitId),
    /// The destination is not a valid map location for movement.
    InvalidDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
        reason: InvalidDestinationReason,
    },
    /// The destination is occupied by a friendly unit, so ordinary movement
    /// is blocked under the one-unit-per-hex rule.
    BlockedDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
        occupant: UnitId,
    },
    /// The destination is occupied by a hostile unit. Combat movement is not
    /// implemented, so ordinary movement is rejected and no order is stored.
    EnemyOccupiedDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
        occupant: UnitId,
    },
    /// The destination is valid and unoccupied but no route reaches it
    /// within the planning horizon or the reachable component is disconnected.
    UnreachableDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
    },
    /// The destination equals the unit's current coordinate, so no order is
    /// stored and the unit stays where it is.
    DestinationEqualsOrigin {
        unit_id: UnitId,
        destination: MicroHexCoord,
    },
}

/// Lifecycle of an authoritative movement order.
///
/// Orders progress through a small deterministic state machine driven by
/// per-tick movement execution.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum OrderStatus {
    /// The order has been accepted but no movement tick has been consumed yet.
    /// This is the status of an order issued while the simulation is paused,
    /// before the first running tick processes it.
    Waiting,
    /// The unit is consuming movement ticks on the current route edge.
    Moving,
    /// The next route edge could not be entered because its destination hex
    /// is occupied. The order retries each tick using an occupancy lookup
    /// and completes the edge once the hex is free.
    Blocked,
    /// The unit has reached the order's destination. Terminal.
    Completed,
    /// The order was cancelled by command. Terminal.
    Cancelled,
}

impl OrderStatus {
    /// Returns `true` when the order still has work to perform or retry.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Waiting | Self::Moving | Self::Blocked)
    }

    /// Returns `true` when the order has reached a terminal state.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }
}

/// Authoritative movement-order state.
///
/// Contains only simulation data: no Bevy entities, transforms, world-space
/// positions, floating-point interpolation values, frame delta, or rendered
/// route entities. A route is calculated when the order is issued and consumed
/// during execution; pathfinding is not repeated per simulation tick.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MovementOrder {
    unit_id: UnitId,
    route: PlannedRoute,
    /// Index of the route edge the unit is currently traversing. Edge `i`
    /// connects `path[i]` to `path[i + 1]`. When `edge_index` equals
    /// `path.len() - 1`, the unit has reached the destination.
    edge_index: usize,
    /// Ticks remaining on the current edge. When this reaches zero the edge
    /// completes and the unit enters the next hex atomically.
    ticks_remaining_on_edge: crate::TravelTicks,
    /// Total movement ticks consumed so far across all edges of this order.
    progress_ticks: crate::TravelTicks,
    /// Absolute simulation tick at which the order was issued.
    issued_at: SimTick,
    status: OrderStatus,
}

impl MovementOrder {
    /// Creates a freshly accepted order in the [`OrderStatus::Waiting`] state.
    #[must_use]
    pub(crate) fn new(unit_id: UnitId, route: PlannedRoute, issued_at: SimTick) -> Self {
        Self {
            unit_id,
            route,
            edge_index: 0,
            ticks_remaining_on_edge: crate::TravelTicks::ZERO,
            progress_ticks: crate::TravelTicks::ZERO,
            issued_at,
            status: OrderStatus::Waiting,
        }
    }

    #[must_use]
    pub const fn unit_id(&self) -> UnitId {
        self.unit_id
    }

    #[must_use]
    pub fn route(&self) -> &PlannedRoute {
        &self.route
    }

    #[must_use]
    pub const fn edge_index(&self) -> usize {
        self.edge_index
    }

    #[must_use]
    pub const fn ticks_remaining_on_edge(&self) -> crate::TravelTicks {
        self.ticks_remaining_on_edge
    }

    #[must_use]
    pub const fn progress_ticks(&self) -> crate::TravelTicks {
        self.progress_ticks
    }

    #[must_use]
    pub const fn issued_at(&self) -> SimTick {
        self.issued_at
    }

    #[must_use]
    pub const fn status(&self) -> OrderStatus {
        self.status
    }

    /// Returns the coordinate the unit currently occupies according to this
    /// order. This is `path[edge_index]` and always equals the authoritative
    /// unit position while the order is active.
    #[must_use]
    pub fn current_coordinate(&self) -> MicroHexCoord {
        self.route.path()[self.edge_index]
    }

    /// Returns the order's final destination coordinate.
    #[must_use]
    pub fn destination(&self) -> MicroHexCoord {
        *self
            .route
            .path()
            .last()
            .expect("a planned route has at least one coordinate")
    }

    /// Returns the remaining path coordinates from the unit's current position
    /// to the destination, inclusive of the current coordinate.
    #[must_use]
    pub fn remaining_path(&self) -> &[MicroHexCoord] {
        &self.route.path()[self.edge_index..]
    }

    /// Returns the estimated remaining travel duration for this order.
    ///
    /// For a waiting order this is the full route duration. For a moving order
    /// it is the ticks remaining on the current edge plus the full duration of
    /// every later edge. Edge durations here use the terrain/elevation cost
    /// without re-evaluating contact friction, matching the estimate shown at
    /// issue time; contact changes can alter later edge durations (documented).
    #[must_use]
    pub fn estimated_remaining(&self, state: &crate::GameState) -> crate::TravelTicks {
        let path = self.route.path();
        let mut total = self.ticks_remaining_on_edge;
        let unit = state.unit(self.unit_id);
        for edge in self.edge_index + 1..path.len() {
            if let Some(unit) = unit
                && let (Some(src), Some(dst)) =
                    (state.map().get(path[edge - 1]), state.map().get(path[edge]))
            {
                total = total
                    .checked_add(unit.movement_profile().adjacent_entry_duration(src, dst))
                    .unwrap_or(total);
            }
        }
        total
    }

    /// Returns `true` when this order has remaining edges to traverse.
    #[must_use]
    pub fn has_remaining_edges(&self) -> bool {
        self.edge_index < self.route.path().len() - 1
    }

    /// Returns the next coordinate the unit will enter, or `None` at the
    /// destination.
    #[must_use]
    pub fn next_coordinate(&self) -> Option<MicroHexCoord> {
        let path = self.route.path();
        path.get(self.edge_index + 1).copied()
    }

    // --- Mutators used by movement execution (crate-private) ---

    pub(crate) fn set_status(&mut self, status: OrderStatus) {
        self.status = status;
    }

    pub(crate) fn set_ticks_remaining_on_edge(&mut self, ticks: crate::TravelTicks) {
        self.ticks_remaining_on_edge = ticks;
    }

    pub(crate) fn decrement_edge_tick(&mut self) {
        self.ticks_remaining_on_edge =
            crate::TravelTicks::new(self.ticks_remaining_on_edge.value().saturating_sub(1));
        self.progress_ticks =
            crate::TravelTicks::new(self.progress_ticks.value().saturating_add(1));
    }

    pub(crate) fn advance_edge(&mut self) {
        self.edge_index += 1;
    }
}
