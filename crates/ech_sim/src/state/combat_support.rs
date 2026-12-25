//! Local anti-tank support modifies only the armoured contribution to
//! ordinary direct attack. The estimator and combat pulse share one choice.

use super::*;
use crate::{ArtilleryPhase, BattalionType};

/// Embedded weapons of participating infantry Regiments share a single
/// allowance. No extra physical Battalion or transferable inventory exists.
const ORGANIC_AT_LIMIT: u32 = 2;
const MAX_ARMOUR_REDUCTION_PERCENT: u32 = 50;

impl GameState {
    /// One ready source at most per side. Recovery immediately excludes
    /// that source from other combats processed on the same tick.
    pub(super) fn anti_tank_pulse(
        &mut self,
        target: MicroHexCoord,
        allies: &[UnitId],
        enemies: &[UnitId],
    ) -> (u32, Option<UnitId>) {
        let result = self.estimate_anti_tank(target, allies, enemies);
        if let Some(id) = result.1 {
            self.spend_support_duty(id);
        }
        result
    }

    /// Callers supply active participants, or only observed opponents for
    /// a planning estimate. Never search enemy positions for extra targets.
    pub(super) fn estimate_anti_tank(
        &self,
        target: MicroHexCoord,
        allies: &[UnitId],
        enemies: &[UnitId],
    ) -> (u32, Option<UnitId>) {
        if !self.has_specialists() {
            return (0, None);
        }
        let Some(side) = allies
            .first()
            .and_then(|id| self.unit(*id))
            .map(Unit::faction)
        else {
            return (0, None);
        };
        let armour: u32 = enemies
            .iter()
            .filter_map(|&id| self.unit(id))
            .filter(|unit| {
                unit.faction() != side
                    && unit.is_organised_combat_unit()
                    && unit
                        .battalion_type()
                        .is_some_and(BattalionType::is_armoured)
            })
            .map(|unit| {
                // The defending stack does not enter the target. The
                // attackers pay the actual terrain and river penalties.
                if unit.position() == target {
                    self.aggregate_unit_combat_value(&[unit.id()], true)
                } else {
                    self.aggregate_attacker_value(&[unit.id()], target)
                }
            })
            .sum();
        let limit = armour.saturating_mul(MAX_ARMOUR_REDUCTION_PERCENT) / 100;
        if limit == 0 {
            return (0, None);
        }
        let organic = allies
            .iter()
            .filter_map(|&id| self.unit(id))
            .filter(|unit| unit.faction() == side)
            .map(|unit| self.regimental_anti_tank(unit))
            .max()
            .unwrap_or_default();
        if limit <= organic {
            return (limit, None);
        }

        // At most seven bounded stacks. The same specialist may fight
        // directly OR assist its effective command, never both.
        let best = std::iter::once(target)
            .chain(target.checked_neighbours().into_iter().flatten())
            .flat_map(|cell| self.occupants_at(cell))
            .filter_map(|&id| {
                let unit = self.unit(id)?;
                if unit.faction() != side || unit.battalion_type()?.support()?.anti_tank == 0 {
                    return None;
                }
                let status = self.support_status(id)?;
                if status.phase != ArtilleryPhase::Ready {
                    return None;
                }
                let power = if allies.contains(&id) {
                    // A direct attack order authorises using the unit's own
                    // weapons in that battle, without lending it elsewhere.
                    if self
                        .engagement_for_unit(id)
                        .is_some_and(|battle| self.active_combat_at(target) != Some(battle))
                    {
                        return None;
                    }
                    self.support_capacity(id)
                } else {
                    if status.unavailable.is_some()
                        || self.engagement_for_unit(id).is_some()
                        || self.defensive_manual(id)
                        || self.mission_owns_unit(id)
                        || self.coherent_reserve_holds(id)
                        || !self.supports_participants(id, allies)
                    {
                        return None;
                    }
                    status.capacity
                };
                (power > 0).then_some((power, Reverse(id)))
            })
            .max();
        match best {
            Some((power, Reverse(id))) => ((organic + u32::from(power)).min(limit), Some(id)),
            None => (organic, None),
        }
    }

    fn regimental_anti_tank(&self, unit: &Unit) -> u32 {
        if !matches!(
            unit.battalion_type(),
            Some(BattalionType::Infantry | BattalionType::MotorisedInfantry)
        ) || self.artillery_crew_block(unit).is_some()
        {
            return 0;
        }
        let Some(leaf) = self.oob.battalion_formation_for_unit(unit.id()) else {
            return 0;
        };
        if !leaf.is_active()
            || self.branch_handoff_pending(leaf.id())
            || self
                .oob
                .effective_parent(leaf.id(), self.clock.elapsed())
                .is_none_or(|regiment| {
                    !regiment.is_active()
                        || regiment.kind() != FormationKind::Regiment
                        || regiment.faction() != unit.faction()
                })
        {
            return 0;
        }
        let current = self.aggregate_unit_combat_value(&[unit.id()], true);
        let full = u32::from(unit.combat_profile().attack()).max(1);
        (current * ORGANIC_AT_LIMIT)
            .div_ceil(full)
            .min(ORGANIC_AT_LIMIT)
    }
}

#[cfg(test)]
mod tests;
