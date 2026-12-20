//! Explicit formation relocation intent and retained ordinary-movement ownership.
use std::collections::BTreeMap;

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{
    FactionId, FormationId, HexDirection, MovementBlockReason, PlannedRoute, SimTick, UnitId,
    UnitRole,
};

/// Hard v1 work limits. Failure is a bounded local search result, not impossibility proof.
pub const RELOCATION_MAX_PARTICIPANTS: usize = 512;
pub const RELOCATION_MAX_GROUPS: usize = 128;
pub const RELOCATION_CANDIDATE_RADIUS: u32 = 2;
pub const RELOCATION_MAX_ROUTE_NODES_PER_UNIT: usize = 4096;
pub const RELOCATION_MAX_ROUTE_NODES: usize = 65_536;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct RelocationPlanId(pub u64);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationRequest {
    pub issuing_faction: FactionId,
    pub formation: FormationId,
    pub hq_destination: MicroHexCoord,
    pub facing: HexDirection,
}

/// Exact effective relationships, including actual physical HQ identities.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationMember {
    pub formation: FormationId,
    pub effective_parent: Option<FormationId>,
    pub unit: Option<UnitId>,
    pub headquarters: Option<UnitId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationAssignment {
    pub unit_id: UnitId,
    pub formation: FormationId,
    pub role: UnitRole,
    pub origin: MicroHexCoord,
    pub destination: MicroHexCoord,
    pub route: PlannedRoute,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationArea {
    pub formation: FormationId,
    pub centre: MicroHexCoord,
    pub destinations: Vec<MicroHexCoord>,
}

/// Per-preview work, separate from ordinary movement execution diagnostics.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationPlanningWork {
    pub candidates: usize,
    pub route_searches: usize,
    pub route_nodes: usize,
}

/// This is a proposal, never a reservation. Admission derives and compares it again.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "RelocationPreviewWire", into = "RelocationPreviewWire")]
pub struct RelocationPreview {
    pub request: RelocationRequest,
    pub headquarters: Option<UnitId>,
    pub membership: Vec<RelocationMember>,
    pub participants: Vec<RelocationAssignment>,
    pub areas: Vec<RelocationArea>,
    pub work: RelocationPlanningWork,
    /// Order revisions guard a stationary participant receiving a later manual command.
    pub order_revisions: Vec<(UnitId, Option<u64>, Option<u64>)>,
}

// Preserve the original binary field layout in every existing save version.
// The zero wire value is interpreted as absent only when the root membership
// has no HQ. A real HQ with stable ID zero stays a physical HQ.
#[derive(Deserialize, Serialize)]
struct RelocationPreviewWire {
    request: RelocationRequest,
    headquarters: UnitId,
    membership: Vec<RelocationMember>,
    participants: Vec<RelocationAssignment>,
    areas: Vec<RelocationArea>,
    work: RelocationPlanningWork,
    order_revisions: Vec<(UnitId, Option<u64>, Option<u64>)>,
}

impl From<RelocationPreview> for RelocationPreviewWire {
    fn from(value: RelocationPreview) -> Self {
        Self {
            request: value.request,
            headquarters: value.headquarters.unwrap_or(UnitId::new(0)),
            membership: value.membership,
            participants: value.participants,
            areas: value.areas,
            work: value.work,
            order_revisions: value.order_revisions,
        }
    }
}

impl TryFrom<RelocationPreviewWire> for RelocationPreview {
    type Error = &'static str;

    fn try_from(value: RelocationPreviewWire) -> Result<Self, Self::Error> {
        let headquarters = value
            .membership
            .iter()
            .find(|member| member.formation == value.request.formation)
            .ok_or("formation relocation has no root membership")?
            .headquarters;
        if headquarters.unwrap_or(UnitId::new(0)) != value.headquarters {
            return Err("formation relocation HQ differs from root membership");
        }
        Ok(Self {
            request: value.request,
            headquarters,
            membership: value.membership,
            participants: value.participants,
            areas: value.areas,
            work: value.work,
            order_revisions: value.order_revisions,
        })
    }
}

/// Advisory deployment and explicit exclusions. Admission re-derives both.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FormationMarchReview {
    pub preview: RelocationPreview,
    pub excluded: Vec<RelocationExclusion>,
    pub routing_work: FormationMarchRoutingWork,
}

