//! Equipment delivered to physical owners. The command hierarchy supplies
//! priorities, never inventory. Loans therefore carry the same holdings.
use super::GameState;
use crate::{
    CountryId, EquipmentFamily, FormationId, SupplyAccessReason, TemplateKey, UnitDisposition,
    UnitId,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod capability;
#[cfg(test)]
mod tests;

/// Only scenario assembly may specify opening balances. There is no
/// equivalent command once an equipment session has been installed.
#[derive(Clone, Debug, Default)]
pub struct EquipmentSetup {
    /// Unissued opening equipment in addition to deployed holdings.
    pub stock: Vec<(CountryId, EquipmentFamily, u64)>,
    /// Unit, family, absent and held but non-operational quantities.
    pub shortages: Vec<(UnitId, EquipmentFamily, u16, u16)>,
    /// Optional reduced opening industrial resource endowment.
    pub steel: Vec<(CountryId, u64)>,
    /// Explicitly pinned existing Regiment rosters. No live conversion.
    pub regiments: Vec<(FormationId, TemplateKey)>,
}

/// A priority applies to one country's administrative chain.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum EquipmentTarget {
    Unit(UnitId),
    Formation(FormationId),
}

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub enum EquipmentPriority {
    Low,
    #[default]
    Normal,
    High,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EquipmentPriorityResult {
    Applied,
    CountryRequired,
    Unavailable,
    InvalidTarget,
}

/// Current delivery status, evaluated entirely from retained state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipmentDelivery {
    Unavailable,
    Complete,
    NonOperational,
    Engaged,
    Moving,
    Isolated,
    AwaitingStock,
    Queued,
}

impl EquipmentDelivery {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "Unavailable",
            Self::Complete => "Fully equipped",
            Self::NonOperational => "Held but unavailable · repair reserved",
            Self::Engaged => "In battle or routed",
            Self::Moving => "In transit",
            Self::Isolated => "No confirmed supply connection",
            Self::AwaitingStock => "Awaiting national stock",
            Self::Queued => "Awaiting hourly allocation",
        }
    }
}

/// Counts since creation or load. Excluded from equality, admission and saves.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EquipmentAllocationWork {
    pub reviews: u64,
    pub visited: u64,
    pub units_supplied: u64,
    pub items: u64,
}

type Pool = (CountryId, EquipmentFamily, EquipmentPriority);

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct EquipmentDistribution {
    overrides: BTreeMap<EquipmentTarget, (CountryId, EquipmentPriority)>,
    /// Continue *after* the last beneficiary of a partial round. One cursor
    /// per country, family and priority, even when the queue becomes empty.
    cursor: BTreeMap<Pool, UnitId>,
}

impl GameState {
    /// Install the country's production and equipment rules as one opening
    /// transaction. Existing sessions and older saves keep their original rules.
    pub fn enable_equipment(&mut self, setup: &EquipmentSetup) -> Result<(), String> {
        if self.equipment_enabled()
            || self.clock().elapsed().value() != 0
            || !self.uses_explicit_countries()
        {
            return Err("Equipment requires a fresh country scenario".into());
        }
        let mut staged = self.clone();
        if staged.production.is_empty() {
            staged.initialise_production(crate::FREE_PLAY_SUPPLY_RATE);
        }
        staged.initialise_equipment()?;
        staged.initialise_equipment_industry();
        let mut regiments = BTreeSet::new();
        for &(id, key) in &setup.regiments {
            if !regiments.insert(id) {
                return Err("Duplicate Regiment binding".into());
            }
            staged.bind_equipment_regiment(id, key)?;
        }
        let mut issued = BTreeSet::new();
        for &(id, family, missing, damaged) in &setup.shortages {
            if !issued.insert((id, family)) {
                return Err("Duplicate opening equipment shortage".into());
            }
            staged.opening_shortage(id, family, missing, damaged)?;
        }
        let mut stocks = BTreeSet::new();
        for &(country, family, count) in &setup.stock {
            if !stocks.insert((country, family)) {
                return Err("Duplicate opening stockpile".into());
            }
            staged.opening_stock(country, family, count)?;
        }
        let mut steel = BTreeSet::new();
        for &(country, count) in &setup.steel {
            if !steel.insert(country) {
                return Err("Duplicate opening steel allocation".into());
            }
            staged.opening_steel(country, count)?;
        }
        staged.validate_countries()?;
        staged.validate_equipment()?;
        staged.validate_equipment_industry()?;
        let changed: Vec<_> = setup.shortages.iter().map(|s| s.0).collect();
        staged.refresh_summaries_after_tick(&changed);
        staged.refresh_strength();
        *self = staged;
        Ok(())
    }

