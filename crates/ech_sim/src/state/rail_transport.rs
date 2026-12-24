//! Strategic redeployment. The physical unit remains authoritative. Each ticket
//! leases at most one station or edge and owns just one future event. Tickets
//! in a subordinate batch share a route, while contacts and blocked stacks
//! affect only the individuals concerned.
use super::*;
use crate::{RailEdgeId, RailError, RailNodeId, RailRoute};
use serde::{Deserialize, Serialize};

mod admission;
mod execution;
#[cfg(test)]
mod tests;
mod validation;

const HANDLING: u64 = 2;
const RETRY: u64 = 4;
const MAX_GROUND_TICKS: u64 = 512;
// Admission is immediate, but country-scale dispatches must not start tens
// of thousands of local marches on one simulation tick.
const ASSEMBLY_STARTS_PER_TICK: usize = 192;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RailPhase {
    Assembly,
    Queued,
    Loading,
    Transit,
    Unloading,
    Reassembly,
}

impl fmt::Display for RailPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Assembly => "March to station",
            Self::Queued => "Queued",
            Self::Loading => "Loading",
            Self::Transit => "In transit",
            Self::Unloading => "Unloading",
            Self::Reassembly => "Reassembling",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RailRefusal {
    Unavailable,
    Engaged,
    Inactive,
    NoRailway,
    FriendlyGround,
    NoStation,
    NoRoute,
    StationFull,
    EdgeFull,
    GroundBlocked,
    Closed,
    Unloading,
    DispatchQueue,
}

impl fmt::Display for RailRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "Select an active, unrouted unit",
            Self::Engaged => "Wait until combat ends",
            Self::Inactive => "No active rail order",
            Self::NoRailway => "No railway in this scenario",
            Self::FriendlyGround => "Choose friendly, traversable ground",
            Self::NoStation => "Move closer to a friendly station",
            Self::NoRoute => "Choose a destination on a connected, open line",
            Self::StationFull => "Waiting for a platform",
            Self::EdgeFull => "Waiting for track capacity",
            Self::GroundBlocked => "Clear space at the station or destination",
            Self::Closed => "Line interrupted. Restore access or cancel",
            Self::Unloading => "Wait until unloading finishes",
            Self::DispatchQueue => "Waiting for assembly slot",
        })
    }
}

impl From<RailError> for RailRefusal {
    fn from(error: RailError) -> Self {
        match error {
            RailError::NoRailway => Self::NoRailway,
            RailError::InvalidOrigin | RailError::InvalidDestination => Self::FriendlyGround,
            RailError::NoEmbarkation | RailError::NoDisembarkation => Self::NoStation,
            _ => Self::NoRoute,
        }
    }
}

/// One entry per distinct requested unit, sorted by stable identity.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RailReceipt {
    pub accepted: Vec<UnitId>,
    pub excluded: Vec<(UnitId, RailRefusal)>,
}

/// Current order. A completed or cancelled ticket leaves a manual hold.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RailTransport {
    pub unit_id: UnitId,
    pub target: MicroHexCoord,
    pub phase: RailPhase,
    /// Lower bound at the most recent event. Waiting for access adds delay.
    pub eta_ticks: u64,
    pub waiting: Option<RailRefusal>,
    pub cancelling: bool,
    /// Stable for the lifetime of this group. No new OOB entity is created.
    pub batch: u64,
    route: u64,
    /// Index of the last confirmed railway node.
    cursor: usize,
    /// A committed segment cannot change destination in mid-journey.
    redirect: Option<u64>,
    assembly_slot: Option<MicroHexCoord>,
    edge: Option<RailEdgeId>,
    platform: Option<RailNodeId>,
    unstarted: bool,
    updated: u64,
    due: u64,
}

impl RailTransport {
    /// Estimated remaining duration without any later delays.
    pub fn remaining_ticks(&self, now: SimTick) -> u64 {
        self.eta_ticks
            .saturating_sub(now.value().saturating_sub(self.updated))
            .max(self.due.saturating_sub(now.value()))
    }

    fn aboard(&self) -> bool {
        matches!(self.phase, RailPhase::Transit | RailPhase::Unloading)
    }
}

/// Constant-time view of the event scheduler. Transit includes unloading.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RailTransportStats {
    pub active: usize,
    pub queued: usize,
    pub transit: usize,
    pub batches: usize,
    pub due: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct RailTransportState {
    active: BTreeMap<UnitId, RailTransport>,
    routes: BTreeMap<u64, RailRoute>,
    sequence: u64,
    #[serde(skip)]
    index: NonAuthoritative<RailIndex>,
}

/// Every entry can be reconstructed solely from the active tickets.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct RailIndex {
    revision: u64,
    due: BTreeSet<(u64, UnitId)>,
    assembly: BTreeMap<u64, usize>,
    available: BTreeSet<u64>,
    edges: BTreeMap<RailEdgeId, usize>,
    stations: BTreeMap<RailNodeId, usize>,
    references: BTreeMap<u64, usize>,
    batches: BTreeMap<u64, usize>,
    transit: usize,
    queued: usize,
}

fn count<K: Ord + Copy>(map: &mut BTreeMap<K, usize>, key: K, add: bool) {
    if add {
        *map.entry(key).or_default() += 1;
    } else if let Some(n) = map.get_mut(&key) {
        *n -= 1;
        if *n == 0 {
            map.remove(&key);
        }
    }
}

