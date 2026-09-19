//! Ordered rear-position intent. These cells are not territorial contact edges.
use crate::{FactionId, FormationId, FrontComponentId, FrontLineOrderId, UnitId};
use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct FallbackPlanId(pub u64);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FallbackPhase {
    Planned,
    Preparing,
    Executing,
    Establishing,
    Complete,
    Suspended,
    Cancelled,
    Failed,
    /// Historical intent replaced transactionally by a successor plan.
    Superseded,
}
impl FallbackPhase {
    pub const fn holds_responsibility(self) -> bool {
        !matches!(
            self,
            Self::Planned | Self::Cancelled | Self::Failed | Self::Superseded
        )
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FallbackAction {
    Execute,
    Resume,
    Cancel,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FallbackReason {
    UnknownPlan,
    WrongFaction,
    InvalidTransition,
    SourceUnavailable,
    OwnerRequired,
    ExistingPlan,
    InvalidLine,
    InsufficientCoverage,
    NoFriendlyRoute,
    PlayerOffensivePlan,
    ManualOrders,
    MembershipChanged,
    TopologyChanged,
    DestinationLost,
    DestinationCompromised,
    EnemyReachedLine,
    RouteLost,
    WaitingForCapacity,
    EngagedCover,
    IdExhausted,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FallbackCommandResult {
    Created(FallbackPlanId),
    Updated(FallbackPlanId),
    Rejected(FallbackReason),
}

/// Stable responsibility and participant snapshots; later attachments never join.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FallbackSegment {
    pub formation: FormationId,
    pub component: FrontComponentId,
    pub cells: Vec<MicroHexCoord>,
    pub participants: Vec<UnitId>,
    pub targets: BTreeMap<UnitId, MicroHexCoord>,
    pub established: BTreeSet<UnitId>,
    pub moving: Option<UnitId>,
    /// A local obstruction; geometry and sibling segment history remain intact.
    #[serde(default)]
    pub compromised: Option<FallbackReason>,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FallbackPlan {
    pub id: FallbackPlanId,
    pub source: FrontLineOrderId,
    pub owner: FormationId,
    pub faction: FactionId,
    pub automatic: bool,
    #[serde(default)]
    pub predecessor: Option<FallbackPlanId>,
    #[serde(default)]
    pub successor: Option<FallbackPlanId>,
    pub cells: Vec<MicroHexCoord>,
    /// Facing references for the existing HQ responsibility solver only.
    pub facing: Vec<crate::FrontLineEdge>,
    pub segments: Vec<FallbackSegment>,
    pub phase: FallbackPhase,
    pub reason: Option<FallbackReason>,
    pub revision: u64,
    pub created_at: u64,
    pub(crate) released: BTreeSet<UnitId>,
    pub(crate) last_inputs: Option<FallbackInputs>,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FallbackInputs {
    pub cells: Vec<(
        MicroHexCoord,
        Option<crate::TerritorialControl>,
        Vec<UnitId>,
    )>,
    pub units: Vec<FallbackUnitInput>,
    pub movement_rules: u64,
    pub orders: Vec<(UnitId, Option<(u64, crate::OrderStatus)>)>,
    pub membership: u64,
    pub oob_revision: u64,
    pub topology: Option<(u64, u64)>,
    pub offensive: bool,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FallbackUnitInput {
    pub id: UnitId,
    pub position: Option<MicroHexCoord>,
    pub organised: bool,
    pub manual: bool,
    pub engagement: Option<crate::CombatId>,
    pub profile: Option<crate::MovementProfile>,
    pub stack_cost: Option<u16>,
}
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FallbackPlans {
    pub next_id: u64,
    pub records: BTreeMap<FallbackPlanId, FallbackPlan>,
    pub by_source: BTreeMap<FrontLineOrderId, FallbackPlanId>,
    pub pending: BTreeSet<FallbackPlanId>,
    #[serde(with = "crate::defensive::ordered_pairs")]
    pub watched: BTreeMap<MicroHexCoord, BTreeSet<FallbackPlanId>>,
}
