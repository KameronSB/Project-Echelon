//! Hourly equipment lines share national military capacity with supply.
//! Production history and control are part of the equipment save extension.
use super::DAY;
use crate::{CountryId, EquipmentFamily, EquipmentModelId, GameState, MINUTES_PER_SIMULATION_TICK};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod review;
#[cfg(test)]
mod tests;
mod validation;
pub use review::ProductionReview;

const HOUR: u64 = 60 / MINUTES_PER_SIMULATION_TICK;
const STEEL: u64 = 96;
const MAX_LINES: usize = 32;
const START: u32 = 25;
const FULL: u32 = 100;
const TOP_PRIORITY: u8 = 9;
const FAMILIES: usize = EquipmentFamily::ALL.len();

impl EquipmentFamily {
    /// Provisional work points per whole V1 item. A fully efficient factory
    /// provides 100 points per hour of funded production.
    pub const fn production_cost(self) -> u32 {
        use EquipmentFamily::*;
        match self {
            InfantryEquipment => 50,
            MachineGun | Communications | Medical => 80,
            Mortar | Logistics | Reconnaissance | Observation => 100,
            Engineering | Maintenance | Headquarters | FieldRepair => 120,
            LightAntiTank | LightAntiAir | Truck => 150,
            LightArtillery => 200,
            HeavyAntiTank | HeavyAntiAir | ArmouredCar => 300,
            MediumArtillery => 400,
            HeavyArtillery | LightTank => 600,
            SuperHeavyArtillery => 1000,
        }
    }

    /// Abstract national steel charged for one productive factory-hour.
    pub const fn steel_per_factory(self) -> u32 {
        use EquipmentFamily::*;
        match self {
            HeavyArtillery | SuperHeavyArtillery | LightTank => 4,
            MediumArtillery | HeavyAntiTank | HeavyAntiAir | ArmouredCar => 3,
            LightArtillery | LightAntiTank | LightAntiAir | Truck | Engineering => 2,
            _ => 1,
        }
    }
}

/// Country-qualified identity. Retiring a line never frees its serial.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct ProductionLineId(CountryId, u32);

impl ProductionLineId {
    pub const fn value(self) -> u32 {
        self.1
    }
}

/// An absolute edit submitted by a host-bound country. Priority 9 is highest.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProductionOrder {
    Create {
        model: EquipmentModelId,
        factories: u32,
        priority: u8,
    },
    SetFactories {
        line: ProductionLineId,
        factories: u32,
    },
    SetPriority {
        line: ProductionLineId,
        priority: u8,
    },
    Switch {
        line: ProductionLineId,
        model: EquipmentModelId,
    },
    Close {
        line: ProductionLineId,
    },
}

/// A rejection leaves both supply and equipment commitments intact.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProductionResult {
    Applied(ProductionLineId),
    CountryRequired,
    Unavailable,
    UnknownModel,
    UnknownLine,
    InvalidPriority,
    AboveCapacity,
    LineLimit,
}

/// Retained work on one model. Output and shortage describe the last hour.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProductionLine {
    pub model: EquipmentModelId,
    pub factories: u32,
    pub priority: u8,
    pub efficiency: u32,
    pub progress: u32,
    pub completed: u64,
    pub shortage: u32,
    pub last_output: u32,
    started: u64,
    // Settle factory changes exactly, without polling lines every tick.
    accounted_until: u64,
    pending_factory_ticks: u64,
    productive_hours: u64,
    initial_efficiency: u32,
}

impl ProductionLine {
    /// Retained percentage when changing to a different model.
    pub const fn switch_efficiency(&self) -> u32 {
        if self.efficiency / 2 > START {
            self.efficiency / 2
        } else {
            START
        }
    }

    fn new(
        model: EquipmentModelId,
        factories: u32,
        priority: u8,
        tick: u64,
        efficiency: u32,
    ) -> Self {
        Self {
            model,
            factories,
            priority,
            efficiency,
            progress: 0,
            completed: 0,
            shortage: 0,
            last_output: 0,
            started: tick,
            accounted_until: tick,
            pending_factory_ticks: 0,
            productive_hours: 0,
            initial_efficiency: efficiency,
        }
    }

