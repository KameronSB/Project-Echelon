//! National command changes. Review data carries the exact identities and
//! participation generation on which the player's decision was based.
use crate::{CountryId, FactionId, FormationId, FrontLineOrderId, GameCommand, SimTick};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

/// Changing who commands a formation is separate from changing its duties.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HandoffAction {
    ReportTo(FormationId),
    Independent,
    Organic,
    Join(FrontLineOrderId),
    Withdraw(FrontLineOrderId),
    /// Exact destinations for the sorted selection. Unused slots equal `army`.
    /// Storing the allocation in the action pins it through review and retries.
    ReportToArmy {
        army: FormationId,
        destinations: [FormationId; MAX_SELECTED],
    },
    /// Change superior where needed, then join exactly the reviewed operation.
    ReportAndJoin {
        superior: FormationId,
        source: FrontLineOrderId,
    },
    /// End the selected command's own line, retaining all reporting edges.
    LeaveOwned(FrontLineOrderId),
}

/// Counts physical battalions. A controller can also hold frontage.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct HandoffDuties {
    pub frontage: usize,
    pub offensive: usize,
    pub defensive: usize,
    pub fallback: usize,
    pub reserve: usize,
    pub relocation: usize,
    pub manual: usize,
    pub engaged: usize,
    pub loan: usize,
}

/// A pending change has no authority over its selected units.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HandoffWait {
    Combat,
    Coverage,
    Relocation,
}
impl fmt::Display for HandoffWait {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Coverage => {
                "Waiting for replacement coverage. Move friendly units into the affected frontage."
            }
            Self::Combat => "Waiting for combat to end. Existing engagements continue.",
            Self::Relocation => {
                "Waiting for relocation to release command. Cancel relocation to proceed."
            }
        })
    }
}

/// Typed failures survive queued admission and save/load.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HandoffRejection {
    Authority,
    Stale,
    Selection,
    Capacity,
    Cycle,
    Echelon,
    SharedHeadquarters,
    Temporary,
    Reserve,
    Fallback,
    Conflict,
    Pending,
    Expired,
    Geometry(String),
}
impl fmt::Display for HandoffRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Authority => "Choose commands belonging to your controlled country.",
            Self::Stale => "The reporting line or duties changed. Review the command again.",
            Self::Selection => "Choose active, distinct commands with available battalions and a different destination.",
            Self::Capacity => "This command lacks capacity for the whole selection. Choose a smaller group or another command.",
            Self::Cycle => "A command cannot report to itself or one of its subordinates.",
            Self::Echelon => "Choose a compatible superior. Armies accept Corps, and battalions can report to a Regiment or Corps.",
            Self::SharedHeadquarters => "This command lacks an independent HQ. Keep its host and move eligible battalions individually.",
            Self::Temporary => "Release the battle group loan or wait for the timed assignment to end first.",
            Self::Reserve => "Release the formation reserve through its owner before changing duties.",
            Self::Fallback => "Finish or cancel the fallback before changing responsibility.",
            Self::Conflict => "The command holds a separate operation. Withdraw it through its current owner first.",
            Self::Pending => "A handoff is already pending for this branch. Cancel it or wait for completion.",
            Self::Expired => "The handoff timed out. Existing orders remain in force. Review again when the duty clears.",
            Self::Geometry(reason) => reason,
        })
    }
}

/// Compare command intent across retries. Planner output and progress can
/// legitimately change while the selected units disengage.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AttackIntent {
    pub id: crate::OffensivePlanId,
    pub objectives: Vec<ech_core::MicroHexCoord>,
    pub phase: crate::OffensiveExecutionPhase,
    pub posture: crate::OffensivePosture,
    pub reserve: crate::OffensiveReservePolicy,
    pub exploitation: crate::OffensiveExploitationPolicy,
    pub handling: crate::OffensiveEnemyHandling,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Responsibility {
    pub source: FrontLineOrderId,
    pub participation: u64,
    pub revision: u64,
    pub plan: Option<AttackIntent>,
    pub defence: Option<crate::DefensiveIntent>,
    pub sectors: Vec<(FormationId, FrontLineOrderId)>,
}

/// Stable, serializable proposal. Admission reconstructs it from live authority.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HandoffPreview {
    pub formations: Vec<FormationId>,
    pub action: HandoffAction,
    pub battalions: usize,
    pub duties: HandoffDuties,
    pub waiting: Option<HandoffWait>,
    pub(crate) country: CountryId,
    pub(crate) faction: FactionId,
    pub(crate) membership: u64,
    pub(crate) generation: u64,
    pub(crate) responsibilities: Vec<Responsibility>,
    pub(crate) members: Vec<crate::UnitId>,
    pub(crate) parents: Vec<Option<FormationId>>,
}
impl HandoffPreview {
    /// The reviewed operational superior for this selected root, if explicit.
    pub fn destination_for(&self, formation: FormationId) -> Option<FormationId> {
        let index = self.formations.binary_search(&formation).ok()?;
        match self.action {
            HandoffAction::ReportTo(target)
            | HandoffAction::ReportAndJoin {
                superior: target, ..
            } => Some(target),
            HandoffAction::ReportToArmy { destinations, .. } => destinations.get(index).copied(),
            _ => None,
        }
    }

