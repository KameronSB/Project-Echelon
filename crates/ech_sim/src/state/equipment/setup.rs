//! Opening authoring and assignment of immutable establishment revisions.
use super::*;

type Requirements = BTreeMap<Family, u16>;

pub(super) fn base_requirements(unit: &Unit) -> Requirements {
    if let Some(kind) = unit.battalion_type() {
        let mut rows: Requirements = kind.equipment_establishment().collect();
        if matches!(
            kind,
            BattalionType::Infantry | BattalionType::MotorisedInfantry
        ) {
            // The implicit V2 allowance applies only to earlier, unbound units.
            rows.insert(
                Family::LightAntiTank,
                crate::support_companies::ORGANIC_AT_LIMIT as u16,
            );
        }
        rows
    } else {
        [(Family::Headquarters, 1)].into()
    }
}

pub(super) fn dedicated(unit: &Unit, family: Family) -> u8 {
    unit.battalion_type()
        .and_then(BattalionType::dedicated_equipment)
        .filter(|(f, _)| *f == family)
        .map_or(0, |(_, count)| count)
}

impl GameState {
    /// Setup is called only inside the host's fresh-game transaction.
    pub(crate) fn initialise_equipment(&mut self) -> Result<(), String> {
        if self.equipment_enabled()
            || self.clock.elapsed().value() != 0
            || !self.uses_explicit_countries()
        {
            return Err("Equipment requires a fresh country-owned roster".into());
        }
        self.validate_artillery_records()?;
        let mut equipment = EquipmentState {
            version: 1,
            ..Default::default()
        };
        for &country in self.countries.entries.keys() {
            equipment.national.insert(country, Accounts::default());
        }
        for unit in self.units().filter(|u| u.is_on_map()) {
            let id = unit.id();
            let owner = self.unit_country(id).ok_or("Missing equipment owner")?;
            let requirements = base_requirements(unit);
            equipment.install(
                unit,
                owner,
                requirements,
                self.artillery.records.get(&id),
                true,
            )?;
        }
        self.equipment = equipment;
        self.refresh_all_equipment();
        Ok(())
    }

    /// Runtime-created HQs start with vacancies. Insertion of a specialist
    /// cannot mint the class's default guns after the opening endowment.
    pub(in crate::state) fn register_equipment_unit(&mut self, id: UnitId) {
        if !self.equipment_enabled() {
            return;
        }
        let Some(country) = self.unit_country(id) else {
            return;
        };
        let Some(unit) = self.units.get(&id).filter(|u| u.is_on_map()) else {
            return;
        };
        if let Some(record) = self.artillery.records.get_mut(&id) {
            record.operational_guns = 0;
            record.gun_loss_remainder = 0;
        }
        // Insertion has already validated country authority. An unfunded
        // establishment cannot overflow the opening endowment.
        let result = self
            .equipment
            .install(unit, country, base_requirements(unit), None, false);
        debug_assert!(result.is_ok());
        self.refresh_equipment_capability(id);
    }

    fn require_opening(&self) -> Result<(), String> {
        if !self.equipment_enabled() || self.clock.elapsed().value() != 0 {
            return Err("Equipment opening has closed".into());
        }
        Ok(())
    }

    pub(crate) fn opening_stock(
        &mut self,
        country: CountryId,
        family: Family,
        amount: u64,
    ) -> Result<(), String> {
        self.require_opening()?;
        let accounts = self
            .equipment
            .national
            .get_mut(&country)
            .ok_or("Unknown stock owner")?;
        let t = &mut accounts[family as usize];
        t.initial = t
            .initial
            .checked_add(amount)
            .ok_or("Equipment endowment overflow")?;
        t.stockpile += amount;
        self.equipment.index.bump();
        Ok(())
    }

    /// Define a smaller endowment. Missing equipment never enters national
    /// stock. Unserviceable items remain the recipient's property.
    pub(crate) fn opening_shortage(
        &mut self,
        id: UnitId,
        family: Family,
        missing: u16,
        damaged: u16,
    ) -> Result<(), String> {
        self.require_opening()?;
        let owner = self.unit_country(id).ok_or("Missing unit owner")?;
        let accounts = self
            .equipment
            .national
            .get_mut(&owner)
            .ok_or("Missing equipment owner")?;
        let line = self
            .equipment
            .inventories
            .get_mut(&id)
            .and_then(|r| r.iter_mut().find(|l| l.family == family))
            .ok_or("Equipment absent from establishment")?;
        let record = self.artillery.records.get_mut(&id);
        let q = line.quantity(record.as_deref());
        if q.operational != q.authorised
            || missing
                .checked_add(damaged)
                .is_none_or(|n| n > q.authorised)
        {
            return Err("Invalid opening shortage or repeated adjustment".into());
        }
        let t = &mut accounts[family as usize];
        let held = q.authorised - missing;
        let after = Quantity {
            authorised: q.authorised,
            held,
            operational: held - damaged,
        };
        t.initial -= u64::from(missing);
        t.held -= u64::from(missing);
        t.operational -= u64::from(missing + damaged);
        line.write(record, after, 0);
        self.equipment.index.note(id, family, after);
        self.refresh_equipment_capability(id);
        Ok(())
    }