    fn settle(&mut self, now: u64) {
        self.pending_factory_ticks += (now - self.accounted_until) * u64::from(self.factories);
        self.accounted_until = now;
    }
}

/// Lifetime accounting survives switches and closures. Work purchased for
/// one family can never be redeemed for another.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct WorkLedger {
    hours: u64,
    points: u64,
    scrapped: u64,
}

/// Authoritative manufacturing resources for one country, separate from
/// ammunition, supply points and the spendable equipment stockpile.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct NationalIndustry {
    pub lines: BTreeMap<ProductionLineId, ProductionLine>,
    pub steel: u64,
    pub daily_steel: u64,
    pub consumed_steel: u64,
    pub review: Option<ProductionReview>,
    opening_steel: u64,
    assigned: u32,
    serial: u32,
    work: [WorkLedger; FAMILIES],
    previous_losses: [u64; FAMILIES],
}

pub(crate) type EquipmentIndustry = BTreeMap<CountryId, NationalIndustry>;

impl NationalIndustry {
    /// Can a new line receive a fresh stable identity in this economy?
    pub fn can_create_line(&self) -> bool {
        self.lines.len() < MAX_LINES && self.serial < u32::MAX
    }

    fn apply(
        &mut self,
        owner: CountryId,
        now: u64,
        idle: u32,
        order: ProductionOrder,
    ) -> ProductionResult {
        use ProductionOrder::*;
        use ProductionResult::*;
        let id = match order {
            Create {
                model,
                factories,
                priority,
            } => {
                if model.family().is_none() {
                    return UnknownModel;
                }
                if priority > TOP_PRIORITY {
                    return InvalidPriority;
                }
                if factories > idle {
                    return AboveCapacity;
                }
                if !self.can_create_line() {
                    return LineLimit;
                }
                self.serial += 1;
                let id = ProductionLineId(owner, self.serial);
                self.lines.insert(
                    id,
                    ProductionLine::new(model, factories, priority, now, START),
                );
                self.assigned += factories;
                id
            }
            SetFactories { line, factories } => {
                let Some(entry) = self.lines.get_mut(&line) else {
                    return UnknownLine;
                };
                if factories > idle + entry.factories {
                    return AboveCapacity;
                }
                if entry.factories != factories {
                    entry.settle(now);
                    self.assigned = self.assigned - entry.factories + factories;
                    entry.factories = factories;
                }
                line
            }
            SetPriority { line, priority } => {
                let Some(entry) = self.lines.get_mut(&line) else {
                    return UnknownLine;
                };
                if priority > TOP_PRIORITY {
                    return InvalidPriority;
                }
                entry.priority = priority;
                line
            }
            Switch { line, model } => {
                let Some(entry) = self.lines.get_mut(&line) else {
                    return UnknownLine;
                };
                if model.family().is_none() {
                    return UnknownModel;
                }
                if entry.model != model {
                    let Some(previous) = entry.model.family() else {
                        return UnknownModel;
                    };
                    self.work[previous as usize].scrapped += u64::from(entry.progress);
                    let efficiency = entry.switch_efficiency();
                    *entry = ProductionLine::new(
                        model,
                        entry.factories,
                        entry.priority,
                        now,
                        efficiency,
                    );
                }
                line
            }
            Close { line } => {
                let Some(entry) = self.lines.remove(&line) else {
                    return UnknownLine;
                };
                if let Some(previous) = entry.model.family() {
                    self.work[previous as usize].scrapped += u64::from(entry.progress);
                }
                self.assigned -= entry.factories;
                line
            }
        };
        Applied(id)
    }

