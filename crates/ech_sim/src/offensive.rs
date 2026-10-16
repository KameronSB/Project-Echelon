//! Authored offensive objectives and stable execution records.
use std::collections::{BTreeMap, BTreeSet};

use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};

use crate::{
    EffectiveFrontLineResult, EffectiveFrontLineUnresolvedReason, FactionId, FormationId,
    FrontLineOrderId, FrontLineRejection, FrontLineSectorPartition, FrontLineSectorPartitionPolicy,
    FrontLineSubordinateStrength, GameState, partition_front_line_frontage,
};

/// Stable identity, independent of owner membership and presentation lifetime.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct OffensivePlanId(u64);

impl OffensivePlanId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for OffensivePlanId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Fixed map-space authored intent. Each adjacent centre is exactly one future
/// objective cell, in stroke order. No projection or route interpretation applies.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensivePlan {
    /// Optional explicit local participant/anchor snapshot for a bounded
    /// operational response. None uses ordinary authored frontage allocation.
    #[serde(default)]
    pub participant_scope: Option<BTreeMap<crate::UnitId, MicroHexCoord>>,
    pub id: OffensivePlanId,
    pub owner: FormationId,
    pub faction: FactionId,
    pub source: FrontLineOrderId,
    /// Explicit primary lineage; a derived containment component cannot inherit it.
    #[serde(default)]
    pub source_component: Option<crate::FrontComponentId>,
    pub objective_cells: Vec<MicroHexCoord>,
    #[serde(default)]
    pub enemy_handling: OffensiveEnemyHandling,
    pub revision: u64,
    pub execution: OffensiveExecution,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveExecutionPhase {
    #[default]
    Planned,
    Active,
    Paused,
    Completed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveExecutionAction {
    Execute,
    Pause,
    Resume,
    Cancel,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveParticipantStatus {
    Waiting,
    Advancing,
    ManualOverride,
    Stalled,
    Failed,
    Removed,
    Satisfied,
}

/// Snapshot allocation and fixed lane survive pauses and source migration.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveParticipant {
    pub unit_id: crate::UnitId,
    /// Effective operational responsibility captured at Execute, never administrative ancestry.
    pub responsibility: FormationId,
    pub source_anchor: MicroHexCoord,
    pub objectives: Vec<MicroHexCoord>,
    pub lane: BTreeSet<MicroHexCoord>,
    pub status: OffensiveParticipantStatus,
    pub decision: OffensiveLocalDecision,
}

/// Local enemy handling never changes the authored objective or combat values.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveEnemyHandling {
    ObjectivePriority,
    #[default]
    Balanced,
    ReductionPriority,
}

/// Versioned bounded locality; geometric separation has no logistical meaning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EnemyHandlingRules {
    pub version: u16,
    pub discovery_radius: u32,
    pub maximum_group_cells: usize,
    pub maximum_tasks: usize,
    pub maximum_rejoin_radius: u32,
    pub objective_diversion_divisor: usize,
    pub balanced_maximum_participants: usize,
    pub negligible_reduction_ratio_percent: u16,
    pub balanced_reduction_ratio_percent: u16,
}

impl Default for EnemyHandlingRules {
    fn default() -> Self {
        Self {
            version: 1,
            discovery_radius: 2,
            maximum_group_cells: 7,
            maximum_tasks: 2,
            maximum_rejoin_radius: 2,
            objective_diversion_divisor: 3,
            balanced_maximum_participants: 2,
            negligible_reduction_ratio_percent: 400,
            balanced_reduction_ratio_percent: 175,
        }
    }
}

/// Monotonic identity scoped by the owning OffensivePlanId.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct OffensiveLocalTaskId(pub u64);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveLocalTaskKind {
    Contain,
    Reduce,
}

