//! Aggregate supply industry. The country balance remains the only spendable stock.
use crate::{CountryId, CountryState, GameState, MINUTES_PER_SIMULATION_TICK};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod equipment;
pub use equipment::*;

const DAY: u64 = 1440 / MINUTES_PER_SIMULATION_TICK;

/// Version 10 Free Play production rule, in supply points per factory-day.
pub const FREE_PLAY_SUPPLY_RATE: u32 = 600;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
/// Outcome of setting an absolute supply allocation.
pub enum AllocationResult {
    Applied(u32),
    CountryRequired,
    Unavailable,
    AboveCapacity,
}

/// Actual credits and national debits, excluding local consumption.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct SupplyFlow {
    pub produced: u64,
    pub delivered: u64,
}

impl SupplyFlow {
    pub fn net(self) -> i128 {
        i128::from(self.produced) - i128::from(self.delivered)
    }
}

/// Immutable view of one country's current allocation and trailing day.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProductionReport {
    pub capacity: u32,
    /// Factories producing supply.
    pub assigned: u32,
    /// Factories assigned to any equipment line, including stalled lines.
    pub equipment_assigned: u32,
    pub daily_rate: u32,
    pub total_produced: u64,
    pub recent: SupplyFlow,
    pub observed_ticks: u64,
    pub stable_ticks: u64,
    pub delivery_cycles: u8,
}

impl ProductionReport {
    pub fn unassigned(self) -> u32 {
        self.capacity - self.assigned - self.equipment_assigned
    }
    pub fn daily_output(self) -> u64 {
        u64::from(self.assigned) * u64::from(self.daily_rate)
    }