    fn hour(&mut self, game: &mut GameState, owner: CountryId, now: u64) {
        // Stable IDs break equal priorities. No per-hour heap allocation.
        let mut order = [(0, ProductionLineId(owner, 0)); MAX_LINES];
        for (slot, (&id, line)) in order.iter_mut().zip(&self.lines) {
            *slot = (TOP_PRIORITY - line.priority, id);
        }
        let active = &mut order[..self.lines.len()];
        active.sort_unstable();
        for &(_, id) in active.iter() {
            let Some(line) = self.lines.get_mut(&id) else {
                continue;
            };
            let Some(family) = line.model.family() else {
                continue;
            };
            line.settle(now);
            let requested = line.pending_factory_ticks / HOUR;
            // A shortage forfeits the unfunded shifts. Only the fraction
            // smaller than a factory-hour can cross the hour boundary.
            line.pending_factory_ticks %= HOUR;
            let steel = u64::from(family.steel_per_factory());
            let funded = requested.min(self.steel / steel);
            line.last_output = 0;
            line.shortage = (requested - funded) as u32;
            if funded == 0 {
                continue;
            }
            let ledger = &mut self.work[family as usize];
            let points = funded * u64::from(line.efficiency);
            let work = points + u64::from(line.progress);
            let cost = u64::from(family.production_cost());
            let output = work / cost;
            let Some(total) = ledger.points.checked_add(points) else {
                continue;
            };
            if output != 0 && !game.credit_equipment(owner, family, output) {
                continue;
            }
            self.steel -= steel * funded;
            self.consumed_steel += steel * funded;
            ledger.points = total;
            ledger.hours += funded;
            line.progress = (work % cost) as u32;
            line.completed += output;
            line.last_output = output as u32;
            line.productive_hours += 1;
            line.efficiency = (line.efficiency + 1).min(FULL);
        }
    }
}

impl GameState {
    pub(crate) fn initialise_equipment_industry(&mut self) {
        self.equipment_industry = self
            .production
            .keys()
            .map(|&id| {
                (
                    id,
                    NationalIndustry {
                        lines: BTreeMap::new(),
                        steel: STEEL,
                        opening_steel: STEEL,
                        daily_steel: STEEL,
                        consumed_steel: 0,
                        review: None,
                        assigned: 0,
                        serial: 0,
                        work: [WorkLedger::default(); FAMILIES],
                        previous_losses: [0; FAMILIES],
                    },
                )
            })
            .collect();
    }

    pub(crate) fn opening_steel(&mut self, country: CountryId, units: u64) -> Result<(), String> {
        if self.clock().elapsed().value() != 0 || units > STEEL {
            return Err("Invalid opening steel".into());
        }
        let industry = self
            .equipment_industry
            .get_mut(&country)
            .ok_or("Missing national industry")?;
        industry.steel = units;
        industry.opening_steel = units;
        Ok(())
    }

    /// Read-only national lines and last review. Historical sessions return None.
    pub fn equipment_production(&self, owner: CountryId) -> Option<&NationalIndustry> {
        self.equipment_industry.get(&owner)
    }

    pub(super) fn equipment_assigned(&self, owner: CountryId) -> u32 {
        self.equipment_production(owner).map_or(0, |n| n.assigned)
    }

    pub(crate) fn apply_production_order(
        &mut self,
        actor: Option<CountryId>,
        order: ProductionOrder,
    ) -> ProductionResult {
        let Some(owner) = actor else {
            return ProductionResult::CountryRequired;
        };
        let Some(report) = self.production_report(owner) else {
            return ProductionResult::Unavailable;
        };
        let now = self.clock().elapsed().value();
        let Some(industry) = self.equipment_industry.get_mut(&owner) else {
            return ProductionResult::Unavailable;
        };
        industry.apply(owner, now, report.unassigned(), order)
    }

    pub(super) fn produce_equipment(&mut self, now: u64) {
        if self.equipment_industry.is_empty() {
            return;
        }
        if now.is_multiple_of(HOUR) {
            let mut industries = std::mem::take(&mut self.equipment_industry);
            for (&owner, industry) in &mut industries {
                if !industry.lines.is_empty() {
                    industry.hour(self, owner, now);
                }
                if now.is_multiple_of(DAY) {
                    let room = u64::MAX - industry.consumed_steel - industry.steel;
                    industry.steel += industry.daily_steel.min(room);
                }
            }
            self.equipment_industry = industries;
        }
        self.review_production(now);
    }
}
