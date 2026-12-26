use std::collections::VecDeque;

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{
    AttackOrderResult, CombatId, CorpsCreationResult, FactionId, FormationId,
    FrontLineCommandResult, FrontLineEdge, FrontLineOrderId, InvalidDestinationReason,
    PlannedRoute, SimTick, TravelTicks, UnitId,
};

/// Authoritative movement intent shared by human and future AI callers.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum GameCommand {
    SetFrontLineObjective {
        preview: Box<crate::FrontLineObjectivePreview>,
    },
    ClearFrontLineObjective {
        issuing_faction: FactionId,
        source: FrontLineOrderId,
        expected_revision: u64,
    },
    /// Revalidates a complete read-only proposal before ordinary movement admission.
    RepositionFormation {
        preview: Box<crate::RelocationPreview>,
    },
    CancelFormationRelocation {
        issuing_faction: FactionId,
        plan_id: crate::RelocationPlanId,
    },
    /// Bounded explicit redistribution; never transfers Battalion command membership.
    ReconsiderArmyResponsibility {
        issuing_faction: FactionId,
        source: FrontLineOrderId,
    },
    SetReserveFormation {
        issuing_faction: FactionId,
        owner: FormationId,
        formation: FormationId,
        designated: bool,
    },
    CommitReserveFormation {
        issuing_faction: FactionId,
        owner: FormationId,
        formation: FormationId,
    },
    SetCorpsObjective {
        issuing_faction: FactionId,
        corps: FormationId,
        objective_cells: Vec<MicroHexCoord>,
    },
    /// Forms an Army through preserved and automatically allocated Corps.
    FormArmy {
        issuing_faction: FactionId,
        subordinate_formations: Vec<FormationId>,
    },
    /// Explicit Standard Defence default for new interactive frontage. Legacy creation stays passive.
    CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId,
        commanding_formation: FormationId,
        edges: Vec<FrontLineEdge>,
    },
    CreateFallbackLine {
        issuing_faction: FactionId,
        owner: FormationId,
        source: FrontLineOrderId,
        cells: Vec<MicroHexCoord>,
    },
    EditFallbackLine {
        issuing_faction: FactionId,
        plan_id: crate::FallbackPlanId,
        cells: Vec<MicroHexCoord>,
    },
    /// Transactionally replaces current rear intent with a new stable plan ID.
    SupersedeFallbackLine {
        issuing_faction: FactionId,
        plan_id: crate::FallbackPlanId,
        cells: Vec<MicroHexCoord>,
    },
    SetOffensiveEnemyHandling {
        issuing_faction: FactionId,
        plan_id: crate::OffensivePlanId,
        policy: crate::OffensiveEnemyHandling,
    },
    SetFallbackExecution {
        issuing_faction: FactionId,
        plan_id: crate::FallbackPlanId,
        action: crate::FallbackAction,
    },
    /// Enables/updates retained defence; None releases only its automatic work.
    SetDefensiveIntent {
        issuing_faction: FactionId,
        source: FrontLineOrderId,
        intent: Option<crate::DefensiveIntent>,
    },
    SetOffensiveReservePolicy {
        issuing_faction: FactionId,
        plan_id: crate::OffensivePlanId,
        policy: crate::OffensiveReservePolicy,
    },
    SetOffensiveExploitationPolicy {
        issuing_faction: FactionId,
        plan_id: crate::OffensivePlanId,
        policy: crate::OffensiveExploitationPolicy,
    },
    SetOffensivePosture {
        issuing_faction: FactionId,
        plan_id: crate::OffensivePlanId,
        posture: crate::OffensivePosture,
    },
    SetOffensiveExecution {
        issuing_faction: FactionId,
        plan_id: crate::OffensivePlanId,
        action: crate::OffensiveExecutionAction,
    },
    /// Authors fixed objective cells; never issues movement or combat.
    CreateOffensivePlan {
        issuing_faction: FactionId,
        source: FrontLineOrderId,
        objective_cells: Vec<MicroHexCoord>,
    },
    EditOffensivePlan {
        issuing_faction: FactionId,
        plan_id: crate::OffensivePlanId,
        objective_cells: Vec<MicroHexCoord>,
    },
    DeleteOffensivePlan {
        issuing_faction: FactionId,
        plan_id: crate::OffensivePlanId,
    },
    /// Creates, replaces, or appends one player-authored geographic advance
    /// intent. The simulation derives executable movement legs and contacts
    /// from current authoritative state.
    IssueAdvanceTo {
        unit_id: UnitId,
        destination: MicroHexCoord,
        append: bool,
    },
    /// Expands one stable-ID selection into independent geographic advance
    /// intents using the authoritative group-area allocator.
    IssueGroupAreaAdvance {
        unit_ids: Vec<UnitId>,
        target: MicroHexCoord,
        append: bool,
    },
    ReplaceMovementPlan {
        unit_id: UnitId,
        destination: MicroHexCoord,
    },
    AppendMovementWaypoint {
        unit_id: UnitId,
        destination: MicroHexCoord,
    },
    ClearMovementPlan {
        unit_id: UnitId,
    },
    /// One stable-ID movement-membership snapshot expanded authoritatively.
    IssueGroupAreaMove {
        unit_ids: Vec<UnitId>,
        target: MicroHexCoord,
        append: bool,
    },
    IssueAttackOrder {
        attacker_ids: Vec<UnitId>,
        target: MicroHexCoord,
    },
    CancelCombat {
        combat_id: CombatId,
    },
    /// Creates one narrow runtime Corps over a stable formation-ID snapshot.
    CreateCorps {
        issuing_faction: FactionId,
        subordinate_formations: Vec<FormationId>,
    },
    CreateFrontLineOrder {
        issuing_faction: FactionId,
        commanding_formation: FormationId,
        edges: Vec<FrontLineEdge>,
    },
    /// Sets one direct operational subordinate's participation in a
    /// Corps-owned frontline without changing either hierarchy.
    SetFrontLineParticipation {
        issuing_faction: FactionId,
        order_id: FrontLineOrderId,
        formation: FormationId,
        participating: bool,
    },
    ReplaceFrontLineGeometry {
        issuing_faction: FactionId,
        order_id: FrontLineOrderId,
        edges: Vec<FrontLineEdge>,
    },
    DeleteFrontLineOrder {
        issuing_faction: FactionId,
        order_id: FrontLineOrderId,
    },
    /// One ordinary movement leg whose host search stays within radius two of
    /// the current position and settles at most nineteen nodes. Append-only
    /// variant preserves every existing saved command discriminant.
    ReplaceLocalMovementPlan {
        unit_id: UnitId,
        destination: MicroHexCoord,
    },
    /// Explicit roster transaction over existing operational assignments.
    ApplyBattleGroup {
        preview: Box<crate::BattleGroupPreview>,
        approved_handoffs: Vec<crate::BattleGroupHandoff>,
    },
    /// Lossless conversion into exactly one trained reserve category.
    ConvertPersonnel {
        issuing_faction: FactionId,
        category: crate::PersonnelCategory,
        quantity: u64,
    },
    SetAutomaticPersonnelConversion {
        issuing_faction: FactionId,
        enabled: bool,
    },
    SetUnitReplacementsEnabled {
        issuing_faction: FactionId,
        unit_id: UnitId,
        enabled: bool,
    },
    /// Operational attachment preserves administrative ancestry and identities.
    AssignFormation {
        issuing_faction: FactionId,
        formation: FormationId,
        parent: FormationId,
        expected_membership_revision: u64,
    },
    KeepFormationIndependent {
        issuing_faction: FactionId,
        formation: FormationId,
        keep: bool,
    },
    /// Atomic operational reassignment. None releases overrides to independence
    /// and is only legal for formations without an administrative superior.
    TransferFormations {
        issuing_faction: FactionId,
        formations: Vec<FormationId>,
        parent: Option<FormationId>,
        expected_membership_revision: u64,
    },
    Reorganise {
        issuing_faction: FactionId,
        preview: Box<crate::HandoffPreview>,
    },
    CancelHandoff {
        issuing_faction: FactionId,
        id: u64,
    },
    /// Local permission changes never implicitly authorise another command.
    SetCommanderPolicy {
        issuing_faction: FactionId,
        formation: FormationId,
        policy: crate::CommanderPolicy,
    },
    ReviewCommanderDecision {
        issuing_faction: FactionId,
        formation: FormationId,
        decision: u64,
        approve: bool,
    },
    /// Set an absolute allocation for the authenticated country.
    SetSupplyFactories {
        issuing_faction: FactionId,
        assigned: u32,
    },
    AssignFrontageMission {
        issuing_faction: FactionId,
        preview: Box<crate::FrontageMissionPreview>,
    },
    ReleaseFrontageMission {
        issuing_faction: FactionId,
        mission: crate::FrontageMissionId,
        expected_revision: u64,
    },
    RecoverOffensivePlan {
        issuing_faction: FactionId,
        stamp: crate::OffensiveRecoveryStamp,
    },
    /// Configure relative-power advice without granting any execution permission.
    SetForcePosture {
        issuing_faction: FactionId,
        formation: FormationId,
        posture: crate::ForcePosture,
    },
    /// Admit a renewed, duty-aware review of a coordinated friendly march.
    MarchFormation {
        review: Box<crate::FormationMarchReview>,
    },
    /// Append a reviewed friendly march to the complete current formation roster.
    AppendFormationMarch {
        review: Box<crate::FormationMarchReview>,
    },
    /// Explicitly reviewed command movement with routine duty release.
    PlayerFormationMarch {
        review: Box<crate::PlayerMarchReview>,
    },
    /// Renew the point, authority, local sector and complete participant snapshot.
    OrderFormationAdvance {
        review: Box<crate::FormationAdvanceReview>,
    },
    MarchFormations {
        batch: Box<crate::PlayerMarchBatch>,
    },
    /// Create a physical reporting headquarters above existing Armies.
    FormArmyGroup {
        issuing_faction: FactionId,
        subordinate_formations: Vec<FormationId>,
    },
    /// Direct march or advance over a stable selection. Accepted units hold until resumed.
    PlayerOrder {
        unit_ids: Vec<UnitId>,
        target: MicroHexCoord,
        append: bool,
    },
    /// Give routine automation back control of the selected units.
    ResumePlan {
        unit_ids: Vec<UnitId>,
    },
    /// Move tool. Preserve singleton waypoints and group slots without initiating combat.
    PlayerMove {
        unit_ids: Vec<UnitId>,
        target: MicroHexCoord,
        append: bool,
    },
    /// Attack tool. Only admitted adjacent attackers acquire or renew a hold.
    PlayerAttack {
        attacker_ids: Vec<UnitId>,
        target: MicroHexCoord,
    },
    /// Direct strategic transport on friendly ground for a stable physical roster.
    Redeploy {
        unit_ids: Vec<UnitId>,
        target: MicroHexCoord,
        append: bool,
    },
    /// Keep the higher command after its last permanent transfer.
    SetCommandRetention {
        formation: FormationId,
        retain: bool,
    },
    /// Explicitly release an idle, unretained and empty higher command.
    DisbandEmptyCommand {
        formation: FormationId,
    },
    /// Change indirect support policy without replacing a movement order.
    SetFireSupportPolicy {
        unit_id: UnitId,
        policy: crate::FireSupportPolicy,
    },
    /// Pin a physical gun Battalion to one existing battle, without moving.
    AssignArtillery {
        unit_id: UnitId,
        combat_id: CombatId,
    },
    /// Publish a country-owned revision. This never modifies fielded troops.
    ChangeTemplate {
        issuing_faction: FactionId,
        change: crate::TemplateChange,
    },
    /// Change the issuing country's equipment lines within shared factory capacity.
    EquipmentProduction {
        issuing_faction: FactionId,
        order: crate::ProductionOrder,
    },
    /// None removes the override and restores inheritance through organic parents.
    SetEquipmentPriority {
        issuing_faction: FactionId,
        target: crate::EquipmentTarget,
        priority: Option<crate::EquipmentPriority>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum GroupUnitFailureReason {
    UnknownUnit,
    WrongFaction,
    AuthorityRejected,
    NoAvailableStackSlot,
    NoRoute,
    OutsidePlanningHorizon,
    CannotMove,
    AlreadyEngaged,
    InvalidTarget,
    GroupSizeLimitExceeded,
    /// Existing work was retained because the first step could not enter combat.
    ContactRejected(crate::AttackUnitFailureReason),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GroupUnitAssignment {
    pub unit_id: UnitId,
    pub destination: MicroHexCoord,
    pub result: Box<CommandResult>,
    pub estimated_arrival: Option<TravelTicks>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GroupUnitFailure {
    pub unit_id: UnitId,
    pub reason: GroupUnitFailureReason,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct GroupAreaMoveResult {
    pub assigned: Vec<GroupUnitAssignment>,
    pub unassigned: Vec<GroupUnitFailure>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum InvalidWaypointReason {
    EqualsCurrentPosition,
    DuplicatesQueueTail,
}

/// Explicit deterministic command outcome.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CommandResult {
    FrontLineObjective(crate::FrontLineObjectiveCommandResult),
    /// This encounter has resolved; restart creates the next command session.
    EncounterFinished,
    FormationRelocation(crate::RelocationCommandResult),
    ArmyResponsibility {
        source: FrontLineOrderId,
        changed: bool,
    },
    ReserveFormation(crate::ReserveFormationResult),
    HierarchyRejected(crate::CommandHierarchyRejection),
    ArmyFormation(crate::ArmyFormationResult),
    Fallback(crate::FallbackCommandResult),
    Defensive(crate::DefensiveCommandResult),
    OffensivePlan(crate::OffensivePlanCommandResult),
    DestinationIntentSet {
        unit_id: UnitId,
        destination: MicroHexCoord,
        issued_at: SimTick,
        revision: u64,
        immediate_contact: Option<AttackOrderResult>,
    },
    DestinationIntentAppended {
        unit_id: UnitId,
        destination: MicroHexCoord,
        waypoint_count: usize,
        revision: u64,
        immediate_contact: Option<AttackOrderResult>,
    },
    GroupAreaAdvance(GroupAreaMoveResult),
    MovementPlanReplaced {
        unit_id: UnitId,
        destination: MicroHexCoord,
        issued_at: SimTick,
        revision: u64,
    },
    MovementWaypointAppended {
        unit_id: UnitId,
        destination: MicroHexCoord,
        waypoint_count: usize,
        revision: u64,
    },
    MovementPlanCleared {
        unit_id: UnitId,
        coordinate: MicroHexCoord,
        revision: u64,
    },
    NoMovementPlan(UnitId),
    UnknownUnit(UnitId),
    InvalidDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
        reason: InvalidDestinationReason,
    },
    InvalidWaypoint {
        unit_id: UnitId,
        waypoint: MicroHexCoord,
        reason: InvalidWaypointReason,
    },
    BlockedDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
        occupant: UnitId,
    },
    EnemyOccupiedDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
        occupant: UnitId,
    },
    UnreachableDestination {
        unit_id: UnitId,
        destination: MicroHexCoord,
    },
    GroupAreaMove(GroupAreaMoveResult),
    AttackOrder(AttackOrderResult),
    CombatCancelled {
        combat_id: CombatId,
    },
    UnknownCombat(CombatId),
    UnitEngaged {
        unit_id: UnitId,
        combat_id: CombatId,
    },
    /// The unit exists and may still recover or receive other commands, but it
    /// is not currently capable of executing a deliberate move-to-contact.
    UnitCannotAdvance(UnitId),
    UnitDefeated(UnitId),
    CorpsCreation(CorpsCreationResult),
    FrontLineOrder(FrontLineCommandResult),
    BattleGroup(crate::BattleGroupCommandResult),
    Personnel(crate::PersonnelCommandResult),
    CommandAssignment(crate::CommandAssignmentResult),
    Handoff(crate::HandoffResult),
    Intelligence(crate::IntelligenceResult),
    SupplyFactories(crate::AllocationResult),
    FrontageMission(crate::FrontageMissionResult),
    OffensiveRecovery(crate::OffensiveRecoveryResult),
    ArmyGroupFormation(crate::ArmyGroupFormationResult),
    /// Only units whose manual protection was actually released.
    PlanResumed {
        unit_ids: Vec<UnitId>,
    },
    CommandRetentionSet {
        formation: FormationId,
        retain: bool,
    },
    EmptyCommandDisbanded {
        formation: FormationId,
    },
    CommandLifecycleRejected(String),
    FireSupportPolicySet {
        unit_id: UnitId,
        policy: crate::FireSupportPolicy,
    },
    FireSupportRejected(String),
    FireSupportAssigned {
        unit_id: UnitId,
        combat_id: CombatId,
    },
    TemplateChanged(crate::TemplateKey),
    TemplateRejected(crate::TemplateError),
    EquipmentProduction(crate::ProductionResult),
    EquipmentPriority(crate::EquipmentPriorityResult),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum OrderStatus {
    Waiting,
    Moving,
    Blocked,
    Completed,
    Cancelled,
}

impl OrderStatus {
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Waiting | Self::Moving | Self::Blocked)
    }
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }
}

