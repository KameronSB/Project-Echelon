//! Formation operational reserve policy and retained selection identity.
use std::collections::{BTreeMap, BTreeSet};

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{OffensivePosture, UnitId};

/// Deliberately withheld formation strength, independent of exploitation policy.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveReservePolicy {
    /// Explicit all-forward compatibility policy; no operational reserve.
    None,
    #[default]
    Auto,
    Percent10,
    Percent20,
    Percent30,
}

/// Player permission for shallow commitment beyond a secured local breach.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveExploitationPolicy {
    #[default]
    None,
    Limited,
}

/// Versioned rules shared by reserve selection and the operational planner.
/// Distances are microhexes, never presentation/world units.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OffensiveOperationalRules {
    pub version: u16,
    pub auto_reserve_percent: u16,
    pub maximum_reserve_front_distance: u64,
    pub reserve_staging_radius: u32,
    pub maximum_active_breaches: usize,
    pub maximum_exploitation_depth: u64,
    pub maximum_local_breach_radius: u64,
    pub maximum_reserves_per_breach: usize,
    pub minimum_friendly_shoulders: u8,
    pub organised_support_secures_breach: bool,
}

impl OffensivePosture {
    #[must_use]
    pub const fn operational_rules(self) -> OffensiveOperationalRules {
        OffensiveOperationalRules {
            version: 4,
            auto_reserve_percent: match self {
                Self::Cautious => 30,
                Self::Balanced => 20,
                Self::Aggressive => 10,
            },
            maximum_reserve_front_distance: 3,
            reserve_staging_radius: 3,
            maximum_active_breaches: 4,
            maximum_exploitation_depth: 2,
            maximum_local_breach_radius: 4,
            maximum_reserves_per_breach: match self {
                Self::Cautious => 1,
                Self::Balanced => 2,
                Self::Aggressive => 3,
            },
            minimum_friendly_shoulders: match self {
                Self::Cautious => 2,
                Self::Balanced => 1,
                Self::Aggressive => 1,
            },
            organised_support_secures_breach: !matches!(self, Self::Cautious),
        }
    }
}

impl OffensiveReservePolicy {
    #[must_use]
    pub const fn percentage(self, posture: OffensivePosture) -> u16 {
        match self {
            Self::None => 0,
            Self::Auto => posture.operational_rules().auto_reserve_percent,
            Self::Percent10 => 10,
            Self::Percent20 => 20,
            Self::Percent30 => 30,
        }
    }

    /// Round down whole Battalions and always leave one eligible non-reserve.
    /// Small formations can correctly have a zero target at these percentages.
    #[must_use]
    pub fn target_count(self, posture: OffensivePosture, eligible: usize) -> usize {
        (eligible.saturating_mul(usize::from(self.percentage(posture))) / 100)
            .min(eligible.saturating_sub(1))
    }
}

/// Authoritative identity survives Pause/Resume; Cancel/completion release it.
/// A selected unit may have an associated typed breakthrough commitment.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveReserves {
    pub selected: BTreeSet<UnitId>,
    /// Stable rear destinations, retained through arrival and Pause/Resume.
    pub staging: BTreeMap<UnitId, MicroHexCoord>,
    pub target: usize,
    pub revision: u64,
    pub(crate) last_inputs: Option<ReserveSelectionInputs>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct ReserveSelectionInputs {
    pub policy: OffensiveReservePolicy,
    pub posture: OffensivePosture,
    pub generation: Option<u64>,
    pub candidates: Vec<ReserveCandidateInput>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct ReserveCandidateInput {
    pub unit: UnitId,
    pub eligible: bool,
    pub selectable: bool,
    pub committed: bool,
    pub position: Option<MicroHexCoord>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_percentages_use_whole_battalions_and_posture_owned_auto_rules() {
        use OffensivePosture::{Aggressive, Balanced, Cautious};
        use OffensiveReservePolicy::{Auto, None, Percent10, Percent20, Percent30};
        assert_eq!(
            [Cautious, Balanced, Aggressive].map(|p| Auto.target_count(p, 25)),
            [7, 5, 2]
        );
        assert_eq!(
            [None, Percent10, Percent20, Percent30].map(|p| p.target_count(Balanced, 25)),
            [0, 2, 5, 7]
        );
        for count in [0, 1, 2, 3, 10, 25, 100] {
            for policy in [None, Auto, Percent10, Percent20, Percent30] {
                assert!(policy.target_count(Cautious, count) <= count.saturating_sub(1));
            }
        }
    }
}
