//! Local frontage obligations and event-driven operational release state.
use std::collections::{BTreeMap, BTreeSet};

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{FormationId, FrontComponentId, FrontLineOrderId, UnitId};

/// Versioned operational load policy, independent of contact geometry/combat.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FrontageCoverageRules {
    pub version: u16,
    pub span_radius: u32,
    pub maximum_windows_per_unit: usize,
    pub minimum_window_power: u64,
}

impl Default for FrontageCoverageRules {
    fn default() -> Self {
        Self {
            version: 2,
            span_radius: 1,
            maximum_windows_per_unit: 3,
            minimum_window_power: 3,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum FrontageCoverageCondition {
    Covered,
    Thin,
    Gap,
    CriticalGap,
}

/// One distinct friendly frontage cell; several contact edges can share it.
/// Combat power is apportioned across a unit's bounded span, never duplicated.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FrontageCoverageWindow {
    pub component: FrontComponentId,
    pub formation: FormationId,
    pub anchor: MicroHexCoord,
    pub required_power: u64,
    pub assigned_power: u64,
    pub present_power: u64,
    pub incoming_power: u64,
    pub condition: FrontageCoverageCondition,
}

/// Passive current observation; deriving this never runs a solver or schedules work.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FrontageCoverageObservation {
    pub source: FrontLineOrderId,
    pub generation: u64,
    pub resolved: bool,
    pub windows: Vec<FrontageCoverageWindow>,
    pub closing_units: BTreeSet<UnitId>,
    pub reserve_gap_units: BTreeSet<UnitId>,
}

impl FrontageCoverageObservation {
    #[must_use]
    pub fn count(&self, condition: FrontageCoverageCondition) -> usize {
        self.windows
            .iter()
            .filter(|window| window.condition == condition)
            .count()
    }
}

/// Retained local duty after a gap response arrives. Geometry remains unchanged.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CoverageAssignment {
    pub component: FrontComponentId,
    pub target: MicroHexCoord,
}

/// Retained minimum-safety allocation. Removing a duty must preserve coverage;
/// closing its own gap is not sufficient reason to release it.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct OffensiveFrontageSafety {
    pub holds: BTreeMap<UnitId, CoverageAssignment>,
    pub reserve_donors: BTreeSet<UnitId>,
    pub critical_deficit: usize,
    pub missing_power: u64,
}

/// A release queues its stable unit identity. Authority is resolved at consumption,
/// so command attachments between release and reassessment cannot leave stale owners.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct OperationalReintegration {
    pub pending: BTreeSet<UnitId>,
    pub decisions: BTreeMap<UnitId, OperationalReintegrationDecision>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum OperationalReintegrationDecision {
    Manual,
    ExplicitOffensive,
    AutomaticMission,
    Coverage,
    Offensive,
    Reserve,
    Frontage,
    Standby,
}

/// Passive current authority, distinct from a unit's physical movement state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OperationalUnitDiagnostic {
    pub physical: &'static str,
    pub owner: Option<FormationId>,
    pub source: Option<FrontLineOrderId>,
    pub offensive: Option<crate::OffensivePlanId>,
    pub defensive_response: Option<u64>,
    pub fallback: Option<crate::FallbackPlanId>,
    pub temporary_task: Option<crate::OffensiveLocalTaskId>,
    pub last_completed_task: Option<crate::OffensiveLocalTaskId>,
    pub role: &'static str,
    pub hard: bool,
    pub available: bool,
    pub next: &'static str,
    pub reason: String,
}

/// Physical presence is deliberately independent from multi-window combat power.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PhysicalFrontageObservation {
    pub source: FrontLineOrderId,
    pub resolved: bool,
    pub positions: Vec<PhysicalFrontagePosition>,
    pub ordinary_stacked_surplus: usize,
    pub reserve_available: usize,
    pub reserve_committed: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PhysicalFrontagePosition {
    pub coordinate: MicroHexCoord,
    pub primary: Option<UnitId>,
    pub incoming: Option<UnitId>,
    pub reason: Option<PhysicalFrontageReason>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PhysicalFrontageReason {
    NoEligibleUnit,
    OutsideAuthority,
    ManualOrder,
    HardCommitment,
    /// An admitted automatic route is currently blocked, not arriving.
    BlockedIncoming,
    RouteUnavailableWithinBudget,
    CapacityRestriction,
    IntentionalFallbackRelease,
    UnresolvedTopology,
}

impl PhysicalFrontageObservation {
    pub fn required(&self) -> usize {
        self.positions
            .iter()
            .filter(|p| p.reason != Some(PhysicalFrontageReason::IntentionalFallbackRelease))
            .count()
    }
    pub fn occupied(&self) -> usize {
        self.positions
            .iter()
            .filter(|p| p.primary.is_some())
            .count()
    }
    pub fn incoming(&self) -> usize {
        self.positions
            .iter()
            .filter(|p| p.primary.is_none() && p.incoming.is_some())
            .count()
    }
    pub fn empty(&self) -> usize {
        self.required()
            .saturating_sub(self.occupied() + self.incoming())
    }
}
