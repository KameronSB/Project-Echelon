//! Basic Supply v1: one abstract integer resource, never a transit simulation.
use std::collections::BTreeMap;

use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};

use crate::{FactionId, SimTick, Unit, UnitId, UnitRole};

pub const MAX_SUPPLY_SOURCES: usize = 8;
pub const MAX_SUPPLY_UNITS: usize = 65_536;
pub const SUPPLY_RATION_SCALE: i64 = 1_000_000;

/// Scenario-owned source identity. Cities and physical HQs are not sources.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct SupplySourceId(u32);
impl SupplySourceId {
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

/// A scenario abstraction, not a historical production/infrastructure claim.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SupplySource {
    pub id: SupplySourceId,
    pub faction: FactionId,
    pub location: MicroHexCoord,
    pub output_per_cycle: u32,
    pub range_cost: u32,
}

/// Immutable scenario policy. Amounts are whole abstract supply points.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SupplyConfig {
    pub version: u32,
    pub cycle_ticks: u64,
    pub battalion_capacity: u32,
    pub headquarters_capacity: u32,
    pub stationary_demand: u32,
    pub moving_demand: u32,
    pub engaged_demand: u32,
    pub headquarters_demand: u32,
    pub headquarters_active_demand: u32,
    pub battalion_refill_limit: u32,
    pub headquarters_refill_limit: u32,
    /// Destination Plains/Hills/Mountains costs, independent of tactical ticks.
    pub terrain_cost: [u32; 3],
    /// Additional canonical river class 1/2/3 freight weights.
    pub river_cost: [u32; 3],
    pub field_node_budget: u32,
    pub sources: Vec<SupplySource>,
}
impl SupplyConfig {
    /// Canonical immutable policy/content identity, independent of filesystem.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        let mut hash = blake3::Hasher::new();
        hash.update(b"ech-basic-supply-v1\0");
        hash.update(&self.version.to_le_bytes());
        hash.update(&self.cycle_ticks.to_le_bytes());
        for value in [
            self.battalion_capacity,
            self.headquarters_capacity,
            self.stationary_demand,
            self.moving_demand,
            self.engaged_demand,
            self.headquarters_demand,
            self.headquarters_active_demand,
            self.battalion_refill_limit,
            self.headquarters_refill_limit,
            self.field_node_budget,
        ]
        .into_iter()
        .chain(self.terrain_cost)
        .chain(self.river_cost)
        {
            hash.update(&value.to_le_bytes());
        }
        for source in &self.sources {
            hash.update(&source.id.value().to_le_bytes());
            hash.update(&[source.faction as u8]);
            hash.update(&source.location.q().to_le_bytes());
            hash.update(&source.location.r().to_le_bytes());
            hash.update(&source.output_per_cycle.to_le_bytes());
            hash.update(&source.range_cost.to_le_bytes());
        }
        hash.finalize().to_hex().to_string()
    }
    #[must_use]
    pub fn v1(mut sources: Vec<SupplySource>) -> Self {
        sources.sort_by_key(|source| source.id);
        Self {
            version: 1,
            cycle_ticks: 4,
            battalion_capacity: 120,
            headquarters_capacity: 40,
            stationary_demand: 2,
            moving_demand: 4,
            engaged_demand: 8,
            headquarters_demand: 1,
            headquarters_active_demand: 2,
            battalion_refill_limit: 8,
            headquarters_refill_limit: 3,
            terrain_cost: [1, 2, 4],
            river_cost: [2, 4, 8],
            field_node_budget: 16_384,
            sources,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        let amounts = [
            self.battalion_capacity,
            self.headquarters_capacity,
            self.stationary_demand,
            self.moving_demand,
            self.engaged_demand,
            self.headquarters_demand,
            self.headquarters_active_demand,
            self.battalion_refill_limit,
            self.headquarters_refill_limit,
        ];
        if self.version != 1
            || !(1..=96).contains(&self.cycle_ticks)
            || amounts.iter().any(|&value| value == 0 || value > 1_000_000)
            || self
                .terrain_cost
                .iter()
                .any(|&value| value == 0 || value > 100)
            || self
                .river_cost
                .iter()
                .any(|&value| value == 0 || value > 100)
            || !(1..=65_536).contains(&self.field_node_budget)
            || self.sources.is_empty()
            || self.sources.len() > MAX_SUPPLY_SOURCES
            || self.sources.windows(2).any(|pair| pair[0].id >= pair[1].id)
            || self.sources.iter().any(|source| {
                source.id.value() == 0
                    || source.output_per_cycle == 0
                    || source.output_per_cycle > 1_000_000
                    || source.range_cost == 0
                    || source.range_cost > 256
            })
        {
            return Err("unsupported or out-of-bounds Basic Supply v1 policy".into());
        }
        Ok(())
    }
    pub(crate) fn validate_map(&self, map: &MicroHexMap) -> Result<(), String> {
        self.validate()?;
        if self.sources.iter().any(|source| {
            !map.get(source.location)
                .is_some_and(|tile| tile.is_traversable())
        }) {
            return Err("supply source must name a present traversable cell".into());
        }
        Ok(())
    }
    #[must_use]
    pub const fn capacity(&self, role: UnitRole) -> u32 {
        match role {
            UnitRole::Battalion => self.battalion_capacity,
            UnitRole::Headquarters => self.headquarters_capacity,
        }
    }
    #[must_use]
    pub const fn refill_limit(&self, role: UnitRole) -> u32 {
        match role {
            UnitRole::Battalion => self.battalion_refill_limit,
            UnitRole::Headquarters => self.headquarters_refill_limit,
        }
    }

    /// Full effectiveness from one-quarter capacity, bounded to 50..100%.
    pub(crate) fn stock_modifier(&self, role: UnitRole, stock: u32) -> u16 {
        let quarter = self.capacity(role).div_ceil(4).max(1);
        5_000 + (u64::from(stock.min(quarter)) * 5_000 / u64::from(quarter)) as u16
    }

    /// Apply capability demand to the scenario rate, keeping the original
    /// million-point bound used by the deterministic rationing arithmetic.
    pub(crate) fn demand_for(&self, unit: &Unit, engaged: bool, moving: bool) -> u32 {
        let Some(definition) = unit.battalion_definition() else {
            return if engaged || moving {
                self.headquarters_active_demand
            } else {
                self.headquarters_demand
            };
        };
        let rate = if engaged {
            self.engaged_demand
        } else if moving {
            self.moving_demand
        } else {
            self.stationary_demand
        };
        (u64::from(rate) * u64::from(definition.supply_percent))
            .div_ceil(100)
            .min(1_000_000) as u32
    }
}