    /// Days at observed net draw. Require a full day of deliveries and a stable allocation.
    pub fn endurance_days(self, stock: u64) -> Option<f64> {
        let draw = self.recent.delivered.checked_sub(self.recent.produced)?;
        (self.stable_ticks == DAY
            && self.delivery_cycles == 24
            && draw > 0
            && self.recent.produced == self.daily_output())
        .then(|| stock as f64 / draw as f64)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Industry {
    assigned: u32,
    rate: u32,
    remainder: u64,
    last_change: u64,
    // Rolling observations are reconciled with the fixed ring on restore.
    recent: SupplyFlow,
    delivery_cycles: u8,
    pub(crate) produced: u64,
    // Fixed history avoids variable-length allocations on decode.
    history: [[SupplyFlow; 4]; 24],
}

pub(crate) type Production = BTreeMap<CountryId, Industry>;

impl Industry {
    fn recent(&self) -> Option<SupplyFlow> {
        self.history
            .iter()
            .flatten()
            .try_fold(SupplyFlow::default(), |sum, f| {
                Some(SupplyFlow {
                    produced: sum.produced.checked_add(f.produced)?,
                    delivered: sum.delivered.checked_add(f.delivered)?,
                })
            })
    }

    pub(crate) fn valid(&self, country: &CountryState, tick: u64) -> bool {
        let maximum = u64::from(country.military_factories) * u64::from(self.rate);
        self.rate == FREE_PLAY_SUPPLY_RATE
            && self.assigned <= country.military_factories
            && self.last_change <= tick
            && self.remainder < DAY
            && self.delivery_cycles as usize
                == self
                    .history
                    .iter()
                    .flatten()
                    .filter(|f| f.delivered > 0)
                    .count()
            && self.recent() == Some(self.recent)
            && u128::from(self.produced) * u128::from(DAY) + u128::from(self.remainder)
                <= u128::from(tick) * u128::from(maximum)
            && self.history.iter().flatten().enumerate().all(|(i, flow)| {
                flow.produced <= maximum.div_ceil(DAY)
                    && ((i as u64) < tick || *flow == SupplyFlow::default())
            })
            && self.recent.produced <= self.produced
            && self.recent.delivered <= country.delivered_supply()
            && (tick > DAY
                || (self.recent.produced == self.produced
                    && self.recent.delivered == country.delivered_supply()))
    }

    fn slot(&mut self, tick: u64) -> &mut SupplyFlow {
        let index = ((tick - 1) % DAY) as usize;
        &mut self.history[index / 4][index % 4]
    }

    fn credit(&mut self, country: &mut CountryState, tick: u64) {
        let numerator =
            u128::from(self.assigned) * u128::from(self.rate) + u128::from(self.remainder);
        self.remainder = (numerator % u128::from(DAY)) as u64;
        // Keep lifetime funds representable, including future debits.
        let room = u64::MAX - country.initial_supply - self.produced;
        let actual = room.min((numerator / u128::from(DAY)) as u64);
        country.national_supply += actual;
        self.produced += actual;
        let old = *self.slot(tick);
        self.recent.produced = self.recent.produced - old.produced + actual;
        self.recent.delivered -= old.delivered;
        self.delivery_cycles -= u8::from(old.delivered > 0);
        *self.slot(tick) = SupplyFlow {
            produced: actual,
            delivered: 0,
        };
    }

    pub(crate) fn record_delivery(&mut self, tick: u64, amount: u64) {
        if amount > 0 && self.slot(tick).delivered == 0 {
            self.delivery_cycles += 1;
        }
        self.slot(tick).delivered += amount;
        self.recent.delivered += amount;
    }
}

impl GameState {
    pub(crate) fn initialise_production(&mut self, rate: u32) {
        self.production = self
            .countries
            .entries
            .iter()
            .map(|(&id, c)| {
                (
                    id,
                    Industry {
                        rate,
                        assigned: c.military_factories,
                        remainder: 0,
                        last_change: 0,
                        recent: SupplyFlow::default(),
                        delivery_cycles: 0,
                        produced: 0,
                        history: Default::default(),
                    },
                )
            })
            .collect();
    }

    /// Constant work after country lookup, including while paused.
    pub fn production_report(&self, id: CountryId) -> Option<ProductionReport> {
        let industry = self.production.get(&id)?;
        Some(ProductionReport {
            capacity: self.country(id)?.military_factories,
            assigned: industry.assigned,
            equipment_assigned: self.equipment_assigned(id),
            daily_rate: industry.rate,
            total_produced: industry.produced,
            recent: industry.recent,
            delivery_cycles: industry.delivery_cycles,
            stable_ticks: (self.clock().elapsed().value() - industry.last_change).min(DAY),
            observed_ticks: self.clock().elapsed().value().min(DAY),
        })
    }

    pub(crate) fn allocate_supply(
        &mut self,
        actor: Option<CountryId>,
        assigned: u32,
    ) -> AllocationResult {
        let Some(id) = actor else {
            return AllocationResult::CountryRequired;
        };
        let Some(country) = self.countries.entries.get(&id) else {
            return AllocationResult::Unavailable;
        };
        let tick = self.clock().elapsed().value();
        let limit = country
            .military_factories
            .saturating_sub(self.equipment_assigned(id));
        let Some(industry) = self.production.get_mut(&id) else {
            return AllocationResult::Unavailable;
        };
        if assigned > limit {
            return AllocationResult::AboveCapacity;
        }
        if assigned != industry.assigned {
            industry.last_change = tick;
            industry.assigned = assigned;
        }
        AllocationResult::Applied(assigned)
    }

    pub(crate) fn produce_supply(&mut self) {
        let tick = self.clock().elapsed().value();
        for (id, industry) in &mut self.production {
            if let Some(country) = self.countries.entries.get_mut(id) {
                industry.credit(country, tick);
            }
        }
        self.produce_equipment(tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FactionId, RiverCrossings, build_northern_italy_free_play};
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};

    #[test]
    fn production_rejects_forged_progress_allocation_history_and_ownership() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let crossings = RiverCrossings::test_environment(&map, &[]);
        let mut game = build_northern_italy_free_play(map, crossings).unwrap();
        game.advance_ticks(100);
        let a = game.unique_country_for_faction(FactionId::SideA).unwrap();
        game.validate_countries().unwrap();
        for corrupt in [
            (|p: &mut Industry| p.remainder = DAY) as fn(&mut Industry),
            |p| p.rate += 1,
            |p| p.assigned += 1,
            |p| p.recent.produced += 1,
            |p| p.produced += 1,
            |p| p.last_change = 101,
            |p| p.delivery_cycles = 0,
            |p| p.history[0][0].delivered = u64::MAX,
        ] {
            let mut invalid = game.clone();
            corrupt(invalid.production.get_mut(&a).unwrap());
            assert!(invalid.validate_countries().is_err());
        }
        game.production.remove(&a);
        assert!(game.validate_countries().is_err());
    }
}
