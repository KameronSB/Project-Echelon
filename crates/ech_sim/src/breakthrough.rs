//! Retained local success and shallow operational reserve commitment history.
use std::collections::{BTreeMap, BTreeSet};

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::offensive::{OffensivePlannerCellInput, OffensivePlannerUnitInput};
use crate::{FormationId, OffensivePosture, UnitId};

/// Identity is monotonic within one offensive execution, never a map coordinate.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct OffensiveBreachId(pub(crate) u64);

impl OffensiveBreachId {
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveBreachPhase {
    LocalSuccess,
    Candidate,
    Secured,
    Exploitable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveBreachReason {
    OrdinaryCapture,
    Disconnected,
    InsufficientOrganisation,
    UnsecuredShoulders,
    NoContinuation,
    FailedContact,
    NoReserve,
    Ready,
}

/// Passive observation of the last reserve admission pass. No planner consumes it.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveCommitmentReason {
    #[default]
    NotEvaluated,
    ExploitationDisabled,
    BreachNotSecured,
    PerBreachLimit,
    NoEligibleReserve,
    NoFriendlyApproach,
    Committed,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveCommitmentObservation {
    pub eligible_reserves: usize,
    pub attempted_reserves: usize,
    pub reason: OffensiveCommitmentReason,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveExploitationState {
    Committed,
    Exploiting,
    Halted,
    Released,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveExploitationHaltReason {
    FrontageSafety,
    Paused,
    Cancelled,
    Completed,
    PolicyDisabled,
    SourceUnresolved,
    ManualOverride,
    MembershipRemoved,
    InsufficientOrganisation,
    FailedContact,
    UnsafeShoulders,
    Disconnected,
    ExcessiveOpposition,
    NoLegalApproach,
    DepthLimit,
    ObjectiveReached,
}

/// A real offensive capture pins the depth origin. Later reserve captures never
/// rebase this record. Geometry is a bounded subset of the fixed responsibility.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveBreach {
    pub id: OffensiveBreachId,
    pub unit_id: UnitId,
    pub responsibility: FormationId,
    pub captured: MicroHexCoord,
    pub objective: MicroHexCoord,
    pub phase: OffensiveBreachPhase,
    pub reason: OffensiveBreachReason,
    pub shoulders: u8,
    pub support: u8,
    pub revision: u64,
    pub commitment_observation: OffensiveCommitmentObservation,
    pub(crate) origin: MicroHexCoord,
    pub(crate) combat_success: bool,
    pub(crate) ribbon: BTreeSet<MicroHexCoord>,
    pub(crate) last_inputs: Option<OffensiveBreachInputs>,
    pub(crate) last_widening_inputs: Option<OffensiveExploitationInputs>,
}

impl OffensiveBreach {
    /// Availability consumed by the last security evaluation, not a fresh query.
    #[must_use]
    pub fn observed_reserve_available(&self) -> Option<bool> {
        self.last_inputs
            .as_ref()
            .map(|inputs| inputs.reserve_available)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct OffensiveBreachInputs {
    pub posture: OffensivePosture,
    pub generation: Option<u64>,
    pub cells: Vec<OffensivePlannerCellInput>,
    pub survivors: Vec<(UnitId, bool, bool, bool, bool, Option<MicroHexCoord>)>,
    pub reserve_available: bool,
    pub failed: BTreeSet<MicroHexCoord>,
}

/// A single Battalion's explicit commitment owns only this pinned envelope.
/// `depth` is the greatest achieved distance, so returning rearward cannot reset it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveExploitationCommitment {
    pub breach_id: OffensiveBreachId,
    pub state: OffensiveExploitationState,
    pub halt_reason: Option<OffensiveExploitationHaltReason>,
    pub depth: u64,
    pub maximum_depth: u64,
    pub envelope: BTreeSet<MicroHexCoord>,
    pub(crate) reached_breach: bool,
    /// Consumed contact failure survives Resume; a newly issued intent has a
    /// larger revision and can independently fail again.
    pub(crate) acknowledged_failure_revision: Option<u64>,
    pub(crate) last_inputs: Option<OffensiveExploitationInputs>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct OffensiveExploitationInputs {
    pub posture: OffensivePosture,
    pub generation: Option<u64>,
    pub breach_revision: u64,
    pub movement_rule_revision: u64,
    pub remaining_budget: usize,
    pub unit: Option<OffensivePlannerUnitInput>,
    pub supporters: Vec<(OffensivePlannerUnitInput, crate::OffensiveParticipantStatus)>,
    pub cells: Vec<OffensivePlannerCellInput>,
    pub failed: BTreeSet<MicroHexCoord>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveBreakthroughs {
    pub breaches: Vec<OffensiveBreach>,
    pub commitments: BTreeMap<UnitId, OffensiveExploitationCommitment>,
    pub revision: u64,
    pub(crate) next_id: u64,
}

impl OffensiveBreakthroughs {
    #[must_use]
    pub fn is_committed(&self, unit: UnitId) -> bool {
        self.commitments.get(&unit).is_some_and(|c| {
            matches!(
                c.state,
                OffensiveExploitationState::Committed | OffensiveExploitationState::Exploiting
            )
        })
    }

    #[must_use]
    pub fn is_halted(&self, unit: UnitId) -> bool {
        self.commitments
            .get(&unit)
            .is_some_and(|c| c.state == OffensiveExploitationState::Halted)
    }

    /// Called after lifecycle cleanup has released plan-owned actions. Pause
    /// keeps a resumable pinned commitment; terminal lifecycle releases it.
    pub(crate) fn release_all(&mut self, reason: OffensiveExploitationHaltReason) {
        let mut changed = false;
        for commitment in self.commitments.values_mut() {
            if commitment.state == OffensiveExploitationState::Released {
                continue;
            }
            let state = if matches!(
                reason,
                OffensiveExploitationHaltReason::Paused
                    | OffensiveExploitationHaltReason::SourceUnresolved
            ) {
                OffensiveExploitationState::Halted
            } else {
                OffensiveExploitationState::Released
            };
            if commitment.state != state || commitment.halt_reason != Some(reason) {
                commitment.state = state;
                commitment.halt_reason = Some(reason);
                commitment.last_inputs = None;
                changed = true;
            }
        }
        if changed {
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Explicit Resume is the only automatic failure retry boundary. The
    /// original depth/envelope survive it, including a previously reached cap.
    pub(crate) fn reactivate(&mut self) {
        let mut changed = false;
        for commitment in self.commitments.values_mut() {
            if commitment.state == OffensiveExploitationState::Halted {
                commitment.state = OffensiveExploitationState::Committed;
                commitment.halt_reason = None;
                commitment.last_inputs = None;
                changed = true;
            }
        }
        if changed {
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Exact bounded dependency region, including neighbours used by contact
    /// friction and organised local support. No full-map candidate scan.
    pub(crate) fn watched_cells(&self) -> BTreeSet<MicroHexCoord> {
        self.breaches
            .iter()
            .flat_map(|b| b.ribbon.iter().copied())
            .chain(
                self.commitments
                    .values()
                    .filter(|c| c.state != OffensiveExploitationState::Released)
                    .flat_map(|c| c.envelope.iter().copied()),
            )
            .flat_map(|c| std::iter::once(c).chain(c.checked_neighbours().into_iter().flatten()))
            .collect()
    }
}
