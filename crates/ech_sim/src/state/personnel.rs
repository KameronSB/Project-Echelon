//! Transactions and indexed, quarter-hourly personnel delivery.
use super::*;
use crate::personnel::{
    CountryPersonnel, UnitPersonnel, apportion, apportion_categories, faction_index,
};
use crate::{
    CountryId, PersonnelCategory, PersonnelCommandFailure, PersonnelCommandResult, PersonnelConfig,
    PersonnelCounts, PersonnelPools, PersonnelState, PersonnelSummary, ReplacementReason,
    SupplyAccessReason, SupplyOffReplacementPolicy, UnitPersonnelStatus,
};

const CREDIT_DENOMINATOR: u64 = 40_000;

impl GameState {
    /// Explicit scenario opt-in. Legacy Strength is mapped downward without
    /// refilling damaged units; reserves are finite authored endowments.
    pub fn enable_personnel(&mut self, config: PersonnelConfig) -> Result<(), String> {
        if self.countries.explicit {
            return Err("explicit country setup owns the starting personnel balances".into());
        }
        let balances = [FactionId::SideA, FactionId::SideB]
            .map(|side| {
                let i = faction_index(side);
                (
                    CountryId::legacy(side),
                    (config.initial_reserves[i], config.automatic_conversion[i]),
                )
            })
            .into_iter()
            .collect();
        self.enable_country_personnel(config, balances)
    }

    pub(crate) fn enable_country_personnel(
        &mut self,
        config: PersonnelConfig,
        balances: BTreeMap<CountryId, (PersonnelPools, bool)>,
    ) -> Result<(), String> {
        config.validate()?;
        if self.personnel.enabled() || self.clock.elapsed() != SimTick::ZERO {
            return Err("personnel must be enabled exactly once at scenario tick zero".into());
        }
        if self.units.len() > crate::personnel::MAX_PERSONNEL_UNITS {
            return Err("initial roster exceeds the personnel container budget".into());
        }
        let mut personnel = PersonnelState::default();
        for (id, (reserves, automatic_conversion)) in balances {
            let initial = reserves
                .checked_total()
                .filter(|&v| v <= u64::from(u32::MAX))
                .ok_or("country personnel reserve exceeds accounting bound")?;
            if self.country(id).is_none() {
                return Err("personnel endowment references an absent country".into());
            }
            personnel.countries.insert(
                id,
                CountryPersonnel {
                    reserves,
                    initial,
                    automatic_conversion,
                    ..Default::default()
                },
            );
        }
        for unit in self.units.values() {
            let authorised = config.establishment(unit.role());
            let ratio = u64::from(unit.strength().value().min(unit.maximum_strength().value()));
            let maximum = u64::from(unit.maximum_strength().value()).max(1);
            let actual = if unit.is_surviving() {
                let target = authorised.total() * ratio / maximum;
                apportion_categories(authorised, target, &mut [0; 3])
            } else {
                PersonnelCounts::default()
            };
            let country = self
                .unit_country(unit.id())
                .ok_or("unit without a national owner")?;
            let account = personnel
                .countries
                .get_mut(&country)
                .ok_or("missing personnel endowment")?;
            account.initial = account
                .initial
                .checked_add(actual.total())
                .filter(|n| *n <= u64::from(u32::MAX))
                .ok_or("initial personnel exceeds the v1 country accounting bound")?;
            let record = UnitPersonnel::new(unit.faction(), authorised, actual);
            if actual != authorised && unit.is_surviving() {
                personnel.deficits.insert(unit.id());
            }
            personnel.records.insert(unit.id(), record);
        }
        personnel.config = Some(config);
        self.personnel = personnel;
        let ids: Vec<_> = self.personnel.records.keys().copied().collect();
        for id in ids {
            self.sync_personnel_unit(id);
        }
        self.refresh_command_graph();
        self.refresh_personnel_summary_cache(&[]);
        self.personnel.revision = self.personnel.revision.saturating_add(1);
        self.validate_personnel()
    }

