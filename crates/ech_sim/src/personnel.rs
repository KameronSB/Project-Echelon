//! Typed, conserved personnel for the explicitly opted-in personnel sandbox.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{BattalionType, CountryId, FactionId, FormationId, Unit, UnitId};

pub(crate) const MAX_PERSONNEL_UNITS: usize = 65_536;

/// Regular personnel excludes NCOs and officers.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum PersonnelCategory {
    Regular,
    Nco,
    Officer,
}

impl PersonnelCategory {
    pub const ALL: [Self; 3] = [Self::Regular, Self::Nco, Self::Officer];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Regular => "Regular",
            Self::Nco => "NCO",
            Self::Officer => "Officer",
        }
    }
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Regular => 0,
            Self::Nco => 1,
            Self::Officer => 2,
        }
    }
}

/// One physical container's authorised or actual staffing, never a hierarchy copy.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct PersonnelCounts {
    pub regular: u32,
    pub ncos: u32,
    pub officers: u32,
}

impl PersonnelCounts {
    pub const fn new(regular: u32, ncos: u32, officers: u32) -> Self {
        Self {
            regular,
            ncos,
            officers,
        }
    }
    pub const fn total(self) -> u64 {
        self.regular as u64 + self.ncos as u64 + self.officers as u64
    }
    pub const fn get(self, category: PersonnelCategory) -> u32 {
        match category {
            PersonnelCategory::Regular => self.regular,
            PersonnelCategory::Nco => self.ncos,
            PersonnelCategory::Officer => self.officers,
        }
    }
    pub(crate) fn set(&mut self, category: PersonnelCategory, count: u32) {
        match category {
            PersonnelCategory::Regular => self.regular = count,
            PersonnelCategory::Nco => self.ncos = count,
            PersonnelCategory::Officer => self.officers = count,
        }
    }
    pub fn within(self, authorised: Self) -> bool {
        self.regular <= authorised.regular
            && self.ncos <= authorised.ncos
            && self.officers <= authorised.officers
    }
    pub fn deficit(self, authorised: Self) -> Self {
        Self::new(
            authorised.regular.saturating_sub(self.regular),
            authorised.ncos.saturating_sub(self.ncos),
            authorised.officers.saturating_sub(self.officers),
        )
    }
    pub(crate) fn add(&mut self, other: Self) {
        self.regular = self.regular.saturating_add(other.regular);
        self.ncos = self.ncos.saturating_add(other.ncos);
        self.officers = self.officers.saturating_add(other.officers);
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct PersonnelPools {
    pub raw: u64,
    pub regular: u64,
    pub ncos: u64,
    pub officers: u64,
}
impl PersonnelPools {
    pub const fn new(raw: u64, regular: u64, ncos: u64, officers: u64) -> Self {
        Self {
            raw,
            regular,
            ncos,
            officers,
        }
    }
    pub const fn get(self, category: PersonnelCategory) -> u64 {
        match category {
            PersonnelCategory::Regular => self.regular,
            PersonnelCategory::Nco => self.ncos,
            PersonnelCategory::Officer => self.officers,
        }
    }
    pub fn checked_total(self) -> Option<u64> {
        self.raw
            .checked_add(self.regular)?
            .checked_add(self.ncos)?
            .checked_add(self.officers)
    }
    pub(crate) fn set(&mut self, category: PersonnelCategory, value: u64) {
        match category {
            PersonnelCategory::Regular => self.regular = value,
            PersonnelCategory::Nco => self.ncos = value,
            PersonnelCategory::Officer => self.officers = value,
        }
    }
}

/// Supply-off eligibility is explicit; existing scenarios remain personnel-off.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SupplyOffReplacementPolicy {
    Blocked,
    FriendlyTerritory,
}

/// Versioned tunables. One tick is fifteen minutes; the default is 2% per hour.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PersonnelConfig {
    pub version: u32,
    pub initial_reserves: [PersonnelPools; 2],
    pub automatic_conversion: [bool; 2],
    pub supply_off_policy: SupplyOffReplacementPolicy,
    pub hourly_rate_basis_points: u16,
    pub leadership_floor_basis_points: u16,
    pub infantry_establishment: PersonnelCounts,
    pub headquarters_establishment: PersonnelCounts,
}
impl PersonnelConfig {
    pub fn v1(
        initial_reserves: [PersonnelPools; 2],
        supply_off_policy: SupplyOffReplacementPolicy,
    ) -> Self {
        Self {
            version: 1,
            initial_reserves,
            automatic_conversion: [true; 2],
            supply_off_policy,
            hourly_rate_basis_points: 200,
            leadership_floor_basis_points: 5_000,
            infantry_establishment: BattalionType::Infantry.definition().personnel,
            headquarters_establishment: PersonnelCounts::new(40, 8, 2),
        }
    }
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.version != 1
            || self.hourly_rate_basis_points == 0
            || self.hourly_rate_basis_points > 10_000
            || self.leadership_floor_basis_points > 10_000
            || self.infantry_establishment.total() == 0
            || self.headquarters_establishment.total() == 0
            || self.infantry_establishment.total() > 65_535
            || self.headquarters_establishment.total() > 65_535
            || self
                .initial_reserves
                .iter()
                .any(|p| p.checked_total().is_none_or(|n| n > u64::from(u32::MAX)))
        {
            return Err("invalid personnel version, rate, establishment or reserve bounds".into());
        }
        Ok(())
    }
    pub(crate) const fn establishment(&self, unit: &Unit) -> PersonnelCounts {
        match unit.battalion_type() {
            Some(BattalionType::Infantry) => self.infantry_establishment,
            Some(kind) => kind.definition().personnel,
            None => match unit.combat_profile_id() {
                crate::CombatProfileId::ArtilleryRegimentHeadquarters => {
                    PersonnelCounts::new(260, 30, 10)
                }
                _ => self.headquarters_establishment,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplacementReason {
    Disabled,
    InCombat,
    Routed,
    Destroyed,
    Isolated,
    ConnectionPending,
    SupplyOffBlocked,
    IntervalPending,
    RegularReserveExhausted,
    NcoReserveExhausted,
    OfficerReserveExhausted,
    FullyStaffed,
    Delivering,
}
impl ReplacementReason {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Replacements disabled",
            Self::InCombat => "In combat",
            Self::Routed => "Routed",
            Self::Destroyed => "Destroyed / captured",
            Self::Isolated => "Isolated",
            Self::ConnectionPending => "Replacement connection pending",
            Self::SupplyOffBlocked => "Supply-off replacements blocked",
            Self::IntervalPending => "Replacement interval pending",
            Self::RegularReserveExhausted => "Regular reserve exhausted",
            Self::NcoReserveExhausted => "NCO reserve exhausted",
            Self::OfficerReserveExhausted => "Officer reserve exhausted",
            Self::FullyStaffed => "Fully staffed",
            Self::Delivering => "Eligible for bounded replacements",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitPersonnelStatus {
    pub actual: PersonnelCounts,
    pub authorised: PersonnelCounts,
    pub losses: PersonnelCounts,
    pub replacements_enabled: bool,
    pub reason: ReplacementReason,
    pub hourly_rate_basis_points: u16,
    pub regular_factor_basis_points: u16,
    pub leadership_factor_basis_points: u16,
    pub combat_factor_basis_points: u16,
}

/// Cumulative losses across physical containers. An operational formation or
/// tactical side can contain several countries, each with a full u32 ledger.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PersonnelLossTotals {
    pub regular: u64,
    pub ncos: u64,
    pub officers: u64,
}

impl PersonnelLossTotals {
    pub const fn total(self) -> u64 {
        self.regular + self.ncos + self.officers
    }

    pub const fn get(self, category: PersonnelCategory) -> u64 {
        match category {
            PersonnelCategory::Regular => self.regular,
            PersonnelCategory::Nco => self.ncos,
            PersonnelCategory::Officer => self.officers,
        }
    }

    pub(crate) fn add(&mut self, other: Self) {
        self.regular += other.regular;
        self.ncos += other.ncos;
        self.officers += other.officers;
    }

    pub(crate) fn subtract(&mut self, previous: Self) {
        self.regular -= previous.regular;
        self.ncos -= previous.ncos;
        self.officers -= previous.officers;
    }
}

impl From<PersonnelCounts> for PersonnelLossTotals {
    fn from(value: PersonnelCounts) -> Self {
        Self {
            regular: u64::from(value.regular),
            ncos: u64::from(value.ncos),
            officers: u64::from(value.officers),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PersonnelSummary {
    pub actual: PersonnelCounts,
    pub authorised: PersonnelCounts,
    pub losses: PersonnelLossTotals,
    pub containers: usize,
}
impl PersonnelSummary {
    pub(crate) fn include(&mut self, record: &UnitPersonnel) {
        self.actual.add(record.actual);
        self.authorised.add(record.authorised);
        self.losses.add(record.losses.into());
        self.containers += 1;
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct UnitPersonnel {
    pub(crate) faction: FactionId,
    pub(crate) authorised: PersonnelCounts,
    pub(crate) actual: PersonnelCounts,
    pub(crate) losses: PersonnelCounts,
    pub(crate) replacements_enabled: bool,
    /// Numerator at denominator 40,000; at most one normal tick plus a fraction.
    pub(crate) replacement_credit: u64,
    pub(crate) casualty_strength_remainder: u64,
    pub(crate) casualty_debts: [i64; 3],
    pub(crate) category_debts: [i64; 3],
}
impl UnitPersonnel {
    pub(crate) fn new(
        faction: FactionId,
        authorised: PersonnelCounts,
        actual: PersonnelCounts,
    ) -> Self {
        Self {
            faction,
            authorised,
            actual,
            losses: PersonnelCounts::default(),
            replacements_enabled: true,
            replacement_credit: 0,
            casualty_strength_remainder: 0,
            casualty_debts: [0; 3],
            category_debts: [0; 3],
        }
    }
    pub(crate) fn factors(&self, leadership_floor: u16) -> (u16, u16, u16) {
        let regular = staffing_ratio(self.actual.regular, self.authorised.regular);
        let leadership_ratio = staffing_ratio(self.actual.ncos, self.authorised.ncos).min(
            staffing_ratio(self.actual.officers, self.authorised.officers),
        );
        let leadership = leadership_floor
            + (u32::from(10_000 - leadership_floor) * u32::from(leadership_ratio) / 10_000) as u16;
        let combined = (u32::from(regular) * u32::from(leadership) / 10_000) as u16;
        (regular, leadership, combined)
    }
}
fn staffing_ratio(actual: u32, authorised: u32) -> u16 {
    if authorised == 0 {
        10_000
    } else {
        (u64::from(actual) * 10_000 / u64::from(authorised)).min(10_000) as u16
    }
}

/// Whole-person conservation; casualties and defeated staff remain accounted.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct PersonnelLedger {
    pub initial: [u64; 2],
    pub declared_sources: [u64; 2],
    pub losses: [u64; 2],
}

/// One country's conserved national reserves and allocation continuation.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct CountryPersonnel {
    pub(crate) reserves: PersonnelPools,
    pub(crate) automatic_conversion: bool,
    pub(crate) initial: u64,
    pub(crate) losses: u64,
    pub(crate) raw_debts: [i64; 3],
}

/// Retained personnel authority. A unit's owning country determines which
/// national balance funds it, independent of its operational assignment.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct PersonnelState {
    pub(crate) config: Option<PersonnelConfig>,
    pub(crate) countries: BTreeMap<CountryId, CountryPersonnel>,
    pub(crate) records: BTreeMap<UnitId, UnitPersonnel>,
    pub(crate) deficits: BTreeSet<UnitId>,
    // Unit IDs are globally unique. The side key is retained for v6 continuity.
    pub(crate) allocation_debts: BTreeMap<(FactionId, PersonnelCategory, UnitId), i64>,
    pub(crate) revision: u64,
    #[serde(skip)]
    pub(crate) summaries: PersonnelSummaryCache,
}
impl PersonnelState {
    pub fn enabled(&self) -> bool {
        self.config.is_some()
    }
    pub fn config(&self) -> Option<&PersonnelConfig> {
        self.config.as_ref()
    }
    /// Compatibility view of the original two prototype countries.
    pub fn ledger(&self) -> PersonnelLedger {
        let accounts = [FactionId::SideA, FactionId::SideB].map(|side| {
            self.countries
                .get(&CountryId::legacy(side))
                .copied()
                .unwrap_or_default()
        });
        PersonnelLedger {
            initial: accounts.map(|a| a.initial),
            declared_sources: [0; 2],
            losses: accounts.map(|a| a.losses),
        }
    }
    pub fn record_count(&self) -> usize {
        self.records.len()
    }
    pub fn deficit_count(&self) -> usize {
        self.deficits.len()
    }
    /// Map-independent decode bounds. Unit/faction/Strength and exact ledger
    /// relationships are validated against the restored host separately.
    pub fn validate_bounds(&self) -> Result<(), String> {
        let Some(config) = &self.config else {
            return if self.records.is_empty()
                && self.deficits.is_empty()
                && self.countries.is_empty()
                && self.allocation_debts.is_empty()
            {
                Ok(())
            } else {
                Err("disabled personnel carries authority".into())
            };
        };
        config.validate()?;
        if self.records.len() > MAX_PERSONNEL_UNITS
            || self.allocation_debts.len() > MAX_PERSONNEL_UNITS * 3
            || self.deficits.len() > self.records.len()
            || self.countries.values().any(|a| {
                a.initial > u64::from(u32::MAX)
                    || a.reserves.checked_total().is_none_or(|r| r > a.initial)
                    || a.losses > a.initial
                    || a.raw_debts.iter().any(|d| d.unsigned_abs() > 1_000_000_000)
            })
            || self.records.values().any(|r| {
                !r.actual.within(r.authorised)
                    || r.authorised.total() == 0
                    || r.authorised.total() > 65_535
                    || r.replacement_credit
                        > r.authorised.total() * u64::from(config.hourly_rate_basis_points) + 39_999
                    || r.casualty_strength_remainder >= 65_536
                    || r.casualty_debts
                        .iter()
                        .chain(&r.category_debts)
                        .any(|d| d.unsigned_abs() > 1_000_000_000)
            })
            || self
                .allocation_debts
                .values()
                .any(|d| d.unsigned_abs() > 1_000_000_000)
        {
            return Err("personnel saved bounds exceeded".into());
        }
        Ok(())
    }
}

mod legacy;
pub(crate) use legacy::LegacyPersonnelState;

/// Disposable incremental presentation rollups; never command inputs.
#[derive(Clone, Debug, Default)]
pub(crate) struct PersonnelSummaryCache {
    pub(crate) membership: Option<u64>,
    pub(crate) factions: [PersonnelSummary; 2],
    pub(crate) countries: BTreeMap<CountryId, PersonnelSummary>,
    pub(crate) formations: BTreeMap<FormationId, PersonnelSummary>,
    pub(crate) units: BTreeMap<UnitId, PersonnelSummary>,
    pub(crate) work: PersonnelWorkDiagnostics,
}
impl PartialEq for PersonnelSummaryCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for PersonnelSummaryCache {}

/// Disposable phase measurements, excluded from equality, saves and decisions.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct PersonnelWorkDiagnostics {
    pub deficit_visits: u64,
    pub delivered_units: u64,
    pub demand_nanoseconds: u64,
    pub allocation_nanoseconds: u64,
    pub notification_nanoseconds: u64,
    pub commanders_nanoseconds: u64,
    pub rollup_nanoseconds: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PersonnelCommandFailure {
    Disabled,
    ZeroQuantity,
    InsufficientRaw { available: u64 },
    Overflow,
    UnknownUnit,
    WrongFaction,
    CountryAuthorityRequired,
}
impl std::fmt::Display for PersonnelCommandFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disabled => f.write_str("Personnel system is unavailable in this scenario"),
            Self::ZeroQuantity => f.write_str("Conversion quantity must be positive"),
            Self::InsufficientRaw { available } => {
                write!(f, "Insufficient raw manpower ({available} available)")
            }
            Self::Overflow => f.write_str("Personnel amount exceeds safe integer bounds"),
            Self::UnknownUnit => f.write_str("Personnel container no longer exists"),
            Self::CountryAuthorityRequired => {
                f.write_str("A matching national command authority is required")
            }
            Self::WrongFaction => f.write_str("Cannot change enemy personnel"),
        }
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PersonnelCommandResult {
    Converted {
        category: PersonnelCategory,
        quantity: u64,
    },
    AutomaticConversionSet {
        enabled: bool,
    },
    ReplacementsSet {
        unit_id: UnitId,
        enabled: bool,
    },
    Rejected(PersonnelCommandFailure),
}

pub(crate) const fn faction_index(faction: FactionId) -> usize {
    faction as usize
}

/// Exact capped proportional rationing. Retained millionth-person debt rotates
/// indivisible residuals; stable keys break equal debt only, never frame order.
pub(crate) fn apportion<K: Copy + Ord>(
    requests: &[(K, u64)],
    available: u64,
    debts: &mut BTreeMap<K, i64>,
) -> Vec<(K, u64)> {
    let total: u64 = requests.iter().map(|(_, n)| *n).sum();
    let budget = available.min(total);
    if budget == total {
        return requests.to_vec();
    }
    if total == 0 || budget == 0 {
        return requests.iter().map(|(k, _)| (*k, 0)).collect();
    }
    let mut assigned = 0;
    let mut result = Vec::with_capacity(requests.len());
    for &(key, request) in requests {
        let numerator = u128::from(budget) * u128::from(request);
        let amount = (numerator / u128::from(total)) as u64;
        let fractional = ((numerator % u128::from(total)) * 1_000_000 / u128::from(total)) as i64;
        *debts.entry(key).or_default() += fractional;
        assigned += amount;
        result.push((key, amount));
    }
    let mut order: Vec<_> = requests
        .iter()
        .enumerate()
        .map(|(i, (key, _))| (ReverseDebt(debts.get(key).copied().unwrap_or(0)), *key, i))
        .collect();
    order.sort_unstable();
    for (_, key, index) in order.into_iter().take((budget - assigned) as usize) {
        if let Some((_, n)) = result.get_mut(index) {
            *n += 1;
        }
        *debts.entry(key).or_default() -= 1_000_000;
    }
    result
}

#[derive(Eq, PartialEq)]
struct ReverseDebt(i64);
impl PartialOrd for ReverseDebt {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ReverseDebt {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.0.cmp(&self.0)
    }
}

pub(crate) fn apportion_categories(
    counts: PersonnelCounts,
    budget: u64,
    debt: &mut [i64; 3],
) -> PersonnelCounts {
    let total = counts.total();
    let budget = budget.min(total);
    if budget == total {
        return counts;
    }
    if budget == 0 {
        return PersonnelCounts::default();
    }
    let mut result = PersonnelCounts::default();
    let mut assigned = 0;
    for category in PersonnelCategory::ALL {
        let numerator = u128::from(budget) * u128::from(counts.get(category));
        let amount = (numerator / u128::from(total)) as u32;
        debt[category.index()] +=
            ((numerator % u128::from(total)) * 1_000_000 / u128::from(total)) as i64;
        result.set(category, amount);
        assigned += u64::from(amount);
    }
    let mut order = PersonnelCategory::ALL;
    order.sort_unstable_by_key(|c| (ReverseDebt(debt[c.index()]), *c));
    let mut remaining = budget - assigned;
    for category in order {
        if remaining == 0 {
            break;
        }
        if result.get(category) < counts.get(category) {
            result.set(category, result.get(category) + 1);
            debt[category.index()] -= 1_000_000;
            remaining -= 1;
        }
    }
    result
}
