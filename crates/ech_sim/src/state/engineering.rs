//! Local field engineering and passive air-defence observations. Support is
//! charged only by the movement and combat executors, never during a query.
use super::*;
use crate::SupportStatus;

#[cfg(test)]
mod tests;

/// A physical Battalion's current capability, reserved for a future air model.
/// No target, operating radius, air mission or success probability is implied.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AirDefenceStatus {
    pub rated: u16,
    pub available: u16,
    pub support: SupportStatus,
}

/// V2 balance values. Both effects scale linearly with the same 0..100 rating.
const CROSSING_RELIEF_PERCENT: u64 = 50;
pub(super) const PREPARED_DEFENCE_POINTS: u32 = 4;

impl GameState {
    /// Shares physical inventory, readiness and command authority with ground
    /// support. Observing a rating cannot create an air engagement.
    #[must_use]
    pub fn air_defence_status(&self, id: UnitId) -> Option<AirDefenceStatus> {
        let rated = self.unit(id)?.battalion_type()?.support()?.air_defence;
        if rated == 0 {
            return None;
        }
        let support = self.support_status(id)?;
        Some(AirDefenceStatus {
            rated,
            available: support.capacity.min(rated),
            support,
        })
    }

    /// One recipient per ready engineer. Prefer the engineer's own stack for
    /// crossings, then the lowest stable eligible ID in the adjacent six
    /// stacks for defensive preparation. No knowledge of enemy orders or
    /// hypothetical combat participants enters this choice.
    fn engineering_assignment(&self, id: UnitId) -> Option<(UnitId, u16)> {
        let engineer = self.unit(id)?;
        let rating = engineer.battalion_type()?.support()?.engineering;
        if rating == 0 {
            return None;
        }
        let status = self.support_status(id)?;
        let capacity = status.capacity.min(rating).min(100);
        if capacity == 0 || status.assignment.is_none() {
            return None;
        }
        let candidate = |cell| {
            self.occupants_at(cell).iter().copied().find(|&other| {
                self.unit(other).is_some_and(|u| {
                    u.faction() == engineer.faction()
                        && u.is_organised_combat_unit()
                        && u.battalion_type().is_some_and(|kind| {
                            kind.support().is_none() && kind.artillery().is_none()
                        })
                }) && self.supports_participants(id, &[other])
            })
        };
        let origin = engineer.position();
        let recipient = candidate(origin).or_else(|| {
            origin
                .checked_neighbours()?
                .into_iter()
                .filter_map(candidate)
                .min()
        })?;
        Some((recipient, capacity))
    }

    /// The current local recipient, for inspection only. A crossing or a
    /// defensive exchange must still satisfy its own eligibility conditions.
    #[must_use]
    pub fn engineering_recipient(&self, id: UnitId) -> Option<UnitId> {
        self.engineering_assignment(id)
            .map(|(recipient, _)| recipient)
    }

    /// Return the discount and its one source together. A representative in a
    /// shared formation field must never pass its discount on to other units.
    pub(crate) fn crossing_assistance(
        &self,
        id: UnitId,
        source: MicroHexCoord,
        surcharge: TravelTicks,
    ) -> Option<(TravelTicks, UnitId)> {
        if surcharge == TravelTicks::ZERO
            || !self.has_specialists()
            || self.unit(id)?.position() != source
            || self.order(id).is_some_and(|order| {
                order.status().is_active()
                    && (order.march_pace().is_some()
                        || order.front_entry_cause() == Some(UnitEntryCause::Redeployment)
                        || matches!(
                            order.source(),
                            MovementPlanSource::FormationRelocation { .. }
                        ))
            })
        {
            return None;
        }
        let (capacity, Reverse(provider)) = self
            .occupants_at(source)
            .iter()
            .filter_map(|&provider| {
                let (recipient, capacity) = self.engineering_assignment(provider)?;
                (recipient == id).then_some((capacity, Reverse(provider)))
            })
            .max()?;
        let saved = surcharge.value() * CROSSING_RELIEF_PERCENT * u64::from(capacity) / 10_000;
        (saved > 0).then_some((TravelTicks::new(saved), provider))
    }

    /// Charge at the exact point where execution freezes the new edge price.
    /// Subsequent recovery, expiry, blockage and reload keep that countdown.
    pub(super) fn begin_supported_edge(
        &mut self,
        id: UnitId,
        changed: &mut Vec<UnitId>,
    ) -> TravelTicks {
        if self.has_specialists()
            && self.river_crossings.enabled()
            && let Some(order) = self.order(id)
            && order.march_pace().is_none()
            && order.front_entry_cause() != Some(UnitEntryCause::Redeployment)
            && let Some(leg) = order.active_route()
            && let Some(next) = leg.next_coordinate()
            && let Some(cost) = self.adjacent_travel_cost(id, leg.current_coordinate(), next)
        {
            if let Some(provider) = cost.engineer {
                self.spend_support_duty(provider);
                changed.push(provider);
            }
            return cost.total;
        }
        self.compute_edge_duration_for_order(id)
    }

    /// One prepared position on controlled ground. An engineer remains out
    /// of direct combat. If multiple teams can assist, higher capacity wins,
    /// then lower stable ID. No defence credit goes to attackers or reserves.
    pub(super) fn prepared_defence(
        &self,
        target: MicroHexCoord,
        defenders: &[UnitId],
    ) -> (u32, Option<UnitId>) {
        if defenders.is_empty() || !self.has_specialists() {
            return (0, None);
        }
        let Some(TerritorialControl::Controlled(side)) = self.control_at(target) else {
            return (0, None);
        };
        let best = target
            .checked_neighbours()
            .into_iter()
            .flatten()
            .flat_map(|cell| self.occupants_at(cell))
            .filter_map(|&id| {
                if self.unit(id)?.faction() != side {
                    return None;
                }
                let (recipient, capacity) = self.engineering_assignment(id)?;
                if !defenders.contains(&recipient)
                    || self.unit(recipient)?.position() != target
                    || self.active_movement_order_ids.contains(&recipient)
                {
                    return None;
                }
                Some((capacity, Reverse(id)))
            })
            .max();
        let Some((capacity, Reverse(id))) = best else {
            return (0, None);
        };
        let points = PREPARED_DEFENCE_POINTS * u32::from(capacity) / 100;
        (points, (points > 0).then_some(id))
    }
}
