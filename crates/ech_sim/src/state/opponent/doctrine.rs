//! Versioned national admission thresholds over the bounded strength report.
use super::*;
use crate::{OffensivePosture, StrengthCoverage, StrengthReport, SupplyAccessReason};

labels!(DoctrineReason {
    Ready => "Ready for a major offensive",
    Topology => "Current frontage is unresolved",
    Coverage => "Insufficient retained frontage coverage",
    Readiness => "Insufficient ready combat power",
    Supply => "Insufficient supply",
    Unknown => "Uncertain enemy strength",
    NoSurplus => "No available offensive power",
    StrongerDefence => "Insufficient advantage over enemy defence"
});

/// Version 1 doctrine choices for national or delegated commander policy.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum ForcePosture {
    Preservation,
    Defensive,
    #[default]
    Balanced,
    Offensive,
}

impl std::fmt::Display for ForcePosture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Preservation => "Force preservation",
            Self::Defensive => "Defensive",
            Self::Balanced => "Balanced",
            Self::Offensive => "Offensive",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DoctrineAssessment {
    pub admit: bool,
    pub sustain: bool,
    pub reason: DoctrineReason,
    pub sustain_reason: DoctrineReason,
    pub required_percent: u32,
}

#[derive(Clone, Copy)]
struct Thresholds {
    odds: u32,
    ready: u16,
    stock: u16,
    cover: u32,
}

impl Thresholds {
    const fn retention(self) -> Self {
        Self {
            odds: self.odds.saturating_sub(25),
            ready: self.ready.saturating_sub(1_500),
            stock: self.stock.saturating_sub(2_000),
            cover: self.cover.saturating_sub(20),
        }
    }
}

impl ForcePosture {
    const fn thresholds(self) -> Thresholds {
        let (odds, ready, stock, cover) = match self {
            Self::Preservation => (180, 8_500, 8_000, 115),
            Self::Defensive => (160, 8_000, 7_500, 105),
            Self::Balanced => (135, 7_000, 6_500, 100),
            Self::Offensive => (115, 6_000, 5_500, 90),
        };
        Thresholds {
            odds,
            ready,
            stock,
            cover,
        }
    }

    pub(super) const fn execution_posture(self) -> OffensivePosture {
        match self {
            Self::Preservation | Self::Defensive => OffensivePosture::Cautious,
            Self::Balanced => OffensivePosture::Balanced,
            Self::Offensive => OffensivePosture::Aggressive,
        }
    }
}

fn ratio_at_least(numerator: u64, denominator: u64, percent: u32) -> bool {
    u128::from(numerator) * 100 >= u128::from(denominator) * u128::from(percent)
}

fn retains_coverage(coverage: &StrengthCoverage, percent: u32) -> bool {
    coverage.resolved
        && coverage.windows > 0
        && coverage.critical_gaps == 0
        && ratio_at_least(
            coverage
                .present_power
                .saturating_add(coverage.incoming_power),
            coverage.required_power,
            percent,
        )
}

/// Compare current available attack against the upper observed deployed defence.
/// A live operation has lower retention thresholds and can use its committed power.
#[must_use]
pub fn assess_doctrine(report: &StrengthReport, posture: ForcePosture) -> DoctrineAssessment {
    let t = posture.thresholds();
    let reason = admission_reason(report, t, report.friendly.local_available.attack);
    let sustain_reason =
        admission_reason(report, t.retention(), report.friendly.deployed_ready.attack);
    DoctrineAssessment {
        admit: reason == DoctrineReason::Ready,
        sustain: sustain_reason == DoctrineReason::Ready,
        reason,
        sustain_reason,
        required_percent: t.odds,
    }
}

fn admission_reason(report: &StrengthReport, t: Thresholds, attack: u64) -> DoctrineReason {
    use DoctrineReason as D;
    let friendly = &report.friendly;
    let coverage = &report.coverage;
    let enemy = report.enemy.deployed.and_then(|range| range.maximum);
    if report.generation.is_none() || !coverage.resolved || coverage.windows == 0 {
        D::Topology
    } else if !retains_coverage(coverage, t.cover) {
        D::Coverage
    } else if !friendly.complete || friendly.ready_bp.is_none_or(|ready| ready < t.ready) {
        D::Readiness
    } else if friendly.supply_bp.is_some_and(|stock| stock < t.stock) {
        D::Supply
    } else if attack == 0 {
        D::NoSurplus
    } else if !report.enemy.complete || enemy.is_none() {
        D::Unknown
    } else if enemy.is_some_and(|power| !ratio_at_least(attack, power.defence, t.odds)) {
        D::StrongerDefence
    } else {
        D::Ready
    }
}