    /// Bind one authored Regiment in the opening transaction. Match only
    /// direct administrative members before any operational assignments.
    pub(crate) fn bind_equipment_regiment(
        &mut self,
        id: FormationId,
        key: TemplateKey,
    ) -> Result<(), String> {
        self.require_opening()?;
        let formation = self
            .oob
            .formation(id)
            .filter(|f| f.kind() == FormationKind::Regiment && f.is_active())
            .ok_or("Missing equipment Regiment")?;
        let hq = formation
            .hq_unit()
            .ok_or("Regiment requires a physical custodian")?;
        let binding = Regiment {
            key,
            hq,
            battalions: self.equipment_custodians(id),
        };
        let quote = self.regiment_requirements(&binding, &self.countries)?;
        if self.equipment.bindings.contains_key(&id)
            || self
                .equipment
                .bindings
                .values()
                .any(|b| b.units().any(|u| quote.contains_key(&u)))
        {
            return Err("Equipment custodian already bound".into());
        }
        let country = self.unit_country(hq).ok_or("Missing Regiment owner")?;
        // Change only the endowment in this opening. Do not let a second
        // initialisation replace an already missing or spent item.
        let mut replacements = EquipmentState::default();
        let accounts = self
            .equipment
            .national
            .get(&country)
            .ok_or("Missing national inventory")?;
        replacements.national.insert(country, *accounts);
        for (unit, req) in quote {
            let totals = replacements
                .national
                .get_mut(&country)
                .ok_or("Missing national inventory")?;
            let rows = self
                .equipment
                .inventories
                .get(&unit)
                .ok_or("Missing physical custodian")?;
            for line in rows {
                let q = line.quantity(self.artillery.records.get(&unit));
                if q.operational != q.authorised {
                    return Err("Bind before applying shortages".into());
                }
                let t = &mut totals[line.family as usize];
                t.authorised -= u64::from(q.authorised);
                t.initial -= u64::from(q.authorised);
                t.held -= u64::from(q.authorised);
                t.operational -= u64::from(q.authorised);
            }
            let physical = self.unit(unit).ok_or("Missing physical custodian")?;
            replacements.install(
                physical,
                country,
                req,
                self.artillery.records.get(&unit),
                true,
            )?;
        }
        self.equipment.national.extend(replacements.national);
        for (unit, lines) in replacements.inventories {
            self.equipment.inventories.insert(unit, lines);
            self.refresh_equipment_capability(unit);
        }
        self.equipment.bindings.insert(id, binding);
        self.equipment.index.bump();
        Ok(())
    }

    /// Administrative leaves retain their identity while on loan or detached.
    pub(super) fn equipment_custodians(&self, id: FormationId) -> Vec<UnitId> {
        let mut battalions: Vec<_> = self.oob.children(id).filter_map(|f| f.unit()).collect();
        battalions.sort_unstable();
        battalions
    }

    pub(super) fn regiment_requirements(
        &self,
        binding: &Regiment,
        registry: &CountryRegistry,
    ) -> Result<BTreeMap<UnitId, Requirements>, String> {
        let template = self
            .templates
            .get(binding.key)
            .ok_or("Unknown pinned equipment template")?;
        let [group] = template.draft.groups.as_slice() else {
            return Err("Expected one Regiment design".into());
        };
        if group.kind != FormationKind::Regiment
            || group.battalions.len() != binding.battalions.len()
            || !binding.battalions.windows(2).all(|w| w[0] < w[1])
            || self
                .unit(binding.hq)
                .is_none_or(|u| u.battalion_type().is_some())
            || binding
                .units()
                .any(|id| registry.unit_owners.get(&id) != Some(&template.owner))
        {
            return Err("Pinned Regiment does not match its custodian roster".into());
        }
        let mut slots = group.battalions.clone();
        slots.sort_unstable_by_key(|b| b.id);
        let mut quote = template.equipment_establishment();
        let mut result = BTreeMap::new();
        result.insert(
            binding.hq,
            quote.remove(&group.id).ok_or("Missing Regiment HQ kit")?,
        );
        for (slot, &id) in slots.iter().zip(&binding.battalions) {
            if self.unit(id).and_then(Unit::battalion_type) != Some(slot.kind) {
                return Err("Physical Battalion does not match pinned template".into());
            }
            result.insert(
                id,
                quote
                    .remove(&slot.id)
                    .ok_or("Missing Battalion establishment")?,
            );
        }
        Ok(result)
    }

    pub(super) fn refresh_all_equipment(&mut self) {
        let ids: Vec<_> = self.equipment.inventories.keys().copied().collect();
        for id in ids {
            self.refresh_equipment_capability(id);
        }
    }
}

impl Regiment {
    fn units(&self) -> impl Iterator<Item = UnitId> + '_ {
        std::iter::once(self.hq).chain(self.battalions.iter().copied())
    }
}

impl EquipmentState {
    fn install(
        &mut self,
        unit: &Unit,
        owner: CountryId,
        requirements: Requirements,
        record: Option<&ArtilleryRecord>,
        funded: bool,
    ) -> Result<(), String> {
        let accounts = self
            .national
            .get_mut(&owner)
            .ok_or("Unknown inventory country")?;
        let mut rows = Vec::with_capacity(requirements.len());
        for (family, authorised) in requirements {
            let dedicated = dedicated(unit, family);
            let local = if funded {
                authorised - u16::from(dedicated)
            } else {
                0
            };
            let line = Line {
                family,
                authorised,
                dedicated,
                local,
                damaged: 0,
                remainder: 0,
            };
            let q = line.quantity(record);
            let t = &mut accounts[family as usize];
            t.initial = t
                .initial
                .checked_add(u64::from(q.held))
                .ok_or("Equipment endowment overflow")?;
            t.authorised += u64::from(q.authorised);
            t.held += u64::from(q.held);
            t.operational += u64::from(q.operational);
            rows.push(line);
            self.index.note(unit.id(), family, q);
        }
        self.inventories.insert(unit.id(), rows);
        Ok(())
    }
}
