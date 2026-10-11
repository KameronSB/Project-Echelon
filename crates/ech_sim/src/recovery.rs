use std::{error::Error, fmt};

use serde::{Deserialize, Serialize};

use crate::BasisPoints;

/// Authoritative integer Organisation-recovery policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OrganisationRecoveryRules {
    pub pulse_interval_ticks: u64,
    pub active_stationary_per_pulse: u16,
    pub routed_stationary_per_pulse: u16,
    pub hostile_adjacency_multiplier: BasisPoints,
    pub reactivation_threshold: BasisPoints,
    pub moving_units_recover: bool,
    pub engaged_units_recover: bool,
    pub headquarters_recover: bool,
    pub territorial_modifier: RecoveryTerritorialModifier,
}

impl Default for OrganisationRecoveryRules {
    fn default() -> Self {
        Self {
            pulse_interval_ticks: 4,
            active_stationary_per_pulse: 2,
            routed_stationary_per_pulse: 4,
            hostile_adjacency_multiplier: BasisPoints::new(5_000),
            reactivation_threshold: BasisPoints::new(2_500),
            moving_units_recover: false,
            engaged_units_recover: false,
            headquarters_recover: false,
            territorial_modifier: RecoveryTerritorialModifier::Neutral,
        }
    }
}

impl OrganisationRecoveryRules {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.pulse_interval_ticks > 0
            && self.hostile_adjacency_multiplier.value() <= 10_000
            && self.reactivation_threshold.value() <= 10_000
    }

    /// Validates this code-owned policy before it enters authoritative state.
    pub const fn validate(self) -> Result<(), OrganisationRecoveryRulesError> {
        if self.pulse_interval_ticks == 0 {
            return Err(OrganisationRecoveryRulesError::ZeroPulseInterval);
        }
        if self.hostile_adjacency_multiplier.value() > 10_000 {
            return Err(
                OrganisationRecoveryRulesError::HostileAdjacencyMultiplierOutOfRange(
                    self.hostile_adjacency_multiplier,
                ),
            );
        }
        if self.reactivation_threshold.value() > 10_000 {
            return Err(
                OrganisationRecoveryRulesError::ReactivationThresholdOutOfRange(
                    self.reactivation_threshold,
                ),
            );
        }
        Ok(())
    }
}

/// Deterministic validation failure for an Organisation-recovery policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OrganisationRecoveryRulesError {
    ZeroPulseInterval,
    HostileAdjacencyMultiplierOutOfRange(BasisPoints),
    ReactivationThresholdOutOfRange(BasisPoints),
}

impl fmt::Display for OrganisationRecoveryRulesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroPulseInterval => {
                formatter.write_str("recovery pulse interval must be positive")
            }
            Self::HostileAdjacencyMultiplierOutOfRange(value) => write!(
                formatter,
                "hostile-adjacency recovery multiplier {} exceeds 10000 basis points",
                value.value()
            ),
            Self::ReactivationThresholdOutOfRange(value) => write!(
                formatter,
                "reactivation threshold {} exceeds 10000 basis points",
                value.value()
            ),
        }
    }
}

impl Error for OrganisationRecoveryRulesError {}

/// Deliberately neutral boundary for later supply, terrain, weather and medical modifiers.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum RecoveryTerritorialModifier {
    #[default]
    Neutral,
}

/// Focused immutable inputs for one recovery calculation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OrganisationRecoveryContext {
    pub hostile_adjacent: bool,
    pub territorial_modifier: RecoveryTerritorialModifier,
}

#[must_use]
pub(crate) fn apply_recovery_modifier(
    amount: u16,
    context: OrganisationRecoveryContext,
    rules: OrganisationRecoveryRules,
) -> u16 {
    let _future_territorial_modifier = context.territorial_modifier;
    if !context.hostile_adjacent {
        return amount;
    }
    u32::from(amount)
        .saturating_mul(u32::from(rules.hostile_adjacency_multiplier.value()))
        .checked_div(10_000)
        .unwrap_or(0)
        .min(u32::from(u16::MAX)) as u16
}

#[must_use]
pub(crate) fn threshold(maximum: u16, basis_points: BasisPoints) -> u16 {
    let numerator = u32::from(maximum).saturating_mul(u32::from(basis_points.value()));
    numerator
        .saturating_add(9_999)
        .checked_div(10_000)
        .unwrap_or(0)
        .min(u32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_future_modifier_and_hostile_integer_multiplier_are_deterministic() {
        let rules = OrganisationRecoveryRules::default();
        assert_eq!(
            apply_recovery_modifier(
                4,
                OrganisationRecoveryContext {
                    hostile_adjacent: true,
                    territorial_modifier: RecoveryTerritorialModifier::Neutral,
                },
                rules,
            ),
            2
        );
        assert_eq!(threshold(100, rules.reactivation_threshold), 25);
    }

    #[test]
    fn validation_reports_each_invalid_field_deterministically() {
        let defaults = OrganisationRecoveryRules::default();
        assert_eq!(
            OrganisationRecoveryRules {
                pulse_interval_ticks: 0,
                ..defaults
            }
            .validate(),
            Err(OrganisationRecoveryRulesError::ZeroPulseInterval)
        );
        assert_eq!(
            OrganisationRecoveryRules {
                hostile_adjacency_multiplier: BasisPoints::new(10_001),
                ..defaults
            }
            .validate(),
            Err(
                OrganisationRecoveryRulesError::HostileAdjacencyMultiplierOutOfRange(
                    BasisPoints::new(10_001)
                )
            )
        );
        assert_eq!(
            OrganisationRecoveryRules {
                reactivation_threshold: BasisPoints::new(10_001),
                ..defaults
            }
            .validate(),
            Err(
                OrganisationRecoveryRulesError::ReactivationThresholdOutOfRange(BasisPoints::new(
                    10_001
                ))
            )
        );
    }
}