/// Authoritative reason a unit is entering an adjacent micro hex.
///
/// The cause is retained with queued movement waypoints so fixed-tick
/// execution can apply the same explicit capture policy that admitted the
/// original command. Defensive frontline deployment uses friendly-only routes
/// and remains deliberately non-capturing.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
pub enum UnitEntryCause {
    #[default]
    OrdinaryMovement,
    GroupMovement,
    CombatAdvance,
    Retreat,
    FrontlineDeployment,
    HeadquartersPositioning,
    /// Strategic transport cannot capture territory.
    Redeployment,
    /// Mixed-column waypoints retain the terrain costs agreed at admission.
    /// The original variants remain byte-compatible for individual orders.
    PacedGroup([u16; 3]),
    PacedDeployment([u16; 3]),
    PacedRedeployment([u16; 3]),
}

impl UnitEntryCause {
    pub(crate) const fn pace(self) -> Option<[u16; 3]> {
        match self {
            Self::PacedGroup(pace)
            | Self::PacedDeployment(pace)
            | Self::PacedRedeployment(pace) => Some(pace),
            _ => None,
        }
    }

    const fn unpaced(self) -> Self {
        match self {
            Self::PacedGroup(_) => Self::GroupMovement,
            Self::PacedDeployment(_) => Self::FrontlineDeployment,
            Self::PacedRedeployment(_) => Self::Redeployment,
            other => other,
        }
    }

