//! Host-side command intelligence. A controller has no execution authority of
//! its own. A selected proposal must survive a fresh check and normal admission.
use super::*;
use crate::{CountryId, OffensiveExecutionPhase, OffensiveLifecycle, OffensivePlanId};
use serde::{Deserialize, Serialize};

mod admission;
mod observation;
mod posture;
pub(crate) use posture::ForcePolicyState;
mod requests;
mod schedule;
#[cfg(test)]
mod tests;
mod utility;
pub use observation::*;
pub use requests::*;
pub use schedule::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum CommanderMode {
    #[default]
    Manual,
    Assisted,
    Delegated,
}

/// Each bit grants only the named action at this exact formation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommanderPermissions {
    pub manage_operations: bool,
    pub suspend: bool,
    pub resume: bool,
    pub commit_reserves: bool,
    pub request_support: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommanderPolicy {
    pub mode: CommanderMode,
    pub permissions: CommanderPermissions,
}
impl CommanderPolicy {
    pub fn assisted() -> Self {
        Self {
            mode: CommanderMode::Assisted,
            ..Default::default()
        }
    }
}

macro_rules! labels {
    ($name:ident { $($key:ident => $text:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        pub enum $name { $($key),+ }
        impl fmt::Display for $name {
            fn fmt(&self, f:&mut fmt::Formatter<'_>)->fmt::Result {
                f.write_str(match self { $(Self::$key => $text),+ })
            }
        }
    };
}
pub(super) use labels;
impl fmt::Display for CommanderMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Manual => "Manual",
            Self::Assisted => "Assisted",
            Self::Delegated => "Delegated",
        })
    }
}

labels!(IntelligenceReason {
    Stable => "Assigned duties are sustainable",
    Defensive => "Maintain existing defensive orders",
    NoDuty => "Awaiting operational orders",
    Recovery => "Existing reorganisation is in control",
    Supply => "Low stocks or inaccessible supply",
    Readiness => "Insufficient organised power",
    Understrength => "Personnel below establishment",
    Gaps => "Critical sectors lack cover",
    Thin => "Insufficient cover on assigned front",
    Subordinate => "Subordinate needs support",
    Recovered => "Readiness and coverage restored",
    Reported => "Support request already open",
    Addressed => "Already acted on this shortage",
    NoReserve => "No eligible command reserve",
    NoSuperior => "No eligible superior",
    Permission => "Delegated permission required",
    Advice => "Player decision only",
    Protected => "Player orders take priority",
    PlayerPaused => "Pause belongs to the player or another operation",
    FailedContact => "Failed contact needs explicit reactivation",
    Topology => "Awaiting a valid, continuous front",
    Combat => "Active combat protected",
    Handoff => "Command handoff pending",
    Borrowed => "Another command owns execution",
    Fallback => "Existing fallback takes priority",
    Blocked => "Execution would disturb a protected duty",
    Authority => "Outside command authority",
    Stale => "Situation changed. Review again",
    Refused => "Order rejected by command validation",
    Cooldown => "Minimum commitment or retry interval",
    Declined => "Dismissed by commander",
    Expired => "Request timed out",
    Withdrawn => "Responsibility changed",
    Committed => "Reserve committed by superior",
    Relieved => "Shortage cleared",
    Escalated => "Referred to higher command",
    Disabled => "Controller switched off",
    Approach => "Reconsider the blocked local approach",
    ForceBalance => "Insufficient relative power or sector support",
});

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum CommanderAction {
    Wait,
    Continue,
    Defend,
    Reorganise,
    Suspend,
    Resume,
    CommitReserve(FormationId),
    Request(RequestKind),
    ConsiderFallback,
    Recover(crate::OffensiveRecoveryStamp),
}
impl fmt::Display for CommanderAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Wait => "Wait and reassess",
            Self::Continue => "Continue orders",
            Self::Defend => "Maintain defence",
            Self::Reorganise => "Allow recovery",
            Self::Suspend => "Suspend offensive",
            Self::Resume => "Resume offensive",
            Self::CommitReserve(id) => return write!(f, "Commit reserve #{id}"),
            Self::Request(kind) => return write!(f, "Request {kind}"),
            Self::ConsiderFallback => "Consider fallback",
            Self::Recover(stamp) => stamp.action.label(),
        })
    }
}
labels!(DecisionOutcome {
    Retained => "Maintaining",
    Recommended => "Recommendation",
    Blocked => "Blocked",
    Dismissed => "Dismissed",
    Accepted => "Approved",
    Executed => "Delegated",
    Rejected => "Rejected",
    Stale => "Out of date",
});

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum IntelligenceResult {
    Configured,
    Approved,
    Dismissed,
    Rejected(IntelligenceReason),
}

/// The score expresses desirability even if admission is prohibited.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommanderCandidate {
    pub action: CommanderAction,
    pub reason: IntelligenceReason,
    pub score: i32,
    pub permitted: bool,
    pub blocker: Option<IntelligenceReason>,
}