impl DoctrineReason {
    fn progress(self) -> Reason {
        match self {
            Self::Topology => Reason::Topology,
            Self::Readiness => Reason::Recovering,
            Self::Supply => Reason::Supply,
            Self::NoSurplus => Reason::NoEligibleAttackers,
            Self::Unknown | Self::StrongerDefence => Reason::StrongerDefence,
            Self::Coverage => Reason::Protected,
            Self::Ready => Reason::Planned,
        }
    }
}

const MAX_CANDIDATES: usize = 64;
const MAX_ACCESS_EDGES: usize = 128;
const MIN_ACCESS_PERCENT: u32 = 75;
const POSTPONEMENT: u64 = 24;

impl Opponent {
    /// Check the Army's current delegation and each responsible Corps. Once
    /// plans exist a completed wing keeps its defence without joining the attack.
    pub(super) fn operation_doctrine(
        &self,
        game: &GameState,
        posture: ForcePosture,
        objectives: &[MicroHexCoord],
        use_children: bool,
        sustaining: bool,
    ) -> Result<(), Reason> {
        let source = self.source.ok_or(Reason::Topology)?;
        let army = self.army.ok_or(Reason::Protected)?;
        let d = game.army_delegation(source).ok_or(Reason::Topology)?;
        if d.army != army || d.offensive != self.plan || !d.overrides.is_empty() {
            return Err(Reason::Protected);
        }
        if objectives.is_empty()
            || crate::validate_offensive_objective(game.map(), objectives).is_err()
        {
            return Err(Reason::UnsupportedObjective);
        }
        let resistance = if sustaining {
            0
        } else {
            observation::objective_resistance(game, self.faction, source, objectives)
                .ok_or(Reason::UnsupportedObjective)?
        };
        let mut available = 0_u64;
        for (&corps, &line) in &d.children {
            if game.command_formation_country(corps) != Some(self.country)
                || game.branch_handoff_pending(corps)
                || game
                    .defensive_operation(line)
                    .is_none_or(|defence| defence.suspended || defence.owner != corps)
            {
                return Err(Reason::Protected);
            }
            if use_children {
                let lane = d
                    .child_objectives
                    .get(&corps)
                    .and_then(|&id| game.offensive_plan(id))
                    .filter(|plan| plan.owner == corps && plan.source == line)
                    .ok_or(Reason::Topology)?;
                if lane.execution.phase == Phase::Completed
                    && lane
                        .objective_cells
                        .iter()
                        .all(|&c| observation::controlled(game, self.faction, c))
                {
                    continue;
                }
            }
            let report = game.assess_strength(corps).ok_or(Reason::Topology)?;
            let assessment = assess_doctrine(&report, posture);
            let reason = if sustaining {
                assessment.sustain_reason
            } else {
                assessment.reason
            };
            if reason != DoctrineReason::Ready {
                return Err(reason.progress());
            }
            self.require_supply_access(game, line, sustaining)?;
            available = available.saturating_add(if sustaining {
                report.friendly.deployed_ready.attack
            } else {
                report.friendly.local_available.attack
            });
        }
        if available == 0 || !ratio_at_least(available, resistance, posture.thresholds().odds) {
            return Err(Reason::StrongerDefence);
        }
        Ok(())
    }