    /// Whether this entry cause permits an otherwise capable unit to claim
    /// neutral or hostile territory.
    #[must_use]
    pub const fn permits_territorial_capture(self) -> bool {
        matches!(
            self.unpaced(),
            Self::OrdinaryMovement | Self::GroupMovement | Self::CombatAdvance
        )
    }
}

/// Stable provenance for a long-lived player destination intent.
///
/// This is deliberately distinct from [`MovementPlanSource`]. A destination
/// intent can survive the completion of multiple derived movement legs and an
/// intermediate combat, while each executable plan has only one current
/// owner/provenance.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum DestinationIntentSource {
    Direct,
    GroupArea,
    OffensivePlan { plan_id: crate::OffensivePlanId },
}

/// Deterministic reason a destination intent ended through an explicit
/// authoritative override rather than execution failure.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DestinationIntentCancellationReason {
    ExplicitStop,
    ReplacedByAdvance,
    ReplacedByMovement,
    ReplacedByAttack,
    CombatCancelled { combat_id: CombatId },
}

/// Deterministic reason a destination intent could not continue.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DestinationIntentFailureReason {
    InvalidDestination { reason: InvalidDestinationReason },
    NoRoute,
    UnitCannotManoeuvre,
    UnitRouted,
    UnitDefeated,
    ContactAttackRejected,
    CombatFailed { combat_id: CombatId },
    ContinuationBlocked,
}

