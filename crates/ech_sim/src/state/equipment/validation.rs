//! Validate establishment, physical counts and country conservation without
//! trusting a runtime cache. Frozen snapshots supply their country binding.
use super::*;

/// Loss residues are reachable in multiples of gcd(establishment, strength).
/// Deliveries change whole items without resetting the accrued fraction.
fn valid_fraction(maximum: u16, authorised: u16, held: u16, remainder: u16) -> bool {
    if remainder >= maximum || (held == 0 && remainder != 0) {
        return false;
    }
    let (mut a, mut b) = (maximum, authorised);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    remainder.is_multiple_of(a)
}

impl GameState {
    pub(crate) fn validate_equipment_for(&self, registry: &CountryRegistry) -> Result<(), String> {
        let state = &self.equipment;
        if !self.equipment_enabled() && state == &EquipmentState::default() {
            return Ok(());
        }
        if state.version != 1
            || !registry.explicit
            || registry.entries.is_empty()
            || !state.national.keys().eq(registry.entries.keys())
            || state.bindings.len() > self.units.len()
            || !state
                .inventories
                .keys()
                .copied()
                .eq(self.units().filter(|u| u.is_on_map()).map(Unit::id))
        {
            return Err("Invalid equipment version, owners or physical roster".into());
        }
        if self.artillery.records.iter().any(|(id, record)| {
            !state.inventories.contains_key(id)
                && (record.operational_guns != 0 || record.gun_loss_remainder != 0)
        }) {
            return Err("Off-map equipment or residual losses".into());
        }
        let mut bound = BTreeMap::new();
        for binding in state.bindings.values() {
            for (unit, requirements) in self.regiment_requirements(binding, registry)? {
                if bound.insert(unit, requirements).is_some() {
                    return Err("Duplicate equipment custodian".into());
                }
            }
        }
        let mut calculated: BTreeMap<_, _> = registry
            .entries
            .keys()
            .map(|&k| (k, Accounts::default()))
            .collect();
        for (&id, lines) in &state.inventories {
            let unit = self.unit(id).ok_or("Equipment missing physical unit")?;
            let t = registry
                .unit_owners
                .get(&id)
                .and_then(|k| calculated.get_mut(k))
                .ok_or("Equipment missing ownership")?;
            let requirements = bound
                .remove(&id)
                .unwrap_or_else(|| setup::base_requirements(unit));
            if lines.len() != requirements.len() {
                return Err("Wrong equipment roster".into());
            }
            let record = self.artillery.records.get(&id);
            for (line, (family, expected)) in lines.iter().zip(requirements) {
                let cap = setup::dedicated(unit, family);
                let q = line.quantity(record);
                if line.family != family
                    || line.authorised != expected
                    || line.dedicated != cap
                    || line.local > expected - u16::from(cap)
                    || (cap > 0
                        && (line.remainder != 0
                            || record.is_none_or(|r| {
                                r.operational_guns > cap
                                    || (r.operational_guns < cap && line.local != 0)
                            })))
                    || q.held > expected
                    || !valid_fraction(
                        unit.maximum_strength().value(),
                        expected,
                        q.held,
                        line.fraction(record),
                    )
                {
                    return Err(format!("Invalid physical equipment for {id} ({family:?})"));
                }
                let a = &mut t[family as usize];
                a.authorised += u64::from(expected);
                a.held += u64::from(q.held);
                a.operational += u64::from(q.operational);
            }
        }
        for (country, accounts) in &state.national {
            let physical = calculated
                .get(country)
                .ok_or("Missing national inventory")?;
            for (t, actual) in accounts.iter().zip(physical) {
                let incoming = t.initial.checked_add(t.produced);
                let outgoing = t
                    .held
                    .checked_add(t.stockpile)
                    .and_then(|v| v.checked_add(t.lost));
                if t.authorised != actual.authorised
                    || t.held != actual.held
                    || t.operational != actual.operational
                    || incoming.is_none()
                    || incoming != outgoing
                {
                    return Err("Equipment conservation failure".into());
                }
            }
        }
        Ok(())
    }

    /// Audit live balances and the derived set of unsatisfied requirements.
    pub fn validate_equipment(&self) -> Result<(), String> {
        self.validate_equipment_for(&self.countries)?;
        self.validate_equipment_bindings()?;
        if self.missing_equipment() != self.equipment.index.missing {
            return Err("Equipment vacancy index mismatch".into());
        }
        Ok(())
    }

    fn missing_equipment(&self) -> BTreeSet<(UnitId, Family)> {
        let mut missing = BTreeSet::new();
        for &id in self.equipment.inventories.keys() {
            for (family, q) in self.unit_equipment_inventory(id) {
                if q.missing() > 0 {
                    missing.insert((id, family));
                }
            }
        }
        missing
    }

    /// Restore only after the country and OOB bindings have been installed.
    pub(crate) fn restore_equipment(&mut self) -> Result<(), String> {
        self.validate_equipment_for(&self.countries)?;
        if !self.equipment_enabled() {
            return Ok(());
        }
        self.validate_equipment_bindings()?;
        self.equipment.index.missing = self.missing_equipment();
        self.equipment.index.bump();
        self.refresh_all_equipment();
        Ok(())
    }

    fn validate_equipment_bindings(&self) -> Result<(), String> {
        for (&formation, binding) in &self.equipment.bindings {
            if self.oob.formation(formation).is_none_or(|f| {
                f.kind() != FormationKind::Regiment || f.hq_unit() != Some(binding.hq)
            }) || self.equipment_custodians(formation) != binding.battalions
            {
                return Err("Regiment lost its pinned equipment identity".into());
            }
        }
        Ok(())
    }
}