/// Explicit release review for a player march. Existing operational orders are
/// preserved until the complete renewed proposal passes admission.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlayerMarchReview {
    pub march: FormationMarchReview,
    pub append: bool,
    pub withdrawal: Option<crate::FrontLineOrderId>,
    /// Pause this own active plan before issuing the march. Never cancel combat.
    pub pause_offensive: Option<(crate::OffensivePlanId, u64)>,
    pub reserve_releases: Vec<(FormationId, FormationId)>,
    pub released_duties: Vec<RelocationExclusion>,
    pub(crate) withdrawal_review: Option<crate::HandoffPreview>,
    pub(crate) reserve_revisions: Vec<(FormationId, u64)>,
    pub(crate) frontline_revisions: Vec<(crate::FrontLineOrderId, u64, u64)>,
}

impl PlayerMarchReview {
    pub fn command(&self) -> crate::GameCommand {
        crate::GameCommand::PlayerFormationMarch {
            review: Box::new(self.clone()),
        }
    }

    pub fn requires_review(&self) -> bool {
        self.withdrawal.is_some()
            || self.pause_offensive.is_some()
            || !self.reserve_releases.is_empty()
            || !self.released_duties.is_empty()
            || !self.march.excluded.is_empty()
    }

    pub fn release_summary(&self) -> String {
        let mut summary = Vec::new();
        if let Some((plan, _)) = self.pause_offensive {
            summary.push(format!("Pause offensive {plan} and retain its objective."));
        }
        if self.withdrawal.is_some() {
            summary.push("Leave inherited frontline and operation. Keep current command.".into());
        }
        if !self.reserve_releases.is_empty() {
            summary.push(format!(
                "Release {} formation reserve designation(s).",
                self.reserve_releases.len()
            ));
        }
        let marches = self
            .released_duties
            .iter()
            .filter(|duty| duty.reason == RelocationExclusionReason::ExistingRelocation)
            .count();
        if marches > 0 {
            summary.push(format!("{marches} members replace their subordinate march or assembly hold with this command's march."));
        }
        let deployments = self.released_duties.len() - marches;
        if deployments > 0 {
            summary.push(format!("{deployments} members leave routine deployment while the march or arrival hold is retained. Authored frontage may lose coverage."));
        }
        summary.join(" ")
    }
}

/// Disposable observations of work performed by one march review.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct FormationMarchRoutingWork {
    pub shared_searches: usize,
    pub shared_nodes: usize,
    pub shared_routes: usize,
    pub local_searches: usize,
    pub local_nodes: usize,
    pub fallback_searches: usize,
    pub fallback_nodes: usize,
    pub inbound_orders_examined: usize,
}

/// A member that will keep its existing duty or cannot assemble here.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationExclusion {
    pub unit_id: UnitId,
    pub origin: Option<MicroHexCoord>,
    pub reason: RelocationExclusionReason,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RelocationExclusionReason {
    Unavailable,
    Engaged,
    ManualOrder,
    ExistingRelocation,
    FrontlineDuty,
    OffensiveDuty,
    DefensiveDuty,
    ReserveDuty,
    FrontageMission,
    NoLocalDeployment,
    SearchBudgetExhausted,
    CommandHandoff,
    DifferentCountry,
    EncounterDuty,
}

impl std::fmt::Display for RelocationExclusionReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "Unit is off map, routed or otherwise unavailable",
            Self::Engaged => "Committed to an active battle",
            Self::ManualOrder => "Protected player order or destination queue",
            Self::ExistingRelocation => "Existing relocation or assembly hold",
            Self::FrontlineDuty => "Assigned to frontline coverage",
            Self::OffensiveDuty => "Assigned to an offensive operation",
            Self::DefensiveDuty => "Assigned to a defensive response, hold or fallback",
            Self::ReserveDuty => "Assigned to operational reserve duty",
            Self::FrontageMission => "Assigned to an independent frontage mission",
            Self::NoLocalDeployment => {
                "No reachable friendly assembly cell within the local search"
            }
            Self::SearchBudgetExhausted => "Assembly route search reached its work limit",
            Self::CommandHandoff => "Command handoff is pending",
            Self::DifferentCountry => "Under a different country's command",
            Self::EncounterDuty => "Assigned to the scenario commander",
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RelocationRejection {
    UnknownFormation,
    WrongFaction,
    UnsupportedScope,
    NotCommandable,
    MissingPhysicalHeadquarters,
    InvalidPhysicalHeadquarters(UnitId),
    NoParticipants,
    ParticipantLimit,
    GroupLimit,
    IneligibleParticipant(UnitId),
    EngagedParticipant(UnitId),
    InvalidHeadquartersDestination,
    CoordinateOverflow,
    MembershipChanged,
    PreviewChanged,
    NoLocalDeployment {
        unit_id: UnitId,
        work: RelocationPlanningWork,
    },
    SearchBudgetExhausted {
        unit_id: UnitId,
        work: RelocationPlanningWork,
    },
    UnknownPlan,
    IdentityExhausted,
    ProtectedHeadquarters {
        unit_id: UnitId,
        reason: RelocationExclusionReason,
    },
    NoMarchParticipants {
        excluded: Vec<RelocationExclusion>,
    },
    MarchRequiresDivision,
    UnsafeAppend,
    WithdrawalRequired(String),
    InsufficientMarchParticipants {
        mobile: usize,
        total: usize,
        excluded: Vec<RelocationExclusion>,
    },
}