/// Authoritative lifecycle of a long-lived geographic destination intent.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DestinationIntentStatus {
    Active,
    WaitingForCombat {
        combat_id: CombatId,
        contact: MicroHexCoord,
    },
    Completed,
    Cancelled {
        reason: DestinationIntentCancellationReason,
    },
    Failed {
        reason: DestinationIntentFailureReason,
    },
}

impl DestinationIntentStatus {
    /// Whether the intent remains live even if no movement plan is executing.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active | Self::WaitingForCombat { .. })
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        !self.is_active()
    }
}

/// Long-lived authoritative geographic intent, independent of its current
/// executable route leg and any intermediate combat.
///
/// Destinations are stored in command order so contextual Shift-append can
/// survive a contact interruption. Exact projected paths remain rebuildable
/// planner output and are never stored here.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DestinationIntent {
    unit_id: UnitId,
    destinations: VecDeque<MicroHexCoord>,
    ultimate_destination: MicroHexCoord,
    issued_at: SimTick,
    revision: u64,
    source: DestinationIntentSource,
    status: DestinationIntentStatus,
}

impl DestinationIntent {
    pub(crate) fn new(
        unit_id: UnitId,
        destination: MicroHexCoord,
        issued_at: SimTick,
        revision: u64,
        source: DestinationIntentSource,
    ) -> Self {
        Self {
            unit_id,
            destinations: VecDeque::from([destination]),
            ultimate_destination: destination,
            issued_at,
            revision,
            source,
            status: DestinationIntentStatus::Active,
        }
    }

