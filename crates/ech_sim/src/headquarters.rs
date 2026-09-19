use serde::{Deserialize, Serialize};

use ech_core::MicroHexCoord;

use crate::{
    EffectiveFrontLineUnresolvedReason, FormationId, FormationKind, FrontLineEdge,
    FrontLineOrderId, OffensivePlanId, SimTick, UnitId,
};

/// Current committed geometry used by the HQ solver. Diagnostic reads never project a line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HeadquartersResponsibility {
    NoSource,
    ProjectionPending(FrontLineOrderId),
    Unresolved {
        order_id: FrontLineOrderId,
        reason: EffectiveFrontLineUnresolvedReason,
    },
    NoSector(FrontLineOrderId),
    Resolved {
        order_id: FrontLineOrderId,
        effective_generation: u64,
        responsibility_revision: u64,
        subordinate_sector: bool,
        edges: Vec<FrontLineEdge>,
    },
}

/// Typed explanation of HQ hysteresis or the last deterministic positioning attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeadquartersPositioningDecision {
    Stay,
    RetainDestination,
    Move,
    RepositionPending,
    NoLegalFriendlyDestination,
    NoReachableFriendlyDestination,
    NoResponsibility,
    OffMap,
    UnsupportedPolicy,
}

/// Disposable observation of solver work, excluded from authoritative state equality.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HeadquartersPositioningOutcome {
    pub tick: SimTick,
    pub responsibility_revision: Option<u64>,
    pub decision: HeadquartersPositioningDecision,
    pub preferred_destination: Option<MicroHexCoord>,
    pub candidates_evaluated: u64,
    pub route_searches: u64,
}

/// Read-only HQ explanation. No diagnostic value participates in solver decisions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeadquartersPositioningDiagnostic {
    pub formation_id: FormationId,
    pub unit_id: UnitId,
    pub responsibility: HeadquartersResponsibility,
    pub current_position: MicroHexCoord,
    pub desired_band: Option<HeadquartersDistanceBand>,
    pub acceptable_band: Option<HeadquartersDistanceBand>,
    pub distance_to_front: Option<u64>,
    /// Distance outside the inclusive band; zero does not imply friendly/rear-side legality.
    pub distance_outside_acceptable_band: Option<u64>,
    pub current_position_acceptable: bool,
    pub active_destination: Option<MicroHexCoord>,
    pub active_destination_acceptable: bool,
    pub manual_destination: Option<MicroHexCoord>,
    pub manual_destination_acceptable: bool,
    pub manual_suppresses_repositioning: bool,
    /// An offensive may use the source; its assault roles never claim an HQ.
    pub source_offensive: Option<OffensivePlanId>,
    pub offensive_controls_headquarters: bool,
    pub decision: HeadquartersPositioningDecision,
    pub last_solver_outcome: Option<HeadquartersPositioningOutcome>,
}

/// Inclusive distance band, in micro hexes, behind a formation's frontage.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct HeadquartersDistanceBand {
    minimum: u64,
    maximum: u64,
}

impl HeadquartersDistanceBand {
    #[must_use]
    pub const fn new(minimum: u64, maximum: u64) -> Self {
        Self { minimum, maximum }
    }

    #[must_use]
    pub const fn minimum(self) -> u64 {
        self.minimum
    }

    #[must_use]
    pub const fn maximum(self) -> u64 {
        self.maximum
    }

    #[must_use]
    pub const fn contains(self, distance: u64) -> bool {
        distance >= self.minimum && distance <= self.maximum
    }

    pub(crate) const fn penalty(self, distance: u64) -> u64 {
        if distance < self.minimum {
            self.minimum - distance
        } else {
            distance.saturating_sub(self.maximum)
        }
    }
}

