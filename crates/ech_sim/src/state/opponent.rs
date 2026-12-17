//! The host owns one explicitly selected Free Play opponent. National intent
//! stops at the normal command boundary. Corps still execute every operation.
use super::*;
use crate::{
    CountryId, OffensiveExecutionAction as Execution, OffensiveExecutionPhase as Phase,
    OffensivePlanCommandResult as PlanResult, OffensivePlanId, OperationalProgress,
    ProgressReason as Reason, ReserveFormationResult, state::intelligence::labels,
};
use serde::{Deserialize, Serialize};

mod doctrine;
mod observation;
mod operations;
mod organisation;
mod roles;
#[cfg(test)]
mod tests;
mod validation;

pub use doctrine::{DoctrineAssessment, DoctrineReason, ForcePosture, assess_doctrine};

// Retain the original national policy for existing V11 saves. The V2
// controller uses the same fields and appends decision labels only.
const VERSION: u16 = 2;
const ADAPTIVE_VERSION: u16 = 3;
pub(super) const DOCTRINE_VERSION: u16 = 4;
const TRACE_LIMIT: usize = 24;
const REVIEW: u64 = 8;
const RETRY: u64 = 32;
const MAX_ATTEMPTS: usize = 3;
const MAX_ROOTS: usize = 5;

type PauseStamp = (u64, Vec<(FormationId, OffensivePlanId, u64)>);

labels!(OpponentPhase {
    Organise => "Organise", Assign => "Assign", Reserve => "Reserve", Defend => "Defend",
    Select => "Assess", Prepare => "Prepare", Allocate => "Allocate", Execute => "Ready",
    Monitor => "Monitor", Recover => "Recover", Contain => "Contain", Hold => "Hold"
});

labels!(OpponentAction {
    Organise => "Form Army", Assign => "Assign formation", Reserve => "Hold reserve",
    Defend => "Deploy defence", Author => "Set objective", Revise => "Revise objective",
    Posture => "Set posture", Allocate => "Set reserve share", Launch => "Launch offensive",
    Reinforce => "Commit reserve", Suspend => "Pause for recovery", Resume => "Resume offensive",
    Assess => "Review front", Rest => "Regroup", Contain => "Defend sector",
    LeadFirst => "Posture · first Corps leads",
    LeadSecond => "Posture · second Corps leads",
    Secure => "Defend lost ground",
    AssignContainment => "Assign independent containment",
    RecoverApproach => "Reconsider local approach"
});

labels!(OpponentCorpsRole {
    Defend => "Defend", Prepare => "Prepare", Attack => "Attack",
    Lead => "Lead", Hold => "Hold", Recover => "Recover", Blocked => "Blocked"
});

labels!(OpponentAdmission {
    Accepted => "Accepted", Rejected => "Rejected", Observed => "Observation"
});

/// One retained transition. The reason is the observation *before* the action.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OpponentDecision {
    pub tick: u64,
    pub phase: OpponentPhase,
    pub action: OpponentAction,
    pub admission: OpponentAdmission,
    pub reason: Option<Reason>,
    pub threatened: bool,
    pub objective: Vec<MicroHexCoord>,
}

/// Versioned national policy and all outstanding work. There is no queue of
/// speculative commands. Each due review can submit at most one current intent.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Opponent {
    pub version: u16,
    pub country: CountryId,
    pub faction: FactionId,
    pub phase: OpponentPhase,
    pub army: Option<FormationId>,
    pub corps: Vec<FormationId>,
    pub reserve: Option<FormationId>,
    pub source: Option<FrontLineOrderId>,
    pub plan: Option<OffensivePlanId>,
    pub objective: Vec<MicroHexCoord>,
    pub assessment: Option<Reason>,
    pub threatened: bool,
    pub history: Vec<OpponentDecision>,
    pub last_command: Option<OpponentDecision>,
    pub last_review: u64,
    pub next_review: u64,
    pub reviews: u64,
    pub submissions: u64,
    pub rejections: u64,
    attempts: usize,
    recover_until: u64,
    suspended: Option<PauseStamp>,
    quiet_since: u64,
    progress: Option<(usize, Option<u64>, Option<u64>)>,
    reinforced: bool,
}

impl GameState {
    /// Explicit host choice at setup. A legacy or already running scenario
    /// cannot acquire a controller by loading it or changing the local view.
    pub fn enable_free_play_opponent(&mut self, human: FactionId) -> Result<(), String> {
        self.enable_free_play_opponent_version(human, VERSION)
    }

