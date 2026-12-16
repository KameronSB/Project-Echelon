use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{
    CombatId, FactionId, FormationId, FrontComponentId, FrontLineEdge, FrontLineOrderId, SimTick,
    UnitId,
};
use std::collections::BTreeMap;

pub(crate) const MAX_ACTIVE_MISSIONS: usize = 8;
pub(crate) const MAX_MISSIONS: usize = 32;
pub(crate) const MAX_PARTICIPANTS: usize = 32;
pub(crate) const MAX_CONTACT_EDGES: usize = 96;
pub(crate) const REVIEW_TICKS: u64 = 8;
pub(crate) const ROUTE_HORIZON: u64 = 192;
pub(crate) const ROUTE_CANDIDATES: usize = 2;
pub(crate) const ROUTE_SEARCH_BUDGET: usize = 8;
pub(crate) const MAX_POCKET_CELLS: usize = 256;

/// Stable identity of an independent command's assigned frontage duty.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct FrontageMissionId(u64);

impl FrontageMissionId {
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }

    pub(crate) const fn new(value: u64) -> Self {
        Self(value)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontageMissionKind {
    Contain,
    Reduce,
    HoldSecondary,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontageMissionRequest {
    pub source: FrontLineOrderId,
    pub component: FrontComponentId,
    pub generation: u64,
    pub owner: FormationId,
    pub kind: FrontageMissionKind,
}

/// Read-only proposal. Admission repeats the lookup and compares this snapshot.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontageMissionPreview {
    pub request: FrontageMissionRequest,
    pub edges: Vec<FrontLineEdge>,
    pub participants: Vec<UnitId>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontageMissionRejection {
    CountryAuthorityRequired,
    UnknownSource,
    StaleTopology,
    UnsupportedComponent,
    WrongCountry,
    IneligibleFormation,
    ExistingDuty,
    NoEligibleParticipants,
    LimitExceeded,
    StalePreview,
    UnknownMission,
    StaleMission,
}

impl std::fmt::Display for FrontageMissionRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::CountryAuthorityRequired => "Country authority is required.",
            Self::UnknownSource => "The source frontage no longer exists.",
            Self::StaleTopology => "Wait for the current frontage and preview again.",
            Self::UnsupportedComponent => "The current component does not support this mission.",
            Self::WrongCountry => "The source and formation must belong to the same country.",
            Self::IneligibleFormation => "Select an independent operational formation.",
            Self::ExistingDuty => {
                "Existing command duties already claim this formation or contact."
            }
            Self::NoEligibleParticipants => "No uncommitted manoeuvre Battalions are available.",
            Self::LimitExceeded => "This mission exceeds the current size or assignment limit.",
            Self::StalePreview => "The mission preview changed. Review it again.",
            Self::UnknownMission => "The mission no longer exists.",
            Self::StaleMission => "The mission changed. Review it again.",
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontageMissionStatus {
    Active,
    Suspended,
    Completed,
    Released,
}

impl FrontageMissionStatus {
    #[must_use]
    pub const fn retains_duty(self) -> bool {
        matches!(self, Self::Active | Self::Suspended)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontageMissionReason {
    CurrentContact,
    ProjectionPending,
    TopologyChanged,
    Reconnected,
    PocketCleared,
    SourceRemoved,
    OwnerUnavailable,
    ExplicitRelease,
    MergeNeedsAssignment,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontageMission {
    pub id: FrontageMissionId,
    pub request: FrontageMissionRequest,
    pub revision: u64,
    pub status: FrontageMissionStatus,
    pub reason: FrontageMissionReason,
    pub edges: Vec<FrontLineEdge>,
    pub participants: Vec<UnitId>,
    pub(crate) faction: FactionId,
    pub(crate) next_review: SimTick,
    pub(crate) observed_generation: Option<u64>,
    pub(crate) pocket_cells: Vec<MicroHexCoord>,
    pub(crate) route_cursor: u8,
    pub(crate) engagements: BTreeMap<UnitId, CombatId>,
    pub(crate) failed_contacts: BTreeMap<UnitId, MicroHexCoord>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontageMissionResult {
    Assigned(FrontageMissionId),
    Released(FrontageMissionId),
    Rejected(FrontageMissionRejection),
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FrontageMissions {
    pub records: BTreeMap<FrontageMissionId, FrontageMission>,
    pub last_id: u64,
}

impl FrontageMissions {
    pub fn present(&self) -> bool {
        self.last_id != 0
    }
}
