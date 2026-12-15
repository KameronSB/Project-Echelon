//! Passive operational evidence. No projection, route search or planner work.
mod history;
mod observation;

use super::*;
use crate::{
    FrontComponentId, OffensiveExecutionPhase as Phase, OffensiveLifecycle, OffensivePlan,
    OffensivePlanBlockReason, OffensivePlanId,
};
pub(super) use history::DisplayHistory;

/// Primary explanation for the current operation. A hold decision by one
/// participant does not imply that an entire offensive has stalled.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ProgressReason {
    #[default]
    Planned,
    NoParticipants,
    Paused,
    Advancing,
    Combat,
    Waiting,
    StrongerDefence,
    NoEligibleAttackers,
    Recovering,
    Supply,
    Protected,
    Topology,
    SplitFront,
    FailedContacts,
    ExploitationLimit,
    UnsupportedObjective,
    Stalled,
    Completed,
}

impl ProgressReason {
    #[must_use]
    pub const fn label(self) -> &'static str {
        self.text().0
    }

    #[must_use]
    pub const fn guidance(self) -> &'static str {
        self.text().1
    }

    const fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::Planned => ("Planned", "Execute to admit eligible battalions."),
            Self::NoParticipants => (
                "No participants",
                "Check Corps assignments and held reserves.",
            ),
            Self::Paused => ("Execution paused", "Review the plan before resuming."),
            Self::Advancing => ("Advancing", "Follow the active approach routes."),
            Self::Combat => ("Battle in progress", "Inspect the battle and its reserves."),
            Self::Waiting => ("Awaiting movement", "Check routes and stacking space."),
            Self::StrongerDefence => (
                "Defence too strong",
                "Review attack odds and available support.",
            ),
            Self::NoEligibleAttackers => (
                "No eligible attackers",
                "Check frontage duties and local reserves.",
            ),
            Self::Recovering => (
                "Recovering",
                "Allow organisation and ready power to recover.",
            ),
            Self::Supply => ("Low supply", "Check local stocks and depot access."),
            Self::Protected => (
                "Protected orders",
                "Review manual queues and competing duties.",
            ),
            Self::Topology => (
                "Frontage unavailable",
                "Check the primary line and pending projection.",
            ),
            Self::SplitFront => (
                "Army front split",
                "Restore a valid primary and Corps scopes before resuming.",
            ),
            Self::FailedContacts => (
                "Failed contacts",
                "Review losses before explicit reactivation.",
            ),
            Self::ExploitationLimit => (
                "Depth limit reached",
                "Review the objective before further advances.",
            ),
            Self::UnsupportedObjective => (
                "No supported approach",
                "Check the objective and assigned lanes.",
            ),
            Self::Stalled => (
                "No recent progress",
                "Inspect blocked approaches and supporting units.",
            ),
            Self::Completed => (
                "Objective complete",
                "Review the new line before giving further orders.",
            ),
        }
    }
}

/// One actual execution source. The Army master never supplies Battalions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProgressLane {
    pub plan: OffensivePlanId,
    pub owner: FormationId,
    pub source: FrontLineOrderId,
    pub phase: Phase,
    pub lifecycle: OffensiveLifecycle,
    pub block: Option<OffensivePlanBlockReason>,
    pub primary: Option<FrontComponentId>,
    pub secondary: Vec<FrontComponentId>,
    pub generation: Option<u64>,
    pub participants: usize,
    pub held_back: bool,
}

/// A snapshot of existing orders and observed outcomes. Counts overlap:
/// e.g. a ready participant may be held as a reserve. Removed rows are history.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OperationalProgress {
    pub reason: ProgressReason,
    pub primary: Option<FrontComponentId>,
    pub secondary: Vec<FrontComponentId>,
    pub generation: Option<u64>,
    pub lanes: Vec<ProgressLane>,
    pub delegated: usize,
    pub active_lanes: usize,
    /// Frontage roster and its subset with deployment targets.
    pub authorised: usize,
    pub assigned: usize,
    pub participants: usize,
    pub ready: usize,
    pub recovering: usize,
    pub satisfied: usize,
    pub moving: usize,
    pub engaged: usize,
    pub manual: usize,
    pub protected: usize,
    pub attack: usize,
    pub support: usize,
    pub holding: usize,
    /// Selected reserve cohort, currently waiting and committed to exploitation.
    pub reserves: usize,
    pub waiting: usize,
    pub committed: usize,
    pub failed_contacts: usize,
    pub failed: usize,
    pub stronger: usize,
    pub depth_limited: usize,
    pub breaches: usize,
    pub routes: usize,
    pub queued: usize,
    pub blocked: usize,
    pub capacity_blocks: usize,
    pub no_approach: usize,
    pub pending: usize,
    pub low_supply: usize,
    pub stock: u64,
    pub capacity: u64,
    /// Connection fields are display only. The supply field can be cold after load.
    pub unconnected: usize,
    pub access_pending: usize,
    pub held: usize,
    pub objectives: usize,
    /// Nearest unheld assigned objective in microhexes, not route cost.
    pub distance: Option<u64>,
    /// Disposable display observations warm again after restore.
    pub quiet_ticks: u64,
    pub observations: u16,
}

impl OperationalProgress {
    /// Participants in currently active lanes. Completed Corps keep a
    /// historical snapshot while another Corps can pursue a new objective.
    #[must_use]
    pub fn active_participants(&self) -> usize {
        self.lanes
            .iter()
            .filter(|l| l.phase == Phase::Active)
            .map(|l| l.participants)
            .sum()
    }
}

impl GameState {
    /// Resolve only linked lanes and the current local override for each Corps.
    #[must_use]
    pub fn execution_plans<'a>(&'a self, plan: &'a OffensivePlan) -> Vec<&'a OffensivePlan> {
        let Some(army) = self.army_delegation(plan.source) else {
            return vec![plan];
        };
        if army.offensive != Some(plan.id) || army.army != plan.owner {
            return Vec::new();
        }
        army.child_objectives
            .iter()
            .filter_map(|(corps, original)| {
                self.offensive_plan(*army.overrides.get(corps).unwrap_or(original))
                    .filter(|child| {
                        child.owner == *corps
                            && child.faction == plan.faction
                            && army.children.get(corps) == Some(&child.source)
                    })
            })
            .collect()
    }

    /// Inspect the operation without advancing time or issuing a command.
    #[must_use]
    pub fn operational_progress(&self, id: OffensivePlanId) -> Option<OperationalProgress> {
        self.observe_operation(id, true)
    }

    /// Authority-only evidence. Decision makers must retain their own windows.
    /// Neither disposable display samples nor supply cache state enter this read.
    #[must_use]
    pub fn operational_facts(&self, id: OffensivePlanId) -> Option<OperationalProgress> {
        self.observe_operation(id, false)
    }
}