    /// Explicitly grant the V3 national policy for a fresh Free Play session.
    pub fn enable_free_play_opponent_v3(&mut self, human: FactionId) -> Result<(), String> {
        self.enable_free_play_opponent_version(human, ADAPTIVE_VERSION)
    }

    /// Explicitly grant the V3.1 national policy with its starting doctrine.
    pub fn enable_free_play_opponent_v31(
        &mut self,
        human: FactionId,
        posture: ForcePosture,
    ) -> Result<(), String> {
        self.enable_free_play_opponent_version(human, DOCTRINE_VERSION)?;
        self.force_policy.national = Some(posture);
        Ok(())
    }

    fn enable_free_play_opponent_version(
        &mut self,
        human: FactionId,
        version: u16,
    ) -> Result<(), String> {
        let faction = human.opposite();
        let country = self
            .unique_country_for_faction(faction)
            .ok_or("Ambiguous opponent")?;
        if self.clock.elapsed().value() != 0
            || self.opponent.is_some()
            || self.production.len() != 2
            || !self.production.contains_key(&country)
            || self.unique_country_for_faction(human).is_none()
            || self.intelligence.present()
            || self.force_policy.present()
            || self.front_line_orders().next().is_some()
            || self.pending_handoffs().next().is_some()
            || self.playable_encounter().is_some()
            || self
                .units()
                .any(|u| u.faction() == faction && self.order(u.id()).is_some())
        {
            return Err("Opponent setup requires fresh Northern Italy Free Play".into());
        }
        self.opponent = Some(Opponent {
            version,
            country,
            faction,
            phase: OpponentPhase::Organise,
            army: None,
            corps: Vec::new(),
            reserve: None,
            source: None,
            plan: None,
            objective: Vec::new(),
            assessment: None,
            threatened: false,
            history: Vec::new(),
            last_command: None,
            last_review: 0,
            next_review: 1,
            reviews: 0,
            submissions: 0,
            rejections: 0,
            attempts: 0,
            recover_until: 0,
            suspended: None,
            quiet_since: 0,
            progress: None,
            reinforced: false,
        });
        Ok(())
    }

    #[must_use]
    pub fn opponent(&self) -> Option<&Opponent> {
        self.opponent.as_ref()
    }

    /// The configured national doctrine, including before an Army exists.
    #[must_use]
    pub fn opponent_force_posture(&self) -> Option<ForcePosture> {
        self.force_policy.national
    }

    /// Retire the sole scheduled country controller. The host checks local
    /// pause and confirmation before requesting this transfer. Existing
    /// orders, including an operation paused for recovery, remain in force.
    pub fn take_over_opponent(
        &mut self,
        actor: CountryId,
        target: FactionId,
    ) -> Result<(), String> {
        let Some(ai) = self.opponent() else {
            return Err("No opponent controller is active".into());
        };
        if ai.faction != target
            || self.unique_country_for_faction(target) != Some(ai.country)
            || self.unique_country_for_faction(target.opposite()) != Some(actor)
            || ai.country == actor
        {
            return Err("Only the current player can take over the opposing country".into());
        }
        self.opponent = None;
        self.force_policy.national = None;
        Ok(())
    }

    pub(super) fn process_opponent(&mut self, changed: &mut Vec<UnitId>) {
        let now = self.clock.elapsed().value();
        // A changed committed generation on this Army's own line can shorten
        // containment backoff. Poll only the source ID at normal review slots.
        // A missing/pending generation cannot wake an attack.
        if let Some(p) = self.opponent.as_ref()
            && p.version < DOCTRINE_VERSION
            && p.phase == OpponentPhase::Contain
            && now < p.next_review
            && now.saturating_sub(p.last_review).is_multiple_of(REVIEW)
            && let Some(front) = p.source.and_then(|id| self.committed_frontage_topology(id))
            && p.progress.and_then(|(_, _, generation)| generation) != Some(front.generation)
            && let Some(opponent) = self.opponent.as_mut()
        {
            opponent.next_review = now;
        }
        // Keep the live grant installed during transactional command clones.
        let Some(mut policy) = self
            .opponent
            .as_ref()
            .filter(|p| p.next_review <= now)
            .cloned()
        else {
            return;
        };
        policy.reviews += 1;
        policy.last_review = now;
        policy.next_review = now.saturating_add(1);
        let before = policy.submissions;
        let action = policy.review(self, now);
        let admitted = policy.submissions != before && action.is_some();
        if admitted && let Some(army) = policy.army {
            changed.extend(self.effective_operational_manoeuvre_battalion_ids(army));
            changed.extend(
                std::iter::once(&army)
                    .chain(&policy.corps)
                    .filter_map(|&id| self.oob().formation(id)?.hq_unit()),
            );
            changed.sort_unstable();
            changed.dedup();
        }
        policy.record(now, action, before);
        self.opponent = Some(policy);
    }
}