    pub(crate) fn equipment_target_owner(&self, target: EquipmentTarget) -> Option<CountryId> {
        match target {
            EquipmentTarget::Unit(id) => self.unit_country(id),
            EquipmentTarget::Formation(id) => self.command_formation_country(id),
        }
    }

    pub(super) fn set_equipment_priority(
        &mut self,
        actor: Option<CountryId>,
        target: EquipmentTarget,
        priority: Option<EquipmentPriority>,
    ) -> EquipmentPriorityResult {
        use EquipmentPriorityResult::*;
        let Some(country) = actor else {
            return CountryRequired;
        };
        if !self.equipment_enabled() {
            return Unavailable;
        }
        if self.equipment_target_owner(target) != Some(country)
            || matches!(target, EquipmentTarget::Formation(id) if self.oob.formation(id).is_none_or(|f|!f.is_active()))
            || matches!(target, EquipmentTarget::Unit(id) if self.unit(id).is_none_or(|u| !u.is_on_map()))
        {
            return InvalidTarget;
        }
        let overrides = &mut self.equipment_distribution.overrides;
        if let Some(priority) = priority {
            overrides.insert(target, (country, priority));
        } else {
            overrides.remove(&target);
        }
        self.bump_equipment_revision();
        Applied
    }

    /// Battalion loans stay on their organic account. A standing command
    /// relationship also carries priority, including newly formed Corps and
    /// Armies. Temporary assignments retain the previous organic channel.
    pub fn equipment_parent(&self, target: EquipmentTarget) -> Option<FormationId> {
        let record = match target {
            EquipmentTarget::Unit(id) => self
                .oob
                .battalion_formation_for_unit(id)
                .or_else(|| self.oob.hq_formation_for_unit(id)),
            EquipmentTarget::Formation(id) => {
                let tick = self.clock().elapsed();
                let formation = self.oob.formation(id)?;
                if formation.unit().is_some()
                    || self
                        .oob
                        .active_operational_assignment(id, tick)
                        .is_some_and(|a| a.expiry_tick.is_some())
                {
                    self.oob.administrative_parent(id)
                } else {
                    self.oob.effective_parent(id, tick)
                }
            }
        };
        record.map(|f| f.id())
    }

