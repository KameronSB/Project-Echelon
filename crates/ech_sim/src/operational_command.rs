//! Hierarchical operational intent and retained, deterministic command summaries.
use std::collections::{BTreeMap, BTreeSet};

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{FormationId, FrontLineOrderId, OffensivePlanId, UnitId};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArmyFormationResult {
    Created {
        army: FormationId,
        corps: Vec<FormationId>,
        created_corps: Vec<FormationId>,
    },
    Rejected(CommandHierarchyRejection),
}

/// Formation of a reporting Army Group over retained physical Army commands.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArmyGroupFormationResult {
    Created {
        army_group: FormationId,
        armies: Vec<FormationId>,
    },
    Rejected(CommandHierarchyRejection),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CommandHierarchyRejection {
    EmptySelection,
    IneligibleFormation(FormationId),
    WrongFaction,
    OperationalConflict(FormationId),
    InvalidHierarchy,
    IdentityExhausted,
    NoHeadquartersPlacement,
    InsufficientScope,
    UnsafeResponsibilityChange,
    ChildOperationRejected,
    FallbackRejected(crate::FallbackReason),
    AmbiguousCountryOwner,
    CountryAuthorityRequired,
    // Appended to preserve serialized discriminants of existing results.
    RequiresReviewedHandoff(FormationId),
    PendingHandoff(FormationId),
    TimedReporting(FormationId),
    IndependentMission(FormationId),
    MissingHeadquarters(FormationId),
}

/// Combat values are derived from the combat engine, with thresholded readiness.
/// Parents combine immediate children only. No unit roster is stored here.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct OperationalSummary {
    /// Organised manoeuvre count, reduced through direct children for initial physical frontage capacity.
    pub line_units: usize,
    pub power: u64,
    pub ready_power: u64,
    pub reserve_power: u64,
    pub frontage: usize,
    pub critical_gaps: usize,
    /// Owned windows lacking assigned or present power; distinct from delegation gaps.
    pub coverage_gaps: usize,
    pub coverage_required_power: u64,
    pub coverage_assigned_power: u64,
    pub thin: usize,
    pub objective_complete: bool,
    pub lifecycle: OffensiveLifecycle,
    pub fallback_phase: Option<crate::FallbackPhase>,
    pub anchor: Option<MicroHexCoord>,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum OffensiveLifecycle {
    #[default]
    Executing,
    Culminated,
    Reorganising,
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CulminationReason {
    InsufficientReadyPower,
    FailedContactRequiresReactivation,
    FrontageSafety,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct OffensiveReorganisation {
    pub admitted_power: u64,
    pub lifecycle: OffensiveLifecycle,
    pub reason: Option<CulminationReason>,
    pub reconsider_at: Option<u64>,
}

/// Versioned simulation tuning; posture never changes actual combat resolution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReorganisationRules {
    pub version: u16,
    pub culminate_ready_percent: u64,
    pub resume_ready_percent: u64,
    pub minimum_ticks: u64,
}

impl crate::OffensivePosture {
    pub const fn reorganisation_rules(self) -> ReorganisationRules {
        let (culminate, resume, ticks) = match self {
            Self::Cautious => (60, 80, 24),
            Self::Balanced => (35, 60, 16),
            Self::Aggressive => (20, 40, 8),
        };
        ReorganisationRules {
            version: 1,
            culminate_ready_percent: culminate,
            resume_ready_percent: resume,
            minimum_ticks: ticks,
        }
    }
}

/// Army owns broad intent; each child retains an independent source/plan identity.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ArmyDelegation {
    pub army: FormationId,
    pub source: FrontLineOrderId,
    pub children: BTreeMap<FormationId, FrontLineOrderId>,
    pub scope_order: Vec<FormationId>,
    /// Exact current Army contact partition. Child projections consume these scopes.
    pub scopes: BTreeMap<FormationId, Vec<crate::FrontLineEdge>>,
    /// Last valid allocation survives pending/unresolved topology without granting authority.
    pub retained_scopes: BTreeMap<FormationId, Vec<crate::FrontLineEdge>>,
    pub scope_generation: Option<u64>,
    pub offensive: Option<OffensivePlanId>,
    pub child_objectives: BTreeMap<FormationId, OffensivePlanId>,
    pub overrides: BTreeMap<FormationId, OffensivePlanId>,
    pub fallback: BTreeMap<FormationId, crate::FallbackPlanId>,
    pub revision: u64,
}

/// Role on the current generation. A territorial pocket is not proof of
/// starvation, occupant identity or a right to reduce the pocket.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontageRole {
    Primary,
    HostilePocket,
    FriendlyPocket,
    SecondaryOpen,
    Unclassified,
}

/// Passive, source-local facts. No presentation snapshot is used for these rows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrontageResponsibility {
    pub component: crate::FrontComponentId,
    pub kind: FrontageRole,
    pub edges: usize,
    pub assigned: usize,
    pub reason: &'static str,
}

/// Passive audit status; unresolved topology never grants speculative responsibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArmyFrontageStatus {
    Complete,
    ProjectionPending,
    Unresolved,
    MultiComponent,
    Fallback,
    DelegationGap,
}