    pub fn personnel_state(&self) -> &PersonnelState {
        &self.personnel
    }
    pub fn personnel_revision(&self) -> u64 {
        self.personnel.revision
    }
    pub fn personnel_work_diagnostics(&self) -> crate::PersonnelWorkDiagnostics {
        self.personnel.summaries.work
    }
    pub fn reset_personnel_work_diagnostics(&mut self) {
        self.personnel.summaries.work = Default::default();
    }
    pub fn personnel_pools(&self, faction: FactionId) -> Option<PersonnelPools> {
        self.country_personnel_pools(self.unique_country_for_faction(faction)?)
    }
    pub fn personnel_auto_conversion(&self, faction: FactionId) -> Option<bool> {
        self.personnel
            .countries
            .get(&self.unique_country_for_faction(faction)?)
            .map(|a| a.automatic_conversion)
    }
    pub fn country_personnel_pools(&self, id: CountryId) -> Option<PersonnelPools> {
        self.personnel.countries.get(&id).map(|a| a.reserves)
    }
    pub fn country_automatic_conversion(&self, id: CountryId) -> bool {
        self.personnel
            .countries
            .get(&id)
            .is_some_and(|a| a.automatic_conversion)
    }
    pub fn country_personnel_losses(&self, id: CountryId) -> u64 {
        self.personnel.countries.get(&id).map_or(0, |a| a.losses)
    }
    pub fn country_personnel_summary(&self, id: CountryId) -> PersonnelSummary {
        self.personnel
            .summaries
            .countries
            .get(&id)
            .copied()
            .unwrap_or_default()
    }
    pub fn faction_personnel_summary(&self, faction: FactionId) -> Option<PersonnelSummary> {
        if !self.personnel.enabled() {
            return None;
        }
        Some(self.personnel.summaries.factions[faction_index(faction)])
    }
    /// Effective membership includes physical HQs once; logical nodes add no staff.
    pub fn formation_personnel_summary(&self, formation: FormationId) -> Option<PersonnelSummary> {
        if !self.personnel.enabled() || self.oob.formation(formation).is_none() {
            return None;
        }
        self.personnel.summaries.formations.get(&formation).copied()
    }
    pub fn unit_personnel_status(&self, id: UnitId) -> Option<UnitPersonnelStatus> {
        let config = self.personnel.config.as_ref()?;
        let record = self.personnel.records.get(&id)?;
        let (regular, leadership, combat) = record.factors(config.leadership_floor_basis_points);
        Some(UnitPersonnelStatus {
            actual: record.actual,
            authorised: record.authorised,
            losses: record.losses,
            replacements_enabled: record.replacements_enabled,
            reason: self.personnel_replacement_reason(id),
            hourly_rate_basis_points: config.hourly_rate_basis_points,
            regular_factor_basis_points: regular,
            leadership_factor_basis_points: leadership,
            combat_factor_basis_points: combat,
        })
    }

    /// Authors a depleted demonstration container. Removed staff become declared
    /// historical losses; this setup operation can never add personnel.
    pub fn set_initial_unit_personnel(
        &mut self,
        id: UnitId,
        actual: PersonnelCounts,
    ) -> Result<(), String> {
        if self.clock.elapsed() != SimTick::ZERO {
            return Err("initial personnel changes require tick zero".into());
        }
        let country = self
            .unit_country(id)
            .ok_or("unit without a national owner")?;
        let account = self
            .personnel
            .countries
            .get_mut(&country)
            .ok_or("unknown personnel account")?;
        let record = self
            .personnel
            .records
            .get_mut(&id)
            .ok_or("unknown personnel container")?;
        if !actual.within(record.actual) {
            return Err("initial depletion may only remove existing personnel".into());
        }
        let old_officers = record.actual.officers;
        let lost = actual.deficit(record.actual);
        record.actual = actual;
        record.losses.add(lost);
        account.losses += lost.total();
        if record.actual != record.authorised {
            self.personnel.deficits.insert(id);
        } else {
            self.personnel.deficits.remove(&id);
        }
        self.personnel.revision = self.personnel.revision.saturating_add(1);
        self.sync_personnel_unit(id);
        self.reconcile_officer_losses(id, old_officers, actual.officers);
        self.note_personnel_changes(&[id]);
        Ok(())
    }