/// Code-owned deterministic HQ-positioning distances and hysteresis.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct HeadquartersPositioningPolicy {
    version: u16,
    regiment_and_brigade_desired: HeadquartersDistanceBand,
    regiment_and_brigade_acceptable: HeadquartersDistanceBand,
    division_desired: HeadquartersDistanceBand,
    division_acceptable: HeadquartersDistanceBand,
    corps_desired: HeadquartersDistanceBand,
    corps_acceptable: HeadquartersDistanceBand,
    army_and_force_desired: HeadquartersDistanceBand,
    army_and_force_acceptable: HeadquartersDistanceBand,
}

impl HeadquartersPositioningPolicy {
    pub const PROVISIONAL: Self = Self {
        version: 2,
        regiment_and_brigade_desired: HeadquartersDistanceBand::new(1, 2),
        regiment_and_brigade_acceptable: HeadquartersDistanceBand::new(1, 3),
        division_desired: HeadquartersDistanceBand::new(2, 4),
        division_acceptable: HeadquartersDistanceBand::new(1, 6),
        corps_desired: HeadquartersDistanceBand::new(4, 8),
        corps_acceptable: HeadquartersDistanceBand::new(2, 12),
        army_and_force_desired: HeadquartersDistanceBand::new(6, 10),
        army_and_force_acceptable: HeadquartersDistanceBand::new(3, 15),
    };

    #[must_use]
    pub const fn desired(self, kind: FormationKind) -> Option<HeadquartersDistanceBand> {
        match kind {
            FormationKind::Regiment | FormationKind::Brigade => {
                Some(self.regiment_and_brigade_desired)
            }
            FormationKind::Division => Some(self.division_desired),
            FormationKind::ArmyCorps => Some(self.corps_desired),
            FormationKind::Army | FormationKind::Force => Some(self.army_and_force_desired),
            _ => None,
        }
    }

    #[must_use]
    pub const fn acceptable(self, kind: FormationKind) -> Option<HeadquartersDistanceBand> {
        match kind {
            FormationKind::Regiment | FormationKind::Brigade => {
                Some(self.regiment_and_brigade_acceptable)
            }
            FormationKind::Division => Some(self.division_acceptable),
            FormationKind::ArmyCorps => Some(self.corps_acceptable),
            FormationKind::Army | FormationKind::Force => Some(self.army_and_force_acceptable),
            _ => None,
        }
    }
}

impl Default for HeadquartersPositioningPolicy {
    fn default() -> Self {
        Self::PROVISIONAL
    }
}

#[cfg(test)]
mod tests {
    use super::{HeadquartersDistanceBand, HeadquartersPositioningPolicy};
    use crate::FormationKind;

    #[test]
    fn provisional_policy_has_explicit_per_echelon_bands() {
        let policy = HeadquartersPositioningPolicy::PROVISIONAL;
        for (kind, desired, acceptable) in [
            (
                FormationKind::Regiment,
                HeadquartersDistanceBand::new(1, 2),
                HeadquartersDistanceBand::new(1, 3),
            ),
            (
                FormationKind::Brigade,
                HeadquartersDistanceBand::new(1, 2),
                HeadquartersDistanceBand::new(1, 3),
            ),
            (
                FormationKind::Division,
                HeadquartersDistanceBand::new(2, 4),
                HeadquartersDistanceBand::new(1, 6),
            ),
            (
                FormationKind::ArmyCorps,
                HeadquartersDistanceBand::new(4, 8),
                HeadquartersDistanceBand::new(2, 12),
            ),
            (
                FormationKind::Army,
                HeadquartersDistanceBand::new(6, 10),
                HeadquartersDistanceBand::new(3, 15),
            ),
            (
                FormationKind::Force,
                HeadquartersDistanceBand::new(6, 10),
                HeadquartersDistanceBand::new(3, 15),
            ),
        ] {
            assert_eq!(policy.desired(kind), Some(desired));
            assert_eq!(policy.acceptable(kind), Some(acceptable));
            assert!(acceptable.contains(desired.minimum()));
            assert!(acceptable.contains(desired.maximum()));
        }
        assert_eq!(policy.desired(FormationKind::BattalionFormation), None);
        assert_eq!(policy.acceptable(FormationKind::BattalionFormation), None);
    }
}