impl Opponent {
    fn review(&mut self, game: &mut GameState, now: u64) -> Option<OpponentAction> {
        use OpponentPhase::*;
        if game.unique_country_for_faction(self.faction) != Some(self.country)
            || self.army.is_some_and(|army| {
                game.command_formation_country(army) != Some(self.country)
                    || game.branch_handoff_pending(army)
            })
        {
            self.assessment = Some(Reason::Protected);
            self.next_review = now.saturating_add(RETRY);
            return Some(OpponentAction::Contain);
        }
        if let Some(source) = self.source {
            self.threatened = observation::threatened(game, self.faction, source);
        }
        if self.version == DOCTRINE_VERSION
            && let Some(result) = self.critical_relief(game, now)
        {
            return result;
        }
        match self.phase {
            Organise | Assign | Reserve | Defend => self.organise(game, now),
            Select | Prepare | Allocate | Execute => self.prepare(game, now),
            Monitor | Recover | Contain => self.monitor(game, now),
            Hold => {
                self.next_review = now.saturating_add(96);
                Some(OpponentAction::Contain)
            }
        }
    }

    fn submit(
        &mut self,
        game: &mut GameState,
        action: OpponentAction,
        command: GameCommand,
    ) -> Option<CommandResult> {
        self.submissions += 1;
        // Retain the attempted action even if admission returns an error.
        self.last_command = Some(self.decision(
            game.clock.elapsed().value(),
            action,
            OpponentAdmission::Rejected,
        ));
        game.apply_opponent_command(self.country, &command).ok()
    }

    fn decision(
        &self,
        tick: u64,
        action: OpponentAction,
        admission: OpponentAdmission,
    ) -> OpponentDecision {
        OpponentDecision {
            tick,
            phase: self.phase,
            action,
            admission,
            reason: self.assessment,
            threatened: self.threatened,
            objective: self.objective.clone(),
        }
    }

    fn record(&mut self, now: u64, action: Option<OpponentAction>, before: u64) {
        let issued = self.submissions != before;
        let (action, admission) = if let Some(action) = action {
            if issued {
                self.attempts = 0;
                (action, OpponentAdmission::Accepted)
            } else {
                (action, OpponentAdmission::Observed)
            }
        } else {
            self.attempts += 1;
            self.next_review = now.saturating_add(RETRY);
            // Bounded survey retries require no command. V2 stops after
            // an actual rejection, even if changed terrain reorders choices.
            let refused_adaptation = issued
                && self.last_command.as_ref().is_some_and(|d| {
                    matches!(
                        d.action,
                        OpponentAction::AssignContainment | OpponentAction::RecoverApproach
                    ) || (self.version == DOCTRINE_VERSION && d.action == OpponentAction::Reinforce)
                });
            if refused_adaptation {
                self.attempts = 0;
            } else if self.attempts >= MAX_ATTEMPTS
                || (issued && (self.version >= VERSION || self.phase != OpponentPhase::Select))
            {
                self.phase = OpponentPhase::Hold;
            }
            if issued {
                self.rejections += 1;
                (
                    self.last_command
                        .as_ref()
                        .map_or(OpponentAction::Assess, |d| d.action),
                    OpponentAdmission::Rejected,
                )
            } else {
                (OpponentAction::Contain, OpponentAdmission::Observed)
            }
        };
        let entry = self.decision(now, action, admission);
        if issued {
            self.last_command = Some(entry.clone());
        }
        if !issued
            && self.history.last().is_some_and(|last| {
                last.phase == entry.phase
                    && last.action == action
                    && last.reason == entry.reason
                    && last.threatened == entry.threatened
                    && last.admission == admission
            })
        {
            return;
        }
        if self.history.len() == TRACE_LIMIT {
            self.history.remove(0);
        }
        self.history.push(entry);
    }
}
