//! One inventory per physical custodian. Orders, assignments and temporary
//! command loans cannot add, remove or reassign items.
use super::{GameState, NonAuthoritative, artillery::ArtilleryRecord};
use crate::{
    BattalionType, CountryId, EquipmentFamily as Family, EquipmentQuantity as Quantity,
    EquipmentTotals as Totals, FormationId, FormationKind, TemplateKey, Unit, UnitId,
    countries::CountryRegistry,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod setup;
#[cfg(test)]
mod tests;
mod validation;

type Accounts = [Totals; Family::ALL.len()];

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct EquipmentState {
    /// Zero leaves legacy scenarios and saves completely unchanged.
    version: u8,
    national: BTreeMap<CountryId, Accounts>,
    inventories: BTreeMap<UnitId, Vec<Line>>,
    bindings: BTreeMap<FormationId, Regiment>,
    #[serde(skip)]
    index: NonAuthoritative<Index>,
}

#[derive(Clone, Debug, Default)]
struct Index {
    revision: u64,
    missing: BTreeSet<(UnitId, Family)>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Regiment {
    key: TemplateKey,
    hq: UnitId,
    /// Original physical identities in ascending template slot order.
    battalions: Vec<UnitId>,
}

/// A row uses the one V1 model compatible with its family. The existing
/// ArtilleryRecord holds dedicated operational items and their loss residue.
/// The local count stores only other items, including excess company sets.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Line {
    family: Family,
    authorised: u16,
    dedicated: u8,
    local: u16,
    damaged: u16,
    remainder: u16,
}

impl Line {
    fn quantity(self, record: Option<&ArtilleryRecord>) -> Quantity {
        let operational = self.local.saturating_add(if self.dedicated == 0 {
            0
        } else {
            record.map_or(0, |r| u16::from(r.operational_guns))
        });
        Quantity {
            authorised: self.authorised,
            held: operational.saturating_add(self.damaged),
            operational,
        }
    }

    fn fraction(self, record: Option<&ArtilleryRecord>) -> u16 {
        if self.dedicated == 0 {
            self.remainder
        } else {
            record.map_or(0, |r| r.gun_loss_remainder)
        }
    }

    /// Publish one count to the existing specialist ledger first. Same-family
    /// company shares can never increase specialist capacity above its limit.
    fn write(&mut self, record: Option<&mut ArtilleryRecord>, q: Quantity, fraction: u16) {
        let dedicated = q.operational.min(u16::from(self.dedicated));
        self.local = q.operational - dedicated;
        self.damaged = q.damaged();
        if self.dedicated == 0 {
            self.remainder = fraction;
        } else if let Some(r) = record {
            r.operational_guns = dedicated as u8;
            r.gun_loss_remainder = fraction;
        }
    }
}

impl Index {
    fn note(&mut self, id: UnitId, family: Family, q: Quantity) {
        if q.missing() > 0 {
            self.missing.insert((id, family));
        } else {
            self.missing.remove(&(id, family));
        }
        self.bump();
    }
    fn bump(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
}

impl GameState {
    pub fn equipment_enabled(&self) -> bool {
        self.equipment.version != 0
    }

    /// Client invalidation hint only. Loading reconstructs it with the index.
    pub fn equipment_revision(&self) -> u64 {
        self.equipment.index.revision
    }
    pub(crate) fn bump_equipment_revision(&mut self) {
        self.equipment.index.bump();
    }

    pub fn equipment_totals(&self, country: CountryId, family: Family) -> Totals {
        self.equipment
            .national
            .get(&country)
            .map(|a| a[family as usize])
            .unwrap_or_default()
    }

    /// Stable country-owned balances. Unknown units and removed units have
    /// neither holdings nor outstanding requirements.
    pub fn unit_equipment(&self, id: UnitId, family: Family) -> Quantity {
        self.equipment
            .inventories
            .get(&id)
            .and_then(|lines| lines.iter().find(|line| line.family == family))
            .map(|line| {
                let record = if line.dedicated == 0 {
                    None
                } else {
                    self.artillery.records.get(&id)
                };
                line.quantity(record)
            })
            .unwrap_or_default()
    }

    pub fn unit_equipment_inventory(
        &self,
        id: UnitId,
    ) -> impl Iterator<Item = (Family, Quantity)> + '_ {
        let record = self.artillery.records.get(&id);
        self.equipment
            .inventories
            .get(&id)
            .into_iter()
            .flatten()
            .map(move |line| (line.family, line.quantity(record)))
    }

    /// Iteration visits only missing families. Damaged holdings do not bid.
    pub fn equipment_deficits(&self) -> impl Iterator<Item = (UnitId, Family, u16)> + '_ {
        self.equipment
            .index
            .missing
            .iter()
            .map(|&(id, family)| (id, family, self.unit_equipment(id, family).missing()))
    }

    /// The pinned publication survives renames, revisions and loans.
    pub fn equipment_template(&self, id: FormationId) -> Option<TemplateKey> {
        self.equipment.bindings.get(&id).map(|b| b.key)
    }

    /// Only the production settlement path can credit completed output.
    pub(crate) fn credit_equipment(
        &mut self,
        country: CountryId,
        family: Family,
        amount: u64,
    ) -> bool {
        let Some(accounts) = self.equipment.national.get_mut(&country) else {
            return false;
        };
        let t = &mut accounts[family as usize];
        if amount == 0
            || t.initial
                .checked_add(t.produced)
                .and_then(|v| v.checked_add(amount))
                .is_none()
        {
            return false;
        }
        t.stockpile += amount;
        t.produced += amount;
        self.equipment.index.bump();
        true
    }

    /// Debit and credit the complete delivery together. Owner identity comes
    /// from the physical roster, never from the requesting HQ or current loan.
    pub(crate) fn issue_equipment(&mut self, id: UnitId, family: Family, amount: u16) -> bool {
        let Some(country) = self.unit_country(id) else {
            return false;
        };
        let Some(accounts) = self.equipment.national.get_mut(&country) else {
            return false;
        };
        let t = &mut accounts[family as usize];
        let Some(line) = self
            .equipment
            .inventories
            .get_mut(&id)
            .and_then(|lines| lines.iter_mut().find(|line| line.family == family))
        else {
            return false;
        };
        let record = self.artillery.records.get_mut(&id);
        let mut q = line.quantity(record.as_deref());
        let fraction = line.fraction(record.as_deref());
        let n = u64::from(amount);
        if amount == 0
            || amount > q.missing()
            || t.stockpile < n
            || (line.dedicated > 0 && record.is_none())
        {
            return false;
        }
        t.stockpile -= n;
        t.held += n;
        t.operational += n;
        q.held += amount;
        q.operational += amount;
        line.write(record, q, fraction);
        self.equipment.index.note(id, family, q);
        self.refresh_equipment_capability(id);
        true
    }

    /// Use the same loss budget and carried whole-item arithmetic as the
    /// existing artillery implementation. Write off operational items first.
    pub(super) fn lose_equipment(&mut self, id: UnitId, loss: u16) {
        let Some(country) = self.unit_country(id) else {
            return;
        };
        let Some(unit) = self.unit(id) else {
            return;
        };
        let position = unit.position();
        let max = u32::from(unit.maximum_strength().value()).max(1);
        let Some(accounts) = self.equipment.national.get_mut(&country) else {
            return;
        };
        let Some(rows) = self.equipment.inventories.get_mut(&id) else {
            return;
        };
        let mut record = self.artillery.records.get_mut(&id);
        let mut changed = false;
        for line in rows {
            let mut q = line.quantity(record.as_deref());
            if q.held == 0 {
                continue;
            }
            let scaled = u32::from(line.fraction(record.as_deref()))
                + u32::from(loss) * u32::from(line.authorised);
            let lost = (scaled / max).min(u32::from(q.held)) as u16;
            let operational = lost.min(q.operational);
            q.held -= lost;
            q.operational -= operational;
            let fraction = if q.held == 0 {
                0
            } else {
                (scaled % max) as u16
            };
            line.write(record.as_deref_mut(), q, fraction);
            if lost == 0 {
                continue;
            }
            let t = &mut accounts[line.family as usize];
            t.held -= u64::from(lost);
            t.operational -= u64::from(operational);
            t.lost += u64::from(lost);
            self.equipment.index.note(id, line.family, q);
            changed = true;
        }
        if changed {
            if record.is_some_and(|r| r.operational_guns == 0) {
                self.clear_fire_target(id);
            }
            self.refresh_equipment_capability(id);
            self.wake_offensives_at(&[position]);
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        }
    }

    /// An orderly disbandment returns usable inventory. Destroyed or
    /// non-operational stores are a recorded write-off.
    pub(super) fn remove_equipment_unit(&mut self, id: UnitId, disband: bool) {
        if !self.equipment_enabled() {
            return;
        }
        let Some(country) = self.unit_country(id) else {
            return;
        };
        let Some(accounts) = self.equipment.national.get_mut(&country) else {
            return;
        };
        let Some(rows) = self.equipment.inventories.remove(&id) else {
            return;
        };
        let record = self.artillery.records.get(&id);
        for line in rows {
            let q = line.quantity(record);
            let t = &mut accounts[line.family as usize];
            let returned = if disband { u64::from(q.operational) } else { 0 };
            t.authorised -= u64::from(q.authorised);
            t.held -= u64::from(q.held);
            t.operational -= u64::from(q.operational);
            t.stockpile += returned;
            t.lost += u64::from(q.held) - returned;
            self.equipment
                .index
                .note(id, line.family, Quantity::default());
        }
        if let Some(r) = self.artillery.records.get_mut(&id) {
            r.operational_guns = 0;
            r.gun_loss_remainder = 0;
        }
        self.refresh_equipment_capability(id);
    }
}