/// One current delegated contact span with independently measured Corps coverage.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArmyCorpsSector {
    pub corps: FormationId,
    pub source: FrontLineOrderId,
    pub edges: Vec<crate::FrontLineEdge>,
    pub coverage_gaps: usize,
    pub critical_gaps: usize,
    pub fallback_phase: Option<crate::FallbackPhase>,
}

/// Reads exact committed responsibility and cached hierarchical summaries only.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArmyFrontageAudit {
    pub army: FormationId,
    pub source: FrontLineOrderId,
    pub revision: u64,
    pub status: ArmyFrontageStatus,
    pub sectors: Vec<ArmyCorpsSector>,
    pub delegation_gaps: Vec<MicroHexCoord>,
    pub overlaps: Vec<MicroHexCoord>,
}

/// Explicit reconsideration is bounded to one adjacent window group per boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArmyPartitionRules {
    pub version: u16,
    pub ready_weight: u64,
    pub total_weight: u64,
    pub maximum_boundary_shift: usize,
}
impl Default for ArmyPartitionRules {
    fn default() -> Self {
        Self {
            version: 1,
            ready_weight: 3,
            total_weight: 1,
            maximum_boundary_shift: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum ReserveFormationState {
    #[default]
    Staging,
    Coherent,
    PartiallyCommitted,
    Committed,
    Reintegrating,
}

/// Explicit membership snapshot and ownership prevent ancestor/descendant borrowing.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReserveFormation {
    /// Automatic designation belongs to this admitted defensive source snapshot.
    #[serde(default)]
    pub automatic_source: Option<crate::FrontLineOrderId>,
    /// Occupied frontage retained until a physical replacement has arrived.
    #[serde(default)]
    pub withdrawing: BTreeMap<UnitId, MicroHexCoord>,
    pub owner: FormationId,
    pub formation: FormationId,
    pub participants: BTreeSet<UnitId>,
    pub committed: BTreeSet<UnitId>,
    pub manual_units: BTreeSet<UnitId>,
    pub staging: Option<MicroHexCoord>,
    /// Exact admitted staging destinations survive route completion for factual arrival reads.
    pub destinations: BTreeMap<UnitId, MicroHexCoord>,
    pub state: ReserveFormationState,
    pub retain_until: u64,
    pub revision: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ReserveFormationResult {
    Updated(FormationId),
    Removed(FormationId),
    Rejected(CommandHierarchyRejection),
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum GapRepairReason {
    AwaitingLocalEvaluation,
    LocalResponseDisabled,
    NoCandidateWithinResponseRadius,
    InsufficientPower,
    ResponseIdentityExhausted,
    NoEligibleUnit,
    UnavailableCombatPower,
    OutsideAuthority,
    ManualOrder,
    HardCommitment,
    RetainedDuty,
    DonorWouldOpenGap,
    RouteUnavailableWithinBudget,
    CapacityRestriction,
    CandidateBudget,
    UnresolvedTopology,
    IntentionalFallbackRelease,
}

/// Retained observations of the last repair attempt. Never an eligibility input.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GapRepairDiagnostic {
    pub anchor: Option<MicroHexCoord>,
    pub reasons: BTreeSet<GapRepairReason>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct OperationalCommandState {
    pub graph_revision: Option<u64>,
    pub children: BTreeMap<FormationId, Vec<FormationId>>,
    pub parents: BTreeMap<FormationId, FormationId>,
    pub depths: BTreeMap<FormationId, usize>,
    pub unit_formations: BTreeMap<UnitId, FormationId>,
    pub dirty: BTreeSet<FormationId>,
    pub summaries: BTreeMap<FormationId, OperationalSummary>,
    pub armies: BTreeMap<FrontLineOrderId, ArmyDelegation>,
    pub army_by_child_source: BTreeMap<FrontLineOrderId, FrontLineOrderId>,
    pub army_pending: BTreeSet<FrontLineOrderId>,
    pub reserves: BTreeMap<FormationId, ReserveFormation>,
    pub reserve_by_unit: BTreeMap<UnitId, FormationId>,
    pub reserve_pending: BTreeSet<FormationId>,
    #[serde(with = "crate::defensive::ordered_pairs")]
    pub reserve_watched: BTreeMap<MicroHexCoord, BTreeSet<FormationId>>,
    pub reserve_coordinates: BTreeMap<FormationId, BTreeSet<MicroHexCoord>>,
    pub reserve_due: BTreeMap<u64, BTreeSet<FormationId>>,
    pub offensive_due: BTreeMap<u64, BTreeSet<OffensivePlanId>>,
}

/// Versioned command/coherence policy. These preferences confer no combat bonus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandCohesionRules {
    pub version: u16,
    pub formations_per_new_corps: usize,
    pub reserve_retention_ticks: u64,
    pub staging_radius: u32,
    pub staging_candidates: usize,
    pub staging_route_ticks: u64,
    pub staging_front_radius: u32,
    pub staging_desired_distance: u64,
    pub staging_acceptable_distance: u64,
    pub corps_objective_radius: u64,
}
impl Default for CommandCohesionRules {
    fn default() -> Self {
        Self {
            version: 2,
            formations_per_new_corps: 3,
            reserve_retention_ticks: 24,
            staging_radius: 2,
            staging_candidates: 4,
            staging_route_ticks: 128,
            staging_front_radius: 3,
            staging_desired_distance: 2,
            staging_acceptable_distance: 4,
            corps_objective_radius: 2,
        }
    }
}