    /// Constructs an intent from an existing non-empty geographic waypoint
    /// queue. Empty input has no authoritative destination and is rejected.
    pub fn from_destinations(
        unit_id: UnitId,
        destinations: impl Into<VecDeque<MicroHexCoord>>,
        issued_at: SimTick,
        revision: u64,
        source: DestinationIntentSource,
    ) -> Option<Self> {
        let destinations = destinations.into();
        let ultimate_destination = destinations.back().copied()?;
        (!destinations.is_empty()).then_some(Self {
            unit_id,
            destinations,
            ultimate_destination,
            issued_at,
            revision,
            source,
            status: DestinationIntentStatus::Active,
        })
    }

    #[must_use]
    pub const fn unit_id(&self) -> UnitId {
        self.unit_id
    }

    #[must_use]
    pub const fn issued_at(&self) -> SimTick {
        self.issued_at
    }

    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    pub const fn status(&self) -> DestinationIntentStatus {
        self.status
    }

    #[must_use]
    pub const fn source(&self) -> DestinationIntentSource {
        self.source
    }

    #[must_use]
    pub fn current_destination(&self) -> Option<MicroHexCoord> {
        self.destinations.front().copied()
    }

    #[must_use]
    pub fn ultimate_destination(&self) -> Option<MicroHexCoord> {
        Some(self.ultimate_destination)
    }

    pub fn destinations(
        &self,
    ) -> impl ExactSizeIterator<Item = MicroHexCoord> + DoubleEndedIterator + '_ {
        self.destinations.iter().copied()
    }

    #[must_use]
    pub fn waypoint_count(&self) -> usize {
        self.destinations.len()
    }

    pub(crate) fn append_destination(
        &mut self,
        destination: MicroHexCoord,
        source: DestinationIntentSource,
    ) {
        self.destinations.push_back(destination);
        self.ultimate_destination = destination;
        self.source = source;
        self.bump_revision();
    }

    /// Completes the current geographic destination and activates the next
    /// queued destination, or completes the whole intent when the queue empties.
    pub(crate) fn advance_current_destination(&mut self) {
        if self.destinations.pop_front().is_none() {
            return;
        }
        self.status = if self.destinations.is_empty() {
            DestinationIntentStatus::Completed
        } else {
            DestinationIntentStatus::Active
        };
        self.bump_revision();
    }

    pub(crate) fn mark_active(&mut self) {
        self.set_status(DestinationIntentStatus::Active);
    }

    pub(crate) fn wait_for_combat(&mut self, combat_id: CombatId, contact: MicroHexCoord) {
        self.set_status(DestinationIntentStatus::WaitingForCombat { combat_id, contact });
    }

    pub(crate) fn complete(&mut self) {
        self.set_status(DestinationIntentStatus::Completed);
    }

    pub(crate) fn cancel(&mut self, reason: DestinationIntentCancellationReason) {
        self.destinations.clear();
        self.set_status(DestinationIntentStatus::Cancelled { reason });
    }

    pub(crate) fn fail(&mut self, reason: DestinationIntentFailureReason) {
        self.destinations.clear();
        self.set_status(DestinationIntentStatus::Failed { reason });
    }

    fn set_status(&mut self, status: DestinationIntentStatus) {
        if self.status != status {
            self.status = status;
            self.bump_revision();
        }
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
}

