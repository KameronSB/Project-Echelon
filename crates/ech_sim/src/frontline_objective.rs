//! Explicit point objectives attached to existing frontline command authority.
use std::collections::{BTreeMap, BTreeSet};

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{
    FactionId, FormationId, FrontLineOrderId, OffensivePlanId, RelocationPlanId, SimTick, UnitId,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineObjectiveMode {
    #[default]
    Hold,
    CaptureAndHold,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontLineObjectiveSpec {
    pub target: MicroHexCoord,
    pub mode: FrontLineObjectiveMode,
    pub minimum_holders: u16,
    pub secure_ticks: u64,
}
impl Default for FrontLineObjectiveSpec {
    fn default() -> Self {
        Self {
            target: MicroHexCoord::new(0, 0),
            mode: FrontLineObjectiveMode::Hold,
            minimum_holders: 1,
            secure_ticks: 0,
        }
    }
}

/// All ownership handoffs are explicit intent, validated before any cancellation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontLineObjectiveRequest {
    pub issuing_faction: FactionId,
    pub source: FrontLineOrderId,
    pub execution_source: Option<FrontLineOrderId>,
    pub objective: FrontLineObjectiveSpec,
    pub relocation_handoffs: Vec<RelocationPlanId>,
    pub offensive_handoff: Option<(OffensivePlanId, u64)>,
}

/// Read-only admission proposal. Stable identity/revision/roster observations
/// are compared again in the transaction; this does not reserve any unit.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontLineObjectivePreview {
    pub request: FrontLineObjectiveRequest,
    pub source_revision: u64,
    pub source_participation_revision: u64,
    pub execution_source: FrontLineOrderId,
    pub execution_revision: u64,
    pub execution_participation_revision: u64,
    pub objective_revision: Option<u64>,
    pub membership: Vec<UnitId>,
    pub participants: Vec<UnitId>,
    pub order_revisions: Vec<(UnitId, Option<u64>, Option<u64>)>,
    pub relocation_owners: Vec<(UnitId, RelocationPlanId)>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineObjectivePhase {
    Capturing,
    Holding,
    Cleared,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineObjectiveWaitReason {
    NoEligibleUnit,
    NoEligibleSnapshotHolder,
    ManualOverride,
    RelocationOwnership,
    DonorWouldOpenGap,
    CapacityRestriction,
    RouteUnavailableWithinBudget,
    RetryBackoff,
    RetryLimit,
    SourceUnresolved,
    SourceDeleted,
    MembershipChanged,
    OutsideLocalScope,
    HostileObjective,
    Contested,
    InsufficientHolders,
    DefenceDisabled,
    OffensivePending,
    InsufficientAttackStrength,
    FailedContact,
    OperationConflict,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineObjectiveStatus {
    Capturing,
    Waiting(FrontLineObjectiveWaitReason),
    Securing,
    Secured,
    Suspended,
    Cleared,
}

/// Retained mission snapshot and leases. Capture transitions to Holding only
/// once; losing the location later never silently restarts offensive execution.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontLineObjective {
    pub policy_version: u16,
    pub source: FrontLineOrderId,
    pub execution_source: FrontLineOrderId,
    pub owner: FormationId,
    pub execution_owner: FormationId,
    pub faction: FactionId,
    pub objective: FrontLineObjectiveSpec,
    /// Authored-intent revision; holder/progress updates do not invalidate drafts.
    pub revision: u64,
    pub phase: FrontLineObjectivePhase,
    pub participants: BTreeSet<UnitId>,
    pub released: BTreeSet<UnitId>,
    pub assigned_holders: BTreeSet<UnitId>,
    pub holders: BTreeSet<UnitId>,
    pub offensive_plan: Option<OffensivePlanId>,
    pub secure_started_at: Option<SimTick>,
    pub secure_progress: u64,
    pub status: FrontLineObjectiveStatus,
    pub next_hold_decision: u64,
    pub next_capture_decision: u64,
    pub hold_attempts: BTreeMap<UnitId, u8>,
    pub hold_retry_after: BTreeMap<UnitId, u64>,
    pub hold_blocked: Option<FrontLineObjectiveWaitReason>,
    pub created_defence: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FrontLineObjectives {
    pub records: BTreeMap<FrontLineOrderId, FrontLineObjective>,
    pub by_execution: BTreeMap<FrontLineOrderId, FrontLineOrderId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineObjectiveRejection {
    UnknownSource,
    WrongFaction,
    OwnerUnavailable,
    SourceUnresolved,
    UnsupportedTopology,
    AmbiguousArmyScope,
    InvalidExecutionSource,
    OutsideLocalScope,
    InvalidTarget,
    InvalidHolderCount,
    HoldRequiresFriendlyControl,
    NoParticipants,
    StalePreview,
    UnknownObjective,
    StaleObjective,
    IdentityExhausted,
    RelocationHandoffRequired(Vec<RelocationPlanId>),
    InvalidRelocationHandoff,
    OffensiveHandoffRequired(OffensivePlanId, u64),
    InvalidOffensiveHandoff,
    ConflictingOperation,
    AdmissionFailed,
    NoCoordinatedApproach,
}
impl std::fmt::Display for FrontLineObjectiveRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use FrontLineObjectiveRejection::*;
        f.write_str(match self {
            UnknownSource=>"Select an existing frontline.",
            WrongFaction=>"This frontline is outside your command authority.",
            OwnerUnavailable=>"The frontline owner cannot currently execute operations.",
            SourceUnresolved=>"The frontline needs a complete resolved primary responsibility.",
            UnsupportedTopology=>"Point objectives require one resolved primary component.",
            AmbiguousArmyScope=>"Select the responsible Corps frontline; this Army point scope is ambiguous.",
            InvalidExecutionSource=>"The selected execution frontline is not an eligible delegated Corps.",
            OutsideLocalScope=>"The objective must be within four cells of the owned primary frontline.",
            InvalidTarget=>"Select one loaded traversable microhex.",
            InvalidHolderCount=>"Require between one and four physical combat Battalion holders.",
            HoldRequiresFriendlyControl=>"Hold requires friendly territory. Choose Capture and Hold for a hostile objective.",
            NoParticipants=>"No available combat Battalions remain in this frontline snapshot.",
            StalePreview=>"Frontline, membership or orders changed. Review a fresh objective proposal.",
            UnknownObjective=>"This frontline has no retained objective.",
            StaleObjective=>"The objective was edited. Review its current revision.",
            IdentityExhausted=>"The objective revision cannot advance further.",
            RelocationHandoffRequired(_)=>"Explicitly hand off the selected formation's relocation before assigning this objective.",
            InvalidRelocationHandoff=>"The relocation handoff is stale or includes units outside the selected execution scope.",
            OffensiveHandoffRequired(_,_)=>"Explicitly hand off the current offensive plan before replacing its intent.",
            InvalidOffensiveHandoff=>"The offensive handoff is stale or belongs to another source.",
            ConflictingOperation=>"A fallback, delegated operation or another objective currently owns this scope.",
            AdmissionFailed=>"The existing subordinate executor could not admit this objective.",
            NoCoordinatedApproach=>"No suitable related approach lanes are available for this coordination mode. Choose Auto or Concentrated, adjust the target within the owned sector, or stage the formation closer.",
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineObjectiveCommandResult {
    Updated {
        source: FrontLineOrderId,
        revision: u64,
    },
    Cleared {
        source: FrontLineOrderId,
        revision: u64,
    },
    Rejected(FrontLineObjectiveRejection),
}

/// Bounds are simulation policy, independent of UI and rendering.
pub struct FrontLineObjectiveRules;
impl FrontLineObjectiveRules {
    pub const VERSION: u16 = 1;
    /// New lower formation captures retain the local coordination policy.
    /// Existing version-one orders keep their original march and support order.
    pub const TACTICAL_VERSION: u16 = 2;
    /// New tactical reviews distinguish physical progress from a safety hold.
    pub const TACTICAL_REVIEW_VERSION: u16 = 3;
    pub const TACTICAL_CONCENTRATED_VERSION: u16 = 4;
    pub const TACTICAL_BROAD_VERSION: u16 = 5;
    pub const LOCAL_RADIUS: u64 = 4;
    pub const MAX_HOLDERS: u16 = 4;
    pub const CAPTURE_CADENCE: u64 = 8;
}
