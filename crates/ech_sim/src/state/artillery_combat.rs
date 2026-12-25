//! Material and crew inputs for the existing combat pulse. Range, support
//! policy, command relationships and scheduling are handled by the allocator.
use super::*;
use crate::BattalionType;

const MINIMUM_CREW_BASIS_POINTS: u16 = 2_500;

/// Shared command inputs for estimates and execution. V1 is deliberately
/// neutral. Future rules must supply retained, own-side observations here.
struct SupportFactors {
    commander_percent: u8,
    staff_percent: u8,
    observation_percent: u8,
    communications_percent: u8,
}

impl SupportFactors {
    const fn for_battalion(_state: &GameState, _id: UnitId) -> Self {
        Self {
            commander_percent: 100,
            staff_percent: 100,
            observation_percent: 100,
            communications_percent: 100,
        }
    }
    fn product(self) -> u128 {
        [
            self.commander_percent,
            self.staff_percent,
            self.observation_percent,
            self.communications_percent,
        ]
        .into_iter()
        .map(u128::from)
        .product()
    }
    const DENOMINATOR: u128 = 100 * 100 * 100 * 100;
}

impl artillery::ArtilleryRecord {
    /// Accept at most one point from this cycle's actual supply delivery.
    /// The caller deducts the same point from the destination supply stock.
    pub(super) fn accept_ammunition_point(&mut self, capacity: u16) -> bool {
        if self.ammunition >= capacity || self.ammunition_resupplied != self.supply_spent {
            return false;
        }
        let Some(total) = self.ammunition_resupplied.checked_add(1) else {
            return false;
        };
        self.ammunition += 1;
        self.ammunition_resupplied = total;
        self.supply_spent = total;
        true
    }
}

fn crew_basis_points(unit: &Unit) -> u16 {
    unit.combat_staffing_basis_points().unwrap_or_else(|| {
        (u32::from(unit.strength().value()) * 10_000
            / u32::from(unit.maximum_strength().value()).max(1)) as u16
    })
}

impl GameState {
    pub(super) fn artillery_crew_block(&self, unit: &Unit) -> Option<&'static str> {
        if !unit.is_organised_combat_unit() || crew_basis_points(unit) < MINIMUM_CREW_BASIS_POINTS {
            Some("Insufficient organised crew")
        } else if self.supply.config.is_some()
            && self
                .supply
                .stocks
                .get(&unit.id())
                .is_none_or(|s| s.stock == 0)
        {
            Some("Out of supply")
        } else {
            None
        }
    }

    /// Read-only value for both estimates and admitted support. Round only
    /// once after combining all factors, including the existing supply scale.
    pub(super) fn artillery_attack_value(&self, id: UnitId) -> u32 {
        let Some(record) = self.artillery.records.get(&id) else {
            return 0;
        };
        let Some(unit) = self.unit(id) else {
            return 0;
        };
        let Some(class) = unit.battalion_type().and_then(BattalionType::artillery) else {
            return 0;
        };
        if record.ammunition < class.ammunition_per_pulse
            || record.operational_guns == 0
            || self.artillery_crew_block(unit).is_some()
        {
            return 0;
        }
        let numerator = u128::from(class.firepower)
            * u128::from(record.operational_guns)
            * u128::from(crew_basis_points(unit))
            * u128::from(unit.organisation().value())
            * u128::from(self.supply.modifiers(unit).0)
            * SupportFactors::for_battalion(self, id).product();
        let denominator = u128::from(class.authorised_guns)
            * u128::from(unit.maximum_organisation().value())
            * 10_000
            * 10_000
            * SupportFactors::DENOMINATOR;
        numerator
            .div_ceil(denominator.max(1))
            .min(u128::from(class.firepower)) as u32
    }

    /// Charge the entire mission or leave both counters untouched.
    pub(super) fn spend_artillery_ammunition(&mut self, id: UnitId) -> bool {
        let Some(class) = self
            .unit(id)
            .and_then(Unit::battalion_type)
            .and_then(BattalionType::artillery)
        else {
            return false;
        };
        let Some(record) = self.artillery.records.get_mut(&id) else {
            return false;
        };
        let Some(remaining) = record.ammunition.checked_sub(class.ammunition_per_pulse) else {
            return false;
        };
        let Some(total) = record
            .ammunition_spent
            .checked_add(u64::from(class.ammunition_per_pulse))
        else {
            return false;
        };
        record.ammunition = remaining;
        record.ammunition_spent = total;
        true
    }

    /// Carry fractional losses between direct combat pulses. Personnel
    /// replacement never increases the number of surviving guns or sets.
    pub(super) fn apply_artillery_gun_losses(&mut self, id: UnitId, strength_loss: u16) {
        if strength_loss == 0 {
            return;
        }
        if self.equipment_enabled() {
            self.lose_equipment(id, strength_loss);
            return;
        }
        if self.artillery.records.is_empty() {
            return;
        }
        let Some(record) = self.artillery.records.get_mut(&id) else {
            return;
        };
        let Some(unit) = self.units.get(&id) else {
            return;
        };
        let Some(kind) = unit.battalion_type() else {
            return;
        };
        let Some(authorised) = kind
            .artillery()
            .map(|class| class.authorised_guns)
            .or_else(|| kind.support().map(|class| class.authorised_equipment))
        else {
            return;
        };
        let scaled =
            u32::from(record.gun_loss_remainder) + u32::from(strength_loss) * u32::from(authorised);
        let maximum = u32::from(unit.maximum_strength().value()).max(1);
        record.operational_guns =
            u32::from(record.operational_guns).saturating_sub(scaled / maximum) as u8;
        record.gun_loss_remainder = if record.operational_guns > 0 {
            (scaled % maximum) as u16
        } else {
            0
        };
    }
}

#[cfg(test)]
mod tests;