/// Stable authoritative provenance for one movement plan.
///
/// This is distinct from entry cause: provenance identifies which command
/// responsibility owns a plan, allowing a frontline to cancel or replace only
/// movement it issued while direct player commands remain explicit overrides.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum MovementPlanSource {
    ObjectiveHold {
        source: FrontLineOrderId,
        revision: u64,
    },
    FormationRelocation {
        plan_id: crate::RelocationPlanId,
    },
    OperationalReserve {
        formation: FormationId,
    },
    Fallback {
        plan_id: crate::FallbackPlanId,
    },
    DefensiveResponse {
        source: FrontLineOrderId,
    },
    #[default]
    Direct,
    GroupArea,
    OffensivePlan {
        plan_id: crate::OffensivePlanId,
    },
    FrontLine {
        order_id: FrontLineOrderId,
        deployment_revision: u64,
    },
    /// Deterministic automatic movement of a physical formation HQ.
    HeadquartersPositioning {
        formation_id: FormationId,
        responsibility_revision: u64,
    },
    FrontageMission {
        mission: crate::FrontageMissionId,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MovementWaypoint {
    coordinate: MicroHexCoord,
    #[serde(default)]
    entry_cause: UnitEntryCause,
}

impl MovementWaypoint {
    #[must_use]
    pub const fn new(coordinate: MicroHexCoord) -> Self {
        Self::with_entry_cause(coordinate, UnitEntryCause::OrdinaryMovement)
    }
    pub(crate) const fn with_entry_cause(
        coordinate: MicroHexCoord,
        entry_cause: UnitEntryCause,
    ) -> Self {
        Self {
            coordinate,
            entry_cause,
        }
    }
    #[must_use]
    pub const fn coordinate(self) -> MicroHexCoord {
        self.coordinate
    }
    #[must_use]
    pub const fn entry_cause(self) -> UnitEntryCause {
        self.entry_cause.unpaced()
    }
    /// Mixed column terrain costs (plains, hills, mountains) for this waypoint.
    #[must_use]
    pub const fn march_pace(self) -> Option<[u16; 3]> {
        self.entry_cause.pace()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MovementBlockReason {
    OccupiedEdge {
        coordinate: MicroHexCoord,
        occupant: UnitId,
    },
    InvalidLaterWaypoint {
        coordinate: MicroHexCoord,
    },
}

/// The single calculated route leg for the front waypoint.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ActiveRouteLeg {
    route: PlannedRoute,
    edge_index: usize,
    ticks_remaining_on_edge: TravelTicks,
    progress_ticks: TravelTicks,
}

impl ActiveRouteLeg {
    pub(crate) fn new(route: PlannedRoute) -> Self {
        Self {
            route,
            edge_index: 0,
            ticks_remaining_on_edge: TravelTicks::ZERO,
            progress_ticks: TravelTicks::ZERO,
        }
    }
    #[must_use]
    pub fn route(&self) -> &PlannedRoute {
        &self.route
    }
    #[must_use]
    pub const fn edge_index(&self) -> usize {
        self.edge_index
    }
    #[must_use]
    pub const fn ticks_remaining_on_edge(&self) -> TravelTicks {
        self.ticks_remaining_on_edge
    }
    #[must_use]
    pub const fn progress_ticks(&self) -> TravelTicks {
        self.progress_ticks
    }
    #[must_use]
    pub fn current_coordinate(&self) -> MicroHexCoord {
        self.route.path()[self.edge_index]
    }
    #[must_use]
    pub fn remaining_path(&self) -> &[MicroHexCoord] {
        &self.route.path()[self.edge_index..]
    }
    #[must_use]
    pub fn next_coordinate(&self) -> Option<MicroHexCoord> {
        self.route.path().get(self.edge_index + 1).copied()
    }
    #[must_use]
    pub fn has_remaining_edges(&self) -> bool {
        self.edge_index + 1 < self.route.path().len()
    }
    pub(crate) fn set_ticks_remaining(&mut self, ticks: TravelTicks) {
        self.ticks_remaining_on_edge = ticks;
    }
    pub(crate) fn decrement_tick(&mut self) {
        self.ticks_remaining_on_edge =
            TravelTicks::new(self.ticks_remaining_on_edge.value().saturating_sub(1));
        self.progress_ticks = TravelTicks::new(self.progress_ticks.value().saturating_add(1));
    }
    pub(crate) fn advance_edge(&mut self) {
        self.edge_index += 1;
    }
}

/// Authoritative queued movement plan. Future waypoints do not store routes.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MovementPlan {
    unit_id: UnitId,
    waypoints: VecDeque<MovementWaypoint>,
    active_route: Option<ActiveRouteLeg>,
    issued_at: SimTick,
    revision: u64,
    status: OrderStatus,
    block_reason: Option<MovementBlockReason>,
    #[serde(default)]
    source: MovementPlanSource,
}

impl MovementPlan {
    pub(crate) fn new(
        unit_id: UnitId,
        destination: MicroHexCoord,
        route: PlannedRoute,
        issued_at: SimTick,
        revision: u64,
        entry_cause: UnitEntryCause,
        source: MovementPlanSource,
    ) -> Self {
        Self {
            unit_id,
            waypoints: VecDeque::from([MovementWaypoint::with_entry_cause(
                destination,
                entry_cause,
            )]),
            active_route: Some(ActiveRouteLeg::new(route)),
            issued_at,
            revision,
            status: OrderStatus::Waiting,
            block_reason: None,
            source,
        }
    }
    #[must_use]
    pub const fn unit_id(&self) -> UnitId {
        self.unit_id
    }
    #[must_use]
    pub const fn issued_at(&self) -> SimTick {
        self.issued_at
    }
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
    #[must_use]
    pub const fn status(&self) -> OrderStatus {
        self.status
    }
    #[must_use]
    pub const fn block_reason(&self) -> Option<MovementBlockReason> {
        self.block_reason
    }
    #[must_use]
    pub const fn source(&self) -> MovementPlanSource {
        self.source
    }
    #[must_use]
    pub const fn active_route(&self) -> Option<&ActiveRouteLeg> {
        self.active_route.as_ref()
    }
    pub fn waypoints(&self) -> impl ExactSizeIterator<Item = MovementWaypoint> + '_ {
        self.waypoints.iter().copied()
    }
    #[must_use]
    pub fn waypoint_count(&self) -> usize {
        self.waypoints.len()
    }
    #[must_use]
    pub fn destination(&self) -> Option<MicroHexCoord> {
        self.waypoints
            .back()
            .copied()
            .map(MovementWaypoint::coordinate)
    }
    #[must_use]
    pub fn remaining_path(&self) -> &[MicroHexCoord] {
        self.active_route
            .as_ref()
            .map_or(&[], ActiveRouteLeg::remaining_path)
    }
    #[must_use]
    pub fn estimated_remaining(&self, state: &crate::GameState) -> TravelTicks {
        if self.front_entry_cause() == Some(UnitEntryCause::Redeployment)
            && let Some(status) = state.redeployment(self.unit_id)
        {
            return status.eta;
        }
        let Some(leg) = &self.active_route else {
            return TravelTicks::ZERO;
        };
        let path = leg.route.path();
        let mut total = leg.ticks_remaining_on_edge;
        let unit = state.unit(self.unit_id);
        // A started edge already contributes its retained countdown. Estimate
        // only following edges; an unstarted edge still needs its full cost.
        let first_edge = leg.edge_index + 1 + usize::from(total != TravelTicks::ZERO);
        for edge in first_edge..path.len() {
            if let Some(unit) = unit {
                total = total
                    .checked_add(crate::movement::paced_edge_duration(
                        state,
                        unit,
                        path[edge - 1],
                        path[edge],
                        self.march_pace(),
                    ))
                    .unwrap_or(total);
            }
        }
        total
    }
    pub(crate) fn append(
        &mut self,
        destination: MicroHexCoord,
        entry_cause: UnitEntryCause,
        source: MovementPlanSource,
    ) {
        self.waypoints
            .push_back(MovementWaypoint::with_entry_cause(destination, entry_cause));
        self.source = source;
        self.bump_revision();
    }
    pub(crate) fn set_source(&mut self, source: MovementPlanSource) {
        self.source = source;
        self.bump_revision();
    }
    pub(crate) fn pop_front_waypoint(&mut self) {
        self.waypoints.pop_front();
    }
    pub(crate) fn front_waypoint(&self) -> Option<MicroHexCoord> {
        self.waypoints
            .front()
            .copied()
            .map(MovementWaypoint::coordinate)
    }
    pub(crate) fn front_entry_cause(&self) -> Option<UnitEntryCause> {
        self.waypoints
            .front()
            .copied()
            .map(MovementWaypoint::entry_cause)
    }
    /// The current leg's admitted mixed column pace, if applicable.
    #[must_use]
    pub fn march_pace(&self) -> Option<[u16; 3]> {
        self.waypoints
            .front()
            .copied()
            .and_then(MovementWaypoint::march_pace)
    }
    pub(crate) fn set_active_route(&mut self, route: Option<PlannedRoute>) {
        self.active_route = route.map(ActiveRouteLeg::new);
        self.bump_revision();
    }
    pub(crate) fn active_route_mut(&mut self) -> Option<&mut ActiveRouteLeg> {
        self.active_route.as_mut()
    }
    pub(crate) fn set_status(&mut self, status: OrderStatus) {
        if self.status != status {
            self.status = status;
            self.bump_revision();
        }
    }
    pub(crate) fn set_block_reason(&mut self, reason: Option<MovementBlockReason>) {
        if self.block_reason != reason {
            self.block_reason = reason;
            self.bump_revision();
        }
    }
    pub(crate) fn clear(&mut self) {
        self.waypoints.clear();
        self.active_route = None;
        self.block_reason = None;
        self.status = OrderStatus::Cancelled;
        self.bump_revision();
    }
    pub(crate) fn bump_revision(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
}

pub type MovementOrder = MovementPlan;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_order_binary_variants_follow_existing_commands() {
        // bincode uses declaration order. Pin the previous tail as well as
        // the appended commands so older command streams cannot be shifted.
        let ids = vec![UnitId::new(7)];
        let commands = [
            (
                58_u32,
                GameCommand::FormArmyGroup {
                    issuing_faction: FactionId::SideA,
                    subordinate_formations: vec![FormationId::new(1)],
                },
            ),
            (
                59,
                GameCommand::PlayerOrder {
                    unit_ids: ids.clone(),
                    target: MicroHexCoord::new(-1, 2),
                    append: true,
                },
            ),
            (
                60,
                GameCommand::ResumePlan {
                    unit_ids: ids.clone(),
                },
            ),
            (
                61,
                GameCommand::PlayerMove {
                    unit_ids: ids.clone(),
                    target: MicroHexCoord::new(-2, 1),
                    append: true,
                },
            ),
            (
                62,
                GameCommand::PlayerAttack {
                    attacker_ids: ids.clone(),
                    target: MicroHexCoord::new(-1, 1),
                },
            ),
        ];
        for (index, command) in commands {
            let bytes = bincode::serialize(&command).unwrap();
            assert_eq!(&bytes[..4], &index.to_le_bytes());
            assert_eq!(
                bincode::deserialize::<GameCommand>(&bytes).unwrap(),
                command
            );
        }
        let result = CommandResult::PlanResumed { unit_ids: ids };
        let bytes = bincode::serialize(&result).unwrap();
        assert_eq!(&bytes[..4], &41_u32.to_le_bytes());
        assert_eq!(
            bincode::deserialize::<CommandResult>(&bytes).unwrap(),
            result
        );
    }

    #[test]
    fn destination_intent_retains_ordered_geographic_destinations() {
        let first = MicroHexCoord::new(1, -1);
        let second = MicroHexCoord::new(3, -2);
        let third = MicroHexCoord::new(5, -3);
        let mut intent = DestinationIntent::from_destinations(
            UnitId::new(7),
            vec![first, second],
            SimTick::new(11),
            4,
            DestinationIntentSource::Direct,
        )
        .expect("the destination queue is non-empty");

        assert_eq!(intent.unit_id(), UnitId::new(7));
        assert_eq!(intent.issued_at(), SimTick::new(11));
        assert_eq!(intent.current_destination(), Some(first));
        assert_eq!(intent.ultimate_destination(), Some(second));
        assert_eq!(
            intent.destinations().collect::<Vec<_>>(),
            vec![first, second]
        );
        assert_eq!(intent.waypoint_count(), 2);

        intent.append_destination(third, DestinationIntentSource::GroupArea);

        assert_eq!(intent.source(), DestinationIntentSource::GroupArea);
        assert_eq!(intent.ultimate_destination(), Some(third));
        assert_eq!(intent.waypoint_count(), 3);
        assert_eq!(intent.revision(), 5);
    }

    #[test]
    fn destination_intent_tracks_combat_waiting_and_queue_completion() {
        let first = MicroHexCoord::new(0, 1);
        let second = MicroHexCoord::new(0, 2);
        let mut intent = DestinationIntent::from_destinations(
            UnitId::new(9),
            VecDeque::from([first, second]),
            SimTick::ZERO,
            2,
            DestinationIntentSource::Direct,
        )
        .expect("the destination queue is non-empty");

        intent.wait_for_combat(CombatId::new(3), first);
        assert_eq!(
            intent.status(),
            DestinationIntentStatus::WaitingForCombat {
                combat_id: CombatId::new(3),
                contact: first,
            }
        );
        assert!(intent.status().is_active());

        intent.advance_current_destination();
        assert_eq!(intent.current_destination(), Some(second));
        assert_eq!(intent.status(), DestinationIntentStatus::Active);

        intent.advance_current_destination();
        assert_eq!(intent.current_destination(), None);
        assert_eq!(intent.ultimate_destination(), Some(second));
        assert_eq!(intent.status(), DestinationIntentStatus::Completed);
        assert!(intent.status().is_terminal());
        assert_eq!(intent.revision(), 5);
    }

    #[test]
    fn destination_intent_rejects_empty_queues_and_records_terminal_reasons() {
        assert!(
            DestinationIntent::from_destinations(
                UnitId::new(1),
                Vec::<MicroHexCoord>::new(),
                SimTick::ZERO,
                0,
                DestinationIntentSource::Direct,
            )
            .is_none()
        );

        let mut cancelled = DestinationIntent::new(
            UnitId::new(1),
            MicroHexCoord::new(1, 0),
            SimTick::ZERO,
            0,
            DestinationIntentSource::Direct,
        );
        cancelled.cancel(DestinationIntentCancellationReason::ExplicitStop);
        assert_eq!(
            cancelled.status(),
            DestinationIntentStatus::Cancelled {
                reason: DestinationIntentCancellationReason::ExplicitStop,
            }
        );
        assert_eq!(cancelled.current_destination(), None);
        assert_eq!(cancelled.destinations().count(), 0);

        let mut failed = DestinationIntent::new(
            UnitId::new(2),
            MicroHexCoord::new(2, 0),
            SimTick::ZERO,
            0,
            DestinationIntentSource::Direct,
        );
        failed.fail(DestinationIntentFailureReason::NoRoute);
        assert_eq!(
            failed.status(),
            DestinationIntentStatus::Failed {
                reason: DestinationIntentFailureReason::NoRoute,
            }
        );
        assert_eq!(failed.current_destination(), None);
        assert_eq!(failed.destinations().count(), 0);
    }
}