impl std::fmt::Display for RelocationRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedScope => write!(
                f,
                "Choose a supported active command formation"
            ),
            Self::MissingPhysicalHeadquarters => write!(
                f,
                "This formation has no physical HQ; choose a formation with its own HQ"
            ),
            Self::NotCommandable => write!(
                f,
                "This formation cannot execute independent orders; select an eligible command formation"
            ),
            Self::MembershipChanged => write!(
                f,
                "Effective membership or HQ identity changed; rebuild the preview"
            ),
            Self::PreviewChanged => write!(
                f,
                "Participant state, orders or deployment changed; rebuild the preview"
            ),
            Self::NoLocalDeployment { unit_id, .. } => write!(
                f,
                "No complete reachable local deployment found for unit {unit_id} within the bounded search"
            ),
            Self::SearchBudgetExhausted { unit_id, .. } => write!(
                f,
                "Route search budget exhausted for unit {unit_id}; try a nearer destination"
            ),
            Self::IneligibleParticipant(id) => write!(
                f,
                "Unit {id} is unavailable, routed, blocked or unable to move"
            ),
            Self::EngagedParticipant(id) => write!(
                f,
                "Unit {id} is engaged; relocation does not withdraw it from combat"
            ),
            Self::InvalidHeadquartersDestination => write!(
                f,
                "Assembly destination must be on-map, traversable and friendly controlled; physical HQs need available capacity"
            ),
            Self::ProtectedHeadquarters { unit_id, reason } => {
                write!(f, "HQ {unit_id} cannot march. {reason}")
            }
            Self::NoMarchParticipants { .. } => {
                f.write_str("No eligible Battalions can assemble at this destination")
            }
            Self::MarchRequiresDivision => {
                f.write_str("Select an independently commandable Division for a coordinated march")
            }
            Self::UnsafeAppend => f.write_str("Cannot queue a formation march while members have excluded, interrupted, changed or conflicting work"),
            Self::WithdrawalRequired(reason) => write!(f, "Cannot safely leave frontline: {reason}"),
            Self::InsufficientMarchParticipants { mobile, total, .. } => write!(f, "Only {mobile}/{total} Battalions may march. Resolve the protected duties or choose a reachable assembly area before moving the formation."),
            reason => write!(f, "Relocation rejected: {reason:?}"),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RelocationCommandResult {
    Accepted { plan_id: RelocationPlanId },
    Cancelled { plan_id: RelocationPlanId },
    Rejected(RelocationRejection),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RelocationReleaseReason {
    ManualOrder,
    Superseded,
    MembershipChanged,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RelocationBlockReason {
    MovementBlocked(Option<MovementBlockReason>),
    Engaged,
    Ineligible,
    Interrupted,
    DestinationNoLongerFriendly,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RelocationParticipantStatus {
    Moving,
    Arrived,
    Stalled(RelocationBlockReason),
    Released(RelocationReleaseReason),
    Excluded(RelocationExclusionReason),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationParticipant {
    pub unit_id: UnitId,
    pub destination: MicroHexCoord,
    pub status: RelocationParticipantStatus,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RelocationStatus {
    Moving,
    Stalled,
    Completed,
    Cancelled,
    PartialCompletion,
}

/// Completion retains the player's hold lease until cancel or an accepted manual override.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelocationPlan {
    pub id: RelocationPlanId,
    pub preview: RelocationPreview,
    pub participants: Vec<RelocationParticipant>,
    pub status: RelocationStatus,
    pub issued_at: SimTick,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FormationRelocations {
    pub records: BTreeMap<RelocationPlanId, RelocationPlan>,
    pub owners: BTreeMap<UnitId, RelocationPlanId>,
    pub next_id: u64,
}