/// Temporary subordinate work; the main participant objective and lane stay intact.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveLocalTask {
    pub id: OffensiveLocalTaskId,
    pub kind: OffensiveLocalTaskKind,
    pub component: Option<crate::FrontComponentId>,
    pub cells: BTreeSet<MicroHexCoord>,
    pub participants: BTreeSet<crate::UnitId>,
    pub required_containment_power: u32,
    pub assigned_containment_power: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveLocalTasks {
    /// Last ended task per participant, retained for native lifecycle diagnosis.
    #[serde(default)]
    pub last_completed: BTreeMap<crate::UnitId, OffensiveLocalTaskId>,
    pub active: BTreeMap<OffensiveLocalTaskId, OffensiveLocalTask>,
    pub revision: u64,
    pub(crate) next_id: Option<u64>,
    /// Friendly local bridges back to immutable main-objective lanes.
    pub(crate) rejoin_cells: BTreeMap<crate::UnitId, BTreeSet<MicroHexCoord>>,
}

impl Default for OffensiveLocalTasks {
    fn default() -> Self {
        Self {
            last_completed: BTreeMap::new(),
            active: BTreeMap::new(),
            revision: 0,
            next_id: Some(1),
            rejoin_cells: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OffensiveEnemyHandlingSummary {
    pub containment_tasks: usize,
    pub reduction_tasks: usize,
    pub task_participants: usize,
    pub main_participants: usize,
}

/// Selection policy only; never a modifier to actual combat resolution.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensivePosture {
    Cautious,
    #[default]
    Balanced,
    Aggressive,
}

/// Versioned, code-owned tuning, like the existing combat/deployment policies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OffensivePlannerRules {
    pub version: u16,
    pub required_ratio_percent: u16,
    pub minimum_organisation_percent: u16,
    pub commitment_percent: u16,
    pub maximum_local_attackers: usize,
    pub maximum_exposure: OffensiveExposure,
}

impl OffensivePosture {
    pub const fn rules(self) -> OffensivePlannerRules {
        use OffensiveExposure::{DangerouslyExposed, Exposed, Supported};
        let (ratio, organisation, commitment, attackers, exposure) = match self {
            Self::Cautious => (175, 60, 50, 3, Supported),
            Self::Balanced => (120, 40, 75, 4, Exposed),
            Self::Aggressive => (85, 25, 100, 6, DangerouslyExposed),
        };
        OffensivePlannerRules {
            version: 2,
            required_ratio_percent: ratio,
            minimum_organisation_percent: organisation,
            commitment_percent: commitment,
            maximum_local_attackers: attackers,
            maximum_exposure: exposure,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveLocalRole {
    #[default]
    Hold,
    Attack,
    Support,
    Reserve,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum OffensiveExposure {
    #[default]
    Supported,
    Exposed,
    DangerouslyExposed,
    Disconnected,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveDecisionReason {
    #[default]
    AwaitingRevision,
    Favourable,
    FrontageHold,
    InsufficientEstimatedStrength,
    InsufficientOrganisation,
    NoLegalTarget,
    NoLegalApproach,
    ManualOverride,
    AlreadyEngaged,
    ExposedAdvance,
    OutsideLocalResponsibility,
    SourceUnresolved,
    FailedContact,
    ObjectiveSatisfied,
    Removed,
    OperationalReserve,
    FrontageSafety,
    RejoiningObjective,
}

/// Narrow intelligence replacement boundary. Today the sandbox observes all
/// occupants; future intelligence supplies this value without changing selection.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct EnemyStrengthEstimate {
    pub defence_power: u32,
    pub known_defenders: usize,
}

/// Existing Strength-scaled attack value and active-axis bonus. Organisation
/// gates admission separately; this is not a forecast or a new combat formula.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct FriendlyAttackEstimate {
    pub attack_power: u32,
    pub active_attackers: usize,
    pub active_axes: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveLocalDecision {
    pub role: OffensiveLocalRole,
    pub reason: OffensiveDecisionReason,
    pub target: Option<MicroHexCoord>,
    pub friendly: FriendlyAttackEstimate,
    pub enemy: EnemyStrengthEstimate,
    pub required_ratio_percent: u16,
    pub exposure: OffensiveExposure,
}

/// Retry memory is authoritative. No frame counters or global combat revision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct OffensivePlannerInputs {
    #[serde(default)]
    pub formation_reserves: Vec<(FormationId, u64)>,
    pub coverage: Option<crate::FrontageCoverageObservation>,
    #[serde(default)]
    pub enemy_handling: OffensiveEnemyHandling,
    #[serde(default)]
    pub local_task_revision: u64,
    #[serde(default)]
    pub rejoin_cells: BTreeMap<crate::UnitId, BTreeSet<MicroHexCoord>>,
    pub posture: OffensivePosture,
    pub reserve_policy: crate::OffensiveReservePolicy,
    pub exploitation_policy: crate::OffensiveExploitationPolicy,
    pub breakthrough_revision: u64,
    pub source_generation: Option<u64>,
    pub excluded_frontage_cells: BTreeSet<MicroHexCoord>,
    pub movement_rule_revision: u64,
    pub units: Vec<OffensivePlannerUnitInput>,
    pub cells: Vec<OffensivePlannerCellInput>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct OffensivePlannerUnitInput {
    pub id: crate::UnitId,
    pub position: Option<MicroHexCoord>,
    pub movement_profile: Option<crate::MovementProfile>,
    /// Exact integer contribution used by combat, not raw continuously changing Strength.
    pub attack_power: u32,
    pub ready: bool,
    pub organised: bool,
    pub member: bool,
    pub engagement: Option<crate::CombatId>,
    pub movement: Option<(u64, crate::OrderStatus)>,
    pub intent: Option<(u64, crate::DestinationIntentStatus)>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct OffensivePlannerCellInput {
    pub cell: MicroHexCoord,
    pub tile: Option<ech_core::MicroHexTile>,
    pub control: Option<crate::TerritorialControl>,
    pub occupants: Vec<crate::UnitId>,
    pub organised_friends: usize,
    pub enemy: EnemyStrengthEstimate,
    pub combat: Option<OffensivePlannerCombatInput>,
}

/// Admission and estimate dependencies exclude combat scheduling/pulse counters.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct OffensivePlannerCombatInput {
    pub id: crate::CombatId,
    pub participants: Vec<(
        crate::UnitId,
        crate::ParticipantState,
        Option<crate::HexDirection>,
    )>,
    pub active_attack_power: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct OffensiveExecution {
    #[serde(default)]
    pub reorganisation: crate::OffensiveReorganisation,
    /// Duties belong to this offensive controller, never a competing defence.
    #[serde(default)]
    pub safety: crate::cohesion::OffensiveFrontageSafety,
    pub phase: OffensiveExecutionPhase,
    pub suspended: Option<OffensivePlanBlockReason>,
    pub participants: Vec<OffensiveParticipant>,
    pub posture: OffensivePosture,
    pub reserve_policy: crate::OffensiveReservePolicy,
    pub exploitation_policy: crate::OffensiveExploitationPolicy,
    pub reserves: crate::OffensiveReserves,
    pub breakthroughs: crate::OffensiveBreakthroughs,
    #[serde(default)]
    pub local_tasks: OffensiveLocalTasks,
    pub planner_revision: u64,
    /// Failed local contacts cannot be recycled through previously holding units.
    /// Only explicit reactivation clears this plan-owned safety latch.
    pub failed_contacts: BTreeSet<MicroHexCoord>,
    pub(crate) last_inputs: Option<OffensivePlannerInputs>,
}

/// Authoritative storage and allocator; the source index is maintained atomically.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct OffensivePlans {
    pub(crate) records: BTreeMap<OffensivePlanId, OffensivePlan>,
    pub(crate) by_source: BTreeMap<FrontLineOrderId, OffensivePlanId>,
    next_id: Option<u64>,
    pub(crate) revision: u64,
    pub(crate) active: BTreeSet<OffensivePlanId>,
    pub(crate) controllers: BTreeMap<crate::UnitId, OffensivePlanId>,
    pub(crate) pending: BTreeSet<crate::UnitId>,
    pub(crate) pending_lifecycle: BTreeSet<OffensivePlanId>,
}

impl Default for OffensivePlans {
    fn default() -> Self {
        Self {
            records: BTreeMap::new(),
            by_source: BTreeMap::new(),
            next_id: Some(1),
            revision: 0,
            active: BTreeSet::new(),
            controllers: BTreeMap::new(),
            pending: BTreeSet::new(),
            pending_lifecycle: BTreeSet::new(),
        }
    }
}

impl OffensivePlans {
    pub(crate) fn validate_saved_storage(&self) -> Result<(), String> {
        for (&id, plan) in &self.records {
            if id != plan.id
                || id.value() == 0
                || self.next_id.is_some_and(|next| next <= id.value())
            {
                return Err("offensive plan identity/allocator mismatch".into());
            }
        }
        for (&source, &id) in &self.by_source {
            if self.records.get(&id).is_none_or(|p| p.source != source) {
                return Err("offensive source association mismatch".into());
            }
        }
        for (&unit, &id) in &self.controllers {
            if self.records.get(&id).is_none_or(|p| {
                !p.execution
                    .participants
                    .iter()
                    .any(|participant| participant.unit_id == unit)
            }) {
                return Err("offensive controller participant reference mismatch".into());
            }
        }
        if self
            .active
            .iter()
            .chain(&self.pending_lifecycle)
            .any(|id| !self.records.contains_key(id))
        {
            return Err("offensive pending/active work references absent plan".into());
        }
        Ok(())
    }

    pub(crate) fn remove_source(&mut self, source: FrontLineOrderId) {
        if let Some(id) = self.by_source.remove(&source) {
            self.records.remove(&id);
            self.revision = self.revision.saturating_add(1);
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensivePlanRejection {
    UnknownPlan,
    UnknownSource,
    WrongFaction,
    OwnerUnavailable(FrontLineRejection),
    SourceOwnershipChanged,
    PlanAlreadyExists,
    ExecutionMustBeCancelled,
    PointObjectiveOwnsPlan,
    InvalidExecutionTransition,
    SourceBlocked,
    NoParticipants,
    IdentityExhausted,
    TooShort,
    OutOfMap(MicroHexCoord),
    RepeatedCell(MicroHexCoord),
    Disconnected {
        from: MicroHexCoord,
        to: MicroHexCoord,
    },
}

impl std::fmt::Display for OffensivePlanRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PointObjectiveOwnsPlan => {
                write!(f, "Edit or clear the linked frontline objective first.")
            }
            Self::ExecutionMustBeCancelled => {
                write!(f, "Cancel execution before editing the objective.")
            }
            Self::InvalidExecutionTransition => write!(
                f,
                "That execution action is unavailable in the current phase."
            ),
            Self::SourceBlocked => {
                write!(f, "Execution requires a resolved source and capable owner.")
            }
            Self::NoParticipants => {
                write!(f, "No eligible Battalions have source-front assignments.")
            }
            Self::UnknownPlan => write!(f, "The offensive objective no longer exists."),
            Self::UnknownSource => write!(f, "Select an existing source frontline."),
            Self::WrongFaction => write!(f, "The command faction does not own this objective."),
            Self::OwnerUnavailable(reason) => {
                write!(f, "Command formation unavailable: {reason:?}.")
            }
            Self::SourceOwnershipChanged => {
                write!(f, "The source no longer belongs to the original owner.")
            }
            Self::PlanAlreadyExists => {
                write!(f, "This frontline already has an offensive objective.")
            }
            Self::IdentityExhausted => write!(f, "No offensive plan identities remain."),
            Self::TooShort => write!(f, "Draw at least two adjacent objective cells."),
            Self::OutOfMap(c) => write!(
                f,
                "Objective cell ({}, {}) is outside the map.",
                c.q(),
                c.r()
            ),
            Self::RepeatedCell(c) => write!(
                f,
                "The objective crosses or repeats cell ({}, {}).",
                c.q(),
                c.r()
            ),
            Self::Disconnected { .. } => {
                write!(f, "Objective cells must form one connected ordered stroke.")
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensivePlanCommandResult {
    Created(OffensivePlanId),
    Edited(OffensivePlanId),
    Deleted(OffensivePlanId),
    ExecutionChanged(OffensivePlanId),
    PostureChanged(OffensivePlanId),
    PolicyChanged(OffensivePlanId),
    Rejected(OffensivePlanRejection),
}

/// Read-only status derived exclusively from current simulation authority.
/// Ready means valid authored intent, never tactical feasibility or execution.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensivePlanStatus {
    Ready,
    Blocked(OffensivePlanBlockReason),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensivePlanBlockReason {
    OwnerUnavailable(FrontLineRejection),
    SourceMissing,
    SourceOwnershipChanged,
    SourcePendingProjection,
    SourceUnresolved(EffectiveFrontLineUnresolvedReason),
}

/// Disposable view of authority. Direction endpoints are explanatory connectors,
/// not movement paths. Partitions never create subordinate authored plans.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OffensivePlanPreview {
    pub status: OffensivePlanStatus,
    pub source_cells: Vec<MicroHexCoord>,
    pub direction: Option<(MicroHexCoord, MicroHexCoord)>,
    pub objective_partition: Option<FrontLineSectorPartition>,
}

/// Validates an adjacent centre chain in O(n log n), without map scanning or
/// pathfinding. Unit edges of the triangular centre lattice cannot cross except
/// at a shared vertex, so rejecting repeated vertices also rejects crossings.
pub fn validate_offensive_objective(
    map: &MicroHexMap,
    cells: &[MicroHexCoord],
) -> Result<(), OffensivePlanRejection> {
    if cells.len() < 2 {
        return Err(OffensivePlanRejection::TooShort);
    }
    let mut seen = BTreeSet::new();
    for (index, &cell) in cells.iter().enumerate() {
        if map.get(cell).is_none() {
            return Err(OffensivePlanRejection::OutOfMap(cell));
        }
        if !seen.insert(cell) {
            return Err(OffensivePlanRejection::RepeatedCell(cell));
        }
        if let Some(&previous) = index.checked_sub(1).and_then(|i| cells.get(i))
            && previous.distance_to(cell) != 1
        {
            return Err(OffensivePlanRejection::Disconnected {
                from: previous,
                to: cell,
            });
        }
    }
    Ok(())
}

impl GameState {
    pub fn offensive_plans(&self) -> impl ExactSizeIterator<Item = &OffensivePlan> {
        self.offensive.records.values()
    }
    pub fn offensive_plan(&self, id: OffensivePlanId) -> Option<&OffensivePlan> {
        self.offensive.records.get(&id)
    }
    pub fn offensive_plan_for_source(&self, source: FrontLineOrderId) -> Option<&OffensivePlan> {
        self.offensive
            .by_source
            .get(&source)
            .and_then(|id| self.offensive_plan(*id))
    }
    pub const fn offensive_plan_revision(&self) -> u64 {
        self.offensive.revision
    }

    pub fn offensive_source_eligibility(
        &self,
        source: FrontLineOrderId,
        faction: FactionId,
    ) -> Result<FormationId, OffensivePlanRejection> {
        let line = self
            .front_line_order(source)
            .ok_or(OffensivePlanRejection::UnknownSource)?;
        if line.owning_faction() != faction {
            return Err(OffensivePlanRejection::WrongFaction);
        }
        crate::frontline::validate_owner(self, line.commanding_formation(), faction)
            .map_err(OffensivePlanRejection::OwnerUnavailable)?;
        Ok(line.commanding_formation())
    }

    pub(crate) fn create_offensive_plan(
        &mut self,
        faction: FactionId,
        source: FrontLineOrderId,
        cells: &[MicroHexCoord],
    ) -> OffensivePlanCommandResult {
        self.create_offensive_plan_validated(faction, source, cells, false)
    }

    pub(crate) fn create_point_offensive_plan(
        &mut self,
        faction: FactionId,
        source: FrontLineOrderId,
        target: MicroHexCoord,
    ) -> OffensivePlanCommandResult {
        self.create_offensive_plan_validated(faction, source, &[target], true)
    }

    fn create_offensive_plan_validated(
        &mut self,
        faction: FactionId,
        source: FrontLineOrderId,
        cells: &[MicroHexCoord],
        point: bool,
    ) -> OffensivePlanCommandResult {
        let result = (|| {
            let owner = self.offensive_source_eligibility(source, faction)?;
            if self.offensive.by_source.contains_key(&source) {
                return Err(OffensivePlanRejection::PlanAlreadyExists);
            }
            if point {
                let Some(target) = cells.first().copied() else {
                    return Err(OffensivePlanRejection::TooShort);
                };
                if cells.len() != 1
                    || !self
                        .map()
                        .get(target)
                        .is_some_and(|tile| tile.is_traversable())
                {
                    return Err(OffensivePlanRejection::OutOfMap(target));
                }
            } else {
                validate_offensive_objective(self.map(), cells)?;
            }
            let value = self
                .offensive
                .next_id
                .ok_or(OffensivePlanRejection::IdentityExhausted)?;
            let id = OffensivePlanId::new(value);
            self.offensive.records.insert(
                id,
                OffensivePlan {
                    participant_scope: None,
                    id,
                    owner,
                    faction,
                    source,
                    source_component: self
                        .committed_frontage_topology(source)
                        .and_then(|t| t.primary),
                    objective_cells: cells.to_vec(),
                    enemy_handling: OffensiveEnemyHandling::default(),
                    revision: 1,
                    execution: OffensiveExecution::default(),
                },
            );
            self.offensive.by_source.insert(source, id);
            self.wake_defensive_source(source);
            self.offensive.next_id = value.checked_add(1);
            self.offensive.revision = self.offensive.revision.saturating_add(1);
            Ok(id)
        })();
        match result {
            Ok(id) => OffensivePlanCommandResult::Created(id),
            Err(e) => OffensivePlanCommandResult::Rejected(e),
        }
    }

    pub(crate) fn edit_offensive_plan(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        cells: &[MicroHexCoord],
    ) -> OffensivePlanCommandResult {
        let result = (|| {
            let plan = self
                .offensive_plan(id)
                .ok_or(OffensivePlanRejection::UnknownPlan)?;
            if plan.faction != faction {
                return Err(OffensivePlanRejection::WrongFaction);
            }
            if matches!(
                plan.execution.phase,
                OffensiveExecutionPhase::Active | OffensiveExecutionPhase::Paused
            ) {
                return Err(OffensivePlanRejection::ExecutionMustBeCancelled);
            }
            let owner = self.offensive_source_eligibility(plan.source, faction)?;
            if owner != plan.owner {
                return Err(OffensivePlanRejection::SourceOwnershipChanged);
            }
            validate_offensive_objective(self.map(), cells)?;
            if let Some(plan) = self.offensive.records.get_mut(&id)
                && plan.objective_cells != cells
            {
                plan.objective_cells = cells.to_vec();
                plan.participant_scope = None; // An accepted player edit takes ownership.
                plan.execution = OffensiveExecution {
                    posture: plan.execution.posture,
                    ..OffensiveExecution::default()
                };
                plan.revision = plan.revision.saturating_add(1);
                self.offensive.revision = self.offensive.revision.saturating_add(1);
            }
            Ok(id)
        })();
        match result {
            Ok(id) => {
                if let Some(source) = self.offensive_plan(id).map(|p| p.source) {
                    self.wake_defensive_source(source);
                }
                OffensivePlanCommandResult::Edited(id)
            }
            Err(e) => OffensivePlanCommandResult::Rejected(e),
        }
    }

    pub(crate) fn delete_offensive_plan(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
    ) -> OffensivePlanCommandResult {
        let Some(plan) = self.offensive_plan(id) else {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::UnknownPlan);
        };
        if plan.faction != faction {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::WrongFaction);
        }
        let source = plan.source;
        self.release_offensive_execution(id);
        self.remove_offensive_timers(id);
        if self.offensive.by_source.get(&source) == Some(&id) {
            self.offensive.remove_source(source);
        } else {
            self.offensive.records.remove(&id);
            self.offensive.revision = self.offensive.revision.saturating_add(1);
        }
        self.wake_defensive_source(source);
        OffensivePlanCommandResult::Deleted(id)
    }

    /// Deletion also retires future wakeups; other plans retain their timers.
    pub(crate) fn remove_offensive_timers(&mut self, id: OffensivePlanId) {
        self.command.offensive_due.retain(|_, plans| {
            plans.remove(&id);
            !plans.is_empty()
        });
    }

    pub fn offensive_plan_status(&self, id: OffensivePlanId) -> Option<OffensivePlanStatus> {
        let plan = self.offensive_plan(id)?;
        let blocked =
            if let Err(reason) = crate::frontline::validate_owner(self, plan.owner, plan.faction) {
                Some(OffensivePlanBlockReason::OwnerUnavailable(reason))
            } else if let Some(source) = self.front_line_order(plan.source) {
                if source.commanding_formation() != plan.owner
                    || source.owning_faction() != plan.faction
                {
                    Some(OffensivePlanBlockReason::SourceOwnershipChanged)
                } else {
                    match self.committed_effective_front_line_result(plan.source) {
                        Some(EffectiveFrontLineResult::Resolved { .. }) => {
                            if plan.source_component.is_some()
                                && self
                                    .committed_frontage_topology(plan.source)
                                    .and_then(|t| t.primary)
                                    != plan.source_component
                            {
                                Some(OffensivePlanBlockReason::SourceUnresolved(
                                    EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath,
                                ))
                            } else {
                                None
                            }
                        }
                        Some(EffectiveFrontLineResult::Unresolved { reason, .. }) => {
                            Some(OffensivePlanBlockReason::SourceUnresolved(*reason))
                        }
                        None => Some(OffensivePlanBlockReason::SourcePendingProjection),
                    }
                }
            } else {
                Some(OffensivePlanBlockReason::SourceMissing)
            };
        Some(blocked.map_or(OffensivePlanStatus::Ready, OffensivePlanStatus::Blocked))
    }

    pub fn offensive_plan_preview(&self, id: OffensivePlanId) -> Option<OffensivePlanPreview> {
        let plan = self.offensive_plan(id)?;
        let status = self.offensive_plan_status(id)?;
        let mut preview = OffensivePlanPreview {
            status,
            source_cells: Vec::new(),
            direction: None,
            objective_partition: None,
        };
        if status != OffensivePlanStatus::Ready {
            return Some(preview);
        }
        let line = self.front_line_order(plan.source)?;
        let effective = self.committed_effective_front_line_result(plan.source)?;
        let mut seen = BTreeSet::new();
        preview.source_cells = effective
            .edges()?
            .iter()
            .map(|edge| edge.friendly())
            .filter(|c| seen.insert(*c))
            .collect();
        preview.direction = preview
            .source_cells
            .get(preview.source_cells.len() / 2)
            .copied()
            .zip(
                plan.objective_cells
                    .get(plan.objective_cells.len() / 2)
                    .copied(),
            );
        // Explicit source participants retain their current operational order.
        // No echelon restriction is introduced here and no children are auto-added.
        let weights = self
            .oob()
            .effective_children(plan.owner, self.clock().elapsed())
            .into_iter()
            .enumerate()
            .filter(|(_, child)| {
                line.participating_formations().contains(&child.id())
                    && child.is_active()
                    && child.capabilities().is_independently_commandable()
            })
            .map(|(index, child)| {
                FrontLineSubordinateStrength::new(
                    child.id(),
                    index,
                    self.effective_operational_manoeuvre_battalion_ids(child.id())
                        .len(),
                )
            })
            .collect::<Vec<_>>();
        if !weights.is_empty() {
            preview.objective_partition = partition_front_line_frontage(
                &plan.objective_cells,
                &weights,
                FrontLineSectorPartitionPolicy::PROVISIONAL,
            )
            .ok();
        }
        Some(preview)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CommandResult, FormationKind, FrontLineCommandResult, GameCommand,
        build_provisional_scenario,
    };
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};

    #[test]
    fn objective_mapping_is_exact_ordered_and_rejects_unsupported_geometry() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let c = MicroHexCoord::new;
        let valid = [c(-3, -1), c(-2, -1), c(-2, 0), c(-1, 0)];
        assert_eq!(validate_offensive_objective(&map, &valid), Ok(()));
        assert_eq!(
            validate_offensive_objective(&map, &valid.iter().rev().copied().collect::<Vec<_>>()),
            Ok(())
        );
        assert_eq!(
            validate_offensive_objective(&map, &[]),
            Err(OffensivePlanRejection::TooShort)
        );
        assert!(matches!(
            validate_offensive_objective(&map, &[c(0, 0), c(2, 0)]),
            Err(OffensivePlanRejection::Disconnected { .. })
        ));
        assert!(matches!(
            validate_offensive_objective(&map, &[c(0, 0), c(1, 0), c(1, -1), c(0, 0), c(-1, 0)]),
            Err(OffensivePlanRejection::RepeatedCell(_))
        ));
        assert!(matches!(
            validate_offensive_objective(&map, &[c(10, 0), c(11, 0)]),
            Err(OffensivePlanRejection::OutOfMap(_))
        ));
        assert!(matches!(
            validate_offensive_objective(&map, &[c(i32::MIN, 0), c(i32::MAX, 0)]),
            Err(OffensivePlanRejection::OutOfMap(_))
        ));
    }

    #[test]
    fn every_current_capable_echelon_uses_one_plan_and_execution_model_and_invalid_owners_reject() {
        let mut scenario = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            scenario.apply_command(&GameCommand::FormArmy {
                issuing_faction: FactionId::SideA,
                subordinate_formations: [110, 130].map(FormationId::new).to_vec()
            }),
            CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { .. })
        ));
        let owners = scenario
            .oob()
            .definition()
            .formations
            .iter()
            .filter(|f| {
                f.faction() == FactionId::SideA && f.capabilities().can_execute_operations()
            })
            .map(|f| (f.id(), f.kind()))
            .collect::<Vec<_>>();
        let mut kinds = BTreeSet::new();
        for (owner, kind) in owners {
            let mut state = scenario.clone();
            let edge = *state
                .territorial_boundary(FactionId::SideA)
                .edges()
                .first()
                .unwrap();
            let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: owner,
                edges: vec![edge],
            });
            let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
                result
            else {
                panic!("{result:?}");
            };
            let cells = vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)];
            let result = state.apply_command(&GameCommand::CreateOffensivePlan {
                issuing_faction: FactionId::SideA,
                source: order_id,
                objective_cells: cells.clone(),
            });
            let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) = result
            else {
                panic!("{result:?}");
            };
            assert_eq!(state.offensive_plan(id).unwrap().owner, owner);
            assert_eq!(state.offensive_plan(id).unwrap().objective_cells, cells);
            assert_eq!(
                state.apply_command(&GameCommand::SetOffensiveExecution {
                    issuing_faction: FactionId::SideA,
                    plan_id: id,
                    action: OffensiveExecutionAction::Execute,
                }),
                CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(id)),
                "{kind:?}"
            );
            if kind == FormationKind::Army {
                assert!(
                    state
                        .offensive_plan(id)
                        .unwrap()
                        .execution
                        .participants
                        .is_empty()
                );
                assert!(
                    !state
                        .army_delegation(order_id)
                        .unwrap()
                        .child_objectives
                        .is_empty()
                );
            } else {
                assert!(
                    !state
                        .offensive_plan(id)
                        .unwrap()
                        .execution
                        .participants
                        .is_empty()
                );
            }
            kinds.insert(kind);
        }
        for kind in [
            FormationKind::Army,
            FormationKind::ArmyCorps,
            FormationKind::Division,
            FormationKind::Brigade,
            FormationKind::Regiment,
        ] {
            assert!(kinds.contains(&kind), "{kind:?}");
        }
        let mut state = scenario;
        let baseline = state.clone();
        assert_eq!(
            state.apply_command(&GameCommand::CreateOffensivePlan {
                issuing_faction: FactionId::SideA,
                source: FrontLineOrderId::new(u64::MAX),
                objective_cells: vec![]
            }),
            CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(
                OffensivePlanRejection::UnknownSource
            ))
        );
        assert_eq!(state, baseline);
    }
}