/// Read-only explanation from the last complete tick; reads never run a solver.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum SupplyAccessReason {
    #[default]
    Pending,
    Connected,
    NoConnection,
    SourceDisabled,
    FieldBudgetExceeded,
    OffMap,
}
impl SupplyAccessReason {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "access pending",
            Self::Connected => "connected",
            Self::NoConnection => "no friendly connection within range",
            Self::SourceDisabled => "faction sources captured or contested",
            Self::FieldBudgetExceeded => "field budget exceeded; refill withheld",
            Self::OffMap => "off map",
        }
    }
}

/// Stock follows only UnitId. Formation membership never appears in this record.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct UnitSupplyStock {
    pub stock: u32,
    pub last_demand: u32,
    pub last_consumed: u32,
    pub last_refill: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitSupplyStatus {
    /// Demand sampled during the last distribution, before local stock limits.
    pub last_demand: u32,
    pub stock: u32,
    pub capacity: u32,
    pub demand_per_cycle: u32,
    pub last_consumed: u32,
    pub last_refill: u32,
    pub source: Option<SupplySourceId>,
    pub reason: SupplyAccessReason,
    /// A valid local connection whose national stockpile is now empty.
    /// This does not affect personnel replacement connectivity.
    pub national_reserve_exhausted: bool,
    pub attack_basis_points: u16,
    pub recovery_basis_points: u16,
}

