//! Faction-scoped local combat evidence. Doctrine reads current authority;
//! the independently scheduled presentation cache retains the last assessment.
use super::*;

mod observation;
#[cfg(test)]
mod tests;

const ASSESSMENTS_PER_TICK: usize = 4;
const REVIEW_INTERVAL: u64 = 24;
const MINIMUM_REVIEW_INTERVAL: u64 = 4;
const MAX_SECTORS: usize = 16;
const MAX_EDGES: usize = 128;
const MAX_ROSTER_NODES: usize = 2_048;
const MAX_OPPORTUNITIES: usize = 8;
const CONTACT_RADIUS: u32 = 1;

/// Age at which a retained observation should be labelled stale.
pub const STRENGTH_STALE_TICKS: u64 = 48;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StrengthPower {
    pub attack: u64,
    pub defence: u64,
}

impl StrengthPower {
    fn include(&mut self, other: Self) {
        self.attack += other.attack;
        self.defence += other.defence;
    }
}

/// Roster, readiness and duty are independent dimensions. Available power
/// excludes reserves and protected duties. Deployed ready power is positional.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FriendlyStrength {
    pub nominal: StrengthPower,
    pub effective: StrengthPower,
    pub ready: StrengthPower,
    pub committed: StrengthPower,
    pub available: StrengthPower,
    pub local_available: StrengthPower,
    /// Indirect share already included in local_available.attack. A gun
    /// covering more than one primary edge contributes to this total once.
    pub artillery_attack: u64,
    /// Assigned, physically ready specialist Battalions. These are roster
    /// counts, never additional attack, coverage or promised support.
    pub ready_anti_tank: u16,
    pub ready_engineers: u16,
    pub ready_anti_air: u16,
    pub deployed_ready: StrengthPower,
    pub reserve: StrengthPower,
    pub usable_reserve: StrengthPower,
    pub deployed_reserve: StrengthPower,
    pub unavailable: StrengthPower,
    pub ready_bp: Option<u16>,
    pub supply_bp: Option<u16>,
    /// Whether the bounded assessment covered the entire effective roster.
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StrengthProvenance {
    #[default]
    Unavailable,
    LocalContact,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StrengthConfidence {
    Unknown,
    Partial,
    Local,
    /// The complete local sample includes additional screened ground.
    Reconnaissance,
}

/// Bounds for the sampled footprint. Partial evidence has no known upper bound.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StrengthRange {
    pub minimum: StrengthPower,
    pub maximum: Option<StrengthPower>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EnemyStrength {
    pub deployed: Option<StrengthRange>,
    pub reserve: Option<StrengthRange>,
    pub provenance: StrengthProvenance,
    pub sampled_cells: usize,
    /// Distinct extra cells observed by local reconnaissance, already included.
    pub recon_cells: usize,
    pub complete: bool,
    /// The current opponent adapter reports defence observations only.
    pub attack_observed: bool,
}

impl EnemyStrength {
    #[must_use]
    pub fn confidence(&self) -> StrengthConfidence {
        if self.deployed.is_none() {
            StrengthConfidence::Unknown
        } else if self.complete && self.recon_cells != 0 {
            StrengthConfidence::Reconnaissance
        } else if self.complete {
            StrengthConfidence::Local
        } else {
            StrengthConfidence::Partial
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StrengthCoverage {
    pub resolved: bool,
    pub windows: usize,
    pub gaps: usize,
    pub critical_gaps: usize,
    pub thin: usize,
    pub required_power: u64,
    pub present_power: u64,
    pub incoming_power: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrengthOpportunity {
    pub target: MicroHexCoord,
    pub friendly_attack: u64,
    pub enemy_defence: StrengthRange,
    pub ratio_bp: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SectorStrength {
    pub formation: FormationId,
    pub source: FrontLineOrderId,
    pub generation: Option<u64>,
    pub anchor: Option<MicroHexCoord>,
    pub friendly: FriendlyStrength,
    pub enemy: EnemyStrength,
    pub coverage: StrengthCoverage,
    pub reserve_commands: Vec<FormationId>,
    pub opportunities: Vec<StrengthOpportunity>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrengthReport {
    pub formation: FormationId,
    pub source: Option<FrontLineOrderId>,
    pub generation: Option<u64>,
    pub observed_at: u64,
    pub sectors: Vec<SectorStrength>,
    pub friendly: FriendlyStrength,
    pub enemy: EnemyStrength,
    pub coverage: StrengthCoverage,
    pub reserve_commands: Vec<FormationId>,
    pub opportunities: Vec<StrengthOpportunity>,
}

impl StrengthReport {
    #[must_use]
    pub fn age_at(&self, tick: u64) -> u64 {
        tick.saturating_sub(self.observed_at)
    }

    #[must_use]
    pub fn is_stale_at(&self, tick: u64) -> bool {
        self.age_at(tick) >= STRENGTH_STALE_TICKS
    }

    #[must_use]
    pub fn attack_ratio_bp(&self) -> Option<u64> {
        local_attack_ratio(&self.friendly, &self.enemy, &self.coverage)
    }

    #[must_use]
    pub fn opportunity(&self, target: MicroHexCoord) -> Option<&StrengthOpportunity> {
        self.opportunities
            .iter()
            .find(|entry| entry.target == target)
    }
}

impl SectorStrength {
    #[must_use]
    pub fn attack_ratio_bp(&self) -> Option<u64> {
        local_attack_ratio(&self.friendly, &self.enemy, &self.coverage)
    }

    #[must_use]
    pub fn opportunity(&self, target: MicroHexCoord) -> Option<&StrengthOpportunity> {
        self.opportunities
            .iter()
            .find(|entry| entry.target == target)
    }
}

fn local_attack_ratio(
    friendly: &FriendlyStrength,
    enemy: &EnemyStrength,
    coverage: &StrengthCoverage,
) -> Option<u64> {
    if !friendly.complete || !coverage.resolved {
        return None;
    }
    ratio_bp(
        friendly.local_available.attack,
        enemy.deployed?.maximum?.defence,
    )
}

fn ratio_bp(numerator: u64, denominator: u64) -> Option<u64> {
    numerator.saturating_mul(10_000).checked_div(denominator)
}

/// Disposable assessment work. The pending fields count due cache work.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StrengthWork {
    pub assessments: u64,
    pub sector_reads: u64,
    /// Distinct sampled cells per assessment, including observed vacancies.
    pub cells_read: u64,
    /// Unique own Battalions inspected during roster reduction.
    pub units_read: u64,
    pub roster_nodes: u64,
    pub opportunity_checks: u64,
    pub donor_checks: u64,
    pub pending: usize,
    pub peak_pending: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct StrengthCache {
    graph_revision: Option<u64>,
    reports: BTreeMap<FormationId, StrengthReport>,
    schedule: BTreeMap<FormationId, u64>,
    due: BTreeSet<(u64, FormationId)>,
    future_counts: BTreeMap<u64, usize>,
    due_count: usize,
    cells_by_formation: BTreeMap<FormationId, BTreeSet<MicroHexCoord>>,
    formations_by_cell: BTreeMap<MicroHexCoord, BTreeSet<FormationId>>,
    last_tick: Option<u64>,
    serviced: usize,
    work: StrengthWork,
}

impl StrengthCache {
    fn schedule(&mut self, formation: FormationId, tick: u64) {
        self.unschedule(formation);
        self.schedule.insert(formation, tick);
        if self.last_tick.is_some_and(|now| tick <= now) {
            self.due_count += 1;
        } else {
            *self.future_counts.entry(tick).or_default() += 1;
        }
        self.due.insert((tick, formation));
    }

    fn unschedule(&mut self, formation: FormationId) {
        let Some(tick) = self.schedule.remove(&formation) else {
            return;
        };
        self.due.remove(&(tick, formation));
        if self.last_tick.is_some_and(|now| tick <= now) {
            self.due_count -= 1;
        } else if let Some(count) = self.future_counts.get_mut(&tick) {
            *count -= 1;
            if *count == 0 {
                self.future_counts.remove(&tick);
            }
        }
    }

    fn start_tick(&mut self, now: u64) {
        if self.last_tick == Some(now) {
            return;
        }
        self.last_tick = Some(now);
        self.serviced = 0;
        while self
            .future_counts
            .first_key_value()
            .is_some_and(|(&tick, _)| tick <= now)
        {
            if let Some((_, count)) = self.future_counts.pop_first() {
                self.due_count += count;
            }
        }
    }

    fn publish(
        &mut self,
        formation: FormationId,
        report: StrengthReport,
        cells: BTreeSet<MicroHexCoord>,
    ) {
        if let Some(old) = self.cells_by_formation.insert(formation, cells.clone()) {
            for cell in old.difference(&cells) {
                if let Some(formations) = self.formations_by_cell.get_mut(cell) {
                    formations.remove(&formation);
                    if formations.is_empty() {
                        self.formations_by_cell.remove(cell);
                    }
                }
            }
        }
        for cell in cells {
            self.formations_by_cell
                .entry(cell)
                .or_default()
                .insert(formation);
        }
        self.reports.insert(formation, report);
    }
}

impl GameState {
    /// Latest fixed-tick report. A read performs no estimate or scheduling work.
    #[must_use]
    pub fn strength_report(&self, id: FormationId) -> Option<&StrengthReport> {
        if self.strength.graph_revision != Some(self.operational_membership_revision) {
            return None;
        }
        self.strength.reports.get(&id)
    }

    #[must_use]
    pub fn strength_work(&self) -> StrengthWork {
        self.strength.work
    }

    fn promote_strength_review(&mut self, formation: FormationId) {
        let Some(&scheduled) = self.strength.schedule.get(&formation) else {
            return;
        };
        let now = self.clock.elapsed().value();
        let earliest = self.strength.reports.get(&formation).map_or(now, |report| {
            now.max(report.observed_at.saturating_add(MINIMUM_REVIEW_INTERVAL))
        });
        if earliest < scheduled {
            self.strength.schedule(formation, earliest);
        }
    }

    pub(super) fn note_strength_formation(&mut self, formation: FormationId) {
        self.promote_strength_review(formation);
    }

    pub(super) fn note_strength_source(&mut self, source: FrontLineOrderId) {
        if let Some(line) = self.front_line_orders.get(&source) {
            self.promote_strength_review(line.commanding_formation());
        }
        if let Some(&parent) = self.command.army_by_child_source.get(&source)
            && let Some(army) = self.command.armies.get(&parent)
        {
            self.promote_strength_review(army.army);
        }
    }

    pub(super) fn note_strength_cells(&mut self, changed: &[MicroHexCoord]) {
        let formations: BTreeSet<_> = changed
            .iter()
            .flat_map(|cell| {
                self.strength
                    .formations_by_cell
                    .get(cell)
                    .into_iter()
                    .flatten()
                    .copied()
            })
            .collect();
        for formation in formations {
            self.promote_strength_review(formation);
        }
    }

    pub(crate) fn refresh_strength(&mut self) {
        let now = self.clock.elapsed().value();
        self.strength.start_tick(now);
        if self.strength.graph_revision != Some(self.operational_membership_revision) {
            let formations: BTreeSet<_> = self
                .oob
                .formations()
                .filter(|formation| {
                    formation.is_active()
                        && matches!(
                            formation.kind(),
                            FormationKind::Army | FormationKind::ArmyCorps
                        )
                })
                .map(FormationRecord::id)
                .collect();
            let removed: Vec<_> = self
                .strength
                .schedule
                .keys()
                .filter(|formation| !formations.contains(formation))
                .copied()
                .collect();
            for formation in removed {
                self.strength.unschedule(formation);
            }
            self.strength.reports.clear();
            self.strength
                .cells_by_formation
                .retain(|formation, _| formations.contains(formation));
            self.strength.formations_by_cell.retain(|_, observers| {
                observers.retain(|formation| formations.contains(formation));
                !observers.is_empty()
            });
            for formation in formations {
                if self.strength.schedule.contains_key(&formation) {
                    self.promote_strength_review(formation);
                } else {
                    self.strength.schedule(formation, now);
                }
            }
            self.strength.graph_revision = Some(self.operational_membership_revision);
        }
        self.strength.work.peak_pending =
            self.strength.work.peak_pending.max(self.strength.due_count);
        while self.strength.serviced < ASSESSMENTS_PER_TICK {
            let Some(&(_, formation)) = self.strength.due.first().filter(|(due, _)| *due <= now)
            else {
                break;
            };
            self.strength.unschedule(formation);
            self.strength.serviced += 1;
            if let Some((report, cells, work)) = self.strength_observation(formation) {
                self.strength.work.assessments += 1;
                self.strength.work.sector_reads += work.sector_reads;
                self.strength.work.cells_read += work.cells_read;
                self.strength.work.units_read += work.units_read;
                self.strength.work.roster_nodes += work.roster_nodes;
                self.strength.work.opportunity_checks += work.opportunity_checks;
                self.strength.work.donor_checks += work.donor_checks;
                self.strength.publish(formation, report, cells);
            }
            let interval = REVIEW_INTERVAL
                .max(self.strength.schedule.len().div_ceil(ASSESSMENTS_PER_TICK) as u64);
            self.strength.schedule(
                formation,
                now.saturating_add(interval + u64::from(formation.value() % 7)),
            );
        }
        self.strength.work.pending = self.strength.due_count;
    }
}
