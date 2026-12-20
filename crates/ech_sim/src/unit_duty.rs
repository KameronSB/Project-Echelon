//! Shared passive unit facts for the OOB, inspector and verification tools.
use ech_core::MicroHexCoord;

use crate::{FormationId, FrontComponentId, FrontLineOrderId, OffensivePlanId};

/// Retained operational role, independent of movement and player protection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitDutyRole {
    Frontline,
    Reserve,
    RearSupport,
    Headquarters,
    Other,
    Unassigned,
}

impl UnitDutyRole {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Frontline => "Frontline",
            Self::Reserve => "Reserve",
            Self::RearSupport => "Rear support (surplus)",
            Self::Headquarters => "HQ",
            Self::Other => "Other assignment",
            Self::Unassigned => "Unassigned",
        }
    }
}

/// Execution is reported separately from role: stationary does not mean available.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitDutyExecution {
    Moving,
    Blocked,
    AtAssignedPosition,
    Engaged,
    Recovering,
    AwaitingOrders,
    AwaitingDeployment,
    Holding,
}

impl UnitDutyExecution {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Moving => "Moving",
            Self::Blocked => "Blocked",
            Self::AtAssignedPosition => "At assigned position",
            Self::Engaged => "Engaged",
            Self::Recovering => "Recovering / unavailable",
            Self::AwaitingOrders => "No destination assigned",
            Self::AwaitingDeployment => "Awaiting deployment",
            Self::Holding => "Intentional hold",
        }
    }
}

/// Physical progress towards an ordinary frontage slot, independently of a
/// unit's current reserve, response, offensive or manual duty.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitFrontlineSlotStatus {
    PendingProjection,
    NoSlot,
    NoRoute,
    AtTarget,
    Incoming,
    Blocked,
    Away,
    Unavailable,
}

impl UnitFrontlineSlotStatus {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PendingProjection => "Awaiting current frontage projection",
            Self::NoSlot => "No ordinary frontage slot allocated",
            Self::NoRoute => "No frontage route found within planning budget",
            Self::AtTarget => "Physically at frontage target",
            Self::Incoming => "Incoming on frontage route",
            Self::Blocked => "Frontage route blocked",
            Self::Away => "Away from frontage target",
            Self::Unavailable => "Unavailable for ordinary deployment",
        }
    }
}

/// Retained association with a frontline. A component or sector is reported
/// only from current committed responsibility; this does not grant authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitFrontlineParticipation {
    pub source: FrontLineOrderId,
    pub owner: FormationId,
    pub component: Option<FrontComponentId>,
    pub sector: Option<FormationId>,
    pub target: Option<MicroHexCoord>,
    pub status: UnitFrontlineSlotStatus,
}

/// Derived from retained authority and movement, with no solver or eligibility query.
/// `committed` describes an existing duty; it is never an inferred availability flag.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitDuty {
    pub role: UnitDutyRole,
    pub controller: Option<FormationId>,
    pub reserve_owner: Option<FormationId>,
    pub reserve_formation: Option<FormationId>,
    pub headquarters_formations: Vec<FormationId>,
    pub source: Option<FrontLineOrderId>,
    pub frontage: Option<UnitFrontlineParticipation>,
    pub offensive: Option<OffensivePlanId>,
    pub manual_protected: bool,
    pub committed: bool,
    pub destination: Option<MicroHexCoord>,
    pub execution: UnitDutyExecution,
    pub reason: String,
}