    /// For on-demand inspection only. Visit this subtree, including its
    /// physical HQs and original loaned leaves, once per stable identity.
    pub fn equipment_members(&self, root: FormationId) -> Vec<UnitId> {
        let Some(owner) = self.command_formation_country(root) else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut seen = BTreeSet::new();
        let mut ids = BTreeSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Some(f) = self.oob.formation(id) else {
                continue;
            };
            for unit in [f.unit(), f.hq_unit()].into_iter().flatten() {
                if self.unit_country(unit) == Some(owner)
                    && self.unit(unit).is_some_and(|u| u.is_on_map())
                {
                    ids.insert(unit);
                }
            }
            for child in self
                .oob
                .children(id)
                .chain(self.oob.current_children(id, self.clock().elapsed()))
            {
                if self.equipment_parent(EquipmentTarget::Formation(child.id())) == Some(id) {
                    stack.push(child.id());
                }
            }
        }
        ids.into_iter().collect()
    }

    /// The nearest override wins. A different national owner cannot change it.
    pub fn equipment_priority(
        &self,
        target: EquipmentTarget,
    ) -> (EquipmentPriority, Option<EquipmentTarget>) {
        let defaults = (EquipmentPriority::Normal, None);
        let overrides = &self.equipment_distribution.overrides;
        if overrides.is_empty() {
            return defaults;
        }
        let Some(owner) = self.equipment_target_owner(target) else {
            return defaults;
        };
        let mut cursor = Some(target);
        for _ in 0..=self.oob.formations().len() {
            let Some(current) = cursor else { break };
            if let Some(&(country, priority)) = overrides.get(&current)
                && country == owner
            {
                return (priority, Some(current));
            }
            cursor = self
                .equipment_parent(current)
                .map(EquipmentTarget::Formation);
        }
        defaults
    }

    pub(crate) fn validate_equipment_distribution(&self) -> Result<(), String> {
        self.validate_distribution_for(&self.oob, &self.countries)
    }

    pub(crate) fn validate_distribution_for(
        &self,
        oob: &crate::OrderOfBattle,
        registry: &crate::countries::CountryRegistry,
    ) -> Result<(), String> {
        let distribution = &self.equipment_distribution;
        let owner = |id| registry.unit_owners.get(&id).copied();
        let unique = |side| {
            let mut eligible = registry.entries.iter().filter(|(_, c)| c.faction == side);
            let (&id, _) = eligible.next()?;
            eligible.next().is_none().then_some(id)
        };
        let authority = |target| match target {
            EquipmentTarget::Unit(id) => owner(id),
            EquipmentTarget::Formation(id) => Self::formation_owner_in(oob, id, owner, unique),
        };
        if distribution
            .overrides
            .iter()
            .any(|(&target, &(country, _))| authority(target) != Some(country))
            || distribution
                .cursor
                .iter()
                .any(|(&(owner, family, _), &id)| {
                    registry.unit_owners.get(&id) != Some(&owner)
                        || self.unit(id).is_none()
                        || (self.unit(id).is_some_and(|u| u.is_on_map())
                            && self.unit_equipment(id, family).authorised == 0)
                })
        {
            return Err("Invalid equipment priority or allocation cursor".into());
        }
        Ok(())
    }

    fn delivery_block(&self, id: UnitId) -> Option<EquipmentDelivery> {
        use EquipmentDelivery::*;
        let Some(unit) = self.unit(id) else {
            return Some(Unavailable);
        };
        if !unit.is_on_map() {
            return Some(Unavailable);
        }
        if unit.disposition() == UnitDisposition::Routed || self.engagements.contains_key(&id) {
            return Some(Engaged);
        }
        if self.order(id).is_some_and(|o| o.status().is_active()) {
            return Some(Moving);
        }
        if self.supply.config.is_some() {
            if !self
                .unit_supply_status(id)
                .is_some_and(|s| s.reason == SupplyAccessReason::Connected)
            {
                return Some(Isolated);
            }
        } else if self.control_at(unit.position())
            != Some(crate::TerritorialControl::Controlled(unit.faction()))
        {
            return Some(Isolated);
        }
        None
    }

    pub fn equipment_delivery(&self, id: UnitId) -> EquipmentDelivery {
        use EquipmentDelivery::*;
        let Some(owner) = self.unit_country(id) else {
            return Unavailable;
        };
        if !self.equipment_enabled() || self.unit(id).is_none_or(|u| !u.is_on_map()) {
            return Unavailable;
        }
        let mut reason = Complete;
        for (family, q) in self.unit_equipment_inventory(id) {
            if q.missing() > 0 {
                if let Some(block) = self.delivery_block(id) {
                    return block;
                }
                if self.equipment_totals(owner, family).stockpile > 0 {
                    return Queued;
                }
                reason = AwaitingStock;
            } else if q.damaged() > 0 && reason == Complete {
                reason = NonOperational
            }
        }
        reason
    }

    pub fn equipment_allocation_work(&self) -> EquipmentAllocationWork {
        *self.equipment_work
    }

    /// One distribution after each completed game hour, after supply has
    /// published connections. Only the deficit index can generate requests.
    pub(super) fn deliver_equipment(&mut self, changed: &mut Vec<UnitId>) {
        if !self.clock().elapsed().value().is_multiple_of(4) {
            return;
        }
        self.equipment_work.reviews = self.equipment_work.reviews.saturating_add(1);
        if !self.production.keys().any(|&c| {
            EquipmentFamily::ALL.into_iter().any(|f| {
                let totals = self.equipment_totals(c, f);
                totals.stockpile > 0 && totals.missing() > 0
            })
        }) {
            return;
        }
        let mut requests = BTreeMap::<Pool, Vec<(UnitId, u16)>>::new();
        let mut visited = 0u64;
        for (id, family, missing) in self.equipment_deficits() {
            visited += 1;
            let Some(country) = self.unit_country(id) else {
                continue;
            };
            if self.equipment_totals(country, family).stockpile == 0
                || self.delivery_block(id).is_some()
            {
                continue;
            }
            let (priority, _) = self.equipment_priority(EquipmentTarget::Unit(id));
            requests
                .entry((country, family, priority))
                .or_default()
                .push((id, missing));
        }
        self.equipment_work.visited = self.equipment_work.visited.saturating_add(visited);
        let start = changed.len();
        for (pool, mut claims) in requests.into_iter().rev() {
            let (country, family, _) = pool;
            let stock = self.equipment_totals(country, family).stockpile;
            if stock == 0 {
                continue;
            }
            // Filtering the ordered deficit index preserves UnitId order within a pool.
            let cursor = self.equipment_distribution.cursor.get(&pool).copied();
            let last = fair_shares(&mut claims, stock, cursor);
            for (id, amount) in claims {
                if amount > 0 && self.issue_equipment(id, family, amount) {
                    self.equipment_work.items =
                        self.equipment_work.items.saturating_add(u64::from(amount));
                    changed.push(id);
                }
            }
            if let Some(id) = last {
                self.equipment_distribution.cursor.insert(pool, id);
            }
        }
        let recipients = &mut changed[start..];
        recipients.sort_unstable();
        let mut previous = None;
        for &id in recipients.iter() {
            if previous == Some(id) {
                continue;
            }
            previous = Some(id);
            self.equipment_work.units_supplied =
                self.equipment_work.units_supplied.saturating_add(1);
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
            if let Some(position) = self.unit(id).map(|u| u.position()) {
                self.wake_offensives_at(&[position]);
            }
        }
    }
}