    pub fn command(&self) -> GameCommand {
        GameCommand::Reorganise {
            issuing_faction: self.faction,
            preview: Box::new(self.clone()),
        }
    }
}

/// Rapid assignment uses ordinary national handoff admission. The flag determines
/// whether the client must show the consequential review before submission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RapidAssignmentPreview {
    pub command: GameCommand,
    pub requires_review: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HandoffStatus {
    Waiting(HandoffWait),
    Completed,
    Rejected(HandoffRejection),
    Cancelled,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HandoffResult {
    Completed(u64),
    Pending(u64, HandoffWait),
    Cancelled(u64),
    Rejected(HandoffRejection),
}

/// Bounded review history includes deferred work until completion or cancellation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HandoffRecord {
    pub id: u64,
    pub preview: HandoffPreview,
    pub status: HandoffStatus,
    pub requested: SimTick,
    pub next_check: SimTick,
    pub deadline: SimTick,
}

/// Half-open periods suppress just the inherited edge. Explicit assignments
/// (including a timed loan) retain their ordinary inclusive expiry semantics.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Independence(pub BTreeMap<FormationId, Vec<(SimTick, Option<SimTick>)>>);
impl Independence {
    pub fn within_budget(&self) -> bool {
        self.0.values().map(Vec::len).sum::<usize>() <= 65_536
    }
    pub fn at(&self, id: FormationId, tick: SimTick) -> bool {
        self.0.get(&id).is_some_and(|periods| {
            let end = periods.partition_point(|(start, _)| *start <= tick);
            periods
                .get(..end)
                .and_then(|prefix| prefix.last())
                .is_some_and(|(_, until)| until.is_none_or(|end| tick < end))
        })
    }
    pub fn set(&mut self, id: FormationId, tick: SimTick, independent: bool) {
        if self.at(id, tick) == independent {
            return;
        }
        let periods = self.0.entry(id).or_default();
        if independent {
            periods.push((tick, None));
        } else if let Some((start, until)) = periods.last_mut() {
            if *start == tick {
                periods.pop();
            } else {
                *until = Some(tick);
            }
            if periods.is_empty() {
                self.0.remove(&id);
            }
        }
    }
}

/// Version-eight extension. Pristine campaigns keep their previous bytes.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Handoffs {
    pub independence: Independence,
    pub revision: u64,
    pub generation: u64,
    pub records: BTreeMap<u64, HandoffRecord>,
}

pub(crate) const MAX_SELECTED: usize = 32;
pub(crate) const MAX_PENDING: usize = 16;
pub(crate) const MAX_HISTORY: usize = 64;
pub(crate) const RETRY: u64 = 4;
pub(crate) const TIMEOUT: u64 = 96;

impl Handoffs {
    pub fn is_pristine(&self) -> bool {
        self.revision == 0
            && self.generation == 0
            && self.records.is_empty()
            && self.independence.0.is_empty()
    }

    pub fn validate_bounds(&self, now: SimTick) -> Result<(), String> {
        if !self.independence.within_budget()
            || self.records.len() > MAX_HISTORY
            || self.generation > self.revision
            || self
                .records
                .values()
                .filter(|r| matches!(r.status, HandoffStatus::Waiting(_)))
                .count()
                > MAX_PENDING
        {
            return Err("invalid handoff history".into());
        }
        for periods in self.independence.0.values() {
            if periods.is_empty()
                || periods
                    .iter()
                    .any(|&(start, end)| start > now || end.is_some_and(|e| e <= start || e > now))
                || periods
                    .windows(2)
                    .any(|p| p[0].1.is_none_or(|e| e > p[1].0))
            {
                return Err("invalid independence interval".into());
            }
        }
        for (&id, r) in &self.records {
            let p = &r.preview;
            if id != r.id
                || id == 0
                || id > self.revision
                || r.requested > now
                || p.generation > self.generation
                || p.members.len() > 65_536
                || p.responsibilities.len() > 65_536
                || p.formations.is_empty()
                || p.formations.len() > MAX_SELECTED
                || p.parents.len() != p.formations.len()
                || p.formations.windows(2).any(|v| v[0] >= v[1])
                || p.members.is_empty()
                || p.members.len() != p.battalions
                || p.members.windows(2).any(|v| v[0] >= v[1])
                || p.responsibilities
                    .windows(2)
                    .any(|v| v[0].source >= v[1].source)
                || r.requested.value().checked_add(TIMEOUT) != Some(r.deadline.value())
                || (matches!(r.status, HandoffStatus::Waiting(_))
                    && (p.waiting.is_none()
                        || r.next_check <= now
                        || r.next_check > r.deadline
                        || r.next_check.value() > now.value().saturating_add(RETRY)
                        || !(r.next_check.value() - r.requested.value()).is_multiple_of(RETRY)))
            {
                return Err("invalid handoff record or retry schedule".into());
            }
        }
        Ok(())
    }
}
