//! National ownership is independent of tactical allegiance and command assignment.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    FactionId, GameState, PersonnelConfig, PersonnelPools, SimTick, SupplyConfig,
    SupplyOffReplacementPolicy, SupplySourceId, UnitId,
};

const MAX_COUNTRIES: usize = 256;
const TEMPLATES: &str = include_str!("../../../assets/countries/templates.json");
const DEMO_SETUP: &str = include_str!("../../../assets/scenarios/national-resources-v1.json");

/// Stable identity across scenario setup, command admission and saves.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct CountryId(u32);

impl CountryId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }
    pub const fn value(self) -> u32 {
        self.0
    }
    /// Unambiguous ownership in sessions predating the country registry.
    pub const fn legacy(faction: FactionId) -> Self {
        match faction {
            FactionId::SideA => Self(1),
            FactionId::SideB => Self(2),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CountryTemplate {
    pub id: CountryId,
    pub name: String,
    pub short_label: String,
}

/// Prototype scenario endowments. Personnel pools exclude all deployed people.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ScenarioCountry {
    pub id: CountryId,
    pub faction: FactionId,
    pub personnel: PersonnelPools,
    pub automatic_conversion: bool,
    pub national_supply: u64,
    pub civilian_factories: u32,
    pub military_factories: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CountrySetup {
    pub version: u32,
    pub personnel: bool,
    pub national_supply: bool,
    pub countries: Vec<ScenarioCountry>,
    /// Shorthand for the authored initial roster. Resolved once at setup.
    pub side_defaults: Vec<(FactionId, CountryId)>,
    pub unit_owners: Vec<(UnitId, CountryId)>,
    pub source_owners: Vec<(SupplySourceId, CountryId)>,
}

/// Current national supplies and aggregate capacity. Personnel authority uses
/// the same CountryId in the typed personnel system.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CountryState {
    pub name: String,
    pub short_label: String,
    pub faction: FactionId,
    pub national_supply: u64,
    pub civilian_factories: u32,
    pub military_factories: u32,
    pub(crate) initial_supply: u64,
    pub(crate) delivered_supply: u64,
}

impl CountryState {
    /// National stock actually credited to units since the scenario began.
    pub const fn delivered_supply(&self) -> u64 {
        self.delivered_supply
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct CountryRegistry {
    pub(crate) explicit: bool,
    pub(crate) national_supply: bool,
    personnel: bool,
    pub(crate) entries: BTreeMap<CountryId, CountryState>,
    pub(crate) unit_owners: BTreeMap<UnitId, CountryId>,
    source_owners: BTreeMap<SupplySourceId, CountryId>,
}

impl Default for CountryRegistry {
    fn default() -> Self {
        // Legacy loads never consult editable templates or grant resources.
        let entries = [FactionId::SideA, FactionId::SideB]
            .map(|faction| {
                let label = faction.technical_label();
                (
                    CountryId::legacy(faction),
                    CountryState {
                        name: format!("Country {label}"),
                        short_label: label.into(),
                        faction,
                        national_supply: 0,
                        initial_supply: 0,
                        delivered_supply: 0,
                        civilian_factories: 0,
                        military_factories: 0,
                    },
                )
            })
            .into();
        Self {
            explicit: false,
            national_supply: false,
            personnel: false,
            entries,
            unit_owners: BTreeMap::new(),
            source_owners: BTreeMap::new(),
        }
    }
}

fn valid_label(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn unique_map<K: Copy + Ord, V: Copy>(pairs: &[(K, V)]) -> Result<BTreeMap<K, V>, String> {
    let map: BTreeMap<_, _> = pairs.iter().copied().collect();
    if map.len() != pairs.len() {
        return Err("duplicate country ownership reference".into());
    }
    Ok(map)
}

impl CountryRegistry {
    pub(crate) fn validate(
        &self,
        state: &GameState,
        supply: Option<&SupplyConfig>,
        personnel_enabled: bool,
    ) -> Result<(), String> {
        if !self.explicit
            || self.entries.is_empty()
            || self.entries.len() > MAX_COUNTRIES
            || self.national_supply && supply.is_none()
            || self.personnel != personnel_enabled
        {
            return Err("incompatible country registry and session features".into());
        }
        if !state.production.is_empty()
            && (!self.national_supply || !state.production.keys().eq(self.entries.keys()))
        {
            return Err("invalid production country set".into());
        }
        if state.lifecycle.returned_supply.iter().any(|(id, &amount)| {
            !self.national_supply
                || amount == 0
                || self
                    .entries
                    .get(id)
                    .is_none_or(|c| amount > c.delivered_supply)
        }) {
            return Err("invalid supply return ledger".into());
        }
        for (id, country) in &self.entries {
            let industry = state.production.get(id);
            let funds = country
                .initial_supply
                .checked_add(industry.map_or(0, |p| p.produced))
                .and_then(|v| {
                    v.checked_add(
                        state
                            .lifecycle
                            .returned_supply
                            .get(id)
                            .copied()
                            .unwrap_or_default(),
                    )
                });
            if id.value() == 0
                || !valid_label(&country.name, 80)
                || !valid_label(&country.short_label, 16)
                || funds.is_none()
                || industry.is_some_and(|p| !p.valid(country, state.clock().elapsed().value()))
                || country
                    .national_supply
                    .checked_add(country.delivered_supply)
                    != funds
                || (!self.national_supply && country.delivered_supply != 0)
            {
                return Err(format!(
                    "invalid identity or supply accounting for country {}",
                    id.value()
                ));
            }
        }
        if self.unit_owners.len() != state.units().len()
            || state.units().any(|unit| {
                self.unit_owners
                    .get(&unit.id())
                    .and_then(|id| self.entries.get(id))
                    .is_none_or(|c| c.faction != unit.faction())
            })
        {
            return Err("unit country ownership disagrees with the physical roster".into());
        }
        let sources = supply.map_or(&[][..], |config| config.sources.as_slice());
        if sources.len() != self.source_owners.len()
            || sources.iter().any(|source| {
                self.source_owners
                    .get(&source.id)
                    .and_then(|id| self.entries.get(id))
                    .is_none_or(|country| country.faction != source.faction)
            })
        {
            return Err(
                "supply source country ownership disagrees with supply configuration".into(),
            );
        }
        Ok(())
    }
}

impl GameState {
    pub fn country(&self, id: CountryId) -> Option<&CountryState> {
        self.countries.entries.get(&id)
    }
    pub fn unit_country(&self, unit: UnitId) -> Option<CountryId> {
        if self.countries.explicit {
            self.countries.unit_owners.get(&unit).copied()
        } else {
            self.unit(unit).map(|u| CountryId::legacy(u.faction()))
        }
    }
    pub fn source_country(&self, source: SupplySourceId) -> Option<CountryId> {
        if self.countries.explicit {
            self.countries.source_owners.get(&source).copied()
        } else {
            self.supply_config()?
                .sources
                .iter()
                .find(|s| s.id == source)
                .map(|s| CountryId::legacy(s.faction))
        }
    }
    pub fn unique_country_for_faction(&self, faction: FactionId) -> Option<CountryId> {
        if !self.countries.explicit {
            return Some(CountryId::legacy(faction));
        }
        let mut matches = self
            .countries
            .entries
            .iter()
            .filter(|(_, c)| c.faction == faction);
        let (&id, _) = matches.next()?;
        matches.next().is_none().then_some(id)
    }
    pub fn national_supply_enabled(&self) -> bool {
        self.countries.national_supply
    }
    pub fn uses_explicit_countries(&self) -> bool {
        self.countries.explicit
    }
    pub(crate) fn validate_countries(&self) -> Result<(), String> {
        if self.countries.explicit {
            self.countries
                .validate(self, self.supply_config(), self.personnel.enabled())?;
        }
        Ok(())
    }

    /// Installs ownership and remaining national reserves once in a fresh session.
    /// A rejected setup leaves the caller's entire simulation intact.
    pub fn install_countries(
        &mut self,
        templates: &[CountryTemplate],
        setup: &CountrySetup,
    ) -> Result<(), String> {
        if self.countries.explicit
            || self.equipment_enabled()
            || !self.templates.is_empty()
            || self.personnel.enabled()
            || self.clock().elapsed() != SimTick::ZERO
            || self.orders().next().is_some()
            || self.combats().next().is_some()
            || self.front_line_orders().next().is_some()
            || setup.version != 1
            || templates.len() > MAX_COUNTRIES
            || setup.countries.len() > MAX_COUNTRIES
            || setup.unit_owners.len() > self.units().len()
            || setup.source_owners.len() != self.supply_config().map_or(0, |s| s.sources.len())
        {
            return Err(
                "country setup requires a fresh session and a supported, bounded registry".into(),
            );
        }
        let mut catalog = BTreeMap::new();
        for template in templates {
            if template.id.value() == 0
                || !valid_label(&template.name, 80)
                || !valid_label(&template.short_label, 16)
                || catalog.insert(template.id, template).is_some()
            {
                return Err("invalid or duplicate country template".into());
            }
        }
        let mut entries = BTreeMap::new();
        let mut balances = BTreeMap::new();
        for country in &setup.countries {
            let template = catalog
                .get(&country.id)
                .ok_or("unknown scenario country template")?;
            if !setup.personnel
                && (country.personnel != PersonnelPools::default() || country.automatic_conversion)
                || country
                    .personnel
                    .checked_total()
                    .is_none_or(|n| n > u64::from(u32::MAX))
            {
                return Err("invalid starting personnel or disabled personnel feature".into());
            }
            if entries
                .insert(
                    country.id,
                    CountryState {
                        name: template.name.clone(),
                        short_label: template.short_label.clone(),
                        faction: country.faction,
                        national_supply: country.national_supply,
                        initial_supply: country.national_supply,
                        delivered_supply: 0,
                        civilian_factories: country.civilian_factories,
                        military_factories: country.military_factories,
                    },
                )
                .is_some()
            {
                return Err("duplicate scenario country".into());
            }
            balances.insert(
                country.id,
                (country.personnel, country.automatic_conversion),
            );
        }
        let defaults = unique_map(&setup.side_defaults)?;
        for (side, id) in &defaults {
            if entries.get(id).is_none_or(|c| c.faction != *side) {
                return Err("invalid country for initial side roster".into());
            }
        }
        let mut owners = unique_map(&setup.unit_owners)?;
        for unit in self.units() {
            if let std::collections::btree_map::Entry::Vacant(entry) = owners.entry(unit.id()) {
                entry.insert(
                    *defaults
                        .get(&unit.faction())
                        .ok_or("missing initial unit country")?,
                );
            }
        }
        let registry = CountryRegistry {
            explicit: true,
            national_supply: setup.national_supply,
            personnel: setup.personnel,
            entries,
            unit_owners: owners,
            source_owners: unique_map(&setup.source_owners)?,
        };
        registry.validate(self, self.supply_config(), setup.personnel)?;
        let mut candidate = self.clone();
        candidate.countries = registry;
        if setup.personnel {
            let rules = PersonnelConfig::v1(
                [PersonnelPools::default(); 2],
                SupplyOffReplacementPolicy::FriendlyTerritory,
            );
            candidate.enable_country_personnel(rules, balances)?;
        }
        *self = candidate;
        Ok(())
    }
}

/// Installs the A/B sandbox configuration after its physical roster and sources.
pub fn install_national_resources_demo(state: &mut GameState) -> Result<(), String> {
    install_sandbox_countries(state, DEMO_SETUP)
}

pub(crate) fn install_sandbox_countries(state: &mut GameState, setup: &str) -> Result<(), String> {
    let templates: Vec<CountryTemplate> =
        serde_json::from_str(TEMPLATES).map_err(|e| e.to_string())?;
    let setup: CountrySetup = serde_json::from_str(setup).map_err(|e| e.to_string())?;
    for side in [FactionId::SideA, FactionId::SideB] {
        if !setup
            .countries
            .iter()
            .any(|country| country.id == CountryId::legacy(side) && country.faction == side)
        {
            return Err(format!(
                "sandbox requires its controllable country on Side {side}"
            ));
        }
    }
    if !setup.national_supply || !setup.personnel {
        return Err("country resource sandbox requires personnel and national supply".into());
    }
    state.install_countries(&templates, &setup)
}

/// Immutable authoring content bound by the demonstration's save identity.
pub fn national_resources_content_fingerprint() -> String {
    sandbox_country_fingerprint(b"ech-national-resources-v1\0", DEMO_SETUP)
}

pub(crate) fn sandbox_country_fingerprint(domain: &[u8], setup: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(TEMPLATES.as_bytes());
    hasher.update(b"\0");
    hasher.update(setup.as_bytes());
    hasher.finalize().to_hex().to_string()
}

#[cfg(test)]
mod tests;