/// Max-min sharing in at most sixteen passes, independent of stock size.
/// A partial round resumes with the next stable ID at the following pulse.
fn fair_shares(claims: &mut [(UnitId, u16)], stock: u64, cursor: Option<UnitId>) -> Option<UnitId> {
    let demand = |level: u16| {
        claims
            .iter()
            .map(|&(_, n)| u64::from(n.min(level)))
            .sum::<u64>()
    };
    if demand(u16::MAX) <= stock {
        return None;
    }
    // Each claim is non-zero. A scarce pulse cannot fund a single full
    // round, so go directly to the rotating remainder.
    let mut lo = 0u16;
    let mut hi = if stock < claims.len() as u64 {
        0
    } else {
        stock.min(u64::from(u16::MAX)) as u16
    };
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if demand(mid) <= stock {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    let mut extra = stock - demand(lo);
    let offset = cursor.map_or(0, |c| claims.partition_point(|&(id, _)| id <= c));
    let (left, right) = claims.split_at_mut(offset);
    let mut last = None;
    for (id, amount) in right.iter_mut().chain(left) {
        let bonus = *amount > lo && extra > 0;
        *amount = (*amount).min(lo) + u16::from(bonus);
        if bonus {
            last = Some(*id);
            extra -= 1
        }
    }
    last
}