impl RailIndex {
    /// Fill the next tick or a slot freed by cancellation. Select
    /// from the ordered index in logarithmic time even after a mass order.
    fn first_assembly_tick(&self, next: u64) -> u64 {
        if self.assembly.get(&next).copied().unwrap_or_default() < ASSEMBLY_STARTS_PER_TICK {
            return next;
        }
        self.available.first().copied().unwrap_or_else(|| {
            self.assembly
                .last_key_value()
                .map_or(next, |(&last, _)| last.saturating_add(1))
        })
    }

    fn track(&mut self, t: &RailTransport, add: bool) {
        let slot = (t.due, t.unit_id);
        if t.unstarted {
            count(&mut self.assembly, t.due, add);
            if self
                .assembly
                .get(&t.due)
                .is_some_and(|&n| n < ASSEMBLY_STARTS_PER_TICK)
            {
                self.available.insert(t.due);
            } else {
                self.available.remove(&t.due);
            }
        }
        let queued = usize::from(
            t.phase == RailPhase::Queued || t.waiting == Some(RailRefusal::DispatchQueue),
        );
        if add {
            self.due.insert(slot);
            self.transit += usize::from(t.aboard());
            self.queued += queued;
        } else {
            self.due.remove(&slot);
            self.transit -= usize::from(t.aboard());
            self.queued -= queued;
        }
        count(&mut self.batches, t.batch, add);
        count(&mut self.references, t.route, add);
        if let Some(id) = t.redirect {
            count(&mut self.references, id, add);
        }
        if let Some(id) = t.edge {
            count(&mut self.edges, id, add);
        }
        if let Some(id) = t.platform {
            count(&mut self.stations, id, add);
        }
    }
}

impl RailTransportState {
    fn allocate(&mut self) -> u64 {
        self.sequence = self.sequence.saturating_add(1);
        self.sequence
    }

    fn take(&mut self, id: UnitId) -> Option<RailTransport> {
        let ticket = self.active.remove(&id)?;
        self.index.track(&ticket, false);
        Some(ticket)
    }

    fn put(&mut self, ticket: RailTransport) {
        self.index.track(&ticket, true);
        self.active.insert(ticket.unit_id, ticket);
    }

    fn retire(&mut self, old: &RailTransport) {
        for id in [Some(old.route), old.redirect].into_iter().flatten() {
            if !self.index.references.contains_key(&id) {
                self.routes.remove(&id);
            }
        }
        if self.active.is_empty() {
            self.sequence = 0;
        }
        self.index.revision = self.index.revision.saturating_add(1);
    }
}

impl GameState {
    /// Effective roster, including physical passengers away from the map.
    pub fn rail_order_units(&self, formation: FormationId) -> Vec<UnitId> {
        self.player_order_units(formation)
    }

    pub fn rail_transport(&self, id: UnitId) -> Option<&RailTransport> {
        self.rail_transport.active.get(&id)
    }

    pub fn rail_transports(&self) -> impl Iterator<Item = &RailTransport> {
        self.rail_transport.active.values()
    }

    pub fn rail_transport_route(&self, id: UnitId) -> Option<&RailRoute> {
        let ticket = self.rail_transport(id)?;
        self.rail_transport
            .routes
            .get(&ticket.redirect.unwrap_or(ticket.route))
    }

    pub fn rail_transport_revision(&self) -> u64 {
        self.rail_transport.index.revision
    }

    pub fn rail_station_load(&self, id: RailNodeId) -> u16 {
        self.rail_transport
            .index
            .stations
            .get(&id)
            .copied()
            .unwrap_or_default() as u16
    }

    pub fn rail_edge_load(&self, id: RailEdgeId) -> u16 {
        self.rail_transport
            .index
            .edges
            .get(&id)
            .copied()
            .unwrap_or_default() as u16
    }

    pub fn rail_transport_stats(&self) -> RailTransportStats {
        let index = &self.rail_transport.index;
        RailTransportStats {
            active: self.rail_transport.active.len(),
            queued: index.queued,
            transit: index.transit,
            batches: index.batches.len(),
            due: index.due.len(),
        }
    }

    pub(crate) fn rail_transport_active(&self) -> bool {
        !self.rail_transport.active.is_empty()
    }

    /// Only an admitted physical replacement owns the unit now. Rejected
    /// members of a group retain both the ticket and the current ground leg.
    pub(crate) fn rail_manual_result(&mut self, result: &CommandResult) {
        if !self.rail_transport_active() {
            return;
        }
        match result {
            CommandResult::MovementPlanReplaced { unit_id, .. }
            | CommandResult::MovementWaypointAppended { unit_id, .. }
            | CommandResult::MovementPlanCleared { unit_id, .. }
            | CommandResult::DestinationIntentSet { unit_id, .. }
            | CommandResult::DestinationIntentAppended { unit_id, .. }
            | CommandResult::NoMovementPlan(unit_id) => self.abandon_ground_rail(*unit_id),
            CommandResult::GroupAreaMove(group) | CommandResult::GroupAreaAdvance(group) => {
                for member in &group.assigned {
                    self.abandon_ground_rail(member.unit_id);
                }
            }
            CommandResult::AttackOrder(attack) => {
                for id in attack.accepted_attackers() {
                    self.abandon_ground_rail(id);
                }
            }
            _ => {}
        }
    }

    /// The caller has already admitted a new ordinary physical order or defeat.
    /// Never clear a replacement movement plan from this cleanup path.
    pub(crate) fn abandon_ground_rail(&mut self, id: UnitId) {
        if self
            .rail_transport(id)
            .is_some_and(|ticket| !ticket.aboard())
            && let Some(ticket) = self.rail_transport.take(id)
        {
            self.rail_transport.retire(&ticket);
        }
    }
}