/// Pinned evidence and identities at review time. Rendering never refreshes it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct IntelligenceDecision {
    pub id: u64,
    pub tick: u64,
    pub action: CommanderAction,
    pub reason: IntelligenceReason,
    pub outcome: DecisionOutcome,
    pub assessment: CommanderAssessment,
    pub candidates: Vec<CommanderCandidate>,
    pub request: Option<u64>,
    membership: u64,
}

impl IntelligenceDecision {
    pub fn can_approve(&self) -> bool {
        self.outcome == DecisionOutcome::Recommended
            && self.action != CommanderAction::ConsiderFallback
    }
    pub fn can_dismiss(&self) -> bool {
        self.outcome == DecisionOutcome::Recommended
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AcceptedAction {
    pub id: u64,
    pub tick: u64,
    pub action: CommanderAction,
    pub reason: IntelligenceReason,
    pub outcome: DecisionOutcome,
    pub operation: Option<OffensivePlanId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Pause {
    id: OffensivePlanId,
    revision: u64,
    source: Option<FrontLineOrderId>,
    children: Vec<(FormationId, OffensivePlanId, u64)>,
    membership: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Controller {
    country: Option<CountryId>,
    faction: FactionId,
    policy: CommanderPolicy,
    next: u64,
    earliest: u64,
    retry: u64,
    commitment: u64,
    decision: Option<IntelligenceDecision>,
    accepted: Option<AcceptedAction>,
    pause: Option<Pause>,
    response: Option<ShortageResponse>,
    rejected: Option<RejectedProposal>,
}

/// Do not retry a refused order against exactly the same target and duty.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct RejectedProposal {
    action: CommanderAction,
    report: Option<u64>,
    source: Option<FrontLineOrderId>,
    generation: Option<u64>,
    operation: Option<(OffensivePlanId, u64)>,
    reserve_revision: Option<u64>,
}
impl RejectedProposal {
    fn new(a: &CommanderAssessment, action: CommanderAction, report: Option<u64>) -> Self {
        Self {
            action,
            report,
            source: a.source,
            generation: a.generation,
            operation: a.offensive.as_ref().map(|p| (p.id, p.revision)),
            reserve_revision: a
                .reserves
                .iter()
                .find(|r| action == CommanderAction::CommitReserve(r.formation))
                .map(|r| r.revision),
        }
    }
}

/// One mobilisation and one report per sustained local need. A change of
/// superior or source establishes a new responsibility. Brief relief does not.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct ShortageResponse {
    source: Option<FrontLineOrderId>,
    superior: Option<FormationId>,
    reported: bool,
    mobilised: bool,
    clear_since: Option<u64>,
}
impl ShortageResponse {
    fn applies(&self, a: &CommanderAssessment) -> bool {
        self.source == a.source && self.superior == a.superior
    }
}

/// Everything consulted by a later choice travels in the v9 envelope.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Intelligence {
    version: u16,
    serial: u64,
    controllers: BTreeMap<FormationId, Controller>,
    manual: BTreeMap<FormationId, CommanderPermissions>,
    due: BTreeSet<(u64, FormationId)>,
    observations: ObservationIndex,
    requests: Requests,
    membership: u64,
}
impl Default for Intelligence {
    fn default() -> Self {
        Self {
            version: utility::VERSION,
            serial: 0,
            controllers: Default::default(),
            manual: Default::default(),
            due: Default::default(),
            observations: Default::default(),
            requests: Default::default(),
            membership: 0,
        }
    }
}
impl Intelligence {
    pub(super) fn enabled(&self) -> bool {
        !self.controllers.is_empty()
    }
    pub(crate) fn present(&self) -> bool {
        self.enabled() || !self.manual.is_empty() || self.serial != 0 || !self.requests.is_empty()
    }
}

impl GameState {
    /// Only an independent operational capability or a delegating Army gets
    /// a controller. The scripted encounter keeps its existing actors.
    pub fn commander_eligible(&self, formation: FormationId) -> bool {
        self.playable_encounter().is_none()
            && self.oob.formation(formation).is_some_and(|f| {
                f.is_active()
                    && f.unit().is_none()
                    && f.kind() != FormationKind::BattalionFormation
                    && (f.capabilities().can_execute_operations() || self.is_army(formation))
                    && (!self.countries.explicit
                        || self.command_formation_country(formation).is_some())
            })
    }
    pub fn commander_policy(&self, id: FormationId) -> CommanderPolicy {
        self.intelligence.controllers.get(&id).map_or_else(
            || CommanderPolicy {
                mode: CommanderMode::Manual,
                permissions: self
                    .intelligence
                    .manual
                    .get(&id)
                    .copied()
                    .unwrap_or_default(),
            },
            |c| c.policy,
        )
    }
    pub fn commander_decision(&self, id: FormationId) -> Option<&IntelligenceDecision> {
        self.intelligence.controllers.get(&id)?.decision.as_ref()
    }
    pub fn commander_last_action(&self, id: FormationId) -> Option<AcceptedAction> {
        self.intelligence.controllers.get(&id)?.accepted
    }
    pub fn commander_next_review(&self, id: FormationId) -> Option<u64> {
        Some(self.intelligence.controllers.get(&id)?.next)
    }
}