/// Demand-weighted stock fractions, including HQs' own demand exactly once.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FormationSupplySummary {
    pub units: usize,
    pub demand_per_cycle: u64,
    pub stock_basis_points: u16,
    pub last_refill: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SupplyWorkDiagnostics {
    /// Disposable elapsed wall time inside supply processing only.
    pub elapsed_nanoseconds: u64,
    pub visited_nodes: u64,
    pub field_rebuilds: u64,
    pub cycle_unit_visits: u64,
    pub cache_input_checks: u64,
    /// Occupied cells checked when a change might affect supply obstruction.
    pub obstruction_cells_checked: u64,
    pub cycles: u64,
    pub delivered: u64,
    pub consumed: u64,
    pub pending_sources: usize,
    pub budget_limited_sources: usize,
    /// Conservative resident allocation estimate including ordered-node overhead.
    pub estimated_resident_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SupplySourceStatus {
    pub id: SupplySourceId,
    pub faction: FactionId,
    pub location: MicroHexCoord,
    pub output_per_cycle: u32,
    pub range_cost: u32,
    pub active: bool,
    pub reason: SupplyAccessReason,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SupplyField {
    pub costs: BTreeMap<MicroHexCoord, u32>,
    pub active: bool,
    pub budget_exceeded: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SupplyCache {
    pub observed: Option<(u64, u64, u64)>,
    /// Last occupancy revision proved to leave the observed blockers intact.
    pub clear_through: u64,
    pub control_revision: Option<u64>,
    pub blocked: std::collections::BTreeSet<(FactionId, MicroHexCoord)>,
    pub fields: BTreeMap<SupplySourceId, SupplyField>,
    pub work: SupplyWorkDiagnostics,
}
// Derived fields/work observations never influence authority equality.
impl PartialEq for SupplyCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for SupplyCache {}

/// Retained authority is encoded by the supply-bound save envelope. Fields are
/// rebuilt atomically from current authority; no delivery is performed on load.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct SupplyState {
    pub(crate) config: Option<SupplyConfig>,
    pub(crate) stocks: BTreeMap<UnitId, UnitSupplyStock>,
    pub(crate) next_cycle_tick: u64,
    pub(crate) cycle: u64,
    pub(crate) rationing_remainders: BTreeMap<(SupplySourceId, UnitId), i64>,
    #[serde(skip)]
    pub(crate) cache: SupplyCache,
}
impl SupplyState {
    /// Number of completed distribution cycles, retained across save and load.
    pub const fn completed_cycles(&self) -> u64 {
        self.cycle
    }

    #[must_use]
    pub fn config(&self) -> Option<&SupplyConfig> {
        self.config.as_ref()
    }
    pub fn validate_saved(
        &self,
        units: &BTreeMap<UnitId, Unit>,
        tick: SimTick,
    ) -> Result<(), String> {
        let Some(config) = &self.config else {
            return if self.stocks.is_empty()
                && self.rationing_remainders.is_empty()
                && self.next_cycle_tick == 0
                && self.cycle == 0
            {
                Ok(())
            } else {
                Err("supply-off state retains supply authority".into())
            };
        };
        config.validate()?;
        if units.len() > MAX_SUPPLY_UNITS
            || self.stocks.len() != units.len()
            || self.next_cycle_tick
                != self
                    .cycle
                    .saturating_add(1)
                    .saturating_mul(config.cycle_ticks)
            || self.cycle != tick.value() / config.cycle_ticks
            || self.next_cycle_tick <= tick.value()
            || self.rationing_remainders.len() > MAX_SUPPLY_UNITS * MAX_SUPPLY_SOURCES
            || self.stocks.iter().any(|(id, stock)| {
                units.get(id).is_none_or(|unit| {
                    stock.stock > config.capacity(unit.role())
                        || stock.last_demand
                            > config
                                .demand_for(unit, true, false)
                                .max(config.demand_for(unit, false, true))
                                .max(config.demand_for(unit, false, false))
                        || stock.last_consumed > stock.last_demand
                        || stock.last_refill > config.refill_limit(unit.role())
                })
            })
            || self
                .rationing_remainders
                .iter()
                .any(|((source, unit), remainder)| {
                    !units.get(unit).is_some_and(|unit| {
                        config
                            .sources
                            .iter()
                            .any(|s| s.id == *source && s.faction == unit.faction())
                    }) || remainder.unsigned_abs()
                        > (SUPPLY_RATION_SCALE as u64) * MAX_SUPPLY_UNITS as u64
                })
        {
            return Err("invalid saved supply stock, cadence or rationing authority".into());
        }
        Ok(())
    }
    pub(crate) fn insert_unit(&mut self, unit: &Unit, fresh: bool) {
        if let Some(config) = &self.config {
            self.stocks.entry(unit.id()).or_insert(UnitSupplyStock {
                stock: if fresh {
                    config.capacity(unit.role())
                } else {
                    0
                },
                last_demand: 0,
                last_consumed: 0,
                last_refill: 0,
            });
        }
    }
    #[must_use]
    pub(crate) fn modifiers(&self, unit: &Unit) -> (u16, u16) {
        let Some(config) = &self.config else {
            return (10_000, 10_000);
        };
        let stock = self.stocks.get(&unit.id()).map_or(0, |stock| stock.stock);
        let modifier = config.stock_modifier(unit.role(), stock);
        (modifier, modifier)
    }
}

/// Shared integer derived-stat rule. Rounding up keeps a positive recovery
/// pulse positive, while all modifiers remain bounded and never compound bases.
#[must_use]
pub(crate) fn apply_supply_modifier(value: u32, basis_points: u16) -> u32 {
    (u64::from(value) * u64::from(basis_points))
        .div_ceil(10_000)
        .min(u64::from(u32::MAX)) as u32
}