    fn require_supply_access(
        &self,
        game: &GameState,
        source: FrontLineOrderId,
        sustaining: bool,
    ) -> Result<(), Reason> {
        if game.supply_config().is_none() {
            return Ok(());
        }
        let ids = game
            .front_line_order(source)
            .ok_or(Reason::Topology)?
            .deployment()
            .unit_ids();
        if ids.len() > MAX_CANDIDATES {
            return Err(Reason::Supply);
        }
        let primary = game
            .committed_frontage_topology(source)
            .and_then(|topology| topology.primary_component())
            .filter(|c| c.edges.len() <= MAX_ACCESS_EDGES)
            .ok_or(Reason::Topology)?;
        let mut eligible = 0;
        let mut connected = 0;
        for &id in ids {
            let Some(unit) = game.unit(id).filter(|unit| unit.faction() == self.faction) else {
                continue;
            };
            if !game.offensive_ready(id, OffensivePosture::Balanced)
                || game.coherent_reserve_holds(id)
                || game.defensive_manual(id)
                || !primary
                    .edges
                    .iter()
                    .any(|edge| edge.friendly().distance_to(unit.position()) <= 1)
            {
                continue;
            }
            let power = u64::from(game.aggregate_unit_combat_value(&[id], true));
            eligible += power;
            if game.unit_supply_status(id).is_some_and(|status| {
                status.reason == SupplyAccessReason::Connected && !status.national_reserve_exhausted
            }) {
                connected += power;
            }
        }
        let minimum = if sustaining { 50 } else { MIN_ACCESS_PERCENT };
        if eligible == 0 || !ratio_at_least(connected, eligible, minimum) {
            Err(Reason::Supply)
        } else {
            Ok(())
        }
    }

    /// A transient failure leaves defence in force and delays a fresh attack.
    pub(super) fn postpone_offensive(&mut self, now: u64, reason: Reason) -> OpponentAction {
        self.assessment = Some(reason);
        self.recover_until = now.saturating_add(POSTPONEMENT);
        self.next_review = now.saturating_add(REVIEW);
        OpponentAction::Rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EnemyStrength, FriendlyStrength, StrengthPower, StrengthRange};

    fn assessment() -> StrengthReport {
        let attack = |attack| StrengthPower { attack, defence: 0 };
        let defender = StrengthPower {
            attack: 0,
            defence: 100,
        };
        StrengthReport {
            formation: FormationId::new(1),
            source: Some(FrontLineOrderId::new(1)),
            generation: Some(1),
            observed_at: 1,
            sectors: Vec::new(),
            friendly: FriendlyStrength {
                available: attack(200),
                local_available: attack(140),
                deployed_ready: attack(125),
                ready_bp: Some(9_000),
                supply_bp: Some(8_500),
                complete: true,
                ..Default::default()
            },
            enemy: EnemyStrength {
                deployed: Some(StrengthRange {
                    minimum: defender,
                    maximum: Some(defender),
                }),
                complete: true,
                ..Default::default()
            },
            coverage: StrengthCoverage {
                resolved: true,
                windows: 2,
                required_power: 100,
                present_power: 120,
                ..Default::default()
            },
            reserve_commands: Vec::new(),
            opportunities: Vec::new(),
        }
    }

    #[test]
    fn doctrine_uses_local_power_and_different_entry_and_retention_thresholds() {
        let mut report = assessment();
        assert!(assess_doctrine(&report, ForcePosture::Balanced).admit);
        assert!(assess_doctrine(&report, ForcePosture::Offensive).admit);
        for posture in [ForcePosture::Preservation, ForcePosture::Defensive] {
            let assessment = assess_doctrine(&report, posture);
            assert!(!assessment.admit);
            assert_eq!(assessment.reason, DoctrineReason::StrongerDefence);
        }
        report.friendly.local_available.attack = 120;
        let assessment = assess_doctrine(&report, ForcePosture::Balanced);
        assert!(!assessment.admit && assessment.sustain);
        report.friendly.deployed_ready.attack = 109;
        assert!(!assess_doctrine(&report, ForcePosture::Balanced).sustain);
    }

    #[test]
    fn doctrine_blocks_incomplete_evidence_and_hard_safety_gates() {
        let mut report = assessment();
        report.friendly.complete = false;
        let decision = assess_doctrine(&report, ForcePosture::Offensive);
        assert!(!decision.admit && !decision.sustain);
        assert_eq!(decision.reason, DoctrineReason::Readiness);
        report.friendly.complete = true;
        report.enemy.complete = false;
        assert_eq!(
            assess_doctrine(&report, ForcePosture::Offensive).reason,
            DoctrineReason::Unknown
        );
        report.enemy.complete = true;
        report.coverage.critical_gaps = 1;
        assert_eq!(
            assess_doctrine(&report, ForcePosture::Offensive).reason,
            DoctrineReason::Coverage
        );
        report.coverage.critical_gaps = 0;
        report.friendly.supply_bp = Some(3_499);
        let decision = assess_doctrine(&report, ForcePosture::Offensive);
        assert!(!decision.admit && !decision.sustain);
        assert_eq!(decision.reason, DoctrineReason::Supply);
    }
}