    pub(super) fn resolve_personnel_actor(
        &self,
        actor: Option<CountryId>,
        side: FactionId,
    ) -> Result<CountryId, PersonnelCommandFailure> {
        actor
            .or_else(|| (!self.countries.explicit).then(|| CountryId::legacy(side)))
            .filter(|id| {
                self.country(*id)
                    .is_some_and(|country| country.faction == side)
            })
            .ok_or(PersonnelCommandFailure::CountryAuthorityRequired)
    }

    pub(crate) fn admit_personnel_conversion(
        &mut self,
        country: CountryId,
        category: PersonnelCategory,
        quantity: u64,
    ) -> PersonnelCommandResult {
        let Some(account) = self.personnel.countries.get_mut(&country) else {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::Disabled);
        };
        let pools = &mut account.reserves;
        if quantity == 0 {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::ZeroQuantity);
        }
        if pools.raw < quantity {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::InsufficientRaw {
                available: pools.raw,
            });
        }
        let Some(next) = pools.get(category).checked_add(quantity) else {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::Overflow);
        };
        pools.raw -= quantity;
        pools.set(category, next);
        self.personnel.revision = self.personnel.revision.saturating_add(1);
        PersonnelCommandResult::Converted { category, quantity }
    }
    pub(crate) fn admit_automatic_personnel_conversion(
        &mut self,
        country: CountryId,
        enabled: bool,
    ) -> PersonnelCommandResult {
        let Some(account) = self.personnel.countries.get_mut(&country) else {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::Disabled);
        };
        account.automatic_conversion = enabled;
        self.personnel.revision = self.personnel.revision.saturating_add(1);
        PersonnelCommandResult::AutomaticConversionSet { enabled }
    }
    pub(crate) fn admit_unit_replacements(
        &mut self,
        country: CountryId,
        id: UnitId,
        enabled: bool,
    ) -> PersonnelCommandResult {
        if !self.personnel.enabled() {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::Disabled);
        }
        let owner = self.unit_country(id);
        let Some(record) = self.personnel.records.get_mut(&id) else {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::UnknownUnit);
        };
        if owner != Some(country) {
            return PersonnelCommandResult::Rejected(PersonnelCommandFailure::WrongFaction);
        }
        record.replacements_enabled = enabled;
        if !enabled {
            record.replacement_credit %= CREDIT_DENOMINATOR;
        }
        self.personnel.revision = self.personnel.revision.saturating_add(1);
        PersonnelCommandResult::ReplacementsSet {
            unit_id: id,
            enabled,
        }
    }

    fn personnel_delivery_block(&self, id: UnitId) -> Option<ReplacementReason> {
        let config = self.personnel.config.as_ref()?;
        let record = self.personnel.records.get(&id)?;
        let Some(unit) = self.units.get(&id) else {
            return Some(ReplacementReason::Destroyed);
        };
        if unit.is_in_rail_transit() {
            return Some(ReplacementReason::RailTransit);
        }
        if !unit.is_on_map() {
            return Some(ReplacementReason::Destroyed);
        }
        if !record.replacements_enabled {
            return Some(ReplacementReason::Disabled);
        }
        if self.engagements.contains_key(&id) {
            return Some(ReplacementReason::InCombat);
        }
        if unit.disposition() == UnitDisposition::Routed {
            return Some(ReplacementReason::Routed);
        }
        if self.supply.config.is_some() {
            match self.unit_supply_status(id).map(|s| s.reason) {
                Some(SupplyAccessReason::Connected) => None,
                Some(SupplyAccessReason::Pending) | None => {
                    Some(ReplacementReason::ConnectionPending)
                }
                _ => Some(ReplacementReason::Isolated),
            }
        } else {
            match config.supply_off_policy {
                SupplyOffReplacementPolicy::Blocked => Some(ReplacementReason::SupplyOffBlocked),
                SupplyOffReplacementPolicy::FriendlyTerritory => (self.control_at(unit.position())
                    != Some(TerritorialControl::Controlled(unit.faction())))
                .then_some(ReplacementReason::Isolated),
            }
        }
    }
    fn personnel_replacement_reason(&self, id: UnitId) -> ReplacementReason {
        if let Some(reason) = self.personnel_delivery_block(id) {
            return reason;
        }
        let Some(record) = self.personnel.records.get(&id) else {
            return ReplacementReason::Destroyed;
        };
        if record.actual == record.authorised {
            return ReplacementReason::FullyStaffed;
        }
        let Some(account) = self
            .unit_country(id)
            .and_then(|c| self.personnel.countries.get(&c))
        else {
            return ReplacementReason::Disabled;
        };
        let pools = account.reserves;
        if !(account.automatic_conversion && pools.raw > 0) {
            for category in PersonnelCategory::ALL {
                if record.actual.get(category) < record.authorised.get(category)
                    && pools.get(category) == 0
                {
                    return match category {
                        PersonnelCategory::Regular => ReplacementReason::RegularReserveExhausted,
                        PersonnelCategory::Nco => ReplacementReason::NcoReserveExhausted,
                        PersonnelCategory::Officer => ReplacementReason::OfficerReserveExhausted,
                    };
                }
            }
        }
        if record.replacement_credit < CREDIT_DENOMINATOR {
            ReplacementReason::IntervalPending
        } else {
            ReplacementReason::Delivering
        }
    }

    pub(super) fn insert_personnel_container(&mut self, unit: &mut Unit) {
        let Some(config) = &self.personnel.config else {
            return;
        };
        let record = UnitPersonnel::new(
            unit.faction(),
            config.establishment(unit.role()),
            PersonnelCounts::default(),
        );
        let (_, leadership, combat) = record.factors(config.leadership_floor_basis_points);
        unit.set_personnel_derived_state(0, record.authorised.total(), combat, leadership);
        self.personnel.records.insert(unit.id(), record);
        self.personnel.deficits.insert(unit.id());
        self.personnel.revision = self.personnel.revision.saturating_add(1);
    }
    fn sync_personnel_unit(&mut self, id: UnitId) {
        let before = self.units.get(&id).map(|u| {
            (
                u.is_organised_combat_unit(),
                unit_represents_manoeuvre_strength(u),
            )
        });
        self.sync_personnel_unit_silent(id);
        let after = self.units.get(&id).map(|u| {
            (
                u.is_organised_combat_unit(),
                unit_represents_manoeuvre_strength(u),
            )
        });
        if before.zip(after).is_some_and(|(a, b)| a.1 != b.1) {
            self.note_manoeuvre_roster_change(id);
        }
        if before.zip(after).is_some_and(|(a, b)| a.0 != b.0) {
            self.mark_assigned_front_line_pending(id);
            if let Some(position) = self.units.get(&id).map(Unit::position) {
                self.wake_offensives_at(&[position]);
                self.wake_defensive_at(&[position]);
            }
        }
    }
    // Loading reconstructs only derived factors; it must not publish new work.
    fn sync_personnel_unit_silent(&mut self, id: UnitId) {
        if let (Some(record), Some(unit)) =
            (self.personnel.records.get(&id), self.units.get_mut(&id))
        {
            let floor = self
                .personnel
                .config
                .as_ref()
                .map_or(5_000, |c| c.leadership_floor_basis_points);
            let (_, leadership, combat) = record.factors(floor);
            unit.set_personnel_derived_state(
                record.actual.total(),
                record.authorised.total(),
                combat,
                leadership,
            );
        }
    }
    pub(super) fn apply_personnel_combat_losses(&mut self, id: UnitId, strength_loss: u16) {
        let Some(country) = self.unit_country(id) else {
            return;
        };
        let Some(account) = self.personnel.countries.get_mut(&country) else {
            return;
        };
        let Some(record) = self.personnel.records.get_mut(&id) else {
            return;
        };
        let maximum_strength = self
            .units
            .get(&id)
            .map_or(100, |u| u.maximum_strength().value())
            .max(1);
        let numerator = u64::from(strength_loss)
            .saturating_mul(record.authorised.total())
            .saturating_add(record.casualty_strength_remainder);
        let total = (numerator / u64::from(maximum_strength)).min(record.actual.total());
        record.casualty_strength_remainder = numerator % u64::from(maximum_strength);
        let old_officers = record.actual.officers;
        let loss = apportion_categories(record.actual, total, &mut record.casualty_debts);
        for c in PersonnelCategory::ALL {
            record.actual.set(c, record.actual.get(c) - loss.get(c));
        }
        record.losses.add(loss);
        let new_officers = record.actual.officers;
        account.losses += total;
        if total > 0 {
            self.personnel.deficits.insert(id);
            self.personnel.revision = self.personnel.revision.saturating_add(1);
        }
        self.sync_personnel_unit(id);
        self.reconcile_officer_losses(id, old_officers, new_officers);
        self.refresh_personnel_summary_cache(&[id]);
    }
    pub(super) fn remove_defeated_personnel(&mut self, id: UnitId) {
        let Some(country) = self.unit_country(id) else {
            return;
        };
        let Some(account) = self.personnel.countries.get_mut(&country) else {
            return;
        };
        let Some(record) = self.personnel.records.get_mut(&id) else {
            return;
        };
        let old_officers = record.actual.officers;
        let lost = record.actual;
        record.losses.add(lost);
        record.actual = PersonnelCounts::default();
        account.losses += lost.total();
        self.personnel.deficits.remove(&id);
        self.personnel.revision = self.personnel.revision.saturating_add(1);
        self.sync_personnel_unit(id);
        self.reconcile_officer_losses(id, old_officers, 0);
        self.refresh_personnel_summary_cache(&[id]);
    }

    pub(super) fn process_personnel_replacements(&mut self) -> Vec<UnitId> {
        if self.personnel.deficits.is_empty() {
            return Vec::new();
        }
        let Some(config) = self.personnel.config.as_ref() else {
            return Vec::new();
        };
        let rate = u64::from(config.hourly_rate_basis_points);
        let phase = std::time::Instant::now();
        let ids: Vec<_> = self.personnel.deficits.iter().copied().collect();
        self.personnel.summaries.work.deficit_visits += ids.len() as u64;
        let mut claims =
            BTreeMap::<CountryId, BTreeMap<PersonnelCategory, Vec<(UnitId, u64)>>>::new();
        for id in ids {
            let blocked = self.personnel_delivery_block(id).is_some();
            let Some(country) = self.unit_country(id) else {
                continue;
            };
            let Some(record) = self.personnel.records.get_mut(&id) else {
                continue;
            };
            if blocked {
                record.replacement_credit %= CREDIT_DENOMINATOR;
                continue;
            }
            let addition = record.authorised.total() * rate;
            record.replacement_credit = record
                .replacement_credit
                .saturating_add(addition)
                .min(addition + CREDIT_DENOMINATOR - 1);
            let entitlement = record.replacement_credit / CREDIT_DENOMINATOR;
            let deficits = record.actual.deficit(record.authorised);
            let requests = apportion_categories(deficits, entitlement, &mut record.category_debts);
            for c in PersonnelCategory::ALL {
                let request = u64::from(requests.get(c));
                if request > 0 {
                    claims
                        .entry(country)
                        .or_default()
                        .entry(c)
                        .or_default()
                        .push((id, request));
                }
            }
        }
        self.personnel.summaries.work.demand_nanoseconds += elapsed_ns(phase);
        let phase = std::time::Instant::now();
        let mut changed = BTreeSet::new();
        let mut officer_recipients = BTreeSet::new();
        for (country, claims) in claims {
            let Some(faction) = self.country(country).map(|entry| entry.faction) else {
                continue;
            };
            let Some(account) = self.personnel.countries.get_mut(&country) else {
                continue;
            };
            if account.automatic_conversion {
                let mut shortages = Vec::new();
                for c in PersonnelCategory::ALL {
                    let demand: u64 = claims.get(&c).into_iter().flatten().map(|(_, n)| *n).sum();
                    let shortfall = demand.saturating_sub(account.reserves.get(c));
                    if shortfall > 0 {
                        shortages.push((c, shortfall));
                    }
                }
                let mut debts = PersonnelCategory::ALL
                    .into_iter()
                    .map(|c| (c, account.raw_debts[c.index()]))
                    .collect();
                for (c, amount) in apportion(&shortages, account.reserves.raw, &mut debts) {
                    let pools = &mut account.reserves;
                    pools.raw -= amount;
                    pools.set(c, pools.get(c) + amount);
                    if amount > 0 {
                        self.personnel.revision = self.personnel.revision.saturating_add(1);
                    }
                }
                for c in PersonnelCategory::ALL {
                    account.raw_debts[c.index()] = debts.get(&c).copied().unwrap_or(0);
                }
            }
            for c in PersonnelCategory::ALL {
                let Some(requests) = claims.get(&c) else {
                    continue;
                };
                let keyed: Vec<_> = requests
                    .iter()
                    .map(|(id, n)| ((faction, c, *id), *n))
                    .collect();
                for ((_, _, id), amount) in apportion(
                    &keyed,
                    account.reserves.get(c),
                    &mut self.personnel.allocation_debts,
                ) {
                    if amount == 0 {
                        continue;
                    }
                    if let Some(record) = self.personnel.records.get_mut(&id) {
                        record.actual.set(c, record.actual.get(c) + amount as u32);
                        record.replacement_credit -= amount * CREDIT_DENOMINATOR;
                        let pools = &mut account.reserves;
                        pools.set(c, pools.get(c) - amount);
                        changed.insert(id);
                        if c == PersonnelCategory::Officer {
                            officer_recipients.insert(id);
                        }
                        self.personnel.revision = self.personnel.revision.saturating_add(1);
                    }
                }
            }
        }
        self.personnel.summaries.work.allocation_nanoseconds += elapsed_ns(phase);
        let phase = std::time::Instant::now();
        let changed: Vec<_> = changed.into_iter().collect();
        for &id in &changed {
            self.sync_personnel_unit(id);
            if self
                .personnel
                .records
                .get(&id)
                .is_some_and(|r| r.actual == r.authorised)
            {
                self.personnel.deficits.remove(&id);
            }
        }
        self.note_personnel_changes(&changed);
        self.personnel.summaries.work.delivered_units += changed.len() as u64;
        self.personnel.summaries.work.notification_nanoseconds += elapsed_ns(phase);
        let phase = std::time::Instant::now();
        // Regular/NCO delivery cannot change an officer slot or fill a vacant
        // billet. Loss and structural lifecycle paths reconcile independently.
        self.reconcile_personnel_commanders(&officer_recipients.into_iter().collect::<Vec<_>>());
        self.personnel.summaries.work.commanders_nanoseconds += elapsed_ns(phase);
        changed
    }
    fn note_personnel_changes(&mut self, ids: &[UnitId]) {
        if ids.is_empty() {
            return;
        }
        self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        let coordinates: Vec<_> = ids
            .iter()
            .filter_map(|id| self.units.get(id))
            .map(Unit::position)
            .collect();
        self.wake_offensives_at(&coordinates);
        self.wake_defensive_at(&coordinates);
        self.note_command_unit_changes(ids);
        for &id in ids {
            self.refresh_recovery_candidate(id);
        }
        self.refresh_personnel_summary_cache(ids);
    }

    /// Save validation reads authority only; no planner, projection or route work.
    pub(crate) fn validate_personnel(&self) -> Result<(), String> {
        self.personnel.validate_bounds()?;
        if !self.personnel.enabled() {
            if !self.personnel.records.is_empty() {
                return Err("disabled personnel contains staffing records".into());
            }
            return Ok(());
        }
        self.personnel
            .config
            .as_ref()
            .ok_or("missing personnel configuration")?
            .validate()?;
        if self.personnel.records.len() != self.units.len()
            || self.personnel.records.len() > crate::personnel::MAX_PERSONNEL_UNITS
        {
            return Err("personnel container count mismatch".into());
        }
        if self.personnel.countries.len() != self.countries.entries.len()
            || self
                .personnel
                .countries
                .keys()
                .any(|id| self.country(*id).is_none())
        {
            return Err("country registry and personnel accounts differ".into());
        }
        let mut totals = BTreeMap::<CountryId, (u64, u64)>::new();
        for (&id, record) in &self.personnel.records {
            let unit = self
                .units
                .get(&id)
                .ok_or("personnel references absent unit")?;
            if record.faction != unit.faction()
                || !record.actual.within(record.authorised)
                || record.authorised.total() == 0
                || record.authorised.total() > 65_535
                || (!unit.is_surviving() && record.actual.total() != 0)
                || record.casualty_strength_remainder
                    >= u64::from(unit.maximum_strength().value()).max(1)
                || record.replacement_credit
                    > record.authorised.total()
                        * u64::from(
                            self.personnel
                                .config
                                .as_ref()
                                .ok_or("missing personnel configuration")?
                                .hourly_rate_basis_points,
                        )
                        + CREDIT_DENOMINATOR
                        - 1
                || record
                    .casualty_debts
                    .iter()
                    .chain(&record.category_debts)
                    .any(|d| d.unsigned_abs() > 1_000_000_000)
            {
                return Err("invalid personnel staffing, residual or credit".into());
            }
            let expected = record.actual.total() * u64::from(unit.maximum_strength().value())
                / record.authorised.total();
            if u64::from(unit.strength().value()) != expected {
                return Err("personnel and legacy Strength disagree".into());
            }
            let country = self
                .unit_country(id)
                .ok_or("personnel container without an owner")?;
            let (surviving, losses) = totals.entry(country).or_default();
            *surviving = surviving
                .checked_add(record.actual.total())
                .ok_or("surviving total overflow")?;
            *losses = losses
                .checked_add(record.losses.total())
                .ok_or("loss total overflow")?;
        }
        for (country, account) in &self.personnel.countries {
            let (surviving, losses) = totals.remove(country).unwrap_or_default();
            let accounted = account
                .reserves
                .checked_total()
                .and_then(|v| v.checked_add(surviving))
                .and_then(|v| v.checked_add(losses))
                .ok_or("accounted personnel overflow")?;
            if account.initial != accounted || losses != account.losses {
                return Err("country personnel conservation ledger differs".into());
            }
        }
        if !totals.is_empty() {
            return Err("personnel container references absent country account".into());
        }
        let expected_deficits: BTreeSet<_> = self
            .personnel
            .records
            .iter()
            .filter_map(|(&id, r)| {
                (r.actual != r.authorised && self.units.get(&id).is_some_and(Unit::is_surviving))
                    .then_some(id)
            })
            .collect();
        if self.personnel.deficits != expected_deficits
            || self.personnel.deficits.iter().any(|id| {
                self.personnel
                    .records
                    .get(id)
                    .is_none_or(|r| r.actual == r.authorised)
            })
            || self
                .personnel
                .allocation_debts
                .iter()
                .any(|((f, _, id), debt)| {
                    self.personnel
                        .records
                        .get(id)
                        .is_none_or(|r| r.faction != *f)
                        || debt.unsigned_abs() > 1_000_000_000
                })
        {
            return Err("invalid personnel deficit or fairness index".into());
        }
        Ok(())
    }
    pub(crate) fn restore_personnel(&mut self, personnel: PersonnelState) -> Result<(), String> {
        self.personnel = personnel;
        self.validate_personnel()?;
        let ids: Vec<_> = self.personnel.records.keys().copied().collect();
        for id in ids {
            self.sync_personnel_unit_silent(id);
        }
        self.refresh_personnel_summary_cache(&[]);
        Ok(())
    }

    /// Rebuild only on command-graph changes; personnel changes reduce cached
    /// direct children through affected ancestry, including each own HQ once.
    pub(super) fn refresh_personnel_summary_cache(&mut self, changed: &[UnitId]) {
        if !self.personnel.enabled() {
            return;
        }
        let phase = std::time::Instant::now();
        let rebuild =
            self.personnel.summaries.membership != Some(self.operational_membership_revision);
        let ids: Vec<_> = if rebuild {
            self.personnel.records.keys().copied().collect()
        } else {
            changed.to_vec()
        };
        if rebuild {
            self.personnel.summaries = Default::default();
        }
        let mut pending = BTreeSet::new();
        for id in ids {
            let Some(country) = self.unit_country(id) else {
                continue;
            };
            let Some(record) = self.personnel.records.get(&id) else {
                continue;
            };
            let mut next = PersonnelSummary::default();
            next.include(record);
            if self.units.get(&id).is_none_or(|u| !u.is_surviving()) {
                next.actual = PersonnelCounts::default();
                next.authorised = PersonnelCounts::default();
                next.containers = 0;
            }
            let previous = self
                .personnel
                .summaries
                .units
                .insert(id, next)
                .unwrap_or_default();
            let national = self
                .personnel
                .summaries
                .countries
                .entry(country)
                .or_default();
            subtract_summary(national, previous);
            add_summary(national, next);
            let total = &mut self.personnel.summaries.factions[faction_index(record.faction)];
            subtract_summary(total, previous);
            add_summary(total, next);
            if let Some(formation) = self
                .oob
                .battalion_formation_for_unit(id)
                .or_else(|| self.oob.hq_formation_for_unit(id))
            {
                pending.insert((
                    Reverse(
                        self.command
                            .depths
                            .get(&formation.id())
                            .copied()
                            .unwrap_or(0),
                    ),
                    formation.id(),
                ));
            }
        }
        if rebuild {
            for formation in self.oob.formations() {
                pending.insert((
                    Reverse(
                        self.command
                            .depths
                            .get(&formation.id())
                            .copied()
                            .unwrap_or(0),
                    ),
                    formation.id(),
                ));
            }
        }
        while let Some((_, id)) = pending.pop_first() {
            let Some(record) = self.oob.formation(id) else {
                continue;
            };
            let mut summary = PersonnelSummary::default();
            for unit in [record.unit(), record.hq_unit()].into_iter().flatten() {
                if let Some(own) = self.personnel.summaries.units.get(&unit) {
                    add_summary(&mut summary, *own);
                }
            }
            if let Some(children) = self.command.children.get(&id) {
                for child in children {
                    if let Some(child_summary) = self.personnel.summaries.formations.get(child) {
                        add_summary(&mut summary, *child_summary);
                    }
                }
            }
            self.personnel.summaries.formations.insert(id, summary);
            if let Some(parent) = self.command.parents.get(&id) {
                pending.insert((
                    Reverse(self.command.depths.get(parent).copied().unwrap_or(0)),
                    *parent,
                ));
            }
        }
        self.personnel.summaries.membership = Some(self.operational_membership_revision);
        self.personnel.summaries.work.rollup_nanoseconds += elapsed_ns(phase);
    }
}

fn elapsed_ns(start: std::time::Instant) -> u64 {
    start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn add_summary(total: &mut PersonnelSummary, value: PersonnelSummary) {
    total.actual.add(value.actual);
    total.authorised.add(value.authorised);
    total.losses.add(value.losses);
    total.containers += value.containers;
}
fn subtract_summary(total: &mut PersonnelSummary, value: PersonnelSummary) {
    for c in PersonnelCategory::ALL {
        total
            .actual
            .set(c, total.actual.get(c).saturating_sub(value.actual.get(c)));
        total.authorised.set(
            c,
            total
                .authorised
                .get(c)
                .saturating_sub(value.authorised.get(c)),
        );
    }
    total.losses.subtract(value.losses);
    total.containers = total.containers.saturating_sub(value.containers);
}

#[cfg(test)]
mod tests;
