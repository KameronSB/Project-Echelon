//! Client-local counter models for the national accounts of the controlled country.
use crate::{hud::HudDetails, simulation::SimulationResource};
use bevy::prelude::Resource;
use ech_sim::{CountryId, FactionId, PersonnelPools, PersonnelSummary};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum ResourceKind {
    Country,
    Manpower,
    Deployed,
    Supply,
    Civilian,
    Military,
}

impl ResourceKind {
    pub(crate) const ALL: [Self; 6] = [
        Self::Country,
        Self::Manpower,
        Self::Deployed,
        Self::Supply,
        Self::Civilian,
        Self::Military,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Country => "Country",
            Self::Manpower => "Manpower",
            Self::Deployed => "Deployed",
            Self::Supply => "Supply",
            Self::Civilian => "Civilian",
            Self::Military => "Military",
        }
    }

    pub(crate) const fn destination(self) -> HudDetails {
        // The country and conversion dock also owns the stockpile and factory readouts.
        HudDetails::Personnel
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct ResourceCounter {
    pub(crate) value: String,
    pub(crate) tooltip: String,
    pub(crate) status: Option<&'static str>,
}

impl ResourceCounter {
    fn quantity(number: u64, tooltip: String) -> Self {
        Self {
            value: compact(number),
            tooltip,
            status: None,
        }
    }

    fn inactive(reason: &str) -> Self {
        Self {
            value: "—".into(),
            tooltip: reason.into(),
            status: Some("Inactive"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PersonnelAccount {
    pools: PersonnelPools,
    staffing: PersonnelSummary,
    losses: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Distribution {
    cycle: u64,
    delivered: u64,
}

impl Distribution {
    fn since(self, previous: Self) -> Option<(u64, u64)> {
        let cycles = self.cycle.checked_sub(previous.cycle)?;
        (cycles > 0).then_some((cycles, self.delivered.checked_sub(previous.delivered)?))
    }
}

/// A bounded, disposable cache. All personnel reads use the simulation's indexed rollups.
/// Switching countries or restoring a session starts a fresh delivery observation.
#[derive(Default, Resource)]
pub(crate) struct NationalToolbar {
    owner: Option<CountryId>,
    faction: Option<FactionId>,
    personnel_revision: Option<u64>,
    personnel: Option<PersonnelAccount>,
    distribution: Option<Distribution>,
    factories: Option<(u32, u32)>,
    production: Option<ech_sim::ProductionReport>,
    equipment: Option<(u64, ResourceCounter)>,
    counters: BTreeMap<ResourceKind, ResourceCounter>,
}

impl NationalToolbar {
    /// The inactive civilian slot links directly to equipment in enabled games.
    pub(crate) fn equipment_counter(&self) -> Option<&ResourceCounter> {
        self.equipment.as_ref().map(|(_, counter)| counter)
    }

    pub(crate) fn counter(&self, kind: ResourceKind) -> Option<&ResourceCounter> {
        self.counters.get(&kind)
    }

    pub(crate) fn faction(&self) -> Option<FactionId> {
        self.faction
    }

    /// Returns whether a counter changed. No UI entity or string is created for an unchanged account.
    pub(crate) fn refresh(&mut self, simulation: &SimulationResource) -> bool {
        let state = simulation.state();
        let Some((owner, country)) = simulation
            .strategic_country()
            .and_then(|id| Some((id, state.country(id)?)))
        else {
            let changed = self.owner.is_some();
            if changed {
                *self = Self::default();
            }
            return changed;
        };

        let switched = self.owner != Some(owner);
        if switched {
            *self = Self {
                owner: Some(owner),
                faction: Some(country.faction),
                ..Self::default()
            };
            self.counters.insert(ResourceKind::Country, ResourceCounter {
                value: country.name.clone(),
                tooltip: format!("{}\nControlled country · {}\nOpen national accounts and personnel conversion.", country.name, country.short_label),
                status: None,
            });
        }
        let mut changed = switched;
        if self.personnel_revision != Some(state.personnel_revision()) {
            self.personnel_revision = Some(state.personnel_revision());
            let account = state
                .country_personnel_pools(owner)
                .map(|pools| PersonnelAccount {
                    pools,
                    staffing: state.country_personnel_summary(owner),
                    losses: state.country_personnel_losses(owner),
                });
            if switched || account != self.personnel {
                let (manpower, deployed) = personnel_counters(account);
                self.counters.insert(ResourceKind::Manpower, manpower);
                self.counters.insert(ResourceKind::Deployed, deployed);
                self.personnel = account;
                changed = true;
            }
        }

        let production = state.production_report(owner);
        let production_changed = self.production != production;
        let allocation = |p: ech_sim::ProductionReport| (p.assigned, p.equipment_assigned);
        let allocation_changed = self.production.map(allocation) != production.map(allocation);
        self.production = production;
        if state.national_supply_enabled() {
            let current = Distribution {
                cycle: state.supply_state().completed_cycles(),
                delivered: country.delivered_supply(),
            };
            if self.distribution != Some(current) || production_changed {
                let recent = self
                    .distribution
                    .and_then(|previous| current.since(previous));
                self.counters.insert(
                    ResourceKind::Supply,
                    {
                        let stock = country.national_supply;
                        let mut counter = supply_counter(stock, current, recent);
                        if let Some(p) = production {
                            counter.tooltip = format!("National stockpile  {} supply points\n{}\nSince start   +{} produced   -{} delivered\n\nDeliveries refill connected units within depot limits. Isolated units consume local stocks.",exact(stock),flow_text(p,stock),exact(p.total_produced),exact(current.delivered));
                        }
                        counter
                    },
                );
                self.distribution = Some(current);
                changed = true;
            }
        } else if switched {
            self.counters.insert(ResourceKind::Supply, ResourceCounter::inactive(
                "National supply backing is disabled in this scenario. Unit-held supply is accounted for locally."
            ));
        }

        let capacities = (country.civilian_factories, country.military_factories);
        let revision = state
            .equipment_enabled()
            .then(|| state.equipment_revision());
        if revision != self.equipment.as_ref().map(|(revision, _)| *revision) {
            self.equipment = revision.map(|revision| {
                let short = ech_sim::EquipmentFamily::ALL.into_iter()
                    .filter(|&family| state.equipment_totals(owner, family).missing() > 0)
                    .count();
                (revision, ResourceCounter {
                    value: if short == 0 { "Full".into() } else { format!("{short} short") },
                    status: None,
                    tooltip: format!("Equipment   {short} families below establishment\n\nSelect one unit or formation, then click to inspect equipment and set replacement priority. With no eligible selection, open national stockpiles.\n\nCivilian factories  {} inactive", capacities.0),
                })
            });
            changed = true;
        }
        if self.factories != Some(capacities) || allocation_changed {
            let tooltip = format!(
                "Factory capacity\nCivilian factories  {}\nMilitary factories  {}\n\nCapacity is inactive. Production and factory assignment are unavailable.",
                exact(u64::from(capacities.0)),
                exact(u64::from(capacities.1))
            );
            let tooltip = production.map_or(tooltip, |p| {
                let destination = if state.equipment_enabled() {
                    "Open Production (P) for equipment lines, factory controls and stockpiles. Time stops during editing."
                } else {
                    "Open Supply & industry to change allocation."
                };
                format!("Military factories  {}\n{} supply   {} equipment   {} unassigned\n{} supply per factory each day\nProjected daily supply  {}\nCivilian factories  {} inactive\n\n{destination}",p.capacity,p.assigned,p.equipment_assigned,p.unassigned(),p.daily_rate,exact(p.daily_output()),capacities.0)
            });
            self.counters.insert(
                ResourceKind::Civilian,
                ResourceCounter::quantity(u64::from(capacities.0), tooltip.clone()),
            );
            self.counters.insert(ResourceKind::Military, {
                let mut counter = ResourceCounter::quantity(u64::from(capacities.1), tooltip);
                if let Some(p) = production {
                    counter.value = format!("{}/{}", p.assigned + p.equipment_assigned, p.capacity);
                }
                counter
            });
            self.factories = Some(capacities);
            changed = true;
        }
        changed
    }
}

fn personnel_counters(account: Option<PersonnelAccount>) -> (ResourceCounter, ResourceCounter) {
    let Some(account) = account else {
        let reason = "Personnel accounting is disabled in this scenario.";
        return (
            ResourceCounter::inactive(reason),
            ResourceCounter::inactive(reason),
        );
    };
    let pools = account.pools;
    let actual = account.staffing.actual;
    let authorised = account.staffing.authorised;
    let shortages = actual.deficit(authorised);
    let losses = exact(account.losses);
    let staffed = format!(
        "Deployed personnel  {}\nRegulars  {}\nNCOs  {}\nOfficers  {}",
        exact(actual.total()),
        exact(u64::from(actual.regular)),
        exact(u64::from(actual.ncos)),
        exact(u64::from(actual.officers))
    );
    let staffing = format!(
        "{staffed}\nIncludes physical HQ staff and named officers.\n\nAuthorised establishment  {}\nVacancies  {} regulars · {} NCOs · {} officers\n\nRecorded personnel losses  {losses}",
        exact(authorised.total()),
        exact(u64::from(shortages.regular)),
        exact(u64::from(shortages.ncos)),
        exact(u64::from(shortages.officers))
    );
    let deployed = ResourceCounter::quantity(actual.total(), staffing);
    let manpower = if let Some(available) = pools.checked_total() {
        let breakdown = format!(
            "Unassigned manpower  {}\nRaw manpower  {}\nRegular reserve  {}\nNCO reserve  {}\nOfficer reserve  {}\n\n{staffed}\nRecorded personnel losses  {losses}\n\nOpen personnel conversion.",
            exact(available),
            exact(pools.raw),
            exact(pools.regular),
            exact(pools.ncos),
            exact(pools.officers)
        );
        ResourceCounter::quantity(available, breakdown)
    } else {
        ResourceCounter::inactive("The national manpower total exceeds the accounting limit.")
    };
    (manpower, deployed)
}

fn supply_counter(
    stockpile: u64,
    current: Distribution,
    recent: Option<(u64, u64)>,
) -> ResourceCounter {
    let interval = match recent {
        Some((1, delivered)) => format!("Distributed last supply cycle  {}", exact(delivered)),
        Some((cycles, delivered)) => format!(
            "Distributed over the last {} supply cycles  {}",
            exact(cycles),
            exact(delivered)
        ),
        None => "Recent distribution will appear after the next supply cycle.".into(),
    };
    let tooltip = format!(
        "National stockpile  {} supply points\n{interval}\nDistributed since scenario start  {}\n\nDeliveries transfer points into unit-held stocks. Units consume their own stocks.",
        exact(stockpile),
        exact(current.delivered)
    );
    let mut counter = ResourceCounter::quantity(stockpile, tooltip);
    counter.status = (stockpile == 0).then_some("Exhausted");
    counter
}

pub(crate) fn flow_text(p: ech_sim::ProductionReport, stock: u64) -> String {
    let duration = if p.observed_ticks == 96 {
        "Last 24 hours".to_string()
    } else {
        format!(
            "First {} min",
            p.observed_ticks * ech_sim::MINUTES_PER_SIMULATION_TICK
        )
    };
    let outlook = if stock == 0 {
        "National reserve empty".into()
    } else {
        p.endurance_days(stock).map_or_else(
            || "Endurance unavailable".into(),
            |days| format!("At this draw: {days:.1} days left"),
        )
    };
    format!(
        "{duration}   Net {:+}\nProduced {}   Delivered {}\n{outlook}",
        p.recent.net(),
        exact(p.recent.produced),
        exact(p.recent.delivered)
    )
}

fn exact(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.bytes().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(char::from(digit));
    }
    grouped
}

/// Round to one decimal in integer arithmetic, carrying 999.95K into 1M.
fn compact(value: u64) -> String {
    if value < 1_000 {
        return value.to_string();
    }
    let number = u128::from(value);
    let mut divisor = 1_000;
    for suffix in ["K", "M", "B", "T", "Qa", "Qi"] {
        let tenths = (number * 10 + divisor / 2) / divisor;
        if tenths < 10_000 {
            let whole = tenths / 10;
            let decimal = tenths % 10;
            return if decimal == 0 {
                format!("{whole}{suffix}")
            } else {
                format!("{whole}.{decimal}{suffix}")
            };
        }
        divisor *= 1_000;
    }
    value.to_string()
}

#[cfg(test)]
mod tests;
