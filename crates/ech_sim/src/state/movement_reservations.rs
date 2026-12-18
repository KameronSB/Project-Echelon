use std::collections::{BTreeMap, BTreeSet};

use ech_core::MicroHexCoord;

use crate::{MovementOrder, UnitId};

/// Derived final-waypoint index. Each active plan contributes at most one
/// reservation, independent of occupancy, capacity, and its execution status
/// within the active lifecycle.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct MovementReservations {
    by_destination: BTreeMap<MicroHexCoord, BTreeSet<UnitId>>,
    by_unit: BTreeMap<UnitId, MicroHexCoord>,
}

impl MovementReservations {
    pub(super) fn synchronize(&mut self, unit: UnitId, destination: Option<MicroHexCoord>) {
        if self.by_unit.get(&unit).copied() == destination {
            return;
        }
        if let Some(previous) = self.by_unit.remove(&unit)
            && let Some(ids) = self.by_destination.get_mut(&previous)
        {
            ids.remove(&unit);
            if ids.is_empty() {
                self.by_destination.remove(&previous);
            }
        }
        if let Some(cell) = destination {
            self.by_unit.insert(unit, cell);
            self.by_destination.entry(cell).or_default().insert(unit);
        }
    }

    pub(super) fn rebuild(orders: &BTreeMap<UnitId, MovementOrder>) -> Self {
        let mut index = Self::default();
        for (&id, order) in orders {
            if order.status().is_active() {
                index.synchronize(id, order.destination());
            }
        }
        index
    }

    pub(super) fn ids_at(&self, cell: MicroHexCoord) -> impl Iterator<Item = UnitId> + '_ {
        self.by_destination
            .get(&cell)
            .into_iter()
            .flatten()
            .copied()
    }
}
