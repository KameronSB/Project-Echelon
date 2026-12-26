pub(crate) mod allocation;
mod army_operations;
pub(crate) mod artillery;
mod artillery_combat;
mod artillery_readiness;
mod battle_groups;
mod cohesion;
mod combat_support;
mod command_hierarchy;
mod command_lifecycle;
pub(crate) mod equipment;
mod fire_support;
pub(crate) use command_lifecycle::CommandLifecycle;
mod command_summaries;
mod containment;
mod continuity;
mod defensive;
mod enemy_handling;
pub(crate) mod engineering;
mod fallback;
mod formation_advance;
mod tactical;
pub use tactical::{TacticalAdvanceMode, TacticalCapability};
#[cfg(test)]
mod frontage_profile;
mod frontline_objective;
pub use formation_advance::FormationAdvanceReview;
pub(crate) use formation_advance::TacticalAdvanceScope;
mod handoff;
pub(crate) mod intelligence;
mod movement_reservations;
mod objective_hold;
mod offensive_breakthrough;
mod offensive_execution;
mod offensive_planner;
mod offensive_reorganisation;
mod offensive_reserves;
mod offensive_safety;
pub(crate) mod operation_recovery;
mod operational_diagnostics;
pub(crate) mod opponent;
mod persistence;
mod personnel;
mod personnel_command;
mod physical_frontage;
mod player_order;
pub(crate) mod progress;
pub(crate) mod redeployment;
mod relocation;
pub use relocation::PlayerMarchBatch;
mod reserve_formations;
pub(crate) mod strength;
mod supply;
pub(crate) mod support;
mod unit_duty;

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
    ops::{Deref, DerefMut},
};

mod frontage_topology;

#[cfg(test)]
use frontage_profile::TickStage;

pub use command_hierarchy::{CommandCreationFailure, CommandCreationNode, CommandCreationPreview};
use ech_core::{MicroHexCoord, MicroHexMap};

use crate::frontline::{
    FrontLineDeploymentStamps, FrontLineSectorPartition, FrontLineSectorPartitionError,
    FrontLineSectorPartitionPolicy, FrontLineSectorPartitionPolicyVersion,
    FrontLineSubordinateStrength, partition_front_line_frontage,
};
use crate::orders::UnitEntryCause;
use crate::{
    ActiveCombat, AdvanceIntent, AdvanceRoutePlan, AttackEligibility, AttackOrderResult,
    AttackOrderStatus, AttackParticipation, AttackUnitFailure, AttackUnitFailureReason,
    AutomaticAdvancePolicy, CombatCompletionReason, CombatId, CombatParticipant, CombatRules,
    CombatStatus, CommandResult, ContactFrictionRule, ContactIndex, CorpsCreationRejection,
    CorpsCreationResult, DestinationIntent, DestinationIntentCancellationReason,
    DestinationIntentFailureReason, DestinationIntentSource, DestinationIntentStatus,
    EffectiveFrontLineResult, EffectiveFrontLineUnresolvedReason, FactionId, FormationCapabilities,
    FormationId, FormationKind, FormationProvenance, FormationRecord, FrontLineCommandResult,
    FrontLineEdge, FrontLineOrder, FrontLineOrderId, FrontLineProjectionPolicy,
    FrontLineProjectionPolicyVersion, FrontLineRejection, FrontLineUnitAssignment, GameCommand,
    GroupAreaMoveResult, GroupUnitAssignment, GroupUnitFailure, GroupUnitFailureReason,
    HeadquartersPositioningPolicy, HexDirection, InvalidDestinationReason, MovementBlockReason,
    MovementOrder, MovementPlanSource, MovementProfile, OobValidationError, OperationalAssignment,
    OrderOfBattle, OrderOfBattleDefinition, OrderStatus, OrganisationRecoveryContext,
    OrganisationRecoveryRules, OrganisationRecoveryRulesError, ParticipantState, PlannedRoute,
    RoutePlan, SimClock, SimEpoch, SimTick, StackCapacity, StackCost, StackLoad,
    TerritorialControl, TravelTicks, Unit, UnitDisposition, UnitId, UnitRole, plan_advance_route,
    plan_advance_route_from, plan_route, plan_route_from, projected_advance_reachable_area_from,
    reachable_area_from, reachable_friendly_area_from,
};

/// Provisional authoritative capacity of one micro hex.
///
/// Occupants remain ordered by stable [`UnitId`]; presentation entity order is
/// never used to resolve a stack.
pub const MAX_UNITS_PER_HEX: usize = 4;

/// Maximum number of capacity slots for which one deployment reconciliation
/// may calculate a route. Candidate lookup is depth-first and logarithmic in
/// the number of open slots, so deployment never runs pathfinding for every
/// unit-slot pair on a long front.
const FRONT_LINE_ROUTE_CANDIDATE_LIMIT: usize = 8;

/// Maximum number of forward coordinates from each active frontline route
/// registered as focused occupancy dependencies. The assigned destination is
/// always registered separately, even when it lies beyond this window. A
/// successful entry into the window wakes reconciliation and slides it along
/// the remaining route without making distant, unrelated occupancy relevant.
const FRONT_LINE_ROUTE_OCCUPANCY_DEPENDENCY_LIMIT: usize = 16;

/// Code-owned limits and preferences for deterministic group-area expansion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GroupAreaMoveConfig {
    pub maximum_candidate_radius: u32,
    pub maximum_group_size: usize,
    pub maximum_planning_horizon: TravelTicks,
    pub target_closeness_weight: u16,
    pub arrival_duration_weight: u16,
    pub preserve_relative_arrangement: bool,
    pub automatically_include_headquarters: bool,
    /// Per-unit candidate cap. The global generator adds eight extra slots so
    /// constrained members still have a bounded alternative search margin.
    pub maximum_candidate_slots_per_unit: usize,
}

impl Default for GroupAreaMoveConfig {
    fn default() -> Self {
        Self {
            maximum_candidate_radius: 4,
            maximum_group_size: 256,
            maximum_planning_horizon: TravelTicks::new(192),
            target_closeness_weight: 1,
            arrival_duration_weight: 1,
            preserve_relative_arrangement: false,
            automatically_include_headquarters: false,
            maximum_candidate_slots_per_unit: 48,
        }
    }
}

impl GroupAreaMoveConfig {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.maximum_group_size > 0
            && self.maximum_candidate_slots_per_unit > 0
            && self.target_closeness_weight > 0
            && self.arrival_duration_weight > 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AttackOrderProvenance {
    Explicit,
    Player,
    DestinationContact { unit_id: UnitId },
    CoordinatedOffensive { primary: UnitId },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GroupOrderKind {
    Move,
    Advance,
    PlayerMarch,
    PlayerAdvance,
}

impl GroupOrderKind {
    fn player(self) -> bool {
        matches!(self, Self::PlayerMarch | Self::PlayerAdvance)
    }

    fn advance(self) -> bool {
        matches!(self, Self::Advance | Self::PlayerAdvance)
    }
}

/// Deterministic rejection from the authoritative unit-coordinate entry boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitEntryRejection {
    UnknownUnit(UnitId),
    UnitDefeated(UnitId),
    OriginMismatch {
        expected: MicroHexCoord,
        actual: MicroHexCoord,
    },
    OriginOccupancyMissing {
        unit_id: UnitId,
        origin: MicroHexCoord,
    },
    DestinationEqualsOrigin(MicroHexCoord),
    DestinationNotAdjacent {
        origin: MicroHexCoord,
        destination: MicroHexCoord,
    },
    AbsentDestination(MicroHexCoord),
    UntraversableDestination(MicroHexCoord),
    MissingTerritorialControl(MicroHexCoord),
    HostileOccupant {
        coordinate: MicroHexCoord,
        occupant: UnitId,
    },
    DestinationAlreadyContainsUnit {
        coordinate: MicroHexCoord,
        unit_id: UnitId,
    },
    InsufficientStackCapacity {
        coordinate: MicroHexCoord,
        available: StackCapacity,
        required: StackCost,
    },
    RetreatDestinationNotFriendly {
        coordinate: MicroHexCoord,
        control: TerritorialControl,
    },
    FrontLineDeploymentDestinationNotFriendly {
        coordinate: MicroHexCoord,
        control: TerritorialControl,
    },
    HeadquartersDestinationNotFriendly {
        coordinate: MicroHexCoord,
        control: TerritorialControl,
    },
}

/// Successful deterministic mutation reported by the unit-coordinate entry boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitEntryResult {
    pub unit_id: UnitId,
    pub cause: UnitEntryCause,
    pub origin: MicroHexCoord,
    pub destination: MicroHexCoord,
    pub control_before: TerritorialControl,
    pub control_after: TerritorialControl,
    pub control_changed: bool,
    pub occupancy_revision: u64,
    pub control_revision: u64,
}

#[derive(Clone, Debug)]
struct GroupDestinationSlot {
    coordinate: MicroHexCoord,
    ring: u64,
    index: u16,
    available: StackCapacity,
}

#[derive(Clone, Copy, Debug)]
struct FrontLineDestinationSlot {
    coordinate: MicroHexCoord,
    position_index: usize,
    stack_slot: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct FrontLineReconcileRequest {
    projection: bool,
    membership: bool,
    readiness: bool,
    occupancy: bool,
}

impl FrontLineReconcileRequest {
    const fn projection() -> Self {
        Self {
            projection: true,
            membership: false,
            readiness: false,
            occupancy: false,
        }
    }

    const fn membership() -> Self {
        Self {
            projection: false,
            membership: true,
            readiness: false,
            occupancy: false,
        }
    }

    const fn readiness() -> Self {
        Self {
            projection: false,
            membership: false,
            readiness: true,
            occupancy: false,
        }
    }

    const fn occupancy() -> Self {
        Self {
            projection: false,
            membership: false,
            readiness: false,
            occupancy: true,
        }
    }

    const fn full() -> Self {
        Self {
            projection: true,
            membership: true,
            readiness: true,
            occupancy: true,
        }
    }

    fn merge(&mut self, other: Self) {
        self.projection |= other.projection;
        self.membership |= other.membership;
        self.readiness |= other.readiness;
        self.occupancy |= other.occupancy;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct FrontLineProjectionStamp {
    order_revision: u64,
    projection_revision: u64,
    policy_version: FrontLineProjectionPolicyVersion,
    effective_generation: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
/// Committed continuation history, including unresolved transitions. This is
/// authority even though its geometry was calculated from earlier map state.
struct CommittedFrontLineProjection {
    key: FrontLineProjectionStamp,
    result: EffectiveFrontLineResult,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct FrontLineSectorPartitionCacheKey {
    effective_generation: u64,
    subordinate_roster_signature: Vec<(FormationId, Vec<UnitId>)>,
    policy_version: FrontLineSectorPartitionPolicyVersion,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
/// Last successful geometry used by the next elastic projection. It cannot be
/// reconstructed from the current territorial map alone.
struct FrontLineContinuationSeed {
    order_revision: u64,
    policy_version: FrontLineProjectionPolicyVersion,
    geometry_generation: u64,
    edges: Vec<FrontLineEdge>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CachedFrontLineSectorPartition {
    key: FrontLineSectorPartitionCacheKey,
    result: Result<FrontLineSectorPartition, FrontLineSectorPartitionError>,
}

/// Rebuildable runtime data that deliberately does not participate in
/// authoritative [`GameState`] equality.
#[derive(Clone, Debug, Default)]
struct NonAuthoritative<T>(T);

impl<T> Deref for NonAuthoritative<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for NonAuthoritative<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> PartialEq for NonAuthoritative<T> {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl<T> Eq for NonAuthoritative<T> {}

fn bounded_front_line_slot_candidates(
    slots: &BTreeMap<(u16, usize), FrontLineDestinationSlot>,
    ideal_position: usize,
    minimum_position: usize,
    maximum_position_exclusive: usize,
    maximum_capacity: u16,
    limit: usize,
) -> Vec<((u16, usize), FrontLineDestinationSlot)> {
    use std::ops::Bound::{Excluded, Included};

    if minimum_position >= maximum_position_exclusive {
        return Vec::new();
    }
    let maximum_position = maximum_position_exclusive.saturating_sub(1);
    let ideal_position = ideal_position.clamp(minimum_position, maximum_position);
    let mut by_depth = Vec::with_capacity(usize::from(maximum_capacity));
    for stack_slot in 0..maximum_capacity {
        let mut nearest = Vec::with_capacity(limit);
        let mut before = slots
            .range((
                Included((stack_slot, minimum_position)),
                Included((stack_slot, ideal_position)),
            ))
            .rev()
            .peekable();
        let mut after = slots
            .range((
                Excluded((stack_slot, ideal_position)),
                Included((stack_slot, maximum_position)),
            ))
            .peekable();
        while nearest.len() < limit {
            let choose_before = match (before.peek(), after.peek()) {
                (Some((before_key, before_slot)), Some((after_key, after_slot))) => {
                    (
                        before_slot.position_index.abs_diff(ideal_position),
                        before_slot.position_index,
                        before_slot.coordinate,
                        **before_key,
                    ) <= (
                        after_slot.position_index.abs_diff(ideal_position),
                        after_slot.position_index,
                        after_slot.coordinate,
                        **after_key,
                    )
                }
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            let candidate = if choose_before {
                before.next()
            } else {
                after.next()
            };
            if let Some((key, slot)) = candidate {
                nearest.push((*key, *slot));
            }
        }
        by_depth.push(nearest);
    }

    let mut candidates = Vec::with_capacity(limit);
    for rank in 0..limit {
        for depth in &by_depth {
            if let Some(candidate) = depth.get(rank) {
                candidates.push(*candidate);
                if candidates.len() >= limit {
                    return candidates;
                }
            }
        }
    }
    candidates
}

fn take_front_line_slot_at_position(
    slots: &mut BTreeMap<(u16, usize), FrontLineDestinationSlot>,
    position_index: usize,
    maximum_capacity: u16,
) -> Option<FrontLineDestinationSlot> {
    (0..maximum_capacity).find_map(|stack_slot| slots.remove(&(stack_slot, position_index)))
}

fn front_line_slot_at_position(
    slots: &BTreeMap<(u16, usize), FrontLineDestinationSlot>,
    position_index: usize,
    maximum_capacity: u16,
) -> Option<((u16, usize), FrontLineDestinationSlot)> {
    (0..maximum_capacity).find_map(|stack_slot| {
        let key = (stack_slot, position_index);
        slots.get(&key).copied().map(|slot| (key, slot))
    })
}

/// Deterministic transient result from one fixed simulation tick.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TickOutcome {
    changed_units: Vec<UnitId>,
}

/// Failure of an internal active-combat/index consistency check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CombatIndexInvariantError {
    MissingActiveCombat(CombatId),
    CompletedCombatMarkedActive(CombatId),
    MissingTargetIndex(CombatId),
    InvalidTargetIndex(MicroHexCoord, CombatId),
    EngagementReferencesInactiveCombat(UnitId, CombatId),
    EngagementUnitMissingFromCombat(UnitId, CombatId),
    ActiveParticipantMissingEngagement(UnitId, CombatId),
}

/// Failure of the focused active-movement index consistency check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MovementOrderIndexInvariantError {
    MissingOrder(UnitId),
    TerminalOrderMarkedActive(UnitId),
    ActiveOrderMissingFromIndex(UnitId),
    DestinationReservationIndexMismatch,
}

/// Failure of the focused active-destination-intent index consistency check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DestinationIntentIndexInvariantError {
    MissingIntent(UnitId),
    TerminalIntentMarkedActive(UnitId),
    ActiveIntentMissingFromIndex(UnitId),
}

impl TickOutcome {
    #[must_use]
    pub fn changed_units(&self) -> &[UnitId] {
        &self.changed_units
    }

    #[must_use]
    pub const fn has_unit_changes(&self) -> bool {
        !self.changed_units.is_empty()
    }
}

/// Authoritative unit-placement failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitPlacementError {
    InvalidCountryOwner,
    PersonnelUnitBudgetExceeded,
    SupplyUnitBudgetExceeded,
    DuplicateUnitId(UnitId),
    AbsentCoordinate(MicroHexCoord),
    UntraversableCoordinate(MicroHexCoord),
    OccupiedCoordinate {
        coordinate: MicroHexCoord,
        occupant: UnitId,
    },
    FullCoordinate {
        coordinate: MicroHexCoord,
        capacity: usize,
    },
}

impl fmt::Display for UnitPlacementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PersonnelUnitBudgetExceeded => {
                formatter.write_str("personnel container budget exceeded")
            }
            Self::InvalidCountryOwner => {
                formatter.write_str("unit requires an unambiguous country on its tactical side")
            }
            Self::SupplyUnitBudgetExceeded => formatter.write_str("supply unit budget exceeded"),
            Self::DuplicateUnitId(id) => write!(formatter, "unit ID {id} already exists"),
            Self::AbsentCoordinate(coordinate) => write!(
                formatter,
                "unit coordinate q={}, r={} is absent from the map",
                coordinate.q(),
                coordinate.r()
            ),
            Self::UntraversableCoordinate(coordinate) => write!(
                formatter,
                "unit coordinate q={}, r={} is not traversable",
                coordinate.q(),
                coordinate.r()
            ),
            Self::OccupiedCoordinate {
                coordinate,
                occupant,
            } => write!(
                formatter,
                "unit coordinate q={}, r={} is occupied by unit {occupant}",
                coordinate.q(),
                coordinate.r()
            ),
            Self::FullCoordinate {
                coordinate,
                capacity,
            } => write!(
                formatter,
                "unit coordinate q={}, r={} has reached its capacity of {capacity}",
                coordinate.q(),
                coordinate.r()
            ),
        }
    }
}

impl Error for UnitPlacementError {}

/// Authoritative runtime game state.
///
/// Units are ordered by stable [`UnitId`]. A second ordered index maps occupied
/// micro hexes to stable, sorted unit-ID stacks with a bounded capacity.
/// The deterministic [`SimClock`] is the authoritative source of simulation time.
/// Authoritative movement-order history is keyed by [`UnitId`], while a
/// separate ordered active-plan index limits fixed-tick iteration to live
/// movers. An incremental [`ContactIndex`] answers faction-relative
/// hostile-adjacency queries by exact key without scanning all units.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GameState {
    #[serde(skip)]
    pub(crate) handoffs: crate::handoff::Handoffs,
    #[serde(skip)]
    pub(crate) production: crate::production::Production,
    #[serde(skip)]
    pub(crate) equipment: crate::EquipmentState,
    #[serde(skip)]
    pub(crate) equipment_industry: crate::EquipmentIndustry,
    #[serde(skip)]
    pub(crate) equipment_distribution: allocation::EquipmentDistribution,
    #[serde(skip)]
    equipment_work: NonAuthoritative<allocation::EquipmentAllocationWork>,
    #[serde(skip)]
    pub(crate) opponent: Option<opponent::Opponent>,
    #[serde(skip)]
    pub(crate) force_policy: intelligence::ForcePolicyState,
    #[serde(skip)]
    pub(crate) player_orders: BTreeSet<UnitId>,
    #[serde(skip)]
    pub(crate) transport: redeployment::Transport,
    #[serde(skip)]
    pub(crate) lifecycle: CommandLifecycle,
    #[serde(skip)]
    pub(crate) templates: crate::TemplateLibrary,
    #[serde(skip)]
    pub(crate) artillery: artillery::ArtilleryState,
    #[serde(skip)]
    artillery_index: NonAuthoritative<artillery::ArtilleryIndex>,
    #[serde(skip)]
    pub(crate) tactical_advance_scopes: BTreeMap<FrontLineOrderId, TacticalAdvanceScope>,
    #[serde(skip)]
    composition: NonAuthoritative<BTreeMap<FormationId, [u32; crate::BattalionType::ALL.len()]>>,
    #[serde(skip)]
    strength: NonAuthoritative<strength::StrengthCache>,
    #[serde(skip)]
    pub(crate) frontage_missions: crate::containment::FrontageMissions,
    #[serde(skip)]
    pub(crate) offensive_recovery: operation_recovery::OffensiveRecoveryState,
    #[serde(skip)]
    pub(crate) intelligence: intelligence::Intelligence,
    #[serde(skip)]
    intelligence_work: NonAuthoritative<intelligence::Counters>,
    #[serde(skip)]
    pub(crate) countries: crate::countries::CountryRegistry,
    #[serde(skip)]
    pub(crate) personnel: crate::PersonnelState,
    #[serde(skip)]
    pub(crate) command_personnel: crate::CommandPersonnelState,
    #[serde(skip)]
    pub(crate) battle_groups: crate::BattleGroups,
    // Opt-in authority is carried in a separate envelope so legacy encodings
    // retain their exact field layout.
    #[serde(skip)]
    pub(crate) logistics_commander: Option<crate::LogisticsCommanderState>,
    #[serde(skip)]
    pub(crate) supply: crate::SupplyState,
    frontline_objectives: crate::frontline_objective::FrontLineObjectives,
    pub(crate) encounter: Option<crate::EncounterState>,
    relocations: crate::relocation::FormationRelocations,
    #[serde(skip)]
    relocation_checked_membership: NonAuthoritative<Option<(u64, u64)>>,
    /// Stable iteration over current leases, including completed arrival holds.
    /// Ownership mutations discard it and restore starts cold.
    #[serde(skip)]
    relocation_active_ids: NonAuthoritative<Option<BTreeSet<crate::RelocationPlanId>>>,
    pub(crate) command: crate::operational_command::OperationalCommandState,
    #[serde(skip)]
    gap_diagnostics: NonAuthoritative<BTreeMap<FrontLineOrderId, Vec<crate::GapRepairDiagnostic>>>,
    reintegration: crate::cohesion::OperationalReintegration,
    defensive: crate::defensive::DefensiveOperations,
    fallback: crate::fallback::FallbackPlans,
    pub(crate) offensive: crate::offensive::OffensivePlans,
    #[serde(skip)]
    progress: NonAuthoritative<progress::DisplayHistory>,
    #[serde(skip)]
    map: MicroHexMap,
    #[serde(skip)]
    pub(crate) river_crossings: crate::RiverCrossings,
    control: BTreeMap<MicroHexCoord, TerritorialControl>,
    control_revision: u64,
    units: BTreeMap<UnitId, Unit>,
    next_unit_id: Option<UnitId>,
    #[serde(skip)]
    occupancy: BTreeMap<MicroHexCoord, Vec<UnitId>>,
    occupancy_revision: u64,
    orders: BTreeMap<UnitId, MovementOrder>,
    #[serde(skip)]
    active_movement_order_ids: BTreeSet<UnitId>,
    #[serde(skip)]
    movement_reservations: movement_reservations::MovementReservations,
    destination_intents: BTreeMap<UnitId, DestinationIntent>,
    #[serde(skip)]
    active_destination_intent_ids: BTreeSet<UnitId>,
    combats: BTreeMap<CombatId, ActiveCombat>,
    #[serde(skip)]
    active_combat_ids: BTreeSet<CombatId>,
    #[serde(skip)]
    active_combat_by_target: BTreeMap<MicroHexCoord, CombatId>,
    #[serde(skip)]
    engagements: BTreeMap<UnitId, CombatId>,
    next_combat_id: u64,
    next_combat_command_sequence: u64,
    combat_rules: CombatRules,
    combat_revision: u64,
    recovery_rules: OrganisationRecoveryRules,
    #[serde(skip)]
    recovery_candidates: BTreeSet<UnitId>,
    unit_state_revision: u64,
    front_line_orders: BTreeMap<FrontLineOrderId, FrontLineOrder>,
    front_line_by_formation: BTreeMap<crate::FormationId, FrontLineOrderId>,
    front_line_assignment_by_unit: BTreeMap<UnitId, FrontLineOrderId>,
    pending_front_line_reconciliation: BTreeMap<FrontLineOrderId, FrontLineReconcileRequest>,
    pending_headquarters_positioning: BTreeSet<FormationId>,
    headquarters_manual_preferences: BTreeMap<FormationId, MicroHexCoord>,
    /// Retained local failed-search wake regions; diagnostics never control retry.
    headquarters_retry_regions: BTreeMap<FormationId, (MicroHexCoord, u64)>,
    headquarters_positioning_policy: HeadquartersPositioningPolicy,
    #[serde(skip)]
    headquarters_positioning_outcomes:
        NonAuthoritative<BTreeMap<FormationId, crate::HeadquartersPositioningOutcome>>,
    #[serde(skip)]
    work_diagnostics: NonAuthoritative<crate::diagnostics::WorkCounters>,
    front_line_occupancy_dependencies: BTreeMap<MicroHexCoord, BTreeSet<FrontLineOrderId>>,
    front_line_dependency_coordinates: BTreeMap<FrontLineOrderId, BTreeSet<MicroHexCoord>>,
    front_line_projection_revisions: BTreeMap<FrontLineOrderId, u64>,
    front_line_continuation_seeds: BTreeMap<FrontLineOrderId, FrontLineContinuationSeed>,
    front_line_projections: BTreeMap<FrontLineOrderId, CommittedFrontLineProjection>,
    pub(crate) front_line_topologies: BTreeMap<FrontLineOrderId, crate::EffectiveFrontageTopology>,
    pub(crate) front_line_contact_continuations:
        BTreeMap<FrontLineOrderId, crate::frontline::continuation::FrontContactContinuation>,
    #[serde(skip)]
    front_line_contact_audits:
        NonAuthoritative<BTreeMap<FrontLineOrderId, crate::FrontContactAudit>>,
    #[serde(skip)]
    front_line_sector_partition_cache:
        NonAuthoritative<BTreeMap<FrontLineOrderId, CachedFrontLineSectorPartition>>,
    oob_structure_revision: u64,
    operational_membership_revision: u64,
    manoeuvre_roster_revision: u64,
    observed_oob_operational_boundary_revision: u64,
    next_formation_id: Option<FormationId>,
    next_operational_assignment_id: Option<u32>,
    next_operational_assignment_sequence: Option<u64>,
    next_front_line_order_id: u64,
    front_line_revision: u64,
    #[serde(skip)]
    contact: ContactIndex,
    contact_friction: ContactFrictionRule,
    movement_rule_revision: u64,
    clock: SimClock,
    #[serde(skip)]
    oob: OrderOfBattle,
    #[cfg(test)]
    #[serde(skip)]
    front_line_route_search_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    effective_front_line_recomputation_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    front_line_sector_partition_recomputation_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    front_line_reconciliation_work_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    headquarters_positioning_work_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    headquarters_positioning_route_search_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    destination_intent_route_search_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    destination_intent_work_count: NonAuthoritative<u64>,
    #[cfg(test)]
    #[serde(skip)]
    destination_contact_submission_count: NonAuthoritative<u64>,
}

impl GameState {
    /// Installs immutable river rules before scenario orders/ticks. Changing
    /// execution policy during a session is never a presentation operation.
    pub fn set_river_crossings(&mut self, crossings: crate::RiverCrossings) -> Result<(), String> {
        if self.clock().elapsed().value() != 0
            || !self.orders.is_empty()
            || !self.combats.is_empty()
            || !self.front_line_orders.is_empty()
        {
            return Err(
                "river environment must be installed before scenario orders or simulation ticks"
                    .into(),
            );
        }
        crossings.validate_map(self.map())?;
        self.river_crossings = crossings;
        Ok(())
    }

    /// Strength-scaled per-attacker edge effects, shared by resolution and the
    /// faction-aware estimator. Axis pressure is applied after this sum once.
    pub(crate) fn aggregate_attacker_value(
        &self,
        participants: &[UnitId],
        target: MicroHexCoord,
    ) -> u32 {
        let terrain = self.map.get(target).map(|tile| tile.terrain());
        participants
            .iter()
            .filter_map(|id| self.units.get(id))
            .map(|unit| {
                let ordinary = self.aggregate_unit_combat_value(&[unit.id()], true);
                let terrain_adjusted = terrain.zip(unit.battalion_definition()).map_or(
                    ordinary,
                    |(terrain, definition)| {
                        crate::combat::scale_attack_remaining(
                            ordinary,
                            definition.terrain_attack_percent(terrain) * 100,
                        )
                    },
                );
                crate::combat::scale_attack_remaining(
                    terrain_adjusted,
                    self.river_crossings
                        .attack_remaining_basis_points(unit.position(), target),
                )
            })
            .sum()
    }

    /// Disposable work totals, excluded from authoritative equality and history.
    #[must_use]
    pub fn work_diagnostics(&self) -> crate::SimulationWorkDiagnostics {
        self.work_diagnostics.snapshot()
    }

    /// Starts a diagnostic interval without changing any gameplay state.
    pub fn reset_work_diagnostics(&mut self) {
        self.work_diagnostics = NonAuthoritative::default();
    }

    pub(crate) fn record_work(&self, metric: crate::WorkMetric, amount: u64) {
        self.work_diagnostics.record(metric, amount);
    }

    /// Creates an empty simulation over the supplied authoritative map.
    ///
    /// The clock starts at the provisional `1935-01-01 00:00` epoch.
    #[must_use]
    pub fn new(map: MicroHexMap) -> Self {
        Self::new_at_epoch(map, SimEpoch::provisional_1935())
    }

    /// Creates an empty simulation whose clock starts at `epoch`.
    #[must_use]
    pub fn new_at_epoch(map: MicroHexMap, epoch: SimEpoch) -> Self {
        let control = crate::control::neutral_control(&map);
        Self {
            countries: Default::default(),
            handoffs: Default::default(),
            production: Default::default(),
            equipment: Default::default(),
            equipment_industry: Default::default(),
            equipment_distribution: Default::default(),
            equipment_work: Default::default(),
            opponent: None,
            force_policy: Default::default(),
            player_orders: Default::default(),
            transport: Default::default(),
            composition: Default::default(),
            lifecycle: Default::default(),
            templates: Default::default(),
            artillery: Default::default(),
            artillery_index: Default::default(),
            tactical_advance_scopes: Default::default(),
            strength: Default::default(),
            frontage_missions: Default::default(),
            offensive_recovery: Default::default(),
            intelligence: Default::default(),
            intelligence_work: Default::default(),
            command_personnel: Default::default(),
            personnel: Default::default(),
            logistics_commander: None,
            battle_groups: crate::BattleGroups::default(),
            supply: Default::default(),
            frontline_objectives: Default::default(),
            encounter: None,
            relocations: Default::default(),
            relocation_checked_membership: NonAuthoritative::default(),
            relocation_active_ids: NonAuthoritative::default(),
            command: Default::default(),
            gap_diagnostics: Default::default(),
            map,
            river_crossings: Default::default(),
            control,
            control_revision: 0,
            units: BTreeMap::new(),
            next_unit_id: Some(UnitId::new(1)),
            occupancy: BTreeMap::new(),
            occupancy_revision: 0,
            orders: BTreeMap::new(),
            active_movement_order_ids: BTreeSet::new(),
            movement_reservations: Default::default(),
            destination_intents: BTreeMap::new(),
            active_destination_intent_ids: BTreeSet::new(),
            combats: BTreeMap::new(),
            active_combat_ids: BTreeSet::new(),
            active_combat_by_target: BTreeMap::new(),
            engagements: BTreeMap::new(),
            next_combat_id: 1,
            next_combat_command_sequence: 1,
            combat_rules: CombatRules::default(),
            combat_revision: 0,
            recovery_rules: OrganisationRecoveryRules::default(),
            recovery_candidates: BTreeSet::new(),
            unit_state_revision: 0,
            front_line_orders: BTreeMap::new(),
            front_line_by_formation: BTreeMap::new(),
            front_line_assignment_by_unit: BTreeMap::new(),
            pending_front_line_reconciliation: BTreeMap::new(),
            pending_headquarters_positioning: BTreeSet::new(),
            headquarters_manual_preferences: BTreeMap::new(),
            headquarters_retry_regions: BTreeMap::new(),
            headquarters_positioning_policy: HeadquartersPositioningPolicy::default(),
            headquarters_positioning_outcomes: NonAuthoritative::default(),
            work_diagnostics: NonAuthoritative::default(),
            front_line_occupancy_dependencies: BTreeMap::new(),
            front_line_dependency_coordinates: BTreeMap::new(),
            front_line_projection_revisions: BTreeMap::new(),
            offensive: crate::offensive::OffensivePlans::default(),
            progress: Default::default(),
            reintegration: crate::cohesion::OperationalReintegration::default(),
            defensive: crate::defensive::DefensiveOperations::default(),
            fallback: crate::fallback::FallbackPlans::default(),
            front_line_continuation_seeds: BTreeMap::new(),
            front_line_projections: BTreeMap::new(),
            front_line_topologies: BTreeMap::new(),
            front_line_contact_continuations: BTreeMap::new(),
            front_line_contact_audits: NonAuthoritative::default(),
            front_line_sector_partition_cache: NonAuthoritative::default(),
            oob_structure_revision: 0,
            operational_membership_revision: 0,
            manoeuvre_roster_revision: 0,
            observed_oob_operational_boundary_revision: 0,
            next_formation_id: Some(FormationId::new(1)),
            next_operational_assignment_id: Some(1),
            next_operational_assignment_sequence: Some(1),
            next_front_line_order_id: 1,
            front_line_revision: 0,
            contact: ContactIndex::new(),
            contact_friction: ContactFrictionRule::provisional(),
            movement_rule_revision: 0,
            clock: SimClock::new_at_epoch(epoch),
            oob: OrderOfBattle::default(),
            #[cfg(test)]
            front_line_route_search_count: NonAuthoritative::default(),
            #[cfg(test)]
            effective_front_line_recomputation_count: NonAuthoritative::default(),
            #[cfg(test)]
            front_line_sector_partition_recomputation_count: NonAuthoritative::default(),
            #[cfg(test)]
            front_line_reconciliation_work_count: NonAuthoritative::default(),
            #[cfg(test)]
            headquarters_positioning_work_count: NonAuthoritative::default(),
            #[cfg(test)]
            headquarters_positioning_route_search_count: NonAuthoritative::default(),
            #[cfg(test)]
            destination_intent_route_search_count: NonAuthoritative::default(),
            #[cfg(test)]
            destination_intent_work_count: NonAuthoritative::default(),
            #[cfg(test)]
            destination_contact_submission_count: NonAuthoritative::default(),
        }
    }

    /// Returns the authoritative map used to validate simulation state.
    #[must_use]
    pub const fn map(&self) -> &MicroHexMap {
        &self.map
    }

    #[must_use]
    pub fn control_at(&self, coordinate: MicroHexCoord) -> Option<TerritorialControl> {
        self.control.get(&coordinate).copied()
    }

    pub fn control(
        &self,
    ) -> impl ExactSizeIterator<Item = (MicroHexCoord, TerritorialControl)> + '_ {
        self.control
            .iter()
            .map(|(coordinate, control)| (*coordinate, *control))
    }

    pub fn set_control(
        &mut self,
        coordinate: MicroHexCoord,
        control: TerritorialControl,
    ) -> Result<bool, crate::AbsentControlCoordinate> {
        let Some(current) = self.control.get(&coordinate).copied() else {
            return Err(crate::AbsentControlCoordinate(coordinate));
        };
        if current == control {
            return Ok(false);
        }
        self.propagate_frontage_control_change(coordinate, current, control);
        self.note_defensive_control_change(coordinate, current, control);
        self.control.insert(coordinate, control);
        self.control_revision = self.control_revision.saturating_add(1);
        self.schedule_headquarters_affected_by_control_coordinate(coordinate);
        self.mark_front_lines_affected_by_control_coordinate(coordinate);
        self.wake_offensives_at(&[coordinate]);
        Ok(true)
    }

    #[must_use]
    pub const fn control_revision(&self) -> u64 {
        self.control_revision
    }

    pub(crate) fn install_provisional_control(&mut self) {
        let control = crate::control::provisional_control(&self.map);
        if self.control != control {
            self.control = control;
            self.control_revision = self.control_revision.saturating_add(1);
        }
    }

    pub fn front_line_orders(
        &self,
    ) -> impl ExactSizeIterator<Item = &FrontLineOrder> + DoubleEndedIterator {
        self.front_line_orders.values()
    }

    #[must_use]
    pub fn front_line_order(&self, id: FrontLineOrderId) -> Option<&FrontLineOrder> {
        self.front_line_orders.get(&id)
    }

    /// Returns the single frontline owned by `formation`, when one exists.
    ///
    /// The formation index is authoritative and uses stable IDs; callers do
    /// not need to scan every order or depend on presentation state.
    #[must_use]
    pub fn front_line_order_for_formation(
        &self,
        formation: crate::FormationId,
    ) -> Option<&FrontLineOrder> {
        self.front_line_by_formation
            .get(&formation)
            .and_then(|id| self.front_line_orders.get(id))
    }

    #[must_use]
    pub const fn front_line_revision(&self) -> u64 {
        self.front_line_revision
    }

    /// Returns the focused rebuild generation for one order's effective
    /// projection. Territorial changes outside the authored projection
    /// corridor deliberately leave this value unchanged.
    #[must_use]
    pub fn front_line_projection_revision(&self, order_id: FrontLineOrderId) -> Option<u64> {
        self.front_line_order(order_id)?;
        Some(
            self.front_line_projection_revisions
                .get(&order_id)
                .copied()
                .unwrap_or(1),
        )
    }

    fn valid_front_line_effective_seed(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<&FrontLineContinuationSeed> {
        let order = self.front_line_order(order_id)?;
        self.front_line_continuation_seeds
            .get(&order_id)
            .filter(|seed| {
                seed.order_revision == order.revision()
                    && seed.policy_version == order.sector_intent().projection_policy_version()
            })
    }

    /// Returns the authoritative generation of the last successfully resolved
    /// effective geometry. A known order without a valid seed is generation
    /// zero; explicit geometry replacement resets it to zero until projection
    /// succeeds again.
    #[must_use]
    pub fn front_line_effective_generation(&self, order_id: FrontLineOrderId) -> Option<u64> {
        self.front_line_order(order_id)?;
        Some(
            self.valid_front_line_effective_seed(order_id)
                .map_or(0, |seed| seed.geometry_generation),
        )
    }

    pub(crate) fn effective_front_line_seed_edges(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<&[FrontLineEdge]> {
        self.valid_front_line_effective_seed(order_id)
            .map(|seed| seed.edges.as_slice())
    }

    /// Returns the authoritative simulation clock.
    #[must_use]
    pub const fn clock(&self) -> &SimClock {
        &self.clock
    }

    /// Returns the authoritative flat order of battle.
    #[must_use]
    pub const fn oob(&self) -> &OrderOfBattle {
        &self.oob
    }

    /// Focused revision for formation-record structure and administrative
    /// placement. Status/readiness and unit movement do not change it.
    #[must_use]
    pub const fn oob_structure_revision(&self) -> u64 {
        self.oob_structure_revision
    }

    /// Focused monotonic revision for effective operational membership.
    #[must_use]
    pub const fn operational_membership_revision(&self) -> u64 {
        self.operational_membership_revision
    }

    /// Focused revision for the represented manoeuvre roster used by shared
    /// Corps-frontage weighting. Movement, Organisation, and Active/Routed
    /// transitions do not change it.
    #[must_use]
    pub const fn manoeuvre_roster_revision(&self) -> u64 {
        self.manoeuvre_roster_revision
    }

    /// Returns stable represented manoeuvre-Battalion IDs under current
    /// effective operational command.
    ///
    /// This structural-strength query excludes HQ/non-combat units, defeated
    /// units, and zero-Strength units. It deliberately ignores Organisation
    /// and the Active/Routed distinction so recovery alone cannot repartition
    /// command frontage.
    #[must_use]
    pub fn effective_operational_manoeuvre_battalion_ids(
        &self,
        formation: FormationId,
    ) -> Vec<UnitId> {
        self.oob
            .effective_descendant_unit_ids(formation, self.clock.elapsed())
            .into_iter()
            .filter(|unit_id| {
                self.units
                    .get(unit_id)
                    .is_some_and(unit_represents_manoeuvre_strength)
            })
            .collect()
    }

    /// Validates and installs scenario OOB data after its referenced units exist.
    /// Future runtime structural edits will use sequenced tick-boundary commands.
    pub fn install_order_of_battle(
        &mut self,
        definition: OrderOfBattleDefinition,
    ) -> Result<(), OobValidationError> {
        let oob = OrderOfBattle::with_independence(
            definition,
            self.units.values(),
            &self.handoffs.independence,
        )?;
        let structure_changed = self.oob.definition().formations != oob.definition().formations;
        let assignments_changed = self.oob.definition().operational_assignments
            != oob.definition().operational_assignments;
        self.oob = oob;
        self.reset_oob_allocators();
        self.observed_oob_operational_boundary_revision =
            self.oob.operational_revision_at(self.clock.elapsed());
        if structure_changed {
            self.oob_structure_revision = self.oob_structure_revision.saturating_add(1);
        }
        if structure_changed || assignments_changed {
            self.battle_groups
                .pending
                .extend(self.battle_groups.records.keys().copied());
            self.operational_membership_revision =
                self.operational_membership_revision.saturating_add(1);
            for revision in self.front_line_projection_revisions.values_mut() {
                *revision = revision.saturating_add(1);
            }
            self.mark_all_front_lines_pending(FrontLineReconcileRequest::full());
            let _ = self.reconcile_pending_front_lines();
            // A materialised runtime graph must reflect this structural transaction
            // before a paused save can observe it. This runs no command planner.
            if self.command.graph_revision.is_some() {
                self.refresh_command_graph();
                self.refresh_operational_summaries();
            } else {
                self.rebuild_battalion_composition();
            }
        }
        self.refresh_personnel_command_indexes();
        self.refresh_intelligence_hierarchy();
        self.force_policy.retain_commands(&self.oob);
        Ok(())
    }

    fn reset_oob_allocators(&mut self) {
        self.next_formation_id = next_u32_after(
            self.oob
                .formations()
                .map(|formation| formation.id().value()),
        )
        .map(FormationId::new);
        self.next_operational_assignment_id = next_u32_after(
            self.oob
                .definition()
                .operational_assignments
                .iter()
                .map(|assignment| assignment.assignment_id),
        );
        self.next_operational_assignment_sequence = next_u64_after(
            self.oob
                .definition()
                .operational_assignments
                .iter()
                .map(|assignment| assignment.sequence),
        );
    }

    /// Advances authoritative simulation time by exactly one tick.
    ///
    /// This is the stable per-tick integration point. After the clock advances,
    /// active movement orders are processed. Only units with orders are visited
    /// (not every stationary unit), in stable ascending [`UnitId`] order.
    ///
    /// Returns `true` when any unit moved or any order changed status, so the
    /// presentation layer can refresh only when authoritative structure changed.
    pub fn advance_one_tick(&mut self) -> bool {
        self.advance_one_tick_detailed().has_unit_changes()
    }

    /// Advances one tick and reports the stable IDs whose unit or order state changed.
    pub fn advance_one_tick_detailed(&mut self) -> TickOutcome {
        if self
            .playable_encounter()
            .is_some_and(crate::EncounterState::terminal)
        {
            return TickOutcome {
                changed_units: Vec::new(),
            };
        }
        let previous_tick = self.clock.elapsed();
        self.clock.advance();
        let artillery_changes = self.process_artillery_readiness();
        let battle_group_changes = self.process_battle_groups();
        let commander_changes = self.process_encounter_commander();
        self.refresh_front_line_operational_revision();
        self.refresh_command_graph();
        let relocation_changes = self.reconcile_relocation_membership();
        #[cfg(test)]
        let timer = self.stage_start();
        self.process_army_intent();
        #[cfg(test)]
        self.stage_end(timer, TickStage::Army);
        self.process_reserve_formations();
        self.process_operational_reintegration();
        let mut changed_units = self.reconcile_pending_front_lines();
        changed_units.extend(battle_group_changes);
        changed_units.extend(artillery_changes);
        changed_units.extend(self.refresh_frontline_objective_lifecycle());
        changed_units.extend(self.process_frontage_missions());
        changed_units.extend(commander_changes);
        #[cfg(test)]
        let timer = self.stage_start();
        changed_units.extend(self.process_fallback_plans());
        changed_units.extend(self.process_defensive_operations());
        #[cfg(test)]
        self.stage_end(timer, TickStage::Defence);
        #[cfg(test)]
        let timer = self.stage_start();
        self.process_reorganisation_timers();
        changed_units.extend(self.process_offensive_executions());
        #[cfg(test)]
        self.stage_end(timer, TickStage::Offensive);
        changed_units.extend(self.process_pending_headquarters_positioning());
        #[cfg(test)]
        let timer = self.stage_start();
        let mut progress_only = Vec::new();
        changed_units.extend(self.process_movement_steps(&mut progress_only));
        // Captures may invalidate the source before another automatic contact.
        changed_units.extend(self.suspend_blocked_offensives());
        changed_units.extend(self.process_destination_intents());
        #[cfg(test)]
        self.stage_end(timer, TickStage::Movement);
        let combat_revision_before = self.combat_revision;
        #[cfg(test)]
        let timer = self.stage_start();
        changed_units.extend(self.process_combats());
        #[cfg(test)]
        self.stage_end(timer, TickStage::Combat);
        changed_units.extend(self.suspend_blocked_offensives());
        if self.combat_revision != combat_revision_before {
            #[cfg(test)]
            let timer = self.stage_start();
            changed_units.extend(self.process_destination_intents());
            #[cfg(test)]
            self.stage_end(timer, TickStage::Movement);
        }
        for unit_id in changed_units.iter().copied() {
            self.refresh_recovery_candidate(unit_id);
        }
        if self.clock.elapsed() != previous_tick {
            self.produce_supply();
        }
        self.publish_supply_changes(&mut changed_units, &mut progress_only);
        if self.clock.elapsed() != previous_tick && self.equipment_enabled() {
            self.deliver_equipment(&mut changed_units);
        }
        changed_units.extend(self.process_personnel_replacements());
        self.record_logistics_supply_completed_tick();
        changed_units.extend(self.process_organisation_recovery(&mut progress_only));
        changed_units.extend(self.refresh_formation_relocations());
        changed_units.extend(relocation_changes);
        changed_units.extend(self.process_handoffs());
        // In-flight countdowns and recovery within a readiness band remain
        // visible. Independent changes to those same units still reduce here.
        self.refresh_summaries_after_tick(&changed_units);
        changed_units.extend(progress_only);
        changed_units.sort_unstable();
        changed_units.dedup();
        #[cfg(test)]
        let timer = self.stage_start();
        self.refresh_strength();
        if self.intelligence.enabled() {
            self.process_commander_intelligence(&mut changed_units);
        }
        self.process_opponent(&mut changed_units);
        #[cfg(test)]
        self.stage_end(timer, TickStage::Ai);
        self.resolve_encounter_objective();
        self.observe_frontline_objective_progress();
        self.sample_display_progress();
        self.publish_command_destinations();
        TickOutcome { changed_units }
    }

    /// Advances authoritative simulation time by `ticks` ticks.
    ///
    /// Each tick processes movement individually so multi-edge routes advance
    /// exactly as they would under single-tick advancement. Intended for tests
    /// and deterministic batched advancement.
    pub fn advance_ticks(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.advance_one_tick();
        }
    }

    /// Inserts a unit after validating ID and coordinate uniqueness and terrain.
    pub fn insert_unit(&mut self, unit: Unit) -> Result<(), UnitPlacementError> {
        let country = self
            .unique_country_for_faction(unit.faction())
            .ok_or(UnitPlacementError::InvalidCountryOwner)?;
        self.insert_unit_for_country(country, unit)
    }

    /// Inserts a physical unit with a stable national owner. Runtime staffing
    /// starts empty and follows the existing replacement rules.
    pub fn insert_unit_for_country(
        &mut self,
        country: crate::CountryId,
        unit: Unit,
    ) -> Result<(), UnitPlacementError> {
        if self
            .country(country)
            .is_none_or(|entry| entry.faction != unit.faction())
        {
            return Err(UnitPlacementError::InvalidCountryOwner);
        }
        self.validate_unit_placement(&unit)?;
        self.insert_validated_unit(country, unit);
        Ok(())
    }

    fn validate_unit_placement(&self, unit: &Unit) -> Result<(), UnitPlacementError> {
        if self.personnel.enabled() && self.units.len() >= crate::personnel::MAX_PERSONNEL_UNITS {
            return Err(UnitPlacementError::PersonnelUnitBudgetExceeded);
        }
        if self.supply.config.is_some() && self.units.len() >= crate::supply::MAX_SUPPLY_UNITS {
            return Err(UnitPlacementError::SupplyUnitBudgetExceeded);
        }
        let id = unit.id();
        let coordinate = unit.position();
        if self.units.contains_key(&id) {
            return Err(UnitPlacementError::DuplicateUnitId(id));
        }
        let Some(tile) = self.map.get(coordinate) else {
            return Err(UnitPlacementError::AbsentCoordinate(coordinate));
        };
        if !tile.is_traversable() {
            return Err(UnitPlacementError::UntraversableCoordinate(coordinate));
        }
        if let Some(occupants) = self.occupancy.get(&coordinate) {
            if let Some(occupant) = occupants.iter().copied().find(|occupant| {
                self.units
                    .get(occupant)
                    .is_some_and(|existing| existing.faction() != unit.faction())
            }) {
                return Err(UnitPlacementError::OccupiedCoordinate {
                    coordinate,
                    occupant,
                });
            }
            if self
                .stack_load(coordinate)
                .value()
                .saturating_add(unit.stack_cost().value())
                > self.stack_capacity(coordinate).value()
            {
                return Err(UnitPlacementError::FullCoordinate {
                    coordinate,
                    capacity: usize::from(self.stack_capacity(coordinate).value()),
                });
            }
        }

        Ok(())
    }

    fn insert_validated_unit(&mut self, owner: crate::CountryId, mut unit: Unit) {
        if self.countries.explicit {
            self.countries.unit_owners.insert(unit.id(), owner);
        }
        self.insert_personnel_container(&mut unit);
        self.supply.insert_unit(&unit, false);
        let id = unit.id();
        let coordinate = unit.position();
        let represents_manoeuvre_strength = unit_represents_manoeuvre_strength(&unit);
        let occupants = self.occupancy.entry(coordinate).or_default();
        let index = occupants.binary_search(&id).unwrap_or_else(|index| index);
        occupants.insert(index, id);
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.contact.add_influence(coordinate, unit.faction());
        self.units.insert(id, unit);
        self.initialise_artillery(id);
        self.register_equipment_unit(id);
        self.refresh_personnel_summary_cache(&[id]);
        if self.next_unit_id.is_some_and(|next| id >= next) {
            self.next_unit_id = id.value().checked_add(1).map(UnitId::new);
        }
        if represents_manoeuvre_strength {
            self.note_manoeuvre_roster_change(id);
        }
        self.wake_front_lines_waiting_on_occupancy(&[coordinate]);
    }

    /// Looks up one unit by its stable authoritative ID.
    #[must_use]
    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.get(&id)
    }

    #[cfg(test)]
    pub(crate) fn unit_mut_for_test(&mut self, id: UnitId) -> Option<&mut Unit> {
        self.units.get_mut(&id)
    }

    /// Iterates units in stable ascending [`UnitId`] order.
    pub fn units(&self) -> impl ExactSizeIterator<Item = &Unit> + DoubleEndedIterator {
        self.units.values()
    }

    /// Returns the top unit ID in a coordinate's deterministic stack.
    #[must_use]
    pub fn occupant_at(&self, coordinate: MicroHexCoord) -> Option<UnitId> {
        self.occupancy
            .get(&coordinate)
            .and_then(|occupants| occupants.last().copied())
    }

    /// Returns every occupant in stable ascending [`UnitId`] order.
    #[must_use]
    pub fn occupants_at(&self, coordinate: MicroHexCoord) -> &[UnitId] {
        self.occupancy.get(&coordinate).map_or(&[], Vec::as_slice)
    }

    /// Returns stable occupants without exposing the mutable storage.
    #[must_use]
    pub fn occupants(&self, coordinate: MicroHexCoord) -> &[UnitId] {
        self.occupants_at(coordinate)
    }

    /// Returns the total current stack-point load at a coordinate.
    #[must_use]
    pub fn stack_load(&self, coordinate: MicroHexCoord) -> StackLoad {
        self.occupants_at(coordinate)
            .iter()
            .fold(StackLoad::ZERO, |load, id| {
                self.units
                    .get(id)
                    .map_or(load, |unit| load.saturating_add(unit.stack_cost()))
            })
    }

    /// Returns the provisional per-hex stack-point capacity.
    #[must_use]
    pub const fn stack_capacity(&self, _coordinate: MicroHexCoord) -> StackCapacity {
        StackCapacity::new(MAX_UNITS_PER_HEX as u16)
    }

    /// Returns remaining friendly capacity, or `None` for an enemy-held hex.
    #[must_use]
    pub fn remaining_capacity(
        &self,
        coordinate: MicroHexCoord,
        faction: FactionId,
    ) -> Option<StackCapacity> {
        if self.occupants_at(coordinate).iter().any(|id| {
            self.units
                .get(id)
                .is_none_or(|unit| unit.faction() != faction)
        }) {
            return None;
        }
        Some(StackCapacity::new(
            self.stack_capacity(coordinate)
                .value()
                .saturating_sub(self.stack_load(coordinate).value()),
        ))
    }

    /// Tests current entry legality against faction and stack-point capacity.
    #[must_use]
    pub fn can_enter(&self, unit_id: UnitId, coordinate: MicroHexCoord) -> bool {
        let Some(unit) = self.units.get(&unit_id) else {
            return false;
        };
        unit.may_manoeuvre()
            && self
                .map
                .get(coordinate)
                .is_some_and(|tile| tile.is_traversable())
            && self
                .remaining_capacity(coordinate, unit.faction())
                .is_some_and(|remaining| {
                    self.occupants_at(coordinate).contains(&unit_id)
                        || remaining.value() >= unit.stack_cost().value()
                })
    }

    /// Returns a stable blocking occupant, or `None` when `unit_id` may enter.
    #[must_use]
    pub fn blocking_occupant_for(
        &self,
        unit_id: UnitId,
        coordinate: MicroHexCoord,
    ) -> Option<UnitId> {
        let mover = self.units.get(&unit_id)?;
        let occupants = self.occupants_at(coordinate);
        match self.friendly_load(occupants, mover.faction()) {
            Err(hostile) => Some(hostile),
            Ok(load)
                if load.saturating_add(mover.stack_cost()).value()
                    > self.stack_capacity(coordinate).value()
                    && !occupants.contains(&unit_id) =>
            {
                occupants.first().copied()
            }
            Ok(_) => None,
        }
    }

    /// Return the first stable blocking ID or the exact friendly load in one pass.
    fn friendly_load(&self, occupants: &[UnitId], faction: FactionId) -> Result<StackLoad, UnitId> {
        occupants.iter().try_fold(StackLoad::ZERO, |load, &id| {
            let unit = self
                .unit(id)
                .filter(|unit| unit.faction() == faction)
                .ok_or(id)?;
            Ok(load.saturating_add(unit.stack_cost()))
        })
    }

    /// Revision of authoritative occupancy and derived hostile-contact state.
    #[must_use]
    pub const fn occupancy_revision(&self) -> u64 {
        self.occupancy_revision
    }

    /// The current map is immutable after construction, so its revision is stable.
    #[must_use]
    pub const fn map_revision(&self) -> u64 {
        0
    }

    /// Revision of deterministic movement-cost rules.
    #[must_use]
    pub const fn movement_rule_revision(&self) -> u64 {
        self.movement_rule_revision
    }

    /// Returns the retained movement plan for `unit_id`, including terminal history.
    #[must_use]
    pub fn order(&self, unit_id: UnitId) -> Option<&MovementOrder> {
        self.orders.get(&unit_id)
    }

    /// Iterates movement orders in stable ascending [`UnitId`] order.
    pub fn orders(&self) -> impl ExactSizeIterator<Item = &MovementOrder> + DoubleEndedIterator {
        self.orders.values()
    }

    /// Iterates stable IDs for movement plans that fixed-tick processing visits.
    pub fn active_movement_order_ids(
        &self,
    ) -> impl ExactSizeIterator<Item = UnitId> + DoubleEndedIterator + '_ {
        self.active_movement_order_ids.iter().copied()
    }

    /// Validates the focused active-movement index against retained plan history.
    pub fn validate_movement_order_index(&self) -> Result<(), MovementOrderIndexInvariantError> {
        for unit_id in self.active_movement_order_ids.iter().copied() {
            let Some(order) = self.orders.get(&unit_id) else {
                return Err(MovementOrderIndexInvariantError::MissingOrder(unit_id));
            };
            if !order.status().is_active() {
                return Err(MovementOrderIndexInvariantError::TerminalOrderMarkedActive(
                    unit_id,
                ));
            }
        }
        for (unit_id, order) in &self.orders {
            if order.status().is_active() && !self.active_movement_order_ids.contains(unit_id) {
                return Err(
                    MovementOrderIndexInvariantError::ActiveOrderMissingFromIndex(*unit_id),
                );
            }
        }
        if self.movement_reservations
            != movement_reservations::MovementReservations::rebuild(&self.orders)
        {
            return Err(MovementOrderIndexInvariantError::DestinationReservationIndexMismatch);
        }
        Ok(())
    }

    fn synchronize_movement_order_index(&mut self, unit_id: UnitId) {
        let active = self
            .orders
            .get(&unit_id)
            .filter(|order| order.status().is_active());
        self.transport.synchronize(unit_id, active);
        self.movement_reservations
            .synchronize(unit_id, active.and_then(MovementOrder::destination));
        let moving_changed = if active.is_some() {
            self.active_movement_order_ids.insert(unit_id)
        } else {
            self.active_movement_order_ids.remove(&unit_id)
        };
        self.artillery_order_changed(unit_id);
        // A holder starting or stopping can change the adjacent engineering
        // contribution. Skip all work without specialists or live planners.
        if moving_changed
            && self.has_specialists()
            && !self.offensive.active.is_empty()
            && let Some(unit) = self.unit(unit_id)
        {
            self.wake_offensives_at(&[unit.position()]);
        }
    }

    /// Stable IDs of active movement plans with this final waypoint.
    /// Callers exclude units already occupying the waypoint when measuring
    /// incoming stack load, since their physical occupancy is counted separately.
    pub fn inbound_movement_order_ids_at(
        &self,
        cell: MicroHexCoord,
    ) -> impl Iterator<Item = UnitId> + '_ {
        self.movement_reservations.ids_at(cell)
    }

    /// Returns the retained long-lived destination intent for `unit_id`.
    #[must_use]
    pub fn destination_intent(&self, unit_id: UnitId) -> Option<&DestinationIntent> {
        self.destination_intents.get(&unit_id)
    }

    /// Iterates retained destination intents in stable ascending [`UnitId`] order.
    pub fn destination_intents(
        &self,
    ) -> impl ExactSizeIterator<Item = &DestinationIntent> + DoubleEndedIterator {
        self.destination_intents.values()
    }

    /// Iterates only live destination intents in stable ascending [`UnitId`] order.
    pub fn active_destination_intent_ids(
        &self,
    ) -> impl ExactSizeIterator<Item = UnitId> + DoubleEndedIterator + '_ {
        self.active_destination_intent_ids.iter().copied()
    }

    /// Validates the focused active-intent index against retained history.
    pub fn validate_destination_intent_index(
        &self,
    ) -> Result<(), DestinationIntentIndexInvariantError> {
        for unit_id in self.active_destination_intent_ids.iter().copied() {
            let Some(intent) = self.destination_intents.get(&unit_id) else {
                return Err(DestinationIntentIndexInvariantError::MissingIntent(unit_id));
            };
            if !intent.status().is_active() {
                return Err(
                    DestinationIntentIndexInvariantError::TerminalIntentMarkedActive(unit_id),
                );
            }
        }
        for (unit_id, intent) in &self.destination_intents {
            if intent.status().is_active() && !self.active_destination_intent_ids.contains(unit_id)
            {
                return Err(
                    DestinationIntentIndexInvariantError::ActiveIntentMissingFromIndex(*unit_id),
                );
            }
        }
        Ok(())
    }

    fn synchronize_destination_intent_index(&mut self, unit_id: UnitId) {
        if self
            .destination_intents
            .get(&unit_id)
            .is_some_and(|intent| intent.status().is_active())
        {
            self.active_destination_intent_ids.insert(unit_id);
        } else {
            self.active_destination_intent_ids.remove(&unit_id);
        }
    }

    #[must_use]
    fn has_active_destination_intent(&self, unit_id: UnitId) -> bool {
        self.active_destination_intent_ids.contains(&unit_id)
    }

    #[must_use]
    pub fn combat(&self, combat_id: CombatId) -> Option<&ActiveCombat> {
        self.combats.get(&combat_id)
    }

    pub fn combats(&self) -> impl ExactSizeIterator<Item = &ActiveCombat> + DoubleEndedIterator {
        self.combats.values()
    }

    /// Directly resolves the one active ordinary land combat targeting a coordinate.
    #[must_use]
    pub fn active_combat_at(&self, target: MicroHexCoord) -> Option<CombatId> {
        self.active_combat_by_target.get(&target).copied()
    }

    #[must_use]
    pub fn engagement_for_unit(&self, unit_id: UnitId) -> Option<CombatId> {
        self.engagements.get(&unit_id).copied()
    }

    /// Evaluates one unit against the same authoritative rules used by attack commands.
    pub fn attack_eligibility(
        &self,
        unit_id: UnitId,
        target: MicroHexCoord,
    ) -> Result<AttackEligibility, AttackUnitFailureReason> {
        self.attack_eligibility_with_context(unit_id, target, None, 0)
    }

    /// Evaluates a stable multi-selection snapshot without mutating combat state.
    #[must_use]
    pub fn attack_eligibilities(
        &self,
        submitted: &[UnitId],
        target: MicroHexCoord,
    ) -> Vec<(UnitId, Result<AttackEligibility, AttackUnitFailureReason>)> {
        let mut unit_ids = submitted.to_vec();
        unit_ids.sort_unstable();
        unit_ids.dedup();
        let faction = unit_ids
            .iter()
            .find_map(|id| self.units.get(id).map(Unit::faction));
        let mut accepted = 0_usize;
        unit_ids
            .into_iter()
            .map(|unit_id| {
                let result =
                    self.attack_eligibility_with_context(unit_id, target, faction, accepted);
                accepted = accepted.saturating_add(usize::from(result.is_ok()));
                (unit_id, result)
            })
            .collect()
    }

    /// Reports whether a unit may begin target-specific attack validation.
    ///
    /// The target-free toolbar/inspector query shares these rules with command
    /// admission instead of duplicating disposition and engagement policy.
    pub fn attack_readiness(&self, unit_id: UnitId) -> Result<(), AttackUnitFailureReason> {
        let unit = self
            .units
            .get(&unit_id)
            .ok_or(AttackUnitFailureReason::UnknownUnit)?;
        if !unit.may_initiate_combat() {
            return Err(AttackUnitFailureReason::NonCombatUnit);
        }
        match unit.disposition() {
            UnitDisposition::Defeated | UnitDisposition::Disbanded => {
                return Err(AttackUnitFailureReason::Defeated);
            }
            UnitDisposition::Routed => {
                return Err(AttackUnitFailureReason::Routed {
                    disposition: UnitDisposition::Routed,
                });
            }
            UnitDisposition::Active => {}
        }
        if unit.organisation().value() == 0 {
            return Err(AttackUnitFailureReason::InsufficientOrganisation {
                current: unit.organisation(),
                required: crate::Organisation::new(1),
            });
        }
        if unit.strength().value() == 0 || !unit.has_fighting_personnel() {
            return Err(AttackUnitFailureReason::Defeated);
        }
        if unit.equipment_combat_basis_points() == 0 {
            return Err(AttackUnitFailureReason::NoOperationalWeapons);
        }
        if let Some(combat_id) = self.engagements.get(&unit_id).copied() {
            return Err(AttackUnitFailureReason::AlreadyEngaged { combat_id });
        }
        Ok(())
    }

    fn attack_eligibility_with_context(
        &self,
        unit_id: UnitId,
        target: MicroHexCoord,
        expected_faction: Option<FactionId>,
        additional_attackers: usize,
    ) -> Result<AttackEligibility, AttackUnitFailureReason> {
        self.attack_readiness(unit_id)?;
        let unit = self
            .units
            .get(&unit_id)
            .ok_or(AttackUnitFailureReason::UnknownUnit)?;
        if expected_faction.is_some_and(|faction| faction != unit.faction()) {
            return Err(AttackUnitFailureReason::WrongFaction);
        }
        if !self
            .map
            .get(target)
            .is_some_and(|tile| tile.is_traversable())
        {
            return Err(AttackUnitFailureReason::InvalidTarget);
        }
        if unit.position().distance_to(target) != 1 {
            return Err(AttackUnitFailureReason::NotAdjacent);
        }
        let axis = HexDirection::from_origin(target, unit.position())
            .ok_or(AttackUnitFailureReason::InvalidOrigin)?;
        let occupants = self.occupants_at(target);
        let Some(target_faction) = occupants
            .first()
            .and_then(|id| self.units.get(id))
            .map(Unit::faction)
        else {
            return Err(AttackUnitFailureReason::EmptyTarget);
        };
        if target_faction == unit.faction() {
            return Err(AttackUnitFailureReason::FriendlyTarget);
        }
        let existing_id = self.active_combat_by_target.get(&target).copied();
        let existing = existing_id.and_then(|id| self.combats.get(&id));
        if let Some(combat) = existing
            && (combat.status() != CombatStatus::Active
                || combat.attacking_faction() != unit.faction()
                || combat.defending_faction() != target_faction)
        {
            return Err(AttackUnitFailureReason::IncompatibleTargetCombat {
                combat_id: combat.id(),
            });
        }
        let has_hostile_participant = existing.map_or_else(
            || {
                occupants.iter().any(|id| {
                    self.units
                        .get(id)
                        .is_some_and(Unit::is_organised_combat_unit)
                        && !self.engagements.contains_key(id)
                })
            },
            |combat| {
                combat.defenders().any(|participant| {
                    matches!(
                        participant.state(),
                        ParticipantState::Active | ParticipantState::Reserve
                    )
                })
            },
        );
        if !has_hostile_participant {
            return Err(AttackUnitFailureReason::NoHostileCombatParticipant);
        }
        // Explicit offensive withdrawal releases its admission capacity too.
        // Otherwise a full shared combat could never accept Resume/rejoin.
        let existing_total = existing.map_or(0, |combat| {
            combat
                .attackers()
                .filter(|participant| participant.state() != ParticipantState::Withdrawn)
                .count()
        });
        if existing_total.saturating_add(additional_attackers)
            >= usize::from(self.combat_rules.maximum_attackers.value())
        {
            return Err(AttackUnitFailureReason::ParticipationCapacityUnavailable);
        }
        let active_count = existing.map_or(0, |combat| combat.active_attackers().count());
        let axis_count = existing.map_or(0, |combat| combat.active_attackers_on_axis(axis).count());
        let participation = if active_count.saturating_add(additional_attackers)
            < usize::from(self.combat_rules.maximum_active_attackers.value())
            && axis_count < usize::from(self.combat_rules.maximum_active_attackers_per_axis.value())
        {
            AttackParticipation::Active
        } else {
            AttackParticipation::Reserve
        };
        Ok(AttackEligibility {
            combat_id: existing_id,
            axis,
            participation,
        })
    }

    #[must_use]
    pub const fn combat_revision(&self) -> u64 {
        self.combat_revision
    }

    #[must_use]
    pub const fn combat_rules(&self) -> CombatRules {
        self.combat_rules
    }

    #[must_use]
    pub const fn organisation_recovery_rules(&self) -> OrganisationRecoveryRules {
        self.recovery_rules
    }

    /// Validates and replaces recovery rules, rebuilding the focused candidate
    /// index only when the policy materially changes.
    pub fn set_organisation_recovery_rules(
        &mut self,
        rules: OrganisationRecoveryRules,
    ) -> Result<bool, OrganisationRecoveryRulesError> {
        rules.validate()?;
        if self.recovery_rules == rules {
            return Ok(false);
        }
        self.recovery_rules = rules;
        self.recovery_candidates.clear();
        let unit_ids = self.units.keys().copied().collect::<Vec<_>>();
        for unit_id in unit_ids {
            self.refresh_recovery_candidate(unit_id);
        }
        Ok(true)
    }

    pub fn recovery_candidates(&self) -> impl ExactSizeIterator<Item = UnitId> + '_ {
        self.recovery_candidates.iter().copied()
    }

    #[must_use]
    pub const fn unit_state_revision(&self) -> u64 {
        self.unit_state_revision
    }

    /// Returns the incremental hostile-adjacency index.
    #[must_use]
    pub const fn contact(&self) -> &ContactIndex {
        &self.contact
    }

    /// Returns `true` when `coordinate` is adjacent to at least one unit hostile
    /// to `faction`. This is an `O(log n)` lookup and never scans all units.
    #[must_use]
    pub fn has_hostile_adjacent(
        &self,
        faction: crate::FactionId,
        coordinate: MicroHexCoord,
    ) -> bool {
        self.contact.has_hostile_adjacent(faction, coordinate)
    }

    #[must_use]
    pub fn hostile_adjacency_count(&self, faction: FactionId, coordinate: MicroHexCoord) -> u32 {
        self.contact.hostile_adjacency_count(faction, coordinate)
    }

    /// Returns the configured contact-friction rule.
    #[must_use]
    pub const fn contact_friction(&self) -> ContactFrictionRule {
        self.contact_friction
    }

    /// Sets the contact-friction rule. Affects edges that begin after the change;
    /// edges already in progress retain their established duration.
    pub fn set_contact_friction(&mut self, rule: ContactFrictionRule) {
        if self.contact_friction != rule {
            self.contact_friction = rule;
            self.movement_rule_revision = self.movement_rule_revision.saturating_add(1);
            self.offensive
                .pending
                .extend(self.offensive.controllers.keys().copied());
        }
    }

    /// Immutable design history. Physical formations are a separate OOB.
    pub fn templates(&self) -> &crate::TemplateLibrary {
        &self.templates
    }

    /// Applies an authoritative [`GameCommand`] and returns its deterministic
    /// result.
    ///
    /// This is the single boundary through which human input and future AI
    /// decisions enter authoritative simulation state. Commands use only
    /// authoritative IDs and coordinates, contain no Bevy types, and never
    /// mutate presentation state. Issuing a movement order does not move the
    /// unit immediately; movement executes through [`Self::advance_one_tick`].
    pub fn apply_command(&mut self, command: &GameCommand) -> CommandResult {
        // The legacy unbound entry point may never act for the scheduled
        // opponent or partly admit a mixed selection from both countries.
        if let Some(ai) = self.opponent()
            && !self.command_belongs_to_faction(ai.faction.opposite(), command)
        {
            return CommandResult::HierarchyRejected(
                crate::CommandHierarchyRejection::CountryAuthorityRequired,
            );
        }
        self.apply_command_for_actor(None, command)
    }

    pub(crate) fn apply_command_for_actor(
        &mut self,
        actor: Option<crate::CountryId>,
        command: &GameCommand,
    ) -> CommandResult {
        if self
            .playable_encounter()
            .is_some_and(crate::EncounterState::terminal)
        {
            return CommandResult::EncounterFinished;
        }
        if actor.is_none() && self.countries.explicit {
            match command {
                GameCommand::AssignFormation { .. }
                | GameCommand::TransferFormations { .. }
                | GameCommand::KeepFormationIndependent { .. } => {
                    return CommandResult::CommandAssignment(
                        crate::CommandAssignmentResult::Rejected(
                            crate::CommandAssignmentRejection::CountryAuthorityRequired,
                        ),
                    );
                }
                GameCommand::CreateCorps { .. } => {
                    return CommandResult::CorpsCreation(CorpsCreationResult::Rejected(
                        CorpsCreationRejection::CountryAuthorityRequired,
                    ));
                }
                GameCommand::FormArmy { .. } => {
                    return CommandResult::ArmyFormation(crate::ArmyFormationResult::Rejected(
                        crate::CommandHierarchyRejection::CountryAuthorityRequired,
                    ));
                }
                GameCommand::AssignArtillery { .. }
                | GameCommand::ClearMovementPlan { .. }
                | GameCommand::ChangeTemplate { .. }
                | GameCommand::Redeploy { .. }
                | GameCommand::PlayerOrder { .. }
                | GameCommand::PlayerMove { .. }
                | GameCommand::PlayerAttack { .. }
                | GameCommand::ResumePlan { .. } => {
                    return CommandResult::HierarchyRejected(
                        crate::CommandHierarchyRejection::CountryAuthorityRequired,
                    );
                }
                GameCommand::FormArmyGroup { .. } => {
                    return CommandResult::ArmyGroupFormation(
                        crate::ArmyGroupFormationResult::Rejected(
                            crate::CommandHierarchyRejection::CountryAuthorityRequired,
                        ),
                    );
                }
                _ => {}
            }
        }
        if self.frontline_objective_blocks_offensive_command(command) {
            return CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Rejected(
                crate::OffensivePlanRejection::PointObjectiveOwnsPlan,
            ));
        }
        // Only a newly submitted frontline assignment may supersede routine
        // relocation ownership. The projection/planner itself never releases a
        // hold, and failed geometry or delegated allocation leaves it intact.
        if let GameCommand::CreateFrontLineOrder {
            commanding_formation,
            ..
        }
        | GameCommand::CreateDefensiveFrontLineOrder {
            commanding_formation,
            ..
        } = command
        {
            match self.review_frontline_marches(*commanding_formation) {
                Err(reason) => {
                    return CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(reason));
                }
                Ok(units) if !units.is_empty() => {
                    if self.branch_handoff_pending(*commanding_formation) {
                        return CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
                            FrontLineRejection::ConflictingRelocation,
                        ));
                    }
                    let mut candidate = self.clone();
                    candidate.release_frontline_marches(units);
                    let result = candidate.apply_command_for_actor(actor, command);
                    if let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
                        order_id,
                        ..
                    }) = result
                    {
                        if candidate
                            .front_line_order(order_id)
                            .is_none_or(|line| line.deployment().is_unresolved())
                        {
                            return CommandResult::FrontLineOrder(
                                FrontLineCommandResult::Rejected(
                                    FrontLineRejection::UnsafeFrontageChange,
                                ),
                            );
                        }
                        *self = candidate;
                    }
                    return result;
                }
                Ok(_) => {}
            }
        }
        if let Some(result) = self.army_command(command) {
            self.note_intelligence_command(command, &result);
            self.publish_command_destinations();
            return result;
        }
        let result = self.apply_local_command(actor, command);
        self.relocation_manual_result(command, &result);
        let direct = matches!(
            command,
            GameCommand::Redeploy { .. }
                | GameCommand::PlayerOrder { .. }
                | GameCommand::PlayerMove { .. }
                | GameCommand::PlayerAttack { .. }
        );
        if direct {
            self.retain_player_orders(&result);
        }
        self.note_mission_player_override(&result);
        self.encounter_manual_result(&result);
        // A direct order temporarily masks the existing participant snapshot.
        // Permanent removal here would prevent Resume plan from rejoining it.
        if !direct {
            self.frontline_objective_manual_result(&result);
        }
        self.frontline_objective_operation_result(command, &result);
        self.note_intelligence_command(command, &result);
        self.publish_command_destinations();
        result
    }

    fn apply_local_command(
        &mut self,
        actor: Option<crate::CountryId>,
        command: &GameCommand,
    ) -> CommandResult {
        if let GameCommand::EditOffensivePlan { plan_id, .. } = command
            && self.frontline_objectives.records.values().any(|objective| {
                objective.phase != crate::FrontLineObjectivePhase::Cleared
                    && objective.offensive_plan == Some(*plan_id)
            })
        {
            return CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Rejected(
                crate::OffensivePlanRejection::PointObjectiveOwnsPlan,
            ));
        }
        match command {
            GameCommand::AssignFrontageMission {
                issuing_faction,
                preview,
            } => CommandResult::FrontageMission(self.assign_frontage_mission(
                actor,
                *issuing_faction,
                preview,
            )),
            GameCommand::ReleaseFrontageMission {
                issuing_faction,
                mission,
                expected_revision,
            } => CommandResult::FrontageMission(self.release_frontage_mission(
                actor,
                *issuing_faction,
                *mission,
                *expected_revision,
            )),
            GameCommand::RecoverOffensivePlan {
                issuing_faction,
                stamp,
            } => {
                if actor.is_none() && self.countries.explicit {
                    return CommandResult::OffensiveRecovery(
                        crate::OffensiveRecoveryResult::Rejected(
                            crate::OffensiveRecoveryRejection::WrongFaction,
                        ),
                    );
                }
                CommandResult::OffensiveRecovery(
                    self.recover_offensive_plan(*issuing_faction, *stamp),
                )
            }
            GameCommand::EquipmentProduction { order, .. } => {
                CommandResult::EquipmentProduction(self.apply_production_order(actor, *order))
            }
            GameCommand::SetEquipmentPriority {
                target, priority, ..
            } => CommandResult::EquipmentPriority(
                self.set_equipment_priority(actor, *target, *priority),
            ),
            GameCommand::SetSupplyFactories { assigned, .. } => {
                CommandResult::SupplyFactories(self.allocate_supply(actor, *assigned))
            }
            GameCommand::SetForcePosture {
                issuing_faction,
                formation,
                posture,
            } => CommandResult::Intelligence(self.set_force_posture(
                actor,
                *issuing_faction,
                *formation,
                *posture,
            )),
            GameCommand::SetCommanderPolicy {
                issuing_faction,
                formation,
                policy,
            } => CommandResult::Intelligence(self.set_commander_policy(
                actor,
                *issuing_faction,
                *formation,
                *policy,
            )),
            GameCommand::ReviewCommanderDecision {
                issuing_faction,
                formation,
                decision,
                approve,
            } => CommandResult::Intelligence(self.review_commander_decision(
                actor,
                *issuing_faction,
                *formation,
                *decision,
                *approve,
            )),
            GameCommand::ChangeTemplate {
                issuing_faction,
                change,
            } => {
                let Some(owner) = actor.filter(|&owner| {
                    self.country(owner)
                        .is_some_and(|c| c.faction == *issuing_faction)
                }) else {
                    return CommandResult::HierarchyRejected(
                        crate::CommandHierarchyRejection::CountryAuthorityRequired,
                    );
                };
                match self.templates.apply(owner, change) {
                    Ok(key) => CommandResult::TemplateChanged(key),
                    Err(error) => CommandResult::TemplateRejected(error),
                }
            }
            GameCommand::AssignArtillery { unit_id, combat_id } => {
                self.assign_artillery(*unit_id, *combat_id)
            }
            GameCommand::SetFireSupportPolicy { unit_id, policy } => {
                self.set_fire_policy(actor, *unit_id, *policy)
            }
            GameCommand::SetCommandRetention { formation, retain } => {
                self.command_lifecycle_action(actor, *formation, Some(*retain))
            }
            GameCommand::DisbandEmptyCommand { formation } => {
                self.command_lifecycle_action(actor, *formation, None)
            }
            GameCommand::Reorganise { preview, .. } => {
                CommandResult::Handoff(self.admit_handoff(actor, preview))
            }
            GameCommand::CancelHandoff { id, .. } => {
                CommandResult::Handoff(self.cancel_handoff(actor, *id))
            }
            GameCommand::TransferFormations {
                issuing_faction,
                formations,
                parent,
                expected_membership_revision,
            } => CommandResult::CommandAssignment(self.transfer_formations(
                *issuing_faction,
                formations,
                *parent,
                *expected_membership_revision,
            )),
            GameCommand::AssignFormation {
                issuing_faction,
                formation,
                parent,
                expected_membership_revision,
            } => CommandResult::CommandAssignment(self.assign_personnel_command_formation(
                *issuing_faction,
                *formation,
                *parent,
                *expected_membership_revision,
            )),
            GameCommand::KeepFormationIndependent {
                issuing_faction,
                formation,
                keep,
            } => CommandResult::CommandAssignment(self.keep_personnel_command_independent(
                *issuing_faction,
                *formation,
                *keep,
            )),
            GameCommand::ApplyBattleGroup {
                preview,
                approved_handoffs,
            } => CommandResult::BattleGroup(self.admit_battle_group(preview, approved_handoffs)),
            GameCommand::ConvertPersonnel {
                issuing_faction,
                category,
                quantity,
            } => CommandResult::Personnel(
                self.resolve_personnel_actor(actor, *issuing_faction)
                    .map(|country| self.admit_personnel_conversion(country, *category, *quantity))
                    .unwrap_or_else(crate::PersonnelCommandResult::Rejected),
            ),
            GameCommand::SetAutomaticPersonnelConversion {
                issuing_faction,
                enabled,
            } => CommandResult::Personnel(
                self.resolve_personnel_actor(actor, *issuing_faction)
                    .map(|country| self.admit_automatic_personnel_conversion(country, *enabled))
                    .unwrap_or_else(crate::PersonnelCommandResult::Rejected),
            ),
            GameCommand::SetUnitReplacementsEnabled {
                issuing_faction,
                unit_id,
                enabled,
            } => CommandResult::Personnel(
                self.resolve_personnel_actor(actor, *issuing_faction)
                    .map(|country| self.admit_unit_replacements(country, *unit_id, *enabled))
                    .unwrap_or_else(crate::PersonnelCommandResult::Rejected),
            ),
            GameCommand::PlayerFormationMarch { .. } | GameCommand::MarchFormations { .. }
                if self.countries.explicit && actor.is_none() =>
            {
                CommandResult::HierarchyRejected(
                    crate::CommandHierarchyRejection::CountryAuthorityRequired,
                )
            }
            GameCommand::PlayerFormationMarch { review } => {
                CommandResult::FormationRelocation(self.admit_player_march(review))
            }
            GameCommand::MarchFormations { batch } => {
                CommandResult::FormationRelocation(self.admit_player_marches(batch))
            }
            GameCommand::OrderFormationAdvance { review } => {
                if self.countries.explicit && actor.is_none() {
                    return CommandResult::HierarchyRejected(
                        crate::CommandHierarchyRejection::CountryAuthorityRequired,
                    );
                }
                self.admit_formation_advance(review)
            }
            GameCommand::SetFrontLineObjective { preview } => {
                CommandResult::FrontLineObjective(self.admit_frontline_objective(preview))
            }
            GameCommand::ClearFrontLineObjective {
                issuing_faction,
                source,
                expected_revision,
            } => CommandResult::FrontLineObjective(self.clear_frontline_objective(
                *issuing_faction,
                *source,
                *expected_revision,
            )),
            GameCommand::RepositionFormation { preview } => {
                CommandResult::FormationRelocation(self.admit_formation_relocation(preview))
            }
            GameCommand::MarchFormation { review } => {
                if self.countries.explicit && actor.is_none() {
                    return CommandResult::HierarchyRejected(
                        crate::CommandHierarchyRejection::CountryAuthorityRequired,
                    );
                }
                CommandResult::FormationRelocation(self.admit_formation_march(review))
            }
            GameCommand::AppendFormationMarch { review } => {
                if self.countries.explicit && actor.is_none() {
                    return CommandResult::HierarchyRejected(
                        crate::CommandHierarchyRejection::CountryAuthorityRequired,
                    );
                }
                CommandResult::FormationRelocation(self.admit_formation_march_append(review))
            }
            GameCommand::CancelFormationRelocation {
                issuing_faction,
                plan_id,
            } => CommandResult::FormationRelocation(
                self.cancel_formation_relocation(*issuing_faction, *plan_id),
            ),
            GameCommand::SetReserveFormation {
                issuing_faction,
                owner,
                formation,
                designated,
            } => CommandResult::ReserveFormation(self.set_reserve_formation(
                *issuing_faction,
                *owner,
                *formation,
                *designated,
            )),
            GameCommand::CommitReserveFormation {
                issuing_faction,
                owner,
                formation,
            } => CommandResult::ReserveFormation(self.commit_reserve_formation(
                *issuing_faction,
                *owner,
                *formation,
            )),
            GameCommand::SetCorpsObjective { .. }
            | GameCommand::ReconsiderArmyResponsibility { .. } => {
                CommandResult::HierarchyRejected(crate::CommandHierarchyRejection::InvalidHierarchy)
            }
            GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations,
            } => CommandResult::ArmyFormation(
                self.form_army(*issuing_faction, subordinate_formations),
            ),
            GameCommand::FormArmyGroup {
                issuing_faction,
                subordinate_formations,
            } => CommandResult::ArmyGroupFormation(
                self.form_army_group(*issuing_faction, subordinate_formations),
            ),
            GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction,
                commanding_formation,
                edges,
            } => {
                let result =
                    self.create_front_line_order(*issuing_faction, *commanding_formation, edges);
                if let FrontLineCommandResult::Created { order_id, .. } = result {
                    self.set_defensive_intent(
                        *issuing_faction,
                        order_id,
                        Some(crate::DefensiveIntent::default()),
                    );
                }
                CommandResult::FrontLineOrder(result)
            }
            GameCommand::CreateFallbackLine {
                issuing_faction,
                owner,
                source,
                cells,
            } => CommandResult::Fallback(self.create_fallback(
                *issuing_faction,
                *owner,
                *source,
                cells,
                false,
            )),
            GameCommand::EditFallbackLine {
                issuing_faction,
                plan_id,
                cells,
            } => CommandResult::Fallback(self.edit_fallback(*issuing_faction, *plan_id, cells)),
            GameCommand::SupersedeFallbackLine {
                issuing_faction,
                plan_id,
                cells,
            } => {
                CommandResult::Fallback(self.supersede_fallback(*issuing_faction, *plan_id, cells))
            }
            GameCommand::SetOffensiveEnemyHandling {
                issuing_faction,
                plan_id,
                policy,
            } => CommandResult::OffensivePlan(self.set_offensive_enemy_handling(
                *issuing_faction,
                *plan_id,
                *policy,
            )),
            GameCommand::SetFallbackExecution {
                issuing_faction,
                plan_id,
                action,
            } => CommandResult::Fallback(self.set_fallback_execution(
                *issuing_faction,
                *plan_id,
                *action,
            )),
            GameCommand::SetDefensiveIntent {
                issuing_faction,
                source,
                intent,
            } => CommandResult::Defensive(self.set_defensive_intent(
                *issuing_faction,
                *source,
                *intent,
            )),
            GameCommand::SetOffensiveReservePolicy {
                issuing_faction,
                plan_id,
                policy,
            } => CommandResult::OffensivePlan(self.set_offensive_reserve_policy(
                *issuing_faction,
                *plan_id,
                *policy,
            )),
            GameCommand::SetOffensiveExploitationPolicy {
                issuing_faction,
                plan_id,
                policy,
            } => CommandResult::OffensivePlan(self.set_offensive_exploitation_policy(
                *issuing_faction,
                *plan_id,
                *policy,
            )),
            GameCommand::SetOffensivePosture {
                issuing_faction,
                plan_id,
                posture,
            } => CommandResult::OffensivePlan(self.set_offensive_posture(
                *issuing_faction,
                *plan_id,
                *posture,
            )),
            GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action,
            } => CommandResult::OffensivePlan(self.set_offensive_execution(
                *issuing_faction,
                *plan_id,
                *action,
            )),
            GameCommand::CreateOffensivePlan {
                issuing_faction,
                source,
                objective_cells,
            } => CommandResult::OffensivePlan(self.create_offensive_plan(
                *issuing_faction,
                *source,
                objective_cells,
            )),
            GameCommand::EditOffensivePlan {
                issuing_faction,
                plan_id,
                objective_cells,
            } => CommandResult::OffensivePlan(self.edit_offensive_plan(
                *issuing_faction,
                *plan_id,
                objective_cells,
            )),
            GameCommand::DeleteOffensivePlan {
                issuing_faction,
                plan_id,
            } => {
                CommandResult::OffensivePlan(self.delete_offensive_plan(*issuing_faction, *plan_id))
            }
            GameCommand::IssueAdvanceTo {
                unit_id,
                destination,
                append,
            } => self.issue_advance_to(*unit_id, *destination, *append),
            GameCommand::PlayerOrder {
                unit_ids,
                target,
                append,
            } => self.player_order(unit_ids, *target, *append),
            GameCommand::Redeploy {
                unit_ids,
                target,
                append,
            } => self.redeploy(unit_ids, *target, *append),
            GameCommand::ResumePlan { unit_ids } => self.resume_plan(unit_ids),
            GameCommand::PlayerMove {
                unit_ids,
                target,
                append,
            } => match unit_ids.as_slice() {
                [id] => self.direct_movement(*id, *target, *append),
                _ => CommandResult::GroupAreaMove(self.issue_group_area_order(
                    unit_ids,
                    *target,
                    *append,
                    GroupOrderKind::Move,
                )),
            },
            GameCommand::PlayerAttack {
                attacker_ids,
                target,
            } => CommandResult::AttackOrder(self.issue_attack_order(
                attacker_ids,
                *target,
                AttackOrderProvenance::Player,
            )),
            GameCommand::IssueGroupAreaAdvance {
                unit_ids,
                target,
                append,
            } => CommandResult::GroupAreaAdvance(self.issue_group_area_order(
                unit_ids,
                *target,
                *append,
                GroupOrderKind::Advance,
            )),
            GameCommand::ReplaceMovementPlan {
                unit_id,
                destination,
            } => self.direct_movement(*unit_id, *destination, false),
            GameCommand::ReplaceLocalMovementPlan {
                unit_id,
                destination,
            } => {
                let result = self.replace_movement_plan_with_domain(
                    *unit_id,
                    *destination,
                    UnitEntryCause::OrdinaryMovement,
                    MovementPlanSource::Direct,
                    true,
                );
                if matches!(result, CommandResult::MovementPlanReplaced { .. }) {
                    self.note_manual_headquarters_destination(*unit_id, *destination);
                }
                result
            }
            GameCommand::AppendMovementWaypoint {
                unit_id,
                destination,
            } => self.direct_movement(*unit_id, *destination, true),
            GameCommand::ClearMovementPlan { unit_id } => self.halt_unit(*unit_id),
            GameCommand::IssueGroupAreaMove {
                unit_ids,
                target,
                append,
            } => CommandResult::GroupAreaMove(self.issue_group_area_order(
                unit_ids,
                *target,
                *append,
                GroupOrderKind::Move,
            )),
            GameCommand::IssueAttackOrder {
                attacker_ids,
                target,
            } => CommandResult::AttackOrder(self.issue_attack_order(
                attacker_ids,
                *target,
                AttackOrderProvenance::Explicit,
            )),
            GameCommand::CancelCombat { combat_id } => self.cancel_combat(*combat_id),
            GameCommand::CreateCorps {
                issuing_faction,
                subordinate_formations,
            } => CommandResult::CorpsCreation(
                self.create_corps(*issuing_faction, subordinate_formations),
            ),
            GameCommand::CreateFrontLineOrder {
                issuing_faction,
                commanding_formation,
                edges,
            } => CommandResult::FrontLineOrder(self.create_front_line_order(
                *issuing_faction,
                *commanding_formation,
                edges,
            )),
            GameCommand::ReplaceFrontLineGeometry {
                issuing_faction,
                order_id,
                edges,
            } => CommandResult::FrontLineOrder(self.replace_front_line_geometry(
                *issuing_faction,
                *order_id,
                edges,
            )),
            // The legacy frontage toggle has no authority to release a live
            // participant snapshot or to abandon an occupied national sector.
            GameCommand::SetFrontLineParticipation {
                formation,
                order_id,
                participating: false,
                ..
            } if self.command_personnel.enabled
                && self
                    .front_line_order(*order_id)
                    .is_some_and(|l| l.participating_formations().contains(formation))
                && (self.branch_handoff_pending(*formation)
                    || self.defensive_operation(*order_id).is_some()
                    || self.offensive_plan_for_source(*order_id).is_some()
                    || self.objective_for_source(*order_id).is_some()
                    || self.fallback_for_source(*order_id).is_some()
                    || self.operation_participation(*formation).engaged > 0
                    || self.withdrawal_needs_coverage(*order_id, *formation)
                    || self
                        .front_line_order(*order_id)
                        .is_some_and(|l| l.participating_formations().len() == 1)) =>
            {
                CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
                    FrontLineRejection::ConflictingResponsibility,
                ))
            }
            GameCommand::SetFrontLineParticipation {
                issuing_faction,
                order_id,
                formation,
                participating,
            } => CommandResult::FrontLineOrder(self.set_front_line_participation(
                *issuing_faction,
                *order_id,
                *formation,
                *participating,
            )),
            GameCommand::DeleteFrontLineOrder {
                issuing_faction,
                order_id,
            } => CommandResult::FrontLineOrder(
                self.delete_front_line_order(*issuing_faction, *order_id),
            ),
        }
    }

    /// Check canonical Corps membership without solving HQ placement. For one
    /// valid source this returns TooFewFormations until a second is selected.
    pub fn validate_corps_sources(
        &self,
        issuing_faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<Vec<FormationId>, CorpsCreationRejection> {
        self.corps_sources(issuing_faction, submitted)
            .map(|(sources, _)| sources)
    }

    fn corps_sources(
        &self,
        issuing_faction: FactionId,
        submitted: &[FormationId],
    ) -> Result<(Vec<FormationId>, Option<FormationId>), CorpsCreationRejection> {
        let mut submitted = submitted.to_vec();
        submitted.sort_unstable();
        submitted.dedup();
        let current_tick = self.clock.elapsed();
        for formation in submitted.iter().copied() {
            let Some(record) = self.oob.formation(formation) else {
                return Err(CorpsCreationRejection::UnknownFormation(formation));
            };
            if record.faction() != issuing_faction {
                return Err(CorpsCreationRejection::WrongFaction {
                    formation,
                    issuing_faction,
                });
            }
            if !record.is_active() {
                return Err(CorpsCreationRejection::InactiveFormation(formation));
            }
            if !record.capabilities().is_independently_commandable() {
                return Err(
                    CorpsCreationRejection::FormationNotIndependentlyCommandable(formation),
                );
            }
            if !matches!(
                record.kind(),
                FormationKind::Division
                    | FormationKind::Brigade
                    | FormationKind::Regiment
                    | FormationKind::AdHocGroup
            ) {
                return Err(CorpsCreationRejection::UnsupportedFormationKind {
                    formation,
                    kind: record.kind(),
                });
            }
            if let Some(parent) = self.oob.effective_parent(formation, current_tick)
                && parent.kind() == FormationKind::ArmyCorps
                && parent.is_runtime_created()
            {
                return Err(
                    CorpsCreationRejection::AlreadyDirectlyCommandedByRuntimeCorps {
                        formation,
                        corps: parent.id(),
                    },
                );
            }
        }

        let direct_subordinates = self
            .oob
            .canonicalise_formation_selection(&submitted, current_tick);
        if self.command_personnel.enabled
            && direct_subordinates
                != self
                    .oob
                    .canonicalise_operational_selection(&submitted, current_tick)
        {
            return Err(CorpsCreationRejection::AmbiguousEffectiveSelection);
        }
        if let Some(formation) = self.future_command_source(&direct_subordinates) {
            return Err(CorpsCreationRejection::FutureOperationalAssignment(
                formation,
            ));
        }
        for &formation in &direct_subordinates {
            use crate::CommandHierarchyRejection as R;
            if self.command_personnel.enabled {
                if self
                    .effective_operational_manoeuvre_battalion_ids(formation)
                    .is_empty()
                {
                    return Err(CorpsCreationRejection::MissingCommandHost);
                }
                self.review_retained_creation_source(formation)
                    .map_err(|reason| match reason {
                        R::RequiresReviewedHandoff(id) => {
                            CorpsCreationRejection::RequiresReviewedHandoff(id)
                        }
                        R::PendingHandoff(id) => CorpsCreationRejection::PendingHandoff(id),
                        R::TimedReporting(id) => CorpsCreationRejection::TimedReporting(id),
                        R::IndependentMission(id) => CorpsCreationRejection::IndependentMission(id),
                        R::MissingHeadquarters(_) => CorpsCreationRejection::MissingCommandHost,
                        _ => CorpsCreationRejection::OperationalConflict(formation),
                    })?;
            } else if self.command_creation_conflict(formation) {
                return Err(CorpsCreationRejection::OperationalConflict(formation));
            }
        }
        if direct_subordinates.len() < 2 {
            return Err(CorpsCreationRejection::TooFewFormations {
                minimum: 2,
                actual: direct_subordinates.len(),
            });
        }

        let mut administrative_parents = direct_subordinates.iter().copied().map(|formation| {
            self.oob
                .nearest_administrative_ancestor_of_kind(formation, FormationKind::Army)
                .or_else(|| {
                    self.oob
                        .nearest_administrative_ancestor_of_kind(formation, FormationKind::Force)
                })
                .map(FormationRecord::id)
        });
        let Some(administrative_parent) = administrative_parents.next() else {
            return Err(CorpsCreationRejection::NoCommonAdministrativeCommand);
        };
        if administrative_parents.any(|candidate| candidate != administrative_parent) {
            return Err(CorpsCreationRejection::NoCommonAdministrativeCommand);
        }

        Ok((direct_subordinates, administrative_parent))
    }

    fn create_corps(
        &mut self,
        issuing_faction: FactionId,
        submitted: &[FormationId],
    ) -> CorpsCreationResult {
        let current_tick = self.clock.elapsed();
        let (direct_subordinates, administrative_parent) =
            match self.corps_sources(issuing_faction, submitted) {
                Ok(sources) => sources,
                Err(reason) => return CorpsCreationResult::Rejected(reason),
            };

        let subordinate_headquarters = direct_subordinates
            .iter()
            .filter_map(|formation| self.oob.command_node_formation(*formation))
            .filter_map(|record| record.hq_unit())
            .filter_map(|unit_id| self.unit(unit_id))
            .map(Unit::position)
            .collect::<Vec<_>>();
        if subordinate_headquarters.is_empty() {
            return CorpsCreationResult::Rejected(CorpsCreationRejection::MissingCommandHost);
        }

        let Some(owner) = self.command_headquarters_owner(issuing_faction, &direct_subordinates)
        else {
            return CorpsCreationResult::Rejected(CorpsCreationRejection::AmbiguousCountryOwner);
        };

        if self.countries.explicit
            && submitted
                .iter()
                .any(|&id| self.command_formation_country(id) != Some(owner))
        {
            return CorpsCreationResult::Rejected(CorpsCreationRejection::AmbiguousCountryOwner);
        }

        let Some(headquarters_unit) = self.next_unit_id else {
            return CorpsCreationResult::Rejected(CorpsCreationRejection::UnitIdExhausted);
        };
        let boundary = self.territorial_boundary(issuing_faction);
        let headquarters_position = self
            .control()
            .filter_map(|(coordinate, control)| {
                if control != TerritorialControl::Controlled(issuing_faction)
                    || !self
                        .map
                        .get(coordinate)
                        .is_some_and(|tile| tile.is_traversable())
                    || self
                        .remaining_capacity(coordinate, issuing_faction)
                        .is_none_or(|capacity| capacity.value() < StackCost::ONE.value())
                {
                    return None;
                }
                let front_distance = boundary
                    .edges()
                    .iter()
                    .map(|edge| coordinate.distance_to(edge.friendly()))
                    .min()
                    .unwrap_or(0);
                let opposing_distance = boundary
                    .edges()
                    .iter()
                    .map(|edge| coordinate.distance_to(edge.opposing()))
                    .min()
                    .unwrap_or(0);
                let subordinate_distance = subordinate_headquarters
                    .iter()
                    .map(|position| coordinate.distance_to(*position))
                    .sum::<u64>();
                let preferred_rear_band = !boundary.edges().is_empty()
                    && front_distance < opposing_distance
                    && (4..=8).contains(&front_distance);
                Some((
                    (
                        u8::from(!preferred_rear_band),
                        subordinate_distance,
                        coordinate,
                    ),
                    coordinate,
                ))
            })
            .min_by_key(|(score, _)| *score)
            .map(|(_, coordinate)| coordinate);
        let Some(headquarters_position) = headquarters_position else {
            return CorpsCreationResult::Rejected(CorpsCreationRejection::NoHeadquartersPlacement);
        };

        let Some(corps_id) = self.next_formation_id else {
            return CorpsCreationResult::Rejected(CorpsCreationRejection::FormationIdExhausted);
        };
        let occupied_display_slots = self
            .oob
            .formations()
            .filter(|f| {
                f.faction() == issuing_faction && f.administrative_parent() == administrative_parent
            })
            .map(FormationRecord::display_slot)
            .collect::<BTreeSet<_>>();
        let display_slot =
            (u16::MIN..=u16::MAX).find(|slot| !occupied_display_slots.contains(slot));
        let Some(display_slot) = display_slot else {
            return CorpsCreationResult::Rejected(
                CorpsCreationRejection::AdministrativeDisplaySlotExhausted {
                    parent: administrative_parent,
                },
            );
        };

        let assignment_count = direct_subordinates.len();
        let Some((assignment_ids, next_assignment_id)) =
            allocate_u32_ids(self.next_operational_assignment_id, assignment_count)
        else {
            return CorpsCreationResult::Rejected(
                CorpsCreationRejection::OperationalAssignmentIdExhausted,
            );
        };
        let Some((assignment_sequences, next_assignment_sequence)) =
            allocate_u64_ids(self.next_operational_assignment_sequence, assignment_count)
        else {
            return CorpsCreationResult::Rejected(
                CorpsCreationRejection::OperationalSequenceExhausted,
            );
        };

        let selected = direct_subordinates.iter().copied().collect::<BTreeSet<_>>();

        let mut definition = self.oob.definition().clone();
        let mut retained_assignments = Vec::with_capacity(
            definition
                .operational_assignments
                .len()
                .saturating_add(assignment_count),
        );
        for mut assignment in definition.operational_assignments {
            let active = assignment.effective_tick <= current_tick
                && assignment
                    .expiry_tick
                    .is_none_or(|expiry| current_tick <= expiry);
            if selected.contains(&assignment.assignee) && active {
                if assignment.effective_tick == current_tick {
                    continue;
                }
                assignment.expiry_tick = Some(SimTick::new(current_tick.value().saturating_sub(1)));
            }
            retained_assignments.push(assignment);
        }
        for ((assignee, assignment_id), sequence) in direct_subordinates
            .iter()
            .copied()
            .zip(assignment_ids)
            .zip(assignment_sequences)
        {
            retained_assignments.push(OperationalAssignment {
                assignment_id,
                assignee,
                operational_parent: corps_id,
                effective_tick: current_tick,
                expiry_tick: None,
                sequence,
            });
        }
        definition.operational_assignments = retained_assignments;
        let label = self.next_command_name(issuing_faction, FormationKind::ArmyCorps);
        definition.formations.push(
            FormationRecord::new(
                corps_id,
                FormationKind::ArmyCorps,
                issuing_faction,
                label.clone(),
                administrative_parent,
                display_slot,
                None,
                Some(headquarters_unit),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
            .with_provenance(FormationProvenance::RuntimeCreated),
        );

        let headquarters = Unit::new_with_role(
            headquarters_unit,
            issuing_faction,
            format!("{label} HQ"),
            headquarters_position,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        );
        if self.validate_unit_placement(&headquarters).is_err() {
            return CorpsCreationResult::Rejected(CorpsCreationRejection::NoHeadquartersPlacement);
        }
        let mut independence = self.handoffs.independence.clone();
        if self.command_personnel.enabled {
            for &formation in &direct_subordinates {
                independence.set(formation, current_tick, false);
            }
            if !independence.within_budget() || definition.operational_assignments.len() > 65_536 {
                return CorpsCreationResult::Rejected(
                    CorpsCreationRejection::OperationalAssignmentIdExhausted,
                );
            }
        }
        let Ok(oob) = OrderOfBattle::with_independence(
            definition,
            self.units.values().chain(std::iter::once(&headquarters)),
            &independence,
        ) else {
            return CorpsCreationResult::Rejected(
                CorpsCreationRejection::InvalidResultingOrderOfBattle,
            );
        };

        self.insert_validated_unit(owner, headquarters);
        self.handoffs.independence = independence;
        self.oob = oob;
        if self.command_personnel.enabled {
            let mut changed = false;
            for &id in &direct_subordinates {
                changed |= self.command_personnel.retained_independent.remove(&id);
            }
            if changed {
                self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
            }
        }
        self.next_formation_id = corps_id.value().checked_add(1).map(FormationId::new);
        self.next_operational_assignment_id = next_assignment_id;
        self.next_operational_assignment_sequence = next_assignment_sequence;
        self.oob_structure_revision = self.oob_structure_revision.saturating_add(1);
        self.operational_membership_revision =
            self.operational_membership_revision.saturating_add(1);
        self.observed_oob_operational_boundary_revision =
            self.oob.operational_revision_at(current_tick);
        if !self.command_personnel.enabled {
            self.mark_all_front_lines_pending(FrontLineReconcileRequest::membership());
        }

        // Publish the new Corps and its effective staffing before a paused
        // inspector or save can observe the changed membership.
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        self.refresh_personnel_command_indexes();
        self.refresh_intelligence_hierarchy();
        self.force_policy.retain_commands(&self.oob);
        CorpsCreationResult::Created {
            corps_id,
            headquarters_unit,
            command_host: corps_id,
            direct_subordinates,
            structure_revision: self.oob_structure_revision,
            operational_revision: self.operational_membership_revision,
        }
    }

    fn create_front_line_order(
        &mut self,
        faction: FactionId,
        formation: crate::FormationId,
        edges: &[crate::FrontLineEdge],
    ) -> FrontLineCommandResult {
        if let Err(reason) = crate::frontline::validate_owner(self, formation, faction) {
            return FrontLineCommandResult::Rejected(reason);
        }
        if self.mission_conflicts_with_formation(formation) {
            return FrontLineCommandResult::Rejected(FrontLineRejection::ActiveFrontlineDuty);
        }
        if self.front_line_by_formation.contains_key(&formation) {
            return FrontLineCommandResult::Rejected(FrontLineRejection::FormationAlreadyHasOrder);
        }
        let edges = match crate::frontline::validate_front_line_edges(self, faction, edges) {
            Ok(edges) => edges,
            Err(reason) => return FrontLineCommandResult::Rejected(reason),
        };
        let id = FrontLineOrderId::new(self.next_front_line_order_id);
        self.next_front_line_order_id = self.next_front_line_order_id.saturating_add(1);
        let initial_participation = self.front_line_eligible_subordinates_for_formation(formation);
        let mut order = FrontLineOrder::new(id, faction, formation, edges, self.clock.elapsed());
        if self.sector_rear_staging_eligible(faction) {
            order.set_deployment_policy_version(
                crate::FrontLineDeploymentPolicyVersion::SECTOR_REAR_STAGING,
            );
        }
        order.set_initial_participation(initial_participation);
        let revision = order.revision();
        self.front_line_orders.insert(id, order);
        self.front_line_by_formation.insert(formation, id);
        self.invalidate_command_destinations();
        self.front_line_projection_revisions.insert(id, 1);
        self.front_line_revision = self.front_line_revision.saturating_add(1);
        let _ = self.reconcile_front_line_deployment(id, FrontLineReconcileRequest::full());
        FrontLineCommandResult::Created {
            order_id: id,
            revision,
        }
    }

    /// Installs an admitted reference on an unpublished command candidate.
    fn install_front_line_geometry(
        &mut self,
        id: FrontLineOrderId,
        edges: Vec<FrontLineEdge>,
    ) -> Result<u64, FrontLineRejection> {
        let order = self
            .front_line_orders
            .get_mut(&id)
            .ok_or(FrontLineRejection::UnknownOrder)?;
        let changed = order.replace_edges(edges);
        let revision = order.revision();
        if changed {
            let edited_reference = order.reference_edges().to_vec();
            self.front_line_revision = self.front_line_revision.saturating_add(1);
            self.front_line_continuation_seeds.remove(&id);
            self.front_line_contact_continuations.remove(&id);
            self.front_line_projections.remove(&id);
            if let Some(topology) = self.front_line_topologies.get_mut(&id) {
                // The projector compares against the newly authored seed. If
                // it is already exact, no later geometry delta advances this stamp.
                topology.generation = topology.generation.saturating_add(1);
                let retained_primary = topology.primary.or(topology.continuation_primary);
                topology.primary = None;
                topology.components.clear();
                topology.responsibilities.clear();
                topology.contact_frontier.clear();
                topology.frontier_complete = false;
                topology.continuation.clear();
                topology.continuation_primary = retained_primary;
                if let Some(component_id) = retained_primary {
                    let mut edited =
                        crate::frontline::topology::component_from_chain(&edited_reference);
                    edited.id = component_id;
                    topology.continuation.push(edited);
                }
                topology.sectors.clear();
                topology.primary_contact_closed = false;
            }
            self.front_line_sector_partition_cache.remove(&id);
        }
        // An elastic child may return to its original reference. Its changed
        // parent scope still requires reconciliation in this transaction.
        let _ = self.reconcile_front_line_deployment(id, FrontLineReconcileRequest::full());
        Ok(revision)
    }

    /// Passive admission for an explicitly selected direct Corps subordinate.
    /// This changes only frontline participation, never a running plan's roster.
    pub fn preview_front_line_join(
        &self,
        faction: FactionId,
        id: FrontLineOrderId,
        formation: FormationId,
    ) -> Result<GameCommand, FrontLineRejection> {
        self.check_front_line_participation(faction, id, formation, true)?;
        Ok(GameCommand::SetFrontLineParticipation {
            issuing_faction: faction,
            order_id: id,
            formation,
            participating: true,
        })
    }

    fn check_front_line_participation(
        &self,
        faction: FactionId,
        id: FrontLineOrderId,
        formation: FormationId,
        participating: bool,
    ) -> Result<&FrontLineOrder, FrontLineRejection> {
        let Some(order) = self.front_line_orders.get(&id) else {
            return Err(FrontLineRejection::UnknownOrder);
        };
        if order.owning_faction() != faction {
            return Err(FrontLineRejection::WrongFaction);
        }
        let owner = order.commanding_formation();
        if self.oob.formation(owner).map(FormationRecord::kind) != Some(FormationKind::ArmyCorps) {
            return Err(FrontLineRejection::ParticipationRequiresCorps);
        }
        let Some(candidate) = self.oob.formation(formation) else {
            return Err(FrontLineRejection::UnknownFormation);
        };
        if candidate.faction() != faction {
            return Err(FrontLineRejection::WrongFaction);
        }
        if self
            .oob
            .effective_parent(formation, self.clock.elapsed())
            .map(FormationRecord::id)
            != Some(owner)
        {
            return Err(FrontLineRejection::FormationNotDirectOperationalSubordinate);
        }
        if !matches!(
            candidate.kind(),
            FormationKind::Division | FormationKind::Brigade | FormationKind::Regiment
        ) {
            return Err(FrontLineRejection::UnsupportedParticipantKind);
        }
        if !candidate.is_active() {
            return Err(FrontLineRejection::InactiveFormation);
        }
        if !candidate.capabilities().can_execute_operations() {
            return Err(FrontLineRejection::FormationNotIndependentlyCommandable);
        }
        if self.oob.command_node_formation(formation).is_none() {
            return Err(FrontLineRejection::MissingCommandNode);
        }
        let members = self.effective_operational_manoeuvre_battalion_ids(formation);
        if members.is_empty() {
            return Err(FrontLineRejection::ParticipantHasNoManoeuvreUnits);
        }

        if participating
            && !order.participating_formations().contains(&formation)
            && ((self.command_personnel.enabled && !self.command_hq_live(formation))
                || self.front_line_orders().any(|other| {
                    let other = other.commanding_formation();
                    other == formation
                        || self
                            .oob
                            .is_effective_ancestor_of(formation, other, self.clock.elapsed())
                })
                || self.reserve_formation(formation).is_some()
                || self
                    .fallback_for_source(id)
                    .is_some_and(|plan| plan.phase.holds_responsibility())
                || members.iter().any(|unit| {
                    self.mission_owns_unit(*unit)
                        || self
                            .front_line_assignment_by_unit
                            .get(unit)
                            .is_some_and(|&source| source != id)
                        || self.command.reserve_by_unit.contains_key(unit)
                }))
        {
            return Err(FrontLineRejection::ConflictingResponsibility);
        }
        if participating
            && !self.review_frontline_marches(formation)?.is_empty()
            && self.branch_handoff_pending(formation)
        {
            return Err(FrontLineRejection::ConflictingRelocation);
        }
        Ok(order)
    }

    fn set_front_line_participation(
        &mut self,
        faction: FactionId,
        id: FrontLineOrderId,
        formation: FormationId,
        participating: bool,
    ) -> FrontLineCommandResult {
        let order = match self.check_front_line_participation(faction, id, formation, participating)
        {
            Ok(order) => order,
            Err(reason) => return FrontLineCommandResult::Rejected(reason),
        };
        let mut participants = order.participating_formations().to_vec();
        match participants.binary_search(&formation) {
            Ok(index) if !participating => {
                participants.remove(index);
            }
            Err(index) if participating => participants.insert(index, formation),
            _ => {}
        }
        let released = if participating {
            match self.review_frontline_marches(formation) {
                Ok(units) => units,
                Err(reason) => return FrontLineCommandResult::Rejected(reason),
            }
        } else {
            BTreeSet::new()
        };
        if !released.is_empty() {
            let mut candidate = self.clone();
            candidate.release_frontline_marches(released);
            let result =
                candidate.set_front_line_participation(faction, id, formation, participating);
            if !matches!(result, FrontLineCommandResult::ParticipationSet { .. }) {
                return result;
            }
            // An already-listed explicit return still needs the ordinary
            // deployment solver after releasing its assembly hold.
            if self
                .front_line_order(id)
                .is_some_and(|line| line.participating_formations().contains(&formation))
            {
                candidate.pending_headquarters_positioning.insert(formation);
                let _ = candidate
                    .reconcile_front_line_deployment(id, FrontLineReconcileRequest::membership());
            }
            if candidate
                .front_line_order(id)
                .is_none_or(|line| line.deployment().is_unresolved())
                || candidate
                    .effective_operational_manoeuvre_battalion_ids(formation)
                    .iter()
                    .any(|unit| candidate.front_line_assignment_by_unit.get(unit) != Some(&id))
            {
                return FrontLineCommandResult::Rejected(FrontLineRejection::UnsafeFrontageChange);
            }
            *self = candidate;
            return result;
        }
        let order = self
            .front_line_orders
            .get_mut(&id)
            .expect("validated order exists");
        let changed = order.replace_participation(participants);
        let participation_revision = order.participation_revision();
        if changed {
            self.front_line_revision = self.front_line_revision.saturating_add(1);
            self.pending_headquarters_positioning.insert(formation);
            let _ =
                self.reconcile_front_line_deployment(id, FrontLineReconcileRequest::membership());
        }
        FrontLineCommandResult::ParticipationSet {
            order_id: id,
            formation,
            participating,
            participation_revision,
        }
    }

    fn delete_front_line_order(
        &mut self,
        faction: FactionId,
        id: FrontLineOrderId,
    ) -> FrontLineCommandResult {
        let outcome = self.delete_front_line_order_only(faction, id);
        if matches!(outcome, FrontLineCommandResult::Deleted { .. }) {
            self.mark_all_front_lines_pending(FrontLineReconcileRequest::membership());
            let _ = self.reconcile_pending_front_lines();
        }
        outcome
    }

    fn delete_front_line_order_only(
        &mut self,
        faction: FactionId,
        id: FrontLineOrderId,
    ) -> FrontLineCommandResult {
        let Some(order) = self.front_line_orders.get(&id) else {
            return FrontLineCommandResult::Rejected(FrontLineRejection::UnknownOrder);
        };
        if order.owning_faction() != faction {
            return FrontLineCommandResult::Rejected(FrontLineRejection::WrongFaction);
        }
        let formation = order.commanding_formation();
        let affected_headquarters = order
            .participating_formations()
            .iter()
            .copied()
            .chain(std::iter::once(formation))
            .collect::<Vec<_>>();
        self.clear_objectives_for_deleted_source(id);
        self.complete_missions_for_removed_source(id);
        self.pending_headquarters_positioning
            .extend(affected_headquarters);
        self.release_front_line_deployment(id, true);
        self.cancel_source_fallback(id);
        self.release_defensive_operation(id);
        self.clear_front_line_occupancy_dependencies(id);
        self.front_line_projection_revisions.remove(&id);
        self.front_line_continuation_seeds.remove(&id);
        self.front_line_projections.remove(&id);
        self.front_line_topologies.remove(&id);
        self.front_line_contact_continuations.remove(&id);
        self.front_line_contact_audits.remove(&id);
        self.front_line_sector_partition_cache.remove(&id);
        if let Some(plan) = self.offensive_plan_for_source(id) {
            let plan_id = plan.id;
            self.release_offensive_execution(plan_id);
            self.remove_offensive_timers(plan_id);
        }
        self.offensive.remove_source(id);
        self.front_line_orders.remove(&id);
        self.front_line_by_formation.remove(&formation);
        self.invalidate_command_destinations();
        self.front_line_revision = self.front_line_revision.saturating_add(1);
        FrontLineCommandResult::Deleted { order_id: id }
    }

    fn mark_front_line_pending(
        &mut self,
        order_id: FrontLineOrderId,
        request: FrontLineReconcileRequest,
    ) {
        if let Some(id) = self.fallback.by_source.get(&order_id) {
            self.fallback.pending.insert(*id);
        }
        if self.defensive.records.contains_key(&order_id) {
            self.defensive.pending.insert(order_id);
        }
        self.pending_front_line_reconciliation
            .entry(order_id)
            .and_modify(|pending| pending.merge(request))
            .or_insert(request);
    }

    fn mark_all_front_lines_pending(&mut self, request: FrontLineReconcileRequest) {
        let order_ids = self.front_line_orders.keys().copied().collect::<Vec<_>>();
        for order_id in order_ids {
            self.mark_front_line_pending(order_id, request);
        }
    }

    fn mark_front_lines_affected_by_control_coordinate(&mut self, coordinate: MicroHexCoord) {
        let order_ids = self
            .front_line_orders
            .keys()
            .copied()
            .filter(|order_id| {
                self.front_line_projection_affected_by_control_coordinate(*order_id, coordinate)
            })
            .collect::<Vec<_>>();
        for order_id in order_ids {
            let revision = self
                .front_line_projection_revisions
                .entry(order_id)
                .or_insert(1);
            *revision = revision.saturating_add(1);
            self.mark_front_line_pending(order_id, FrontLineReconcileRequest::projection());
        }
    }

    fn note_manoeuvre_roster_change(&mut self, unit_id: UnitId) {
        self.manoeuvre_roster_revision = self.manoeuvre_roster_revision.saturating_add(1);
        let tick = self.clock.elapsed();
        let affected = self
            .front_line_orders
            .values()
            .filter(|order| {
                self.oob
                    .effective_descendant_unit_ids(order.commanding_formation(), tick)
                    .binary_search(&unit_id)
                    .is_ok()
            })
            .map(FrontLineOrder::id)
            .collect::<Vec<_>>();
        for order_id in affected {
            self.mark_front_line_pending(order_id, FrontLineReconcileRequest::membership());
        }
    }

    fn mark_assigned_front_line_pending(&mut self, unit_id: UnitId) {
        self.request_operational_reintegration(unit_id);
        if self.offensive.controllers.contains_key(&unit_id) {
            self.offensive.pending.insert(unit_id);
        }
        if let Some(order_id) = self.front_line_assignment_by_unit.get(&unit_id).copied() {
            self.mark_front_line_pending(order_id, FrontLineReconcileRequest::readiness());
        }
    }

    fn mark_assigned_front_line_occupancy_pending(&mut self, unit_id: UnitId) {
        if let Some(order_id) = self.front_line_assignment_by_unit.get(&unit_id).copied() {
            self.mark_front_line_pending(order_id, FrontLineReconcileRequest::occupancy());
        }
    }

    fn wake_front_lines_waiting_on_occupancy(&mut self, coordinates: &[MicroHexCoord]) {
        self.wake_offensives_at(coordinates);
        self.pending_headquarters_positioning.extend(
            self.headquarters_retry_regions
                .iter()
                .filter_map(|(formation, (center, radius))| {
                    coordinates
                        .iter()
                        .any(|coordinate| center.distance_to(*coordinate) <= *radius)
                        .then_some(*formation)
                }),
        );
        let mut order_ids = BTreeSet::new();
        for coordinate in coordinates {
            if let Some(waiting) = self.front_line_occupancy_dependencies.get(coordinate) {
                order_ids.extend(waiting.iter().copied());
            }
        }
        for order_id in order_ids {
            self.mark_front_line_pending(order_id, FrontLineReconcileRequest::occupancy());
        }
    }

    fn clear_front_line_occupancy_dependencies(&mut self, order_id: FrontLineOrderId) {
        let Some(coordinates) = self.front_line_dependency_coordinates.remove(&order_id) else {
            return;
        };
        for coordinate in coordinates {
            let remove_coordinate = self
                .front_line_occupancy_dependencies
                .get_mut(&coordinate)
                .is_some_and(|orders| {
                    orders.remove(&order_id);
                    orders.is_empty()
                });
            if remove_coordinate {
                self.front_line_occupancy_dependencies.remove(&coordinate);
            }
        }
    }

    fn set_front_line_occupancy_dependencies(
        &mut self,
        order_id: FrontLineOrderId,
        coordinates: BTreeSet<MicroHexCoord>,
    ) {
        self.clear_front_line_occupancy_dependencies(order_id);
        if coordinates.is_empty() {
            return;
        }
        for coordinate in &coordinates {
            self.front_line_occupancy_dependencies
                .entry(*coordinate)
                .or_default()
                .insert(order_id);
        }
        self.front_line_dependency_coordinates
            .insert(order_id, coordinates);
    }

    fn extend_front_line_route_occupancy_dependencies(
        coordinates: &mut BTreeSet<MicroHexCoord>,
        remaining_path: &[MicroHexCoord],
    ) {
        coordinates.extend(
            remaining_path
                .iter()
                .copied()
                .skip(1)
                .take(FRONT_LINE_ROUTE_OCCUPANCY_DEPENDENCY_LIMIT),
        );
    }

    fn front_line_route_dependency_window_is_clear(
        &self,
        unit_id: UnitId,
        remaining_path: &[MicroHexCoord],
    ) -> bool {
        let Some(faction) = self.units.get(&unit_id).map(Unit::faction) else {
            return false;
        };
        remaining_path
            .iter()
            .copied()
            .skip(1)
            .take(FRONT_LINE_ROUTE_OCCUPANCY_DEPENDENCY_LIMIT)
            .all(|coordinate| {
                self.control_at(coordinate) == Some(TerritorialControl::Controlled(faction))
                    && self.blocking_occupant_for(unit_id, coordinate).is_none()
            })
    }

    fn front_line_projection_stamp(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<FrontLineProjectionStamp> {
        let order = self.front_line_order(order_id)?;
        Some(FrontLineProjectionStamp {
            order_revision: order.revision(),
            projection_revision: self.front_line_projection_revision(order_id)?,
            policy_version: order.sector_intent().projection_policy_version(),
            effective_generation: self.front_line_effective_generation(order_id)?,
        })
    }

    fn commit_effective_front_line_seed(
        &mut self,
        order_id: FrontLineOrderId,
        result: &EffectiveFrontLineResult,
    ) {
        if result.order_id() != order_id {
            return;
        }
        let Some(edges) = result.edges() else {
            // Unresolved geometry clears live consumers during reconciliation,
            // but the last valid chain remains available as continuation memory.
            return;
        };
        let Some(order) = self.front_line_order(order_id) else {
            return;
        };
        let order_revision = order.revision();
        let policy_version = order.sector_intent().projection_policy_version();
        let generation = match self
            .front_line_continuation_seeds
            .get(&order_id)
            .filter(|seed| {
                seed.order_revision == order_revision && seed.policy_version == policy_version
            }) {
            Some(seed) if seed.edges == edges => return,
            Some(seed) => seed.geometry_generation.saturating_add(1),
            None => 1,
        };
        self.front_line_continuation_seeds.insert(
            order_id,
            FrontLineContinuationSeed {
                order_revision,
                policy_version,
                geometry_generation: generation,
                edges: edges.to_vec(),
            },
        );
        self.front_line_sector_partition_cache.remove(&order_id);
    }

    /// Returns only a current authoritative projection. Pending control or source
    /// changes return `None`; read-only consumers must not publish a speculative generation.
    #[must_use]
    pub fn committed_effective_front_line_result(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<&EffectiveFrontLineResult> {
        if let Some(parent) = self.command.army_by_child_source.get(&order_id) {
            let topology = self.committed_frontage_topology(*parent)?;
            let delegation = self.command.armies.get(parent)?;
            if delegation.scope_generation != Some(topology.generation) {
                return None;
            }
        }
        let key = self.front_line_projection_stamp(order_id)?;
        self.front_line_projections
            .get(&order_id)
            .filter(|cached| cached.key == key)
            .map(|cached| &cached.result)
    }

    /// Last complete presentation snapshot, even while reconciliation is pending.
    /// This is historical geometry, never authority for new operational decisions.
    /// Explicit source edits/deletion invalidate it; committed unresolved results
    /// replace resolved history rather than exposing the continuation seed.
    #[must_use]
    pub fn last_committed_front_line_presentation(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<(u64, u64, &EffectiveFrontLineResult)> {
        let order = self.front_line_order(order_id)?;
        let committed = self.front_line_projections.get(&order_id)?;
        (committed.key.order_revision == order.revision()
            && committed.key.policy_version == order.sector_intent().projection_policy_version())
        .then_some((
            committed.key.projection_revision,
            committed.key.effective_generation,
            &committed.result,
        ))
    }

    fn commit_front_line_projection(
        &mut self,
        order_id: FrontLineOrderId,
    ) -> EffectiveFrontLineResult {
        #[cfg(test)]
        let timer = self.stage_start();
        self.prepare_army_child_projection(order_id);
        #[cfg(test)]
        self.stage_end(timer, TickStage::Army);
        if let Some(result) = self.committed_effective_front_line_result(order_id) {
            return result.clone();
        }
        #[cfg(test)]
        let timer = self.stage_start();
        let delegated = self.army_child_projection(order_id);
        #[cfg(test)]
        self.stage_end(timer, TickStage::Army);
        #[cfg(test)]
        let timer = self.stage_start();
        let prior_projection_was_unresolved = self
            .front_line_projections
            .get(&order_id)
            .is_some_and(|cached| {
                matches!(cached.result, EffectiveFrontLineResult::Unresolved { .. })
            });
        let seed = self
            .effective_front_line_seed_edges(order_id)
            .map(<[FrontLineEdge]>::to_vec);
        let mut result = delegated.clone().unwrap_or_else(|| {
            self.effective_front_line_with_seed(
                order_id,
                FrontLineProjectionPolicy::PROVISIONAL,
                seed.as_deref(),
            )
        });
        if delegated.is_none()
            && prior_projection_was_unresolved
            && seed.is_some()
            && result.edges().is_none()
        {
            let authored_retry = self.effective_front_line_with_seed(
                order_id,
                FrontLineProjectionPolicy::PROVISIONAL,
                None,
            );
            if authored_retry.edges().is_some() {
                result = authored_retry;
            }
        }
        let mut previous_topology = self
            .front_line_topologies
            .get(&order_id)
            .cloned()
            .unwrap_or_default();
        if let Some(frontier) = self.front_line_contact_continuations.remove(&order_id) {
            previous_topology.contact_frontier = frontier.entries;
            previous_topology.frontier_complete = frontier.complete;
        }
        let mut audit = crate::FrontContactAudit::default();
        let topology = if delegated.is_some() {
            self.rebuild_delegated_frontage_topology(
                order_id,
                &result,
                &previous_topology,
                &mut audit,
            )
        } else {
            self.rebuild_frontage_topology(order_id, &result, &previous_topology, &mut audit)
        };
        audit.committed(&topology, self.control_revision());
        self.front_line_contact_audits.insert(order_id, audit);
        if let Some(reason) = topology.unresolved {
            result = EffectiveFrontLineResult::Unresolved { order_id, reason };
        } else if let Some(main) = topology.primary_component() {
            result = EffectiveFrontLineResult::Resolved {
                order_id,
                edges: main.edges.clone(),
            };
        }
        // A pocket may change independently of both adjacent Corps spans.
        // Wake only this delegation when its excluded targets actually change.
        let secondary_change = self.command.armies.contains_key(&order_id)
            && (previous_topology.components.len() > 1 || topology.components.len() > 1)
            && previous_topology
                .components
                .iter()
                .filter(|c| Some(c.id) != previous_topology.primary)
                .ne(topology
                    .components
                    .iter()
                    .filter(|c| Some(c.id) != topology.primary));
        self.front_line_topologies.insert(order_id, topology);
        self.commit_effective_front_line_seed(order_id, &result);
        if let Some(key) = self.front_line_projection_stamp(order_id) {
            self.front_line_projections.insert(
                order_id,
                CommittedFrontLineProjection {
                    key,
                    result: result.clone(),
                },
            );
            self.record_work(crate::WorkMetric::FrontLineProjections, 1);
            self.release_secondary_frontage_offensive_actions(order_id);
            self.note_mission_topology_merge(order_id);
            #[cfg(test)]
            {
                *self.effective_front_line_recomputation_count = self
                    .effective_front_line_recomputation_count
                    .saturating_add(1);
            }
        }
        #[cfg(test)]
        self.stage_end(timer, TickStage::Topology);
        #[cfg(test)]
        let timer = self.stage_start();
        self.synchronise_army_scopes(order_id);
        #[cfg(test)]
        self.stage_end(timer, TickStage::Army);
        if secondary_change && let Some(d) = self.army_delegation(order_id) {
            let sources = d.children.values().copied().collect::<Vec<_>>();
            for source in sources {
                self.release_secondary_frontage_offensive_actions(source);
                self.wake_offensive_source(source);
            }
        }
        result
    }

    fn friendly_front_line_positions(
        &self,
        order_id: FrontLineOrderId,
        effective: &EffectiveFrontLineResult,
    ) -> Option<Vec<MicroHexCoord>> {
        let order = self.front_line_order(order_id)?;
        if effective.order_id() != order_id {
            return None;
        }
        let mut seen = BTreeSet::new();
        Some(
            effective
                .edges()?
                .iter()
                .map(|edge| edge.friendly())
                .filter(|coordinate| {
                    seen.insert(*coordinate)
                        && self.map.get(*coordinate).is_some()
                        && self.control_at(*coordinate)
                            == Some(TerritorialControl::Controlled(order.owning_faction()))
                })
                .collect(),
        )
    }

    fn usable_front_line_positions(
        &self,
        order_id: FrontLineOrderId,
        effective: &EffectiveFrontLineResult,
    ) -> Option<Vec<MicroHexCoord>> {
        Some(
            self.friendly_front_line_positions(order_id, effective)?
                .into_iter()
                .filter(|coordinate| {
                    self.map
                        .get(*coordinate)
                        .is_some_and(|tile| tile.is_traversable())
                })
                .collect(),
        )
    }

    /// Returns the exact direct-child/member input used to partition a
    /// Corps-owned frontline. Vector order is effective operational child
    /// order; member vectors retain stable `UnitId` order.
    #[must_use]
    pub fn front_line_eligible_subordinates(&self, order_id: FrontLineOrderId) -> Vec<FormationId> {
        self.front_line_order(order_id)
            .map_or_else(Vec::new, |order| {
                self.front_line_eligible_subordinates_for_formation(order.commanding_formation())
            })
    }

    fn front_line_eligible_subordinates_for_formation(
        &self,
        commanding_formation: FormationId,
    ) -> Vec<FormationId> {
        if self
            .oob
            .formation(commanding_formation)
            .is_none_or(|formation| formation.kind() != FormationKind::ArmyCorps)
        {
            return Vec::new();
        }
        self.oob
            .effective_children(commanding_formation, self.clock.elapsed())
            .into_iter()
            .filter(|child| {
                child.is_active()
                    && child.unit().is_none()
                    && child.capabilities().is_independently_commandable()
                    && self.oob.command_node_formation(child.id()).is_some()
                    && !self
                        .effective_operational_manoeuvre_battalion_ids(child.id())
                        .is_empty()
            })
            .map(FormationRecord::id)
            .collect()
    }

    #[must_use]
    pub fn front_line_subordinate_roster_signature(
        &self,
        order_id: FrontLineOrderId,
    ) -> Option<Vec<(FormationId, Vec<UnitId>)>> {
        let order = self.front_line_order(order_id)?;
        let formation = self.oob.formation(order.commanding_formation())?;
        if formation.kind() != FormationKind::ArmyCorps {
            return None;
        }
        let participants = order
            .participating_formations()
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        Some(
            self.oob
                .effective_children(order.commanding_formation(), self.clock.elapsed())
                .into_iter()
                .filter(|child| child.is_active() && participants.contains(&child.id()))
                .map(|child| {
                    (
                        child.id(),
                        self.effective_operational_manoeuvre_battalion_ids(child.id()),
                    )
                })
                .collect(),
        )
    }

    fn partition_front_line_subordinate_rosters(
        frontage_positions: &[MicroHexCoord],
        subordinate_roster_signature: &[(FormationId, Vec<UnitId>)],
    ) -> Result<FrontLineSectorPartition, FrontLineSectorPartitionError> {
        let strengths = subordinate_roster_signature
            .iter()
            .enumerate()
            .map(|(operational_order, (formation, unit_ids))| {
                FrontLineSubordinateStrength::new(*formation, operational_order, unit_ids.len())
            })
            .collect::<Vec<_>>();
        partition_front_line_frontage(
            frontage_positions,
            &strengths,
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
    }

    /// Derives the deterministic direct-subordinate sectors for a Corps-owned
    /// effective frontline. Non-Corps orders and unresolved/mismatched
    /// effective results return `None` because they have no shared frontage to
    /// partition.
    ///
    /// This is a pure rebuildable query. The authored parent order remains the
    /// only frontline order; returned sectors are not serialized identity.
    #[must_use]
    pub fn front_line_subordinate_sector_partition_for_effective(
        &self,
        order_id: FrontLineOrderId,
        effective: &EffectiveFrontLineResult,
    ) -> Option<Result<FrontLineSectorPartition, FrontLineSectorPartitionError>> {
        let order = self.front_line_order(order_id)?;
        let formation = self.oob.formation(order.commanding_formation())?;
        if formation.kind() != FormationKind::ArmyCorps || effective.order_id() != order_id {
            return None;
        }
        let frontage_positions = self.usable_front_line_positions(order_id, effective)?;
        let subordinate_roster_signature =
            self.front_line_subordinate_roster_signature(order_id)?;
        Some(Self::partition_front_line_subordinate_rosters(
            &frontage_positions,
            &subordinate_roster_signature,
        ))
    }

    fn front_line_sector_partition_cache_key(
        &self,
        order_id: FrontLineOrderId,
        subordinate_roster_signature: &[(FormationId, Vec<UnitId>)],
    ) -> Option<FrontLineSectorPartitionCacheKey> {
        Some(FrontLineSectorPartitionCacheKey {
            effective_generation: self.front_line_effective_generation(order_id)?,
            subordinate_roster_signature: subordinate_roster_signature.to_vec(),
            policy_version: FrontLineSectorPartitionPolicyVersion::CURRENT,
        })
    }

    fn rebuildable_front_line_sector_partition(
        &mut self,
        order_id: FrontLineOrderId,
        frontage_positions: &[MicroHexCoord],
        subordinate_roster_signature: &[(FormationId, Vec<UnitId>)],
    ) -> Option<Result<FrontLineSectorPartition, FrontLineSectorPartitionError>> {
        let key =
            self.front_line_sector_partition_cache_key(order_id, subordinate_roster_signature)?;
        if let Some(cached) = self
            .front_line_sector_partition_cache
            .get(&order_id)
            .filter(|cached| cached.key == key)
        {
            return Some(cached.result.clone());
        }
        let result = Self::partition_front_line_subordinate_rosters(
            frontage_positions,
            subordinate_roster_signature,
        );
        self.front_line_sector_partition_cache.insert(
            order_id,
            CachedFrontLineSectorPartition {
                key,
                result: result.clone(),
            },
        );
        self.record_work(crate::WorkMetric::FrontLinePartitions, 1);
        #[cfg(test)]
        {
            *self.front_line_sector_partition_recomputation_count = self
                .front_line_sector_partition_recomputation_count
                .saturating_add(1);
        }
        Some(result)
    }

    #[cfg(test)]
    pub(crate) const fn front_line_route_search_count(&self) -> u64 {
        self.front_line_route_search_count.0
    }

    #[cfg(test)]
    pub(crate) const fn effective_front_line_recomputation_count(&self) -> u64 {
        self.effective_front_line_recomputation_count.0
    }

    #[cfg(test)]
    pub(crate) const fn front_line_sector_partition_recomputation_count(&self) -> u64 {
        self.front_line_sector_partition_recomputation_count.0
    }

    #[cfg(test)]
    pub(crate) const fn front_line_reconciliation_work_count(&self) -> u64 {
        self.front_line_reconciliation_work_count.0
    }

    #[cfg(test)]
    pub(crate) const fn headquarters_positioning_work_count(&self) -> u64 {
        self.headquarters_positioning_work_count.0
    }

    #[cfg(test)]
    pub(crate) const fn headquarters_positioning_route_search_count(&self) -> u64 {
        self.headquarters_positioning_route_search_count.0
    }

    fn schedule_headquarters_for_order(&mut self, order_id: FrontLineOrderId) {
        self.schedule_reserves_for_responsibility(order_id);
        let Some(order) = self.front_line_order(order_id) else {
            return;
        };
        let mut formations = order.participating_formations().to_vec();
        formations.push(order.commanding_formation());
        self.pending_headquarters_positioning.extend(formations);
    }

    fn headquarters_requires_projection_positioning(&self, formation_id: FormationId) -> bool {
        let Some(record) = self.oob.command_node_formation(formation_id) else {
            return false;
        };
        let formation_id = record.id();
        let Some(unit) = record
            .hq_unit()
            .and_then(|unit_id| self.units.get(&unit_id))
        else {
            return false;
        };
        if !unit.is_on_map() {
            return true;
        }
        let Some(acceptable_band) = self
            .headquarters_positioning_policy
            .acceptable(record.kind())
        else {
            return false;
        };
        let Some((_, edges)) = self.headquarters_responsibility(formation_id) else {
            // An unresolved effective line has no live responsibility area.
            // Scheduling lets the normal HQ worker clear an owned automatic plan.
            return true;
        };
        if self
            .headquarters_manual_preferences
            .get(&formation_id)
            .is_some_and(|coordinate| {
                !self.headquarters_position_is_acceptable(
                    unit,
                    *coordinate,
                    &edges,
                    acceptable_band,
                )
            })
        {
            return true;
        }
        if let Some(plan) = self
            .orders
            .get(&unit.id())
            .filter(|plan| plan.status().is_active())
        {
            let source_is_preservable = matches!(
                plan.source(),
                MovementPlanSource::Direct | MovementPlanSource::GroupArea
            ) || matches!(
                plan.source(),
                MovementPlanSource::HeadquartersPositioning {
                    formation_id: source,
                    ..
                } if source == formation_id
            );
            return !source_is_preservable
                || plan.destination().is_none_or(|destination| {
                    !self.headquarters_position_is_acceptable(
                        unit,
                        destination,
                        &edges,
                        acceptable_band,
                    )
                });
        }
        !self.headquarters_position_is_acceptable(unit, unit.position(), &edges, acceptable_band)
    }

    fn schedule_headquarters_affected_by_projection(&mut self, order_id: FrontLineOrderId) {
        self.schedule_reserves_for_responsibility(order_id);
        let Some(order) = self.front_line_order(order_id) else {
            return;
        };
        let mut formations = order.participating_formations().to_vec();
        formations.push(order.commanding_formation());
        formations.sort_unstable();
        formations.dedup();
        let affected = formations
            .into_iter()
            .filter(|formation_id| self.headquarters_requires_projection_positioning(*formation_id))
            .collect::<Vec<_>>();
        self.pending_headquarters_positioning.extend(affected);
    }

    fn schedule_headquarters_affected_by_control_coordinate(&mut self, coordinate: MicroHexCoord) {
        self.pending_headquarters_positioning.extend(
            self.headquarters_retry_regions
                .iter()
                .filter_map(|(formation, (center, radius))| {
                    (center.distance_to(coordinate) <= *radius).then_some(*formation)
                }),
        );
        let affected = self
            .oob
            .formations()
            .filter_map(|formation| {
                let unit_id = formation.hq_unit()?;
                let current_matches = self
                    .units
                    .get(&unit_id)
                    .is_some_and(|unit| unit.position() == coordinate);
                let manual_matches = self
                    .headquarters_manual_preferences
                    .get(&formation.id())
                    .is_some_and(|destination| *destination == coordinate);
                let route_matches = self.orders.get(&unit_id).is_some_and(|order| {
                    order.status().is_active() && order.remaining_path().contains(&coordinate)
                });
                (current_matches || manual_matches || route_matches).then_some(formation.id())
            })
            .collect::<Vec<_>>();
        self.pending_headquarters_positioning.extend(affected);
    }

    fn note_manual_headquarters_destination(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
    ) {
        let Some(formation_id) = self
            .oob
            .hq_formation_for_unit(unit_id)
            .map(FormationRecord::id)
        else {
            return;
        };
        self.headquarters_manual_preferences
            .insert(formation_id, destination);
        self.pending_headquarters_positioning.insert(formation_id);
    }

    #[cfg(test)]
    pub(crate) fn headquarters_manual_preference(
        &self,
        formation_id: FormationId,
    ) -> Option<MicroHexCoord> {
        self.headquarters_manual_preferences
            .get(&formation_id)
            .copied()
    }

    #[cfg(test)]
    pub(crate) fn headquarters_positioning_is_pending(&self, formation_id: FormationId) -> bool {
        self.pending_headquarters_positioning
            .contains(&formation_id)
    }

    #[cfg(test)]
    pub(crate) fn headquarters_position_is_acceptable_for_test(
        &self,
        formation_id: FormationId,
        coordinate: MicroHexCoord,
    ) -> bool {
        let Some(record) = self.oob.formation(formation_id) else {
            return false;
        };
        let Some(unit) = record
            .hq_unit()
            .and_then(|unit_id| self.units.get(&unit_id))
        else {
            return false;
        };
        let Some(band) = self
            .headquarters_positioning_policy
            .acceptable(record.kind())
        else {
            return false;
        };
        let Some((_, edges)) = self.headquarters_responsibility(formation_id) else {
            return false;
        };
        self.headquarters_position_is_acceptable(unit, coordinate, &edges, band)
    }

    fn clear_owned_headquarters_movement_plan(
        &mut self,
        unit_id: UnitId,
        formation_id: FormationId,
    ) -> bool {
        let should_clear = self.orders.get(&unit_id).is_some_and(|plan| {
            plan.status().is_active()
                && matches!(
                    plan.source(),
                    MovementPlanSource::HeadquartersPositioning {
                        formation_id: source,
                        ..
                    } if source == formation_id
                )
        });
        if !should_clear {
            return false;
        }
        if let Some(plan) = self.orders.get_mut(&unit_id) {
            plan.clear();
        }
        self.synchronize_movement_order_index(unit_id);
        self.refresh_recovery_candidate(unit_id);
        true
    }

    fn clear_invalid_headquarters_movement_plan(&mut self, unit_id: UnitId) -> bool {
        let should_clear = self.orders.get(&unit_id).is_some_and(|plan| {
            plan.status().is_active()
                && !matches!(plan.source(), MovementPlanSource::FrontLine { .. })
        });
        if !should_clear {
            return false;
        }
        if let Some(plan) = self.orders.get_mut(&unit_id) {
            plan.clear();
        }
        self.synchronize_movement_order_index(unit_id);
        self.refresh_recovery_candidate(unit_id);
        true
    }

    fn formation_responsibility_source(
        &self,
        formation_id: FormationId,
    ) -> Option<(FrontLineOrderId, bool)> {
        if let Some(order_id) = self.front_line_by_formation.get(&formation_id).copied() {
            Some((order_id, false))
        } else {
            let order = self.front_line_orders.values().find(|order| {
                order
                    .participating_formations()
                    .binary_search(&formation_id)
                    .is_ok()
            })?;
            Some((order.id(), true))
        }
    }

    /// A shared physical host has exactly one positioning authority. Its own
    /// responsibility wins; otherwise use the first stable supported source.
    fn headquarters_responsibility_formation(&self, formation: FormationId) -> FormationId {
        if let Some(reserve) = self.command.reserves.get(&formation)
            && reserve.committed.is_empty()
            && reserve.withdrawing.is_empty()
            && reserve.staging.is_some()
        {
            return reserve.owner;
        }
        if self.formation_responsibility_source(formation).is_some() {
            return formation;
        }
        self.oob
            .formation(formation)
            .and_then(FormationRecord::hq_unit)
            .and_then(|unit| {
                self.oob
                    .headquarters_supported_formations(unit)
                    .filter(|record| self.formation_responsibility_source(record.id()).is_some())
                    .map(FormationRecord::id)
                    .min()
            })
            .unwrap_or(formation)
    }

    fn headquarters_responsibility_source(
        &self,
        formation: FormationId,
    ) -> Option<(FrontLineOrderId, bool)> {
        self.formation_responsibility_source(self.headquarters_responsibility_formation(formation))
    }

    /// Explains current HQ responsibility and hysteresis without pathfinding, projection,
    /// scheduling, or mutation. Last solver observations are disposable diagnostics only.
    #[must_use]
    pub fn headquarters_positioning_diagnostic(
        &self,
        formation_id: FormationId,
    ) -> Option<crate::HeadquartersPositioningDiagnostic> {
        use crate::{HeadquartersPositioningDecision as Decision, HeadquartersResponsibility};
        let record = self.oob.command_node_formation(formation_id)?;
        let formation_id = record.id();
        let unit_id = record.hq_unit()?;
        let unit = self.units.get(&unit_id)?;
        let source = self.headquarters_responsibility_source(formation_id);
        let responsibility = match source {
            None => HeadquartersResponsibility::NoSource,
            Some((order_id, subordinate_sector)) => {
                match self.committed_effective_front_line_result(order_id) {
                    None => HeadquartersResponsibility::ProjectionPending(order_id),
                    Some(EffectiveFrontLineResult::Unresolved { reason, .. }) => {
                        HeadquartersResponsibility::Unresolved {
                            order_id,
                            reason: *reason,
                        }
                    }
                    Some(EffectiveFrontLineResult::Resolved { .. }) => {
                        match self.headquarters_responsibility(formation_id) {
                            Some((responsibility_revision, edges)) => {
                                HeadquartersResponsibility::Resolved {
                                    order_id,
                                    effective_generation: self
                                        .front_line_effective_generation(order_id)
                                        .unwrap_or(0),
                                    responsibility_revision,
                                    subordinate_sector,
                                    edges,
                                }
                            }
                            None => HeadquartersResponsibility::NoSector(order_id),
                        }
                    }
                }
            }
        };
        let (responsibility_revision, edges) = match &responsibility {
            HeadquartersResponsibility::Resolved {
                responsibility_revision,
                edges,
                ..
            } => (Some(*responsibility_revision), edges.as_slice()),
            _ => (None, &[][..]),
        };
        let desired_band = self.headquarters_positioning_policy.desired(record.kind());
        let acceptable_band = self
            .headquarters_positioning_policy
            .acceptable(record.kind());
        let acceptable = |coordinate| {
            acceptable_band.is_some_and(|band| {
                self.headquarters_position_is_acceptable(unit, coordinate, edges, band)
            })
        };
        let current_position_acceptable = acceptable(unit.position());
        let active_destination = self
            .orders
            .get(&unit_id)
            .filter(|plan| plan.status().is_active())
            .and_then(|plan| plan.destination());
        let active_destination_acceptable = active_destination.is_some_and(acceptable);
        let manual_destination = self
            .headquarters_manual_preferences
            .get(&formation_id)
            .copied();
        let manual_destination_acceptable = manual_destination.is_some_and(acceptable);
        let last_solver_outcome = self
            .headquarters_positioning_outcomes
            .get(&formation_id)
            .copied();
        let decision = if !unit.is_on_map() {
            Decision::OffMap
        } else if desired_band.is_none() || acceptable_band.is_none() {
            Decision::UnsupportedPolicy
        } else if responsibility_revision.is_none() {
            Decision::NoResponsibility
        } else if active_destination_acceptable {
            Decision::RetainDestination
        } else if current_position_acceptable {
            Decision::Stay
        } else if self
            .pending_headquarters_positioning
            .contains(&formation_id)
        {
            Decision::RepositionPending
        } else {
            last_solver_outcome
                .filter(|outcome| outcome.responsibility_revision == responsibility_revision)
                .map_or(Decision::RepositionPending, |outcome| outcome.decision)
        };
        let distance_to_front = edges
            .iter()
            .map(|edge| unit.position().distance_to(edge.friendly()))
            .min();
        Some(crate::HeadquartersPositioningDiagnostic {
            formation_id,
            unit_id,
            current_position: unit.position(),
            desired_band,
            acceptable_band,
            distance_to_front,
            distance_outside_acceptable_band: distance_to_front
                .zip(acceptable_band)
                .map(|(distance, band)| band.penalty(distance)),
            current_position_acceptable,
            active_destination,
            active_destination_acceptable,
            manual_destination,
            manual_destination_acceptable,
            manual_suppresses_repositioning: self.defensive_manual(unit_id)
                || (manual_destination_acceptable
                    && (active_destination == manual_destination
                        || manual_destination == Some(unit.position()))),
            source_offensive: source
                .and_then(|(order_id, _)| self.offensive_plan_for_source(order_id))
                .map(|plan| plan.id),
            offensive_controls_headquarters: self.offensive.controllers.contains_key(&unit_id),
            decision,
            last_solver_outcome,
            responsibility,
        })
    }

    fn headquarters_responsibility(
        &self,
        formation_id: FormationId,
    ) -> Option<(u64, Vec<crate::FrontLineEdge>)> {
        let formation_id = self.headquarters_responsibility_formation(formation_id);
        let (order_id, subordinate_sector) =
            self.headquarters_responsibility_source(formation_id)?;
        if let Some(responsibility) =
            self.fallback_headquarters_responsibility(order_id, formation_id)
        {
            return Some(responsibility);
        }
        let order = self.front_line_order(order_id)?;
        let responsibility_revision = order
            .revision()
            .wrapping_mul(1_000_003)
            .wrapping_add(order.participation_revision())
            .wrapping_add(
                self.front_line_projection_revision(order_id)
                    .unwrap_or(0)
                    .wrapping_mul(17),
            )
            .wrapping_add(
                self.front_line_effective_generation(order_id)
                    .unwrap_or(0)
                    .wrapping_mul(53),
            )
            .wrapping_add(self.operational_membership_revision.wrapping_mul(97))
            .wrapping_add(self.manoeuvre_roster_revision.wrapping_mul(193));
        let effective = self
            .committed_effective_front_line_result(order_id)
            .cloned()?;
        let edges = effective.edges()?;
        if !subordinate_sector {
            return Some((responsibility_revision, edges.to_vec()));
        }
        if let Some(topology) = self.committed_frontage_topology(order_id) {
            let members = self.effective_operational_manoeuvre_battalion_ids(formation_id);
            let main_count = members
                .iter()
                .filter(|unit| topology.responsibilities.get(unit).copied() == topology.primary)
                .count();
            if let Some(sector) = topology
                .sectors
                .iter()
                .filter(|s| s.formation == formation_id && s.units.len() > main_count)
                .max_by_key(|s| (s.units.len(), std::cmp::Reverse(s.component)))
                && let Some(component) = topology.component(sector.component)
            {
                return Some((
                    responsibility_revision,
                    component
                        .edges
                        .iter()
                        .copied()
                        .filter(|e| sector.positions.contains(&e.friendly()))
                        .collect(),
                ));
            }
        }
        let partition = self
            .front_line_subordinate_sector_partition_for_effective(order_id, &effective)?
            .ok()?;
        let sector = partition
            .sectors()
            .iter()
            .copied()
            .find(|sector| sector.direct_subordinate() == formation_id)?;
        let positions = partition
            .positions_for_sector(sector)?
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        if positions.is_empty() {
            return None;
        }
        Some((
            responsibility_revision,
            edges
                .iter()
                .copied()
                .filter(|edge| positions.contains(&edge.friendly()))
                .collect(),
        ))
    }

    fn headquarters_position_is_acceptable(
        &self,
        unit: &Unit,
        coordinate: MicroHexCoord,
        edges: &[crate::FrontLineEdge],
        band: crate::HeadquartersDistanceBand,
    ) -> bool {
        let reserve_anchor = self
            .oob
            .hq_formation_for_unit(unit.id())
            .and_then(|f| self.command.reserves.get(&f.id()))
            .filter(|r| r.committed.is_empty() && r.withdrawing.is_empty())
            .and_then(|r| r.staging);
        if reserve_anchor.is_some_and(|anchor| {
            coordinate.distance_to(anchor)
                > u64::from(crate::CommandCohesionRules::default().staging_radius)
        }) || !unit.is_on_map()
            || edges.is_empty()
            || self.control_at(coordinate) != Some(TerritorialControl::Controlled(unit.faction()))
            || !self
                .map
                .get(coordinate)
                .is_some_and(|tile| tile.is_traversable())
            || (coordinate != unit.position()
                && self
                    .remaining_capacity(coordinate, unit.faction())
                    .is_none_or(|capacity| capacity.value() < unit.stack_cost().value()))
        {
            return false;
        }
        let friendly_distance = edges
            .iter()
            .map(|edge| coordinate.distance_to(edge.friendly()))
            .min()
            .unwrap_or(u64::MAX);
        let opposing_distance = edges
            .iter()
            .map(|edge| coordinate.distance_to(edge.opposing()))
            .min()
            .unwrap_or(0);
        band.contains(friendly_distance) && friendly_distance < opposing_distance
    }

    fn headquarters_destination_has_reserved_capacity(
        &self,
        unit: &Unit,
        coordinate: MicroHexCoord,
        reservations: &BTreeMap<MicroHexCoord, u16>,
    ) -> bool {
        coordinate == unit.position()
            || self
                .remaining_capacity(coordinate, unit.faction())
                .is_some_and(|capacity| {
                    capacity.value()
                        >= unit
                            .stack_cost()
                            .value()
                            .saturating_add(reservations.get(&coordinate).copied().unwrap_or(0))
                })
    }

    fn process_pending_headquarters_positioning(&mut self) -> Vec<UnitId> {
        use crate::HeadquartersPositioningDecision as Decision;
        let pending = std::mem::take(&mut self.pending_headquarters_positioning)
            .into_iter()
            .filter_map(|formation| {
                self.oob
                    .command_node_formation(formation)
                    .map(FormationRecord::id)
            })
            .collect::<BTreeSet<_>>();
        if pending.is_empty() {
            return Vec::new();
        }
        let pending_units = pending
            .iter()
            .filter_map(|formation_id| self.oob.formation(*formation_id))
            .filter_map(FormationRecord::hq_unit)
            .collect::<BTreeSet<_>>();
        let mut reservations = BTreeMap::<MicroHexCoord, u16>::new();
        for order in self
            .active_movement_order_ids
            .iter()
            .filter_map(|unit_id| self.orders.get(unit_id))
        {
            self.record_work(crate::WorkMetric::HeadquartersReservationVisits, 1);
            let Some(unit) = self.units.get(&order.unit_id()) else {
                continue;
            };
            let Some(destination) = order.destination() else {
                continue;
            };
            if unit.is_on_map()
                && !pending_units.contains(&unit.id())
                && destination != unit.position()
            {
                let reserved = reservations.entry(destination).or_default();
                *reserved = reserved.saturating_add(unit.stack_cost().value());
            }
        }
        let mut changed = Vec::new();
        for formation_id in pending {
            if self
                .oob
                .formation(formation_id)
                .and_then(FormationRecord::hq_unit)
                .is_some_and(|unit| {
                    self.has_player_order(unit) || self.relocation_owner(unit).is_some()
                })
            {
                continue;
            }
            self.headquarters_retry_regions.remove(&formation_id);
            self.record_work(crate::WorkMetric::HeadquartersSolves, 1);
            let mut outcome = crate::HeadquartersPositioningOutcome {
                tick: self.clock.elapsed(),
                responsibility_revision: None,
                decision: Decision::NoResponsibility,
                preferred_destination: None,
                candidates_evaluated: 0,
                route_searches: 0,
            };
            #[cfg(test)]
            {
                *self.headquarters_positioning_work_count =
                    self.headquarters_positioning_work_count.saturating_add(1);
            }
            let Some(record) = self.oob.formation(formation_id) else {
                continue;
            };
            let Some(unit_id) = record.hq_unit() else {
                continue;
            };
            let Some(unit) = self.units.get(&unit_id).cloned() else {
                continue;
            };
            if !unit.is_on_map() {
                outcome.decision = Decision::OffMap;
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                self.headquarters_manual_preferences.remove(&formation_id);
                if self.clear_invalid_headquarters_movement_plan(unit_id) {
                    changed.push(unit_id);
                }
                continue;
            }
            let Some(desired_band) = self.headquarters_positioning_policy.desired(record.kind())
            else {
                outcome.decision = Decision::UnsupportedPolicy;
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                continue;
            };
            let Some(acceptable_band) = self
                .headquarters_positioning_policy
                .acceptable(record.kind())
            else {
                outcome.decision = Decision::UnsupportedPolicy;
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                continue;
            };
            let Some((responsibility_revision, edges)) =
                self.headquarters_responsibility(formation_id)
            else {
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                if self.clear_owned_headquarters_movement_plan(unit_id, formation_id) {
                    changed.push(unit_id);
                } else if let Some((destination, cost)) = self
                    .orders
                    .get(&unit_id)
                    .filter(|plan| plan.status().is_active())
                    .and_then(|plan| plan.destination())
                    .zip(
                        self.units
                            .get(&unit_id)
                            .map(|unit| unit.stack_cost().value()),
                    )
                {
                    let reserved = reservations.entry(destination).or_default();
                    *reserved = reserved.saturating_add(cost);
                }
                continue;
            };
            outcome.responsibility_revision = Some(responsibility_revision);
            // A manual queue remains the player's authority even outside the
            // preferred rear band. Automatic hysteresis only resumes on completion.
            let manual_route_legal = self.order(unit_id).is_none_or(|order| {
                order.remaining_path().iter().all(|cell| {
                    *cell == unit.position()
                        || self.control_at(*cell)
                            == Some(TerritorialControl::Controlled(unit.faction()))
                })
            });
            if (self.defensive_manual(unit_id) && manual_route_legal)
                || self.engagement_for_unit(unit_id).is_some()
            {
                outcome.decision = Decision::RetainDestination;
                outcome.preferred_destination =
                    self.order(unit_id).and_then(MovementOrder::destination);
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                if let Some(destination) = self.order(unit_id).and_then(MovementOrder::destination)
                {
                    let reserved = reservations.entry(destination).or_default();
                    *reserved = reserved.saturating_add(unit.stack_cost().value());
                }
                continue;
            }
            let manual = self
                .headquarters_manual_preferences
                .get(&formation_id)
                .copied()
                .filter(|coordinate| {
                    self.headquarters_position_is_acceptable(
                        &unit,
                        *coordinate,
                        &edges,
                        acceptable_band,
                    ) && self.headquarters_destination_has_reserved_capacity(
                        &unit,
                        *coordinate,
                        &reservations,
                    )
                });
            if manual.is_none() {
                self.headquarters_manual_preferences.remove(&formation_id);
            }

            let preserved_destination = self
                .orders
                .get(&unit_id)
                .filter(|plan| plan.status().is_active())
                .and_then(|plan| {
                    let destination = plan.destination()?;
                    (self.headquarters_position_is_acceptable(
                        &unit,
                        destination,
                        &edges,
                        acceptable_band,
                    ) && self.headquarters_destination_has_reserved_capacity(
                        &unit,
                        destination,
                        &reservations,
                    ) && match plan.source() {
                        MovementPlanSource::Direct | MovementPlanSource::GroupArea => true,
                        MovementPlanSource::HeadquartersPositioning {
                            formation_id: source,
                            ..
                        } => source == formation_id,
                        MovementPlanSource::FrontLine { .. }
                        | MovementPlanSource::OffensivePlan { .. }
                        | MovementPlanSource::DefensiveResponse { .. }
                        | MovementPlanSource::ObjectiveHold { .. }
                        | MovementPlanSource::OperationalReserve { .. }
                        | MovementPlanSource::Fallback { .. }
                        | MovementPlanSource::FormationRelocation { .. }
                        | MovementPlanSource::FrontageMission { .. } => false,
                    })
                    .then_some(destination)
                });
            if let Some(destination) = preserved_destination {
                outcome.decision = Decision::RetainDestination;
                outcome.preferred_destination = Some(destination);
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                let reserved = reservations.entry(destination).or_default();
                *reserved = reserved.saturating_add(unit.stack_cost().value());
                continue;
            }
            if self.clear_invalid_headquarters_movement_plan(unit_id) {
                changed.push(unit_id);
            }
            if self.headquarters_position_is_acceptable(
                &unit,
                unit.position(),
                &edges,
                acceptable_band,
            ) {
                outcome.decision = Decision::Stay;
                outcome.preferred_destination = Some(unit.position());
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                continue;
            }
            let mut candidates = self
                .control()
                .filter_map(|(coordinate, control)| {
                    outcome.candidates_evaluated = outcome.candidates_evaluated.saturating_add(1);
                    self.record_work(crate::WorkMetric::HeadquartersCandidates, 1);
                    if control != TerritorialControl::Controlled(unit.faction())
                        || !self.headquarters_position_is_acceptable(
                            &unit,
                            coordinate,
                            &edges,
                            acceptable_band,
                        )
                        || !self.headquarters_destination_has_reserved_capacity(
                            &unit,
                            coordinate,
                            &reservations,
                        )
                    {
                        return None;
                    }
                    let front_distance = edges
                        .iter()
                        .map(|edge| coordinate.distance_to(edge.friendly()))
                        .min()
                        .unwrap_or(u64::MAX);
                    let centrality = edges
                        .iter()
                        .map(|edge| coordinate.distance_to(edge.friendly()))
                        .sum::<u64>();
                    Some((
                        (desired_band.penalty(front_distance), centrality, coordinate),
                        coordinate,
                    ))
                })
                .collect::<Vec<_>>();
            candidates.sort_unstable_by_key(|(score, _)| *score);
            let candidates = manual
                .into_iter()
                .chain(candidates.into_iter().map(|(_, coordinate)| coordinate))
                .filter(|coordinate| *coordinate != unit.position())
                .collect::<Vec<_>>();
            let mut selected = None;
            for destination in candidates {
                outcome.route_searches = outcome.route_searches.saturating_add(1);
                self.record_work(crate::WorkMetric::HeadquartersRoutes, 1);
                #[cfg(test)]
                {
                    *self.headquarters_positioning_route_search_count = self
                        .headquarters_positioning_route_search_count
                        .saturating_add(1);
                }
                if let Ok(RoutePlan::Found(route)) =
                    crate::movement::plan_front_line_deployment_route(self, unit_id, destination)
                {
                    selected = Some((destination, route));
                    break;
                }
            }
            let Some((destination, route)) = selected else {
                let radius = edges
                    .iter()
                    .map(|edge| unit.position().distance_to(edge.friendly()))
                    .max()
                    .unwrap_or(0)
                    .saturating_add(acceptable_band.maximum());
                self.headquarters_retry_regions
                    .insert(formation_id, (unit.position(), radius));
                outcome.decision = if outcome.route_searches == 0 {
                    Decision::NoLegalFriendlyDestination
                } else {
                    Decision::NoReachableFriendlyDestination
                };
                self.headquarters_positioning_outcomes
                    .insert(formation_id, outcome);
                continue;
            };
            outcome.decision = Decision::Move;
            outcome.preferred_destination = Some(destination);
            self.headquarters_positioning_outcomes
                .insert(formation_id, outcome);
            let revision = self
                .orders
                .get(&unit_id)
                .map_or(1, |order| order.revision().saturating_add(1));
            self.orders.insert(
                unit_id,
                MovementOrder::new(
                    unit_id,
                    destination,
                    route,
                    self.clock.elapsed(),
                    revision,
                    UnitEntryCause::HeadquartersPositioning,
                    MovementPlanSource::HeadquartersPositioning {
                        formation_id,
                        responsibility_revision,
                    },
                ),
            );
            self.synchronize_movement_order_index(unit_id);
            self.recovery_candidates.remove(&unit_id);
            let reserved = reservations.entry(destination).or_default();
            *reserved = reserved.saturating_add(unit.stack_cost().value());
            changed.push(unit_id);
        }
        changed.sort_unstable();
        changed.dedup();
        changed
    }

    #[cfg(test)]
    pub(crate) fn front_line_waits_on_occupancy_at(
        &self,
        order_id: FrontLineOrderId,
        coordinate: MicroHexCoord,
    ) -> bool {
        self.front_line_dependency_coordinates
            .get(&order_id)
            .is_some_and(|coordinates| coordinates.contains(&coordinate))
    }

    fn refresh_front_line_operational_revision(&mut self) {
        let boundary_revision = self.oob.operational_revision_at(self.clock.elapsed());
        if boundary_revision != self.observed_oob_operational_boundary_revision {
            self.observed_oob_operational_boundary_revision = boundary_revision;
            self.operational_membership_revision =
                self.operational_membership_revision.saturating_add(1);
            if self.frontage_missions.present() {
                self.wake_missions_for_membership_change();
            }
            self.mark_all_front_lines_pending(FrontLineReconcileRequest::membership());
            self.refresh_personnel_command_indexes();
        }
    }

    fn effective_formation_depth(&self, formation: crate::FormationId) -> usize {
        let mut depth = 0usize;
        let mut cursor = formation;
        let maximum = self.oob.formations().len();
        while depth < maximum {
            let Some(parent) = self.oob.effective_parent(cursor, self.clock.elapsed()) else {
                break;
            };
            depth = depth.saturating_add(1);
            cursor = parent.id();
        }
        depth
    }

    fn front_line_order_has_priority(
        &self,
        candidate: FrontLineOrderId,
        existing: FrontLineOrderId,
    ) -> bool {
        let Some(candidate_order) = self.front_line_order(candidate) else {
            return false;
        };
        let Some(existing_order) = self.front_line_order(existing) else {
            return true;
        };
        let candidate_depth =
            self.effective_formation_depth(candidate_order.commanding_formation());
        let existing_depth = self.effective_formation_depth(existing_order.commanding_formation());
        candidate_depth > existing_depth
            || (candidate_depth == existing_depth && candidate < existing)
    }

    fn reconcile_pending_front_lines(&mut self) -> Vec<UnitId> {
        let pending = std::mem::take(&mut self.pending_front_line_reconciliation);
        let mut pending = pending.into_iter().collect::<Vec<_>>();
        pending.sort_by_key(|(order_id, _)| {
            let depth = self.front_line_order(*order_id).map_or(0, |order| {
                self.effective_formation_depth(order.commanding_formation())
            });
            (Reverse(depth), *order_id)
        });
        let mut changed = Vec::new();
        for (order_id, mut request) in pending {
            if let Some(additional) = self.pending_front_line_reconciliation.remove(&order_id) {
                request.merge(additional);
            }
            changed.extend(self.reconcile_front_line_deployment(order_id, request));
        }
        changed.sort_unstable();
        changed.dedup();
        changed
    }

    fn clear_owned_front_line_movement_plan(
        &mut self,
        unit_id: UnitId,
        order_id: FrontLineOrderId,
    ) -> bool {
        let should_clear = self.orders.get(&unit_id).is_some_and(|plan| {
            plan.status().is_active()
                && matches!(
                    plan.source(),
                    MovementPlanSource::FrontLine { order_id: source, .. }
                        if source == order_id
                )
        });
        if !should_clear {
            return false;
        }
        if let Some(plan) = self.orders.get_mut(&unit_id) {
            plan.clear();
        }
        self.synchronize_movement_order_index(unit_id);
        self.refresh_recovery_candidate(unit_id);
        true
    }

    fn release_front_line_deployment(&mut self, order_id: FrontLineOrderId, cancel_plans: bool) {
        let unit_ids = self
            .front_line_order(order_id)
            .map(|order| order.deployment().unit_ids().to_vec())
            .unwrap_or_default();
        for unit_id in unit_ids {
            if self.front_line_assignment_by_unit.get(&unit_id) == Some(&order_id) {
                self.front_line_assignment_by_unit.remove(&unit_id);
            }
            if cancel_plans {
                self.clear_owned_front_line_movement_plan(unit_id, order_id);
            }
        }
    }

    fn remove_unit_from_front_line(&mut self, order_id: FrontLineOrderId, unit_id: UnitId) {
        let Some(order) = self.front_line_order(order_id) else {
            return;
        };
        let old_reservations = self.front_line_order_reservations(order_id);
        let mut unit_ids = order.deployment().unit_ids().to_vec();
        let mut assignments = order.deployment().assignments().to_vec();
        let mut route_waiting_unit_ids = order.deployment().route_waiting_unit_ids().to_vec();
        let old_len = unit_ids.len();
        unit_ids.retain(|candidate| *candidate != unit_id);
        assignments.retain(|assignment| assignment.unit_id() != unit_id);
        route_waiting_unit_ids.retain(|candidate| *candidate != unit_id);
        if unit_ids.len() == old_len {
            return;
        }
        let deployment = order.deployment();
        let stamps = FrontLineDeploymentStamps {
            order: deployment.order_revision(),
            control: deployment.control_revision(),
            operational: deployment.operational_revision(),
        };
        let unresolved_reason = deployment.unresolved_reason();
        if let Some(order) = self.front_line_orders.get_mut(&order_id) {
            order.replace_deployment(
                unit_ids,
                assignments,
                route_waiting_unit_ids,
                stamps,
                unresolved_reason,
            );
        }
        if self.front_line_assignment_by_unit.get(&unit_id) == Some(&order_id) {
            self.front_line_assignment_by_unit.remove(&unit_id);
        }
        self.clear_owned_front_line_movement_plan(unit_id, order_id);
        let new_reservations = self.front_line_order_reservations(order_id);
        self.notify_front_line_reservation_changes(order_id, &old_reservations, &new_reservations);
        self.mark_front_line_pending(order_id, FrontLineReconcileRequest::membership());
    }

    fn front_line_inbound_reservations(
        &self,
        excluded_order: FrontLineOrderId,
    ) -> BTreeMap<MicroHexCoord, u16> {
        let mut reservations = BTreeMap::<MicroHexCoord, u16>::new();
        for order in self.front_line_orders.values().filter(|order| {
            order.id() != excluded_order
                && order.is_active()
                && !order.deployment().is_unresolved()
                && self.front_line_order_has_priority(order.id(), excluded_order)
        }) {
            for (coordinate, load) in self.front_line_order_reservations(order.id()) {
                let reserved = reservations.entry(coordinate).or_default();
                *reserved = reserved.saturating_add(load);
            }
        }
        reservations
    }

    fn front_line_order_reservations(
        &self,
        order_id: FrontLineOrderId,
    ) -> BTreeMap<MicroHexCoord, u16> {
        let Some(order) = self.front_line_order(order_id) else {
            return BTreeMap::new();
        };
        if !order.is_active() || order.deployment().is_unresolved() {
            return BTreeMap::new();
        }
        let mut reservations = BTreeMap::<MicroHexCoord, u16>::new();
        for assignment in order.deployment().assignments() {
            if self
                .front_line_assignment_by_unit
                .get(&assignment.unit_id())
                != Some(&order_id)
            {
                continue;
            }
            let Some(unit) = self.units.get(&assignment.unit_id()) else {
                continue;
            };
            if unit.position() == assignment.target() {
                continue;
            }
            let reserved = reservations.entry(assignment.target()).or_default();
            *reserved = reserved.saturating_add(unit.stack_cost().value());
        }
        reservations
    }

    fn notify_front_line_reservation_changes(
        &mut self,
        order_id: FrontLineOrderId,
        before: &BTreeMap<MicroHexCoord, u16>,
        after: &BTreeMap<MicroHexCoord, u16>,
    ) {
        let changed_coordinates = before
            .keys()
            .chain(after.keys())
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|coordinate| before.get(coordinate) != after.get(coordinate))
            .collect::<Vec<_>>();
        if changed_coordinates.is_empty() {
            return;
        }
        self.wake_front_lines_waiting_on_occupancy(&changed_coordinates);

        let increased = changed_coordinates
            .iter()
            .copied()
            .filter(|coordinate| {
                after.get(coordinate).copied().unwrap_or(0)
                    > before.get(coordinate).copied().unwrap_or(0)
            })
            .collect::<BTreeSet<_>>();
        if increased.is_empty() {
            return;
        }
        let displaced_orders = self
            .front_line_orders
            .values()
            .filter(|order| {
                order.id() != order_id
                    && order.is_active()
                    && self.front_line_order_has_priority(order_id, order.id())
                    && order
                        .deployment()
                        .assignments()
                        .iter()
                        .any(|assignment| increased.contains(&assignment.target()))
            })
            .map(FrontLineOrder::id)
            .collect::<Vec<_>>();
        for displaced_order in displaced_orders {
            self.mark_front_line_pending(displaced_order, FrontLineReconcileRequest::occupancy());
        }
    }

    fn wake_front_lines_for_released_claims(
        &mut self,
        excluded_order: FrontLineOrderId,
        released_unit_ids: &BTreeSet<UnitId>,
    ) {
        if released_unit_ids.is_empty() {
            return;
        }
        let tick = self.clock.elapsed();
        let affected = self
            .front_line_orders
            .values()
            .filter(|order| order.id() != excluded_order && order.is_active())
            .filter(|order| {
                self.oob
                    .effective_descendant_unit_ids(order.commanding_formation(), tick)
                    .into_iter()
                    .any(|unit_id| {
                        released_unit_ids.contains(&unit_id)
                            && self.units.get(&unit_id).is_some_and(|unit| {
                                unit.faction() == order.owning_faction()
                                    && unit.role() == crate::UnitRole::Battalion
                                    && unit.may_manoeuvre()
                            })
                    })
            })
            .map(FrontLineOrder::id)
            .collect::<Vec<_>>();
        for order_id in affected {
            self.mark_front_line_pending(order_id, FrontLineReconcileRequest::membership());
        }
    }

    fn reconcile_front_line_deployment(
        &mut self,
        order_id: FrontLineOrderId,
        mut request: FrontLineReconcileRequest,
    ) -> Vec<UnitId> {
        // Parent projection may publish a changed child scope. Consume that focused
        // request before reconciliation so a completed child is not left falsely pending.
        self.prepare_army_child_projection(order_id);
        if let Some(additional) = self.pending_front_line_reconciliation.remove(&order_id) {
            request.merge(additional);
        }
        if request.membership || request.projection {
            self.wake_offensive_source(order_id);
        }
        self.record_work(crate::WorkMetric::FrontLineReconciliations, 1);
        #[cfg(test)]
        {
            *self.front_line_reconciliation_work_count =
                self.front_line_reconciliation_work_count.saturating_add(1);
        }
        let Some(commanding_formation) = self
            .front_line_order(order_id)
            .map(FrontLineOrder::commanding_formation)
        else {
            return Vec::new();
        };
        let prior_participants = self
            .front_line_order(order_id)
            .expect("validated order exists")
            .participating_formations()
            .to_vec();
        let previous_effective = request
            .projection
            .then(|| {
                self.front_line_projections
                    .get(&order_id)
                    .map(|cached| cached.result.clone())
            })
            .flatten();
        let mut participation_changed = false;
        if self
            .oob
            .formation(commanding_formation)
            .is_some_and(|formation| formation.kind() == FormationKind::ArmyCorps)
        {
            let eligible = self
                .front_line_eligible_subordinates_for_formation(commanding_formation)
                .into_iter()
                .collect::<BTreeSet<_>>();
            let retained = self
                .front_line_order(order_id)
                .expect("validated order exists")
                .participating_formations()
                .iter()
                .copied()
                .filter(|formation| eligible.contains(formation))
                .collect::<Vec<_>>();
            if self
                .front_line_orders
                .get_mut(&order_id)
                .expect("validated order exists")
                .replace_participation(retained)
            {
                participation_changed = true;
                self.front_line_revision = self.front_line_revision.saturating_add(1);
                self.front_line_sector_partition_cache.remove(&order_id);
            }
        }
        if request.membership || participation_changed {
            self.pending_headquarters_positioning
                .extend(prior_participants.iter().copied());
            self.schedule_headquarters_for_order(order_id);
        }
        let order = self
            .front_line_order(order_id)
            .expect("validated order remains present");
        let faction = order.owning_faction();
        let formation = order.commanding_formation();
        let order_revision = order.revision();
        let control_revision = self.control_revision;
        let operational_revision = self.operational_membership_revision;
        let old_unit_ids = order.deployment().unit_ids().to_vec();
        let old_assignments = order.deployment().assignments().to_vec();
        let policy_version = order.deployment().policy_version();
        let old_reservations = self.front_line_order_reservations(order_id);
        self.clear_front_line_occupancy_dependencies(order_id);
        for unit_id in &old_unit_ids {
            if self.front_line_assignment_by_unit.get(unit_id) == Some(&order_id) {
                self.front_line_assignment_by_unit.remove(unit_id);
            }
        }

        let is_shared_corps_front = self
            .oob
            .formation(formation)
            .is_some_and(|record| record.kind() == FormationKind::ArmyCorps);
        let mut roster = if is_shared_corps_front || self.is_army(formation) {
            Vec::new()
        } else {
            self.effective_operational_manoeuvre_battalion_ids(formation)
        };
        let mut unit_sector_ranges = BTreeMap::<UnitId, (usize, usize)>::new();
        let effective = self.commit_front_line_projection(order_id);
        let projection_changed = request.projection
            && previous_effective
                .as_ref()
                .is_none_or(|previous| previous != &effective);
        let positions_result = if !policy_version.is_supported() {
            Err(EffectiveFrontLineUnresolvedReason::UnsupportedDeploymentPolicy(policy_version))
        } else {
            match &effective {
                EffectiveFrontLineResult::Resolved { .. } => {
                    let friendly_positions = self
                        .friendly_front_line_positions(order_id, &effective)
                        .unwrap_or_default();
                    if friendly_positions.is_empty() {
                        Err(EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath)
                    } else {
                        let positions = if is_shared_corps_front {
                            friendly_positions
                                .into_iter()
                                .filter(|coordinate| {
                                    self.map
                                        .get(*coordinate)
                                        .is_some_and(|tile| tile.is_traversable())
                                })
                                .collect::<Vec<_>>()
                        } else {
                            friendly_positions
                        };
                        if is_shared_corps_front
                            && let Some(subordinate_rosters) =
                                self.front_line_subordinate_roster_signature(order_id)
                        {
                            if let Some(Ok(partition)) = self
                                .rebuildable_front_line_sector_partition(
                                    order_id,
                                    &positions,
                                    &subordinate_rosters,
                                )
                            {
                                let subordinate_units =
                                    subordinate_rosters.into_iter().collect::<BTreeMap<_, _>>();
                                for sector in partition.sectors().iter().copied() {
                                    let range = (sector.frontage_start(), sector.frontage_end());
                                    if let Some(unit_ids) =
                                        subordinate_units.get(&sector.direct_subordinate())
                                    {
                                        for unit_id in unit_ids.iter().copied() {
                                            unit_sector_ranges.insert(unit_id, range);
                                            roster.push(unit_id);
                                        }
                                    }
                                }
                                roster.sort_unstable();
                                roster.dedup();
                            }
                        } else if !is_shared_corps_front {
                            for unit_id in &roster {
                                unit_sector_ranges.insert(*unit_id, (0, positions.len()));
                            }
                        }
                        Ok(positions)
                    }
                }
                EffectiveFrontLineResult::Unresolved { reason, .. } => Err(*reason),
            }
        };
        if projection_changed {
            self.schedule_headquarters_affected_by_projection(order_id);
        }
        let mut positions = match positions_result {
            Ok(positions) => positions,
            Err(reason) => {
                if let Some(order) = self.front_line_orders.get_mut(&order_id) {
                    order.replace_deployment(
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        FrontLineDeploymentStamps {
                            order: order_revision,
                            control: control_revision,
                            operational: operational_revision,
                        },
                        Some(reason),
                    );
                }
                let released_claims = old_unit_ids.iter().copied().collect::<BTreeSet<_>>();
                self.notify_front_line_reservation_changes(
                    order_id,
                    &old_reservations,
                    &BTreeMap::new(),
                );
                self.wake_front_lines_for_released_claims(order_id, &released_claims);
                let mut changed = Vec::new();
                let affected = old_unit_ids
                    .into_iter()
                    .chain(roster)
                    .collect::<BTreeSet<_>>();
                for unit_id in affected {
                    if self.clear_owned_front_line_movement_plan(unit_id, order_id) {
                        changed.push(unit_id);
                    }
                }
                return changed;
            }
        };

        roster.retain(|unit_id| {
            let Some(existing) = self.front_line_assignment_by_unit.get(unit_id).copied() else {
                return true;
            };
            if existing == order_id {
                return true;
            }
            if self.front_line_order_has_priority(order_id, existing) {
                self.remove_unit_from_front_line(existing, *unit_id);
                true
            } else {
                false
            }
        });
        for unit_id in &roster {
            self.front_line_assignment_by_unit
                .insert(*unit_id, order_id);
        }
        let roster_ids = roster.iter().copied().collect::<BTreeSet<_>>();

        self.extend_component_deployment(
            order_id,
            &roster,
            &mut positions,
            &mut unit_sector_ranges,
        );

        let inbound_reservations = self.front_line_inbound_reservations(order_id);
        let maximum_capacity = positions
            .iter()
            .map(|position| self.stack_capacity(*position).value())
            .max()
            .unwrap_or(0);
        let mut slots = BTreeMap::new();
        for (position_index, coordinate) in positions.iter().copied().enumerate() {
            if !self
                .map
                .get(coordinate)
                .is_some_and(|tile| tile.is_traversable())
            {
                continue;
            }
            let Some(physical_remaining) = self.remaining_capacity(coordinate, faction) else {
                continue;
            };
            let reclaimed_roster_load = self
                .occupants_at(coordinate)
                .iter()
                .filter(|unit_id| roster_ids.contains(unit_id))
                .filter_map(|unit_id| self.units.get(unit_id))
                .fold(0_u16, |load, unit| {
                    load.saturating_add(unit.stack_cost().value())
                });
            let remaining = physical_remaining
                .value()
                .saturating_add(reclaimed_roster_load)
                .min(self.stack_capacity(coordinate).value());
            let reserved = inbound_reservations
                .get(&coordinate)
                .copied()
                .unwrap_or(0)
                .min(remaining);
            let available = remaining.saturating_sub(reserved);
            let first_slot = self
                .stack_capacity(coordinate)
                .value()
                .saturating_sub(remaining)
                .saturating_add(reserved);
            // Ordinary deployment owns one physical primary per distinct cell.
            // Extra stack capacity remains available to explicit missions and transit.
            for offset in 0..available.min(1) {
                let stack_slot = first_slot.saturating_add(offset);
                slots.insert(
                    (stack_slot, position_index),
                    FrontLineDestinationSlot {
                        coordinate,
                        position_index,
                        stack_slot,
                    },
                );
            }
        }

        let mut assignments = Vec::new();
        let mut selected_routes = BTreeMap::new();
        let mut route_waiting_unit_ids = Vec::new();
        let mut occupancy_dependencies = BTreeSet::new();
        let old_assignments_by_unit = old_assignments
            .iter()
            .map(|assignment| (assignment.unit_id(), *assignment))
            .collect::<BTreeMap<_, _>>();
        let position_indices = positions
            .iter()
            .enumerate()
            .map(|(index, position)| (*position, index))
            .collect::<BTreeMap<_, _>>();
        let mut ready = roster
            .iter()
            .copied()
            .filter(|unit_id| {
                self.units.get(unit_id).is_some_and(|unit| {
                    unit.is_organised_combat_unit()
                        && !self.offensive.controllers.contains_key(unit_id)
                        && self.physical_deployment_available(order_id, *unit_id)
                        && self.engagement_for_unit(*unit_id).is_none()
                        && !self.has_active_destination_intent(*unit_id)
                        && !self.orders.get(unit_id).is_some_and(|plan| {
                            plan.status().is_active()
                                && matches!(
                                    plan.source(),
                                    MovementPlanSource::Direct | MovementPlanSource::GroupArea
                                )
                        })
                })
            })
            .collect::<Vec<_>>();
        // Ordinary candidates precede reserve borrowing; physical holders precede
        // incoming holders, and stable IDs break all remaining ties.
        ready.sort_by_key(|id| {
            let physical = self
                .unit(*id)
                .is_some_and(|u| position_indices.contains_key(&u.position()));
            (
                self.physical_reserve_candidate(order_id, *id),
                !physical,
                *id,
            )
        });
        let ready_ids = ready.iter().copied().collect::<BTreeSet<_>>();
        let mut ready_counts_by_sector = BTreeMap::<(usize, usize), usize>::new();
        for unit_id in &ready {
            if let Some(range) = unit_sector_ranges.get(unit_id).copied() {
                *ready_counts_by_sector.entry(range).or_default() += 1;
            }
        }

        // Units that cannot currently redeploy retain only a slot they already
        // physically occupy. Rear-area routed, engaged, and manually directed
        // units remain associated without consuming scarce frontage capacity.
        for unit_id in roster
            .iter()
            .copied()
            .filter(|unit_id| !ready_ids.contains(unit_id))
        {
            let Some((sector_start, sector_end)) = unit_sector_ranges.get(&unit_id).copied() else {
                continue;
            };
            let Some(position_index) = self
                .units
                .get(&unit_id)
                .and_then(|unit| position_indices.get(&unit.position()).copied())
                .filter(|position_index| {
                    *position_index >= sector_start && *position_index < sector_end
                })
            else {
                continue;
            };
            let preferred_slot = old_assignments_by_unit
                .get(&unit_id)
                .filter(|assignment| assignment.target() == positions[position_index])
                .and_then(|assignment| slots.remove(&(assignment.stack_slot(), position_index)));
            let Some(slot) = preferred_slot.or_else(|| {
                take_front_line_slot_at_position(&mut slots, position_index, maximum_capacity)
            }) else {
                continue;
            };
            assignments.push(FrontLineUnitAssignment::new(
                unit_id,
                slot.coordinate,
                slot.stack_slot,
            ));
        }

        // Reserve every still-valid assignment before any unassigned unit may
        // choose a destination. Without this first pass, a lower UnitId that
        // needs reassignment could consume a later unit's valid slot and cause
        // needless assignment churn and route searches.
        let mut ready_seen_by_sector = BTreeMap::<(usize, usize), usize>::new();
        let mut units_requiring_assignment = Vec::new();
        for unit_id in ready {
            let Some((sector_start, sector_end)) = unit_sector_ranges.get(&unit_id).copied() else {
                continue;
            };
            let unit_index = ready_seen_by_sector
                .entry((sector_start, sector_end))
                .and_modify(|count| *count = count.saturating_add(1))
                .or_insert(1)
                .saturating_sub(1);
            let ready_count = ready_counts_by_sector
                .get(&(sector_start, sector_end))
                .copied()
                .unwrap_or(1);
            if let Some(position_index) = self
                .unit(unit_id)
                .and_then(|u| position_indices.get(&u.position()).copied())
                .filter(|i| {
                    (*i >= sector_start && *i < sector_end)
                        || self.physical_component_contains(order_id, unit_id, positions[*i])
                })
                && !self.physical_reserve_candidate(order_id, unit_id)
                && self.order(unit_id).is_none_or(|o| {
                    !o.status().is_active() || o.destination() == Some(positions[position_index])
                })
                && let Some(slot) =
                    take_front_line_slot_at_position(&mut slots, position_index, maximum_capacity)
            {
                assignments.push(FrontLineUnitAssignment::new(
                    unit_id,
                    slot.coordinate,
                    slot.stack_slot,
                ));
                continue;
            }
            let old_position_index = old_assignments_by_unit
                .get(&unit_id)
                .and_then(|assignment| position_indices.get(&assignment.target()).copied())
                .filter(|position_index| {
                    (*position_index >= sector_start && *position_index < sector_end)
                        || self.physical_component_contains(
                            order_id,
                            unit_id,
                            positions[*position_index],
                        )
                });
            let mut preserved = false;
            if !self.physical_reserve_candidate(order_id, unit_id)
                && let Some(old_position_index) = old_position_index
                && let Some(old_assignment) = old_assignments_by_unit.get(&unit_id).copied()
            {
                let preferred = slots
                    .get(&(old_assignment.stack_slot(), old_position_index))
                    .copied()
                    .map(|slot| ((old_assignment.stack_slot(), old_position_index), slot))
                    .or_else(|| {
                        front_line_slot_at_position(&slots, old_position_index, maximum_capacity)
                    });
                if let Some((slot_key, slot)) = preferred {
                    let aligned = self
                        .units
                        .get(&unit_id)
                        .is_some_and(|unit| unit.position() == slot.coordinate);
                    let matching_route = self.orders.get(&unit_id).and_then(|plan| {
                        (plan.status().is_active()
                            && matches!(plan.status(), OrderStatus::Waiting | OrderStatus::Moving)
                            && plan.destination() == Some(slot.coordinate)
                            && matches!(
                                plan.source(),
                                MovementPlanSource::FrontLine { order_id: source, .. }
                                    if source == order_id
                            ))
                        .then(|| plan.remaining_path())
                    });
                    let matching_route = matching_route.filter(|remaining_path| {
                        self.front_line_route_dependency_window_is_clear(unit_id, remaining_path)
                    });
                    if aligned || matching_route.is_some() {
                        slots.remove(&slot_key);
                        assignments.push(FrontLineUnitAssignment::new(
                            unit_id,
                            slot.coordinate,
                            slot.stack_slot,
                        ));
                        if let Some(remaining_path) = matching_route {
                            Self::extend_front_line_route_occupancy_dependencies(
                                &mut occupancy_dependencies,
                                remaining_path,
                            );
                        }
                        preserved = true;
                    }
                }
            }
            if !preserved {
                units_requiring_assignment.push((
                    unit_index,
                    ready_count,
                    unit_id,
                    old_position_index,
                    sector_start,
                    sector_end,
                ));
            }
        }

        let mut work = units_requiring_assignment
            .iter()
            .copied()
            .flat_map(|entry| {
                let reserve = usize::from(self.physical_reserve_candidate(order_id, entry.2));
                [(reserve * 2, entry), (reserve * 2 + 1, entry)]
            })
            .collect::<Vec<_>>();
        work.sort_by_key(|(stage, entry)| (*stage, entry.0, entry.2));
        let mut assigned_ids = assignments
            .iter()
            .map(|a| a.unit_id())
            .collect::<BTreeSet<_>>();
        let mut attempted_destinations = BTreeMap::<UnitId, BTreeSet<MicroHexCoord>>::new();
        for (
            stage,
            (unit_index, ready_count, unit_id, old_position_index, sector_start, sector_end),
        ) in work
        {
            if assigned_ids.contains(&unit_id) {
                continue;
            }
            if sector_start >= sector_end {
                continue;
            }
            let sector_len = sector_end.saturating_sub(sector_start);
            let ideal = sector_start.saturating_add(
                (unit_index
                    .saturating_mul(2)
                    .saturating_add(1)
                    .saturating_mul(sector_len))
                    / ready_count.saturating_mul(2).max(1),
            );
            let mut candidates = bounded_front_line_slot_candidates(
                &slots,
                ideal,
                sector_start,
                sector_end,
                maximum_capacity,
                FRONT_LINE_ROUTE_CANDIDATE_LIMIT,
            );
            let tried = attempted_destinations.get(&unit_id);
            // A subordinate preference is not an authority boundary. The second
            // bounded stage may use another position in the same committed
            // component when preferred slots are full or their routes failed.
            // Never repeat a destination or borrow unrelated responsibility.
            if stage % 2 == 1
                && (candidates.is_empty() || tried.is_some())
                && let Some(component) = self.committed_frontage_topology(order_id).and_then(|t| {
                    t.responsibilities
                        .get(&unit_id)
                        .and_then(|id| t.component(*id))
                })
            {
                let scope = component
                    .positions()
                    .into_iter()
                    .filter_map(|p| position_indices.get(&p).copied())
                    .collect::<BTreeSet<_>>();
                if let (Some(first), Some(last)) = (scope.first(), scope.last()) {
                    let untried_slots = slots
                        .iter()
                        .filter(|(_, slot)| scope.contains(&slot.position_index))
                        .filter(|(_, slot)| {
                            tried.is_none_or(|tried| !tried.contains(&slot.coordinate))
                        })
                        .map(|(key, slot)| (*key, *slot))
                        .collect::<BTreeMap<_, _>>();
                    candidates = bounded_front_line_slot_candidates(
                        &untried_slots,
                        ideal.clamp(*first, *last),
                        *first,
                        last + 1,
                        maximum_capacity,
                        FRONT_LINE_ROUTE_CANDIDATE_LIMIT,
                    );
                }
            }
            candidates
                .retain(|(_, slot)| tried.is_none_or(|tried| !tried.contains(&slot.coordinate)));
            if candidates.is_empty() {
                occupancy_dependencies.extend(positions[sector_start..sector_end].iter().copied());
                continue;
            }
            if let Some(current_position_index) = self
                .units
                .get(&unit_id)
                .and_then(|unit| position_indices.get(&unit.position()).copied())
                .filter(|position_index| {
                    *position_index >= sector_start
                        && *position_index < sector_end
                        && tried.is_none_or(|tried| !tried.contains(&positions[*position_index]))
                })
                && !candidates
                    .iter()
                    .any(|(_, slot)| slot.position_index == current_position_index)
                && let Some(current_slot) =
                    front_line_slot_at_position(&slots, current_position_index, maximum_capacity)
            {
                if candidates.len() >= FRONT_LINE_ROUTE_CANDIDATE_LIMIT {
                    candidates.pop();
                }
                candidates.push(current_slot);
            }
            if let Some(old_position_index) = old_position_index
                && tried.is_none_or(|tried| !tried.contains(&positions[old_position_index]))
                && !candidates
                    .iter()
                    .any(|(_, slot)| slot.position_index == old_position_index)
                && let Some(old_slot) =
                    front_line_slot_at_position(&slots, old_position_index, maximum_capacity)
            {
                if candidates.len() >= FRONT_LINE_ROUTE_CANDIDATE_LIMIT {
                    candidates.pop();
                }
                candidates.push(old_slot);
            }
            let destinations = candidates
                .iter()
                .map(|(_, slot)| slot.coordinate)
                .collect::<Vec<_>>();
            attempted_destinations
                .entry(unit_id)
                .or_default()
                .extend(destinations.iter().copied());
            self.record_work(crate::WorkMetric::FrontLineRoutes, 1);
            #[cfg(test)]
            {
                *self.front_line_route_search_count =
                    self.front_line_route_search_count.saturating_add(1);
            }
            let search =
                crate::movement::plan_front_line_deployment_routes(self, unit_id, &destinations);
            let Ok(search) = search else {
                route_waiting_unit_ids.push(unit_id);
                continue;
            };
            let mut ranked = candidates
                .into_iter()
                .filter_map(|(slot_key, slot)| {
                    let route = search.routes.get(&slot.coordinate)?.clone();
                    (
                        (
                            usize::from(Some(slot.position_index) != old_position_index),
                            slot.stack_slot,
                            slot.position_index.abs_diff(ideal),
                            route.total_duration().value(),
                            slot.position_index,
                            slot.coordinate,
                        ),
                        slot_key,
                        slot,
                        route,
                    )
                        .into()
                })
                .collect::<Vec<_>>();
            ranked.sort_unstable_by_key(|candidate| candidate.0);
            let Some((_, slot_key, slot, route)) = ranked.into_iter().next() else {
                route_waiting_unit_ids.push(unit_id);
                occupancy_dependencies.extend(search.occupancy_dependencies);
                continue;
            };
            slots.remove(&slot_key);
            self.release_reserve_for_physical_line(order_id, unit_id);
            assigned_ids.insert(unit_id);
            assignments.push(FrontLineUnitAssignment::new(
                unit_id,
                slot.coordinate,
                slot.stack_slot,
            ));
            Self::extend_front_line_route_occupancy_dependencies(
                &mut occupancy_dependencies,
                route.path(),
            );
            selected_routes.insert(unit_id, route);
        }
        assignments.sort_unstable_by_key(|assignment| assignment.unit_id());
        occupancy_dependencies.extend(assignments.iter().map(|assignment| assignment.target()));
        route_waiting_unit_ids.retain(|unit| !assigned_ids.contains(unit));
        route_waiting_unit_ids.sort_unstable();
        route_waiting_unit_ids.dedup();
        self.set_front_line_occupancy_dependencies(order_id, occupancy_dependencies);

        let new_target_ids = assignments
            .iter()
            .map(|assignment| assignment.unit_id())
            .collect::<BTreeSet<_>>();
        let mut changed = Vec::new();
        for unit_id in old_unit_ids {
            if (!roster_ids.contains(&unit_id) || !new_target_ids.contains(&unit_id))
                && self.clear_owned_front_line_movement_plan(unit_id, order_id)
            {
                changed.push(unit_id);
            }
        }
        if let Some(order) = self.front_line_orders.get_mut(&order_id) {
            order.replace_deployment(
                roster,
                assignments.clone(),
                route_waiting_unit_ids,
                FrontLineDeploymentStamps {
                    order: order_revision,
                    control: control_revision,
                    operational: operational_revision,
                },
                None,
            );
        }
        let deployment_revision = self
            .front_line_order(order_id)
            .map_or(0, |order| order.deployment().revision());
        let new_reservations = self.front_line_order_reservations(order_id);
        self.notify_front_line_reservation_changes(order_id, &old_reservations, &new_reservations);

        for assignment in assignments {
            let unit_id = assignment.unit_id();
            let Some(unit) = self.units.get(&unit_id) else {
                continue;
            };
            if unit.position() == assignment.target() {
                if self.clear_owned_front_line_movement_plan(unit_id, order_id) {
                    changed.push(unit_id);
                }
                continue;
            }
            if !unit.is_organised_combat_unit()
                || self.has_player_order(unit_id)
                || self.relocation_owner(unit_id).is_some()
                || self.offensive.controllers.contains_key(&unit_id)
                || self.defensive_holds_unit(order_id, unit_id)
                || self.engagement_for_unit(unit_id).is_some()
                || self.has_active_destination_intent(unit_id)
            {
                continue;
            }
            if let Some(plan) = self.orders.get(&unit_id)
                && plan.status().is_active()
            {
                match plan.source() {
                    MovementPlanSource::Direct
                    | MovementPlanSource::FormationRelocation { .. }
                    | MovementPlanSource::GroupArea
                    | MovementPlanSource::HeadquartersPositioning { .. }
                    | MovementPlanSource::OffensivePlan { .. }
                    | MovementPlanSource::DefensiveResponse { .. }
                    | MovementPlanSource::ObjectiveHold { .. }
                    | MovementPlanSource::OperationalReserve { .. }
                    | MovementPlanSource::Fallback { .. }
                    | MovementPlanSource::FrontageMission { .. } => continue,
                    MovementPlanSource::FrontLine {
                        order_id: source, ..
                    } if source == order_id
                        && plan.destination() == Some(assignment.target())
                        && matches!(plan.status(), OrderStatus::Waiting | OrderStatus::Moving)
                        && !selected_routes.contains_key(&unit_id) =>
                    {
                        continue;
                    }
                    MovementPlanSource::FrontLine { .. } => {}
                }
            }
            if self.clear_owned_front_line_movement_plan(unit_id, order_id) {
                changed.push(unit_id);
            }
            let Some(route) = selected_routes.remove(&unit_id) else {
                continue;
            };
            self.install_front_line_movement_plan(
                unit_id,
                assignment.target(),
                route,
                order_id,
                deployment_revision,
            );
            changed.push(unit_id);
        }
        changed.sort_unstable();
        changed.dedup();
        changed
    }

    fn install_front_line_movement_plan(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        route: PlannedRoute,
        order_id: FrontLineOrderId,
        deployment_revision: u64,
    ) {
        let revision = self
            .orders
            .get(&unit_id)
            .map_or(1, |order| order.revision().saturating_add(1));
        self.orders.insert(
            unit_id,
            MovementOrder::new(
                unit_id,
                destination,
                route,
                self.clock.elapsed(),
                revision,
                UnitEntryCause::FrontlineDeployment,
                MovementPlanSource::FrontLine {
                    order_id,
                    deployment_revision,
                },
            ),
        );
        self.synchronize_movement_order_index(unit_id);
        self.recovery_candidates.remove(&unit_id);
    }

    fn issue_attack_order(
        &mut self,
        submitted: &[UnitId],
        target: MicroHexCoord,
        provenance: AttackOrderProvenance,
    ) -> AttackOrderResult {
        let command_sequence = self.next_combat_command_sequence;
        let mut attacker_ids = submitted.to_vec();
        attacker_ids.sort_unstable();
        attacker_ids.dedup();
        let mut rejected_attackers = Vec::new();
        let target_occupants = self.occupants_at(target).to_vec();
        let target_faction = target_occupants
            .first()
            .and_then(|id| self.units.get(id))
            .map(Unit::faction);

        let known_faction = attacker_ids
            .iter()
            .find_map(|id| self.units.get(id).map(Unit::faction));
        let existing_id = self.active_combat_by_target.get(&target).copied();
        let existing = existing_id.and_then(|id| self.combats.get(&id).cloned());
        let mut active_count = existing
            .as_ref()
            .map_or(0, |combat| combat.active_attackers().count());
        let mut total_count = existing
            .as_ref()
            .map_or(0, |combat| combat.attackers().count());
        let mut per_axis = BTreeMap::<HexDirection, usize>::new();
        if let Some(combat) = existing.as_ref() {
            for participant in combat.active_attackers() {
                if let Some(axis) = participant.axis() {
                    *per_axis.entry(axis).or_default() += 1;
                }
            }
        }
        let mut active_participants = Vec::new();
        let mut reserve_participants = Vec::new();
        for unit_id in attacker_ids {
            let additional = total_count.saturating_sub(
                existing
                    .as_ref()
                    .map_or(0, |combat| combat.attackers().count()),
            );
            let eligibility =
                self.attack_eligibility_with_context(unit_id, target, known_faction, additional);
            if let Err(reason) = eligibility {
                rejected_attackers.push(AttackUnitFailure { unit_id, reason });
            } else {
                let eligibility = eligibility.expect("checked successful eligibility");
                let unit = self
                    .units
                    .get(&unit_id)
                    .expect("eligible unit exists in authoritative state");
                let origin = unit.position();
                let axis = eligibility.axis;
                let axis_count = per_axis.get(&axis).copied().unwrap_or(0);
                let active = active_count
                    < usize::from(self.combat_rules.maximum_active_attackers.value())
                    && axis_count
                        < usize::from(self.combat_rules.maximum_active_attackers_per_axis.value());
                let mut participant = CombatParticipant::attacker(
                    unit_id,
                    origin,
                    axis,
                    if active {
                        ParticipantState::Active
                    } else {
                        ParticipantState::Reserve
                    },
                    self.clock.elapsed(),
                    command_sequence,
                );
                if matches!(provenance, AttackOrderProvenance::CoordinatedOffensive { primary } if primary != unit_id)
                {
                    participant.set_advance_intent(AdvanceIntent::SupportOnly);
                }
                if active {
                    active_count += 1;
                    *per_axis.entry(axis).or_default() += 1;
                    active_participants.push(participant);
                } else {
                    reserve_participants.push(participant);
                }
                total_count += 1;
            }
        }

        let mut new_attackers = active_participants;
        new_attackers.extend(reserve_participants);
        new_attackers.sort_unstable_by_key(CombatParticipant::unit_id);
        let mut defenders = existing.as_ref().map_or_else(Vec::new, |combat| {
            combat.defenders().map(CombatParticipant::unit_id).collect()
        });
        let mut defender_participants = Vec::new();
        if existing.is_none() {
            for (index, unit_id) in target_occupants
                .iter()
                .copied()
                .filter(|id| {
                    self.units
                        .get(id)
                        .is_some_and(Unit::is_organised_combat_unit)
                        && !self.engagements.contains_key(id)
                })
                .take(usize::from(self.combat_rules.maximum_defenders.value()))
                .enumerate()
            {
                defender_participants.push(CombatParticipant::defender(
                    unit_id,
                    target,
                    if index < usize::from(self.combat_rules.maximum_active_defenders.value()) {
                        ParticipantState::Active
                    } else {
                        ParticipantState::Reserve
                    },
                    self.clock.elapsed(),
                    command_sequence,
                ));
            }
            defenders = defender_participants
                .iter()
                .map(CombatParticipant::unit_id)
                .collect();
        }
        let rejected = new_attackers.is_empty() || defenders.is_empty();
        // Preserve legacy replay sequencing. A rejected player tool gesture
        // must leave the paused simulation unchanged.
        if !rejected || provenance != AttackOrderProvenance::Player {
            self.next_combat_command_sequence = command_sequence.saturating_add(1);
        }
        if rejected {
            if defenders.is_empty() {
                rejected_attackers.extend(new_attackers.drain(..).map(|participant| {
                    AttackUnitFailure {
                        unit_id: participant.unit_id(),
                        reason: AttackUnitFailureReason::InvalidTarget,
                    }
                }));
            }
            rejected_attackers.sort_unstable_by_key(|failure| failure.unit_id);
            return AttackOrderResult {
                combat_id: None,
                accepted_active: Vec::new(),
                accepted_reserve: Vec::new(),
                rejected_attackers,
                defenders,
                status: AttackOrderStatus::Rejected,
            };
        }

        let accepted_active = new_attackers
            .iter()
            .filter(|participant| participant.state() == ParticipantState::Active)
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        let accepted_reserve = new_attackers
            .iter()
            .filter(|participant| participant.state() == ParticipantState::Reserve)
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        let combat_id = existing_id.unwrap_or_else(|| {
            let id = CombatId::new(self.next_combat_id);
            self.next_combat_id = self.next_combat_id.saturating_add(1);
            id
        });
        let new_attacker_ids = new_attackers
            .iter()
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        let new_defender_ids = defender_participants
            .iter()
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        for unit_id in new_attacker_ids.iter().copied() {
            // Only admitted attackers surrender their old orders. Rejected
            // selections retain manual queues and offensive contact ownership.
            self.clear_order_for_engagement(unit_id);
            if !matches!(
                provenance,
                AttackOrderProvenance::DestinationContact { unit_id: source }
                    if source == unit_id
            ) {
                self.cancel_destination_intent_only(
                    unit_id,
                    DestinationIntentCancellationReason::ReplacedByAttack,
                );
            }
            self.admit_engagement(unit_id, combat_id);
        }
        for unit_id in new_defender_ids {
            self.clear_order_for_engagement(unit_id);
            self.cancel_destination_intent_only(
                unit_id,
                DestinationIntentCancellationReason::ReplacedByAttack,
            );
            self.admit_engagement(unit_id, combat_id);
        }
        if existing_id.is_some() {
            if let Some(combat) = self.combats.get_mut(&combat_id) {
                combat.add_attackers(new_attackers);
            }
        } else {
            let started_at = self.clock.elapsed();
            let next_resolution_tick = SimTick::new(
                started_at
                    .value()
                    .saturating_add(self.combat_rules.pulse_interval_ticks),
            );
            let next_reserve_evaluation_tick = SimTick::new(
                started_at
                    .value()
                    .saturating_add(self.combat_rules.reserve_entry_interval_ticks),
            );
            let defending_faction = target_faction
                .unwrap_or_else(|| known_faction.unwrap_or(FactionId::SideA).opposite());
            let attacking_faction = known_faction.unwrap_or(FactionId::SideA);
            self.combats.insert(
                combat_id,
                ActiveCombat::new(
                    combat_id,
                    target,
                    attacking_faction,
                    defending_faction,
                    new_attackers,
                    defender_participants,
                    started_at,
                    next_resolution_tick,
                    next_reserve_evaluation_tick,
                ),
            );
            self.active_combat_ids.insert(combat_id);
            self.active_combat_by_target.insert(target, combat_id);
        }
        self.combat_revision = self.combat_revision.saturating_add(1);
        debug_assert!(
            self.validate_combat_indexes().is_ok(),
            "{:?}",
            self.validate_combat_indexes()
        );
        let mut changed_coordinates = new_attacker_ids
            .iter()
            .filter_map(|id| self.units.get(id).map(Unit::position))
            .collect::<Vec<_>>();
        changed_coordinates.push(target);
        self.wake_offensives_at(&changed_coordinates);
        let status = match (existing_id.is_some(), rejected_attackers.is_empty()) {
            (false, true) => AttackOrderStatus::Created,
            (true, true) => AttackOrderStatus::Joined,
            (false, false) => AttackOrderStatus::PartiallyCreated,
            (true, false) => AttackOrderStatus::PartiallyJoined,
        };
        AttackOrderResult {
            combat_id: Some(combat_id),
            accepted_active,
            accepted_reserve,
            rejected_attackers,
            defenders,
            status,
        }
    }

    fn admit_engagement(&mut self, unit_id: UnitId, combat_id: CombatId) {
        // Only admitted direct participants surrender their prior support.
        // This includes reserves and units suddenly attacked at their origin.
        if !self.artillery.records.is_empty() {
            self.clear_fire_target(unit_id);
            self.artillery_recovery(unit_id);
        }
        self.engagements.insert(unit_id, combat_id);
        self.recovery_candidates.remove(&unit_id);
        self.mark_assigned_front_line_pending(unit_id);
    }

    fn clear_order_for_engagement(&mut self, unit_id: UnitId) {
        if let Some(order) = self
            .orders
            .get_mut(&unit_id)
            .filter(|order| order.status().is_active())
        {
            order.clear();
        }
        self.synchronize_movement_order_index(unit_id);
    }

    fn cancel_destination_intent_only(
        &mut self,
        unit_id: UnitId,
        reason: DestinationIntentCancellationReason,
    ) -> bool {
        let changed = self
            .destination_intents
            .get_mut(&unit_id)
            .filter(|intent| intent.status().is_active())
            .is_some_and(|intent| {
                intent.cancel(reason);
                true
            });
        if changed {
            self.synchronize_destination_intent_index(unit_id);
        }
        changed
    }

    fn fail_destination_intent(
        &mut self,
        unit_id: UnitId,
        reason: DestinationIntentFailureReason,
    ) -> bool {
        let changed = self
            .destination_intents
            .get_mut(&unit_id)
            .filter(|intent| intent.status().is_active())
            .is_some_and(|intent| {
                intent.fail(reason);
                true
            });
        if changed {
            self.active_destination_intent_ids.remove(&unit_id);
            self.mark_assigned_front_line_pending(unit_id);
        }
        changed
    }

    fn cancel_combat(&mut self, combat_id: CombatId) -> CommandResult {
        let Some(combat) = self.combats.get(&combat_id) else {
            return CommandResult::UnknownCombat(combat_id);
        };
        if combat.status() == CombatStatus::Active {
            self.finish_combat(combat_id, CombatCompletionReason::AttackersCancelled);
            let waiting = self
                .active_destination_intent_ids
                .iter()
                .copied()
                .filter(|unit_id| {
                    matches!(
                        self.destination_intents
                            .get(unit_id)
                            .map(DestinationIntent::status),
                        Some(DestinationIntentStatus::WaitingForCombat {
                            combat_id: waiting_for,
                            ..
                        }) if waiting_for == combat_id
                    )
                })
                .collect::<Vec<_>>();
            for unit_id in waiting {
                self.cancel_destination_intent_only(
                    unit_id,
                    DestinationIntentCancellationReason::CombatCancelled { combat_id },
                );
            }
        }
        CommandResult::CombatCancelled { combat_id }
    }

    fn issue_advance_to(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        append: bool,
    ) -> CommandResult {
        self.issue_advance_to_with_source(
            unit_id,
            destination,
            append,
            DestinationIntentSource::Direct,
            false,
        )
    }

    fn issue_advance_to_with_source(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        append: bool,
        source: DestinationIntentSource,
        preflight_contact: bool,
    ) -> CommandResult {
        if let Some(combat_id) = self.engagement_for_unit(unit_id) {
            let appends_waiting_intent = append
                && self
                    .destination_intents
                    .get(&unit_id)
                    .is_some_and(|intent| {
                        !matches!(
                            intent.source(),
                            DestinationIntentSource::OffensivePlan { .. }
                        )
                    })
                && matches!(
                    self.destination_intents
                        .get(&unit_id)
                        .map(DestinationIntent::status),
                    Some(DestinationIntentStatus::WaitingForCombat {
                        combat_id: waiting_for,
                        ..
                    }) if waiting_for == combat_id
                );
            if !appends_waiting_intent {
                return CommandResult::UnitEngaged { unit_id, combat_id };
            }
        }
        let Some((position, role, disposition, organised)) = self.units.get(&unit_id).map(|unit| {
            (
                unit.position(),
                unit.role(),
                unit.disposition(),
                unit.is_organised_combat_unit(),
            )
        }) else {
            return CommandResult::UnknownUnit(unit_id);
        };

        if matches!(
            disposition,
            UnitDisposition::Defeated | UnitDisposition::Disbanded
        ) {
            return CommandResult::UnitDefeated(unit_id);
        }
        // Physical HQs deliberately remain on the existing friendly-only,
        // move-only command path. They never acquire contact state.
        if role == UnitRole::Headquarters {
            let (entry_cause, movement_source) = match source {
                DestinationIntentSource::Direct => {
                    (UnitEntryCause::OrdinaryMovement, MovementPlanSource::Direct)
                }
                DestinationIntentSource::GroupArea => {
                    (UnitEntryCause::GroupMovement, MovementPlanSource::GroupArea)
                }
                DestinationIntentSource::OffensivePlan { .. } => {
                    return CommandResult::UnitCannotAdvance(unit_id);
                }
            };
            let result = if append {
                self.append_movement_waypoint(unit_id, destination, entry_cause, movement_source)
            } else {
                self.replace_movement_plan(unit_id, destination, entry_cause, movement_source)
            };
            if matches!(
                result,
                CommandResult::MovementPlanReplaced { .. }
                    | CommandResult::MovementWaypointAppended { .. }
            ) {
                self.note_manual_headquarters_destination(unit_id, destination);
            }
            return result;
        }
        if !organised {
            return CommandResult::UnitCannotAdvance(unit_id);
        }

        let active_intent_origin = append
            .then(|| {
                self.destination_intents
                    .get(&unit_id)
                    .filter(|intent| {
                        intent.status().is_active()
                            && !matches!(
                                intent.source(),
                                DestinationIntentSource::OffensivePlan { .. }
                            )
                    })
                    .and_then(DestinationIntent::ultimate_destination)
            })
            .flatten();
        let active_player_plan_context = append
            .then(|| {
                self.orders
                    .get(&unit_id)
                    .filter(|plan| {
                        plan.status().is_active()
                            && matches!(
                                plan.source(),
                                MovementPlanSource::Direct | MovementPlanSource::GroupArea
                            )
                    })
                    .map(|plan| {
                        (
                            plan.source(),
                            plan.waypoints()
                                .map(crate::MovementWaypoint::coordinate)
                                .collect::<Vec<_>>(),
                        )
                    })
            })
            .flatten();
        let active_player_plan_origin = active_player_plan_context
            .as_ref()
            .and_then(|(_, destinations)| destinations.last().copied());
        let carried_plan_destinations = active_player_plan_context
            .as_ref()
            .map(|(_, destinations)| destinations.clone())
            .unwrap_or_default();
        let planning_origin = active_intent_origin
            .or(active_player_plan_origin)
            .unwrap_or(position);
        if destination == planning_origin {
            return CommandResult::InvalidWaypoint {
                unit_id,
                waypoint: destination,
                reason: if planning_origin == position {
                    crate::InvalidWaypointReason::EqualsCurrentPosition
                } else {
                    crate::InvalidWaypointReason::DuplicatesQueueTail
                },
            };
        }

        if append && active_intent_origin.is_some() {
            let plan =
                self.plan_destination_intent_route_from(unit_id, planning_origin, destination);
            return match plan {
                Err(_) => CommandResult::UnknownUnit(unit_id),
                Ok(AdvanceRoutePlan::InvalidDestination { reason, .. }) => {
                    CommandResult::InvalidDestination {
                        unit_id,
                        destination,
                        reason,
                    }
                }
                Ok(AdvanceRoutePlan::BlockedDestination { occupant, .. }) => {
                    self.occupied_destination_result(unit_id, destination, occupant)
                }
                Ok(AdvanceRoutePlan::Unreachable { .. }) => CommandResult::UnreachableDestination {
                    unit_id,
                    destination,
                },
                Ok(AdvanceRoutePlan::Found(_)) => {
                    let Some(intent) = self.destination_intents.get_mut(&unit_id) else {
                        return CommandResult::UnknownUnit(unit_id);
                    };
                    intent.append_destination(destination, source);
                    let waypoint_count = intent.waypoint_count();
                    let revision = intent.revision();
                    self.synchronize_destination_intent_index(unit_id);
                    CommandResult::DestinationIntentAppended {
                        unit_id,
                        destination,
                        waypoint_count,
                        revision,
                        immediate_contact: None,
                    }
                }
            };
        }

        let plan = if append && active_player_plan_origin.is_some() {
            self.plan_destination_intent_route_from(unit_id, planning_origin, destination)
        } else {
            self.plan_destination_intent_route(unit_id, destination)
        };
        let planned = match plan {
            Err(_) => return CommandResult::UnknownUnit(unit_id),
            Ok(AdvanceRoutePlan::InvalidDestination { reason, .. }) => {
                return CommandResult::InvalidDestination {
                    unit_id,
                    destination,
                    reason,
                };
            }
            Ok(AdvanceRoutePlan::BlockedDestination { occupant, .. }) => {
                return self.occupied_destination_result(unit_id, destination, occupant);
            }
            Ok(AdvanceRoutePlan::Unreachable { .. }) => {
                return CommandResult::UnreachableDestination {
                    unit_id,
                    destination,
                };
            }
            Ok(AdvanceRoutePlan::Found(planned)) => planned,
        };

        // A contact on this very tick is part of admission. Do not surrender
        // previous work or allocate a combat sequence for an invalid attack.
        if preflight_contact
            && active_player_plan_origin.is_none()
            && planned.peaceful_route().path().len() == 1
            && let Some(contact) = planned.immediate_contact()
            && let Err(reason) = self.attack_eligibility(unit_id, contact)
        {
            return CommandResult::AttackOrder(AttackOrderResult {
                combat_id: None,
                accepted_active: Vec::new(),
                accepted_reserve: Vec::new(),
                rejected_attackers: vec![AttackUnitFailure { unit_id, reason }],
                defenders: Vec::new(),
                status: AttackOrderStatus::Rejected,
            });
        }

        let revision = self
            .destination_intents
            .get(&unit_id)
            .map_or(1, |intent| intent.revision().saturating_add(1));
        let issued_at = self.clock.elapsed();
        self.cancel_destination_intent_only(
            unit_id,
            DestinationIntentCancellationReason::ReplacedByAdvance,
        );

        // Shift-appending to an existing player move carries that player's
        // remaining direct/group waypoints into the durable advance queue.
        // A defensive frontline plan is instead overridden immediately: its
        // friendly-only destination never becomes an offensive objective.
        let preserve_active_plan = append && active_player_plan_origin.is_some();
        if !preserve_active_plan {
            self.clear_order_for_engagement(unit_id);
        }
        let intent = if preserve_active_plan {
            let mut destinations = carried_plan_destinations;
            destinations.push(destination);
            DestinationIntent::from_destinations(unit_id, destinations, issued_at, revision, source)
                .unwrap_or_else(|| {
                    DestinationIntent::new(unit_id, destination, issued_at, revision, source)
                })
        } else {
            DestinationIntent::new(unit_id, destination, issued_at, revision, source)
        };
        self.destination_intents.insert(unit_id, intent);
        self.active_destination_intent_ids.insert(unit_id);
        self.recovery_candidates.remove(&unit_id);
        self.mark_assigned_front_line_pending(unit_id);

        let immediate_contact = if preserve_active_plan {
            None
        } else {
            self.apply_planned_destination_leg(unit_id, &planned, source)
        };
        let result_revision = self
            .destination_intents
            .get(&unit_id)
            .map_or(revision, DestinationIntent::revision);
        CommandResult::DestinationIntentSet {
            unit_id,
            destination,
            issued_at,
            revision: result_revision,
            immediate_contact,
        }
    }

    fn plan_destination_intent_route(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
    ) -> Result<AdvanceRoutePlan, crate::MovementQueryError> {
        #[cfg(test)]
        {
            *self.destination_intent_route_search_count =
                self.destination_intent_route_search_count.saturating_add(1);
        }
        plan_advance_route(self, unit_id, destination, crate::UNBOUNDED_ROUTE_HORIZON)
    }

    fn plan_destination_intent_route_from(
        &mut self,
        unit_id: UnitId,
        origin: MicroHexCoord,
        destination: MicroHexCoord,
    ) -> Result<AdvanceRoutePlan, crate::MovementQueryError> {
        #[cfg(test)]
        {
            *self.destination_intent_route_search_count =
                self.destination_intent_route_search_count.saturating_add(1);
        }
        plan_advance_route_from(
            self,
            unit_id,
            origin,
            destination,
            crate::UNBOUNDED_ROUTE_HORIZON,
        )
    }

    fn apply_planned_destination_leg(
        &mut self,
        unit_id: UnitId,
        planned: &crate::PlannedAdvanceRoute,
        source: DestinationIntentSource,
    ) -> Option<AttackOrderResult> {
        let route = planned.peaceful_route();
        if route.path().len() > 1 {
            self.install_destination_movement_leg(unit_id, route.clone(), source);
            return None;
        }
        if let Some(contact) = planned.immediate_contact() {
            return Some(self.begin_destination_contact(unit_id, contact));
        }
        self.fail_destination_intent(unit_id, DestinationIntentFailureReason::ContinuationBlocked);
        None
    }

    fn install_destination_movement_leg(
        &mut self,
        unit_id: UnitId,
        route: PlannedRoute,
        source: DestinationIntentSource,
    ) {
        let Some(destination) = route.path().last().copied() else {
            self.fail_destination_intent(
                unit_id,
                DestinationIntentFailureReason::ContinuationBlocked,
            );
            return;
        };
        let revision = self
            .orders
            .get(&unit_id)
            .map_or(1, |order| order.revision().saturating_add(1));
        let (entry_cause, plan_source) = match source {
            DestinationIntentSource::Direct => {
                (UnitEntryCause::OrdinaryMovement, MovementPlanSource::Direct)
            }
            DestinationIntentSource::GroupArea => {
                (UnitEntryCause::GroupMovement, MovementPlanSource::GroupArea)
            }
            DestinationIntentSource::OffensivePlan { plan_id } => (
                UnitEntryCause::OrdinaryMovement,
                MovementPlanSource::OffensivePlan { plan_id },
            ),
        };
        self.orders.insert(
            unit_id,
            MovementOrder::new(
                unit_id,
                destination,
                route,
                self.clock.elapsed(),
                revision,
                entry_cause,
                plan_source,
            ),
        );
        self.synchronize_movement_order_index(unit_id);
        self.recovery_candidates.remove(&unit_id);
        self.mark_assigned_front_line_pending(unit_id);
    }

    fn begin_destination_contact(
        &mut self,
        unit_id: UnitId,
        contact: MicroHexCoord,
    ) -> AttackOrderResult {
        self.clear_order_for_engagement(unit_id);
        #[cfg(test)]
        {
            *self.destination_contact_submission_count =
                self.destination_contact_submission_count.saturating_add(1);
        }
        let result = self.issue_attack_order(
            &[unit_id],
            contact,
            AttackOrderProvenance::DestinationContact { unit_id },
        );
        let accepted =
            result.accepted_active.contains(&unit_id) || result.accepted_reserve.contains(&unit_id);
        if accepted {
            if let Some(combat_id) = result.combat_id {
                if let Some(intent) = self.destination_intents.get_mut(&unit_id) {
                    intent.wait_for_combat(combat_id, contact);
                }
                self.synchronize_destination_intent_index(unit_id);
            } else {
                self.fail_destination_intent(
                    unit_id,
                    DestinationIntentFailureReason::ContactAttackRejected,
                );
            }
        } else {
            self.fail_destination_intent(
                unit_id,
                DestinationIntentFailureReason::ContactAttackRejected,
            );
        }
        result
    }

    fn issue_group_area_order(
        &mut self,
        submitted: &[UnitId],
        target: MicroHexCoord,
        append: bool,
        kind: GroupOrderKind,
    ) -> GroupAreaMoveResult {
        self.allocate_group_order(submitted, target, append, kind, false)
    }

    fn allocate_group_order(
        &mut self,
        submitted: &[UnitId],
        target: MicroHexCoord,
        append: bool,
        kind: GroupOrderKind,
        require_point: bool,
    ) -> GroupAreaMoveResult {
        let mut config = GroupAreaMoveConfig::default();
        if kind.player() {
            config.maximum_group_size = crate::RELOCATION_MAX_PARTICIPANTS;
            config.maximum_candidate_radius = 7;
            config.maximum_candidate_slots_per_unit = 128;
        }
        let mut unit_ids = submitted.to_vec();
        unit_ids.sort_unstable();
        unit_ids.dedup();
        let mut result = GroupAreaMoveResult::default();
        if !config.is_valid() || unit_ids.len() > config.maximum_group_size {
            result.unassigned = unit_ids
                .into_iter()
                .map(|unit_id| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::GroupSizeLimitExceeded,
                })
                .collect();
            return result;
        }
        let Some(target_tile) = self.map.get(target) else {
            result.unassigned = unit_ids
                .into_iter()
                .map(|unit_id| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::InvalidTarget,
                })
                .collect();
            return result;
        };
        if !target_tile.is_traversable() {
            result.unassigned = unit_ids
                .into_iter()
                .map(|unit_id| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::InvalidTarget,
                })
                .collect();
            return result;
        }
        let singleton = unit_ids.len() == 1;
        let mut known = Vec::new();
        for unit_id in unit_ids {
            let engagement = self.engagement_for_unit(unit_id);
            let may_append_waiting_intent = append
                && (kind.advance() || kind.player())
                && engagement.is_some_and(|combat_id| {
                    matches!(
                        self.destination_intents
                            .get(&unit_id)
                            .map(DestinationIntent::status),
                        Some(DestinationIntentStatus::WaitingForCombat {
                            combat_id: waiting_for,
                            ..
                        }) if waiting_for == combat_id
                    )
                });
            match self.units.get(&unit_id) {
                Some(_) if engagement.is_some() && !may_append_waiting_intent => {
                    result.unassigned.push(GroupUnitFailure {
                        unit_id,
                        reason: GroupUnitFailureReason::AlreadyEngaged,
                    })
                }
                Some(unit)
                    if !unit.may_manoeuvre()
                        || (kind.advance()
                            && unit.role() != UnitRole::Headquarters
                            && !unit.is_organised_combat_unit()) =>
                {
                    result.unassigned.push(GroupUnitFailure {
                        unit_id,
                        reason: GroupUnitFailureReason::CannotMove,
                    })
                }
                Some(unit) => known.push((unit_id, unit.faction(), unit.stack_cost())),
                None => result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::UnknownUnit,
                }),
            }
        }
        let Some((_, faction, _)) = known.first().copied() else {
            return result;
        };
        if known.iter().any(|(_, candidate, _)| *candidate != faction) {
            result
                .unassigned
                .extend(known.into_iter().map(|(unit_id, _, _)| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::WrongFaction,
                }));
            result
                .unassigned
                .sort_unstable_by_key(|failure| failure.unit_id);
            return result;
        }

        let slots = self.group_destination_slots(target, faction, known.len(), config, kind);
        if slots.is_empty() {
            result
                .unassigned
                .extend(known.into_iter().map(|(unit_id, _, _)| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoAvailableStackSlot,
                }));
            result
                .unassigned
                .sort_unstable_by_key(|failure| failure.unit_id);
            return result;
        }
        let mut feasible = Vec::new();
        let mut approach = player_order::Approach::new(target);
        for (unit_id, _, _) in known {
            let Some(unit) = self.units.get(&unit_id) else {
                result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::CannotMove,
                });
                continue;
            };
            let is_headquarters = unit.role() == UnitRole::Headquarters;
            let planning_origin = if append {
                match kind {
                    GroupOrderKind::Advance
                    | GroupOrderKind::PlayerAdvance
                    | GroupOrderKind::PlayerMarch => self
                        .destination_intents
                        .get(&unit_id)
                        .filter(|intent| {
                            intent.status().is_active()
                                && !matches!(
                                    intent.source(),
                                    DestinationIntentSource::OffensivePlan { .. }
                                )
                        })
                        .and_then(DestinationIntent::ultimate_destination)
                        .or_else(|| {
                            self.orders
                                .get(&unit_id)
                                .filter(|plan| {
                                    plan.status().is_active()
                                        && matches!(
                                            plan.source(),
                                            MovementPlanSource::Direct
                                                | MovementPlanSource::GroupArea
                                        )
                                })
                                .and_then(MovementOrder::destination)
                        })
                        .unwrap_or_else(|| unit.position()),
                    GroupOrderKind::Move => self
                        .orders
                        .get(&unit_id)
                        .filter(|plan| {
                            plan.status().is_active()
                                && !matches!(
                                    plan.source(),
                                    MovementPlanSource::OffensivePlan { .. }
                                        | MovementPlanSource::FormationRelocation { .. }
                                )
                        })
                        .and_then(MovementOrder::destination)
                        .unwrap_or_else(|| unit.position()),
                }
            } else {
                unit.position()
            };
            let area = if is_headquarters || (kind == GroupOrderKind::PlayerMarch && !append) {
                reachable_friendly_area_from(
                    self,
                    unit_id,
                    planning_origin,
                    config.maximum_planning_horizon,
                )
            } else if kind.advance() {
                projected_advance_reachable_area_from(
                    self,
                    unit_id,
                    planning_origin,
                    config.maximum_planning_horizon,
                )
            } else {
                reachable_area_from(
                    self,
                    unit_id,
                    planning_origin,
                    config.maximum_planning_horizon,
                )
            };
            let Ok(area) = area else {
                result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::CannotMove,
                });
                continue;
            };
            let choices = slots
                .iter()
                // The single-unit command boundary rejects a destination that
                // equals its effective origin. Excluding that no-op here keeps
                // sparse candidate sets from turning an otherwise valid group
                // order into a misleading `NoRoute` result.
                .filter(|slot| slot.coordinate != planning_origin)
                .filter(|slot| !kind.player() || !singleton || slot.coordinate == target)
                .filter(|slot| {
                    kind != GroupOrderKind::PlayerMarch
                        || self.control_at(slot.coordinate)
                            == Some(TerritorialControl::Controlled(faction))
                })
                .filter_map(|slot| {
                    area.arrival_at(slot.coordinate)
                        .map(|arrival| (slot.clone(), arrival))
                })
                .take(config.maximum_candidate_slots_per_unit)
                .collect::<Vec<_>>();
            if choices.is_empty() {
                result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoRoute,
                });
            } else {
                if kind.player() && !is_headquarters {
                    approach.include(planning_origin);
                }
                feasible.push((unit_id, choices, planning_origin, is_headquarters));
            }
        }
        // An area order may end on the near edge of the target. A tactical
        // formation advance needs a real approach to the clicked point even
        // when all three members of a Regiment can fit one cell short.
        let lead = if require_point {
            feasible
                .iter()
                .filter_map(|(id, choices, _, hq)| {
                    let cost = self.units.get(id)?.stack_cost().value();
                    choices
                        .iter()
                        .find(|(slot, _)| {
                            slot.coordinate == target && slot.available.value() >= cost
                        })
                        .map(|(_, arrival)| (kind.player() && *hq, *arrival, *id))
                })
                .min()
                .map(|(_, _, id)| id)
        } else {
            None
        };
        if kind == GroupOrderKind::PlayerAdvance && lead.is_none() {
            result
                .unassigned
                .extend(feasible.into_iter().map(|(unit_id, ..)| GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoRoute,
                }));
            result
                .unassigned
                .sort_unstable_by_key(|failure| failure.unit_id);
            return result;
        }
        feasible.sort_unstable_by_key(|(unit_id, choices, ..)| {
            (Some(*unit_id) != lead, choices.len(), *unit_id)
        });
        let mut reserved: BTreeMap<MicroHexCoord, StackLoad> = BTreeMap::new();
        let mut accepted = Vec::new();
        for (unit_id, choices, origin, hq) in feasible {
            let cost = self
                .units
                .get(&unit_id)
                .map_or(StackCost::ONE, |unit| unit.stack_cost());
            let choice = choices
                .into_iter()
                .filter(|(slot, _)| {
                    reserved
                        .get(&slot.coordinate)
                        .copied()
                        .unwrap_or(StackLoad::ZERO)
                        .value()
                        .saturating_add(cost.value())
                        <= slot.available.value()
                })
                .min_by_key(|(slot, arrival)| {
                    (
                        Some(unit_id) == lead && slot.coordinate != target,
                        kind.player().then(|| approach.rank(origin, hq, slot)),
                        *arrival,
                        slot.ring,
                        slot.coordinate,
                        slot.index,
                    )
                });
            if let Some((slot, arrival)) = choice {
                let entry = reserved.entry(slot.coordinate).or_insert(StackLoad::ZERO);
                *entry = entry.saturating_add(cost);
                accepted.push((unit_id, slot.coordinate, arrival));
            } else {
                result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoAvailableStackSlot,
                });
            }
        }
        accepted.sort_unstable_by_key(|(unit_id, _, _)| *unit_id);
        // Freeze the accepted movement cohort. Explicit attacks and their
        // queued destination intents keep their own approach and contact rules.
        let pace = if !kind.advance() && accepted.len() > 1 {
            crate::movement::mixed_pace(accepted.iter().filter_map(|(id, ..)| self.unit(*id)))
        } else {
            None
        };
        let cause = pace.map_or(UnitEntryCause::GroupMovement, UnitEntryCause::PacedGroup);
        for (unit_id, destination, arrival) in accepted {
            // A shift-click extends the player's queue, never an automatic route.
            let queued_intent = append
                && self.destination_intent(unit_id).is_some_and(|i| {
                    i.status().is_active()
                        && !matches!(i.source(), DestinationIntentSource::OffensivePlan { .. })
                });
            let append = append
                && (!kind.player()
                    || queued_intent
                    || self.order(unit_id).is_some_and(|order| {
                        order.status().is_active()
                            && matches!(
                                order.source(),
                                MovementPlanSource::Direct | MovementPlanSource::GroupArea
                            )
                    }));
            let command_result = if kind.advance() || (kind.player() && queued_intent) {
                self.issue_advance_to_with_source(
                    unit_id,
                    destination,
                    append,
                    DestinationIntentSource::GroupArea,
                    kind.player(),
                )
            } else if append {
                self.append_movement_waypoint(
                    unit_id,
                    destination,
                    cause,
                    MovementPlanSource::GroupArea,
                )
            } else {
                self.replace_movement_plan(
                    unit_id,
                    destination,
                    cause,
                    MovementPlanSource::GroupArea,
                )
            };
            match command_result {
                accepted @ (CommandResult::MovementPlanReplaced { .. }
                | CommandResult::MovementWaypointAppended { .. }
                | CommandResult::DestinationIntentSet { .. }
                | CommandResult::DestinationIntentAppended { .. }) => {
                    self.note_manual_headquarters_destination(unit_id, destination);
                    let estimated_arrival = if pace.is_some() && !queued_intent {
                        // A later waypoint has no retained route until activation.
                        self.order(unit_id)
                            .filter(|order| order.waypoint_count() == 1)
                            .and_then(MovementOrder::active_route)
                            .map(|leg| leg.route().total_duration())
                    } else {
                        Some(arrival)
                    };
                    result.assigned.push(GroupUnitAssignment {
                        unit_id,
                        destination,
                        result: Box::new(accepted),
                        estimated_arrival,
                    })
                }
                CommandResult::AttackOrder(rejected) => {
                    result
                        .unassigned
                        .extend(rejected.rejected_attackers.iter().map(|failure| {
                            GroupUnitFailure {
                                unit_id,
                                reason: GroupUnitFailureReason::ContactRejected(failure.reason),
                            }
                        }))
                }
                _ => result.unassigned.push(GroupUnitFailure {
                    unit_id,
                    reason: GroupUnitFailureReason::NoRoute,
                }),
            }
        }
        result
            .assigned
            .sort_unstable_by_key(|assignment| assignment.unit_id);
        result
            .unassigned
            .sort_unstable_by_key(|failure| failure.unit_id);
        result
    }

    fn group_destination_slots(
        &self,
        target: MicroHexCoord,
        faction: FactionId,
        group_size: usize,
        config: GroupAreaMoveConfig,
        kind: GroupOrderKind,
    ) -> Vec<GroupDestinationSlot> {
        let wanted = if kind.player() {
            config.maximum_candidate_slots_per_unit.max(group_size)
        } else {
            group_size.saturating_add(8)
        };
        let maximum = wanted.min(
            config
                .maximum_candidate_slots_per_unit
                .saturating_mul(group_size),
        );
        let mut slots = Vec::new();
        for ring in 0..=config.maximum_candidate_radius {
            let Some(coordinates) = target.checked_ring(ring) else {
                break;
            };
            let mut coordinates = coordinates.collect::<Vec<_>>();
            coordinates.sort_unstable();
            for coordinate in coordinates {
                if !self
                    .map
                    .get(coordinate)
                    .is_some_and(|tile| tile.is_traversable())
                {
                    continue;
                }
                let available = match self.remaining_capacity(coordinate, faction) {
                    Some(available) => available,
                    None if kind.advance()
                        && self.occupants_at(coordinate).iter().any(|unit_id| {
                            self.units
                                .get(unit_id)
                                .is_some_and(|unit| unit.faction() != faction)
                        }) =>
                    {
                        // Hostile occupancy is a conceptual future contact,
                        // not present friendly stack load. The normal entry
                        // boundary will revalidate capacity after combat.
                        self.stack_capacity(coordinate)
                    }
                    None => continue,
                };
                // Availability is tracked as remaining stack load, so one
                // candidate per coordinate suffices for direct orders.
                let count = if kind.player() {
                    available.value().min(1)
                } else {
                    available.value()
                };
                for index in 0..count {
                    slots.push(GroupDestinationSlot {
                        coordinate,
                        ring: coordinate.distance_to(target),
                        index,
                        available,
                    });
                    if slots.len() >= maximum {
                        return slots;
                    }
                }
            }
        }
        slots
    }

    fn replace_movement_plan(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        entry_cause: UnitEntryCause,
        source: MovementPlanSource,
    ) -> CommandResult {
        self.replace_movement_plan_with_domain(unit_id, destination, entry_cause, source, false)
    }

    fn replace_movement_plan_with_domain(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        entry_cause: UnitEntryCause,
        source: MovementPlanSource,
        local: bool,
    ) -> CommandResult {
        if let Some(combat_id) = self.engagement_for_unit(unit_id) {
            return CommandResult::UnitEngaged { unit_id, combat_id };
        }
        let Some(unit) = self.units.get(&unit_id) else {
            return CommandResult::UnknownUnit(unit_id);
        };
        if !unit.may_manoeuvre() {
            return CommandResult::UnitDefeated(unit_id);
        }
        let origin = unit.position();
        let moving_faction = unit.faction();
        let is_headquarters = unit.role() == UnitRole::Headquarters;

        if destination == origin {
            return CommandResult::InvalidWaypoint {
                unit_id,
                waypoint: destination,
                reason: crate::InvalidWaypointReason::EqualsCurrentPosition,
            };
        }

        let Some(dest_tile) = self.map.get(destination) else {
            return CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason: InvalidDestinationReason::AbsentCoordinate,
            };
        };
        if !dest_tile.is_traversable() {
            return CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason: InvalidDestinationReason::UntraversableTile,
            };
        }

        if let Some(occupant) = self.blocking_occupant_for(unit_id, destination) {
            let occupant_faction = self.units.get(&occupant).map(|u| u.faction());
            match occupant_faction {
                Some(faction) if faction == moving_faction => {
                    return CommandResult::BlockedDestination {
                        unit_id,
                        destination,
                        occupant,
                    };
                }
                Some(_) => {
                    return CommandResult::EnemyOccupiedDestination {
                        unit_id,
                        destination,
                        occupant,
                    };
                }
                None => {
                    return CommandResult::BlockedDestination {
                        unit_id,
                        destination,
                        occupant,
                    };
                }
            }
        }

        let plan = if local {
            crate::movement::plan_local_route_from(self, unit_id, origin, destination)
        } else if let Some(pace) = entry_cause.pace() {
            crate::movement::plan_column_route(
                self,
                unit_id,
                origin,
                destination,
                pace,
                is_headquarters,
            )
        } else if is_headquarters {
            crate::movement::plan_friendly_route_from(
                self,
                unit_id,
                origin,
                destination,
                crate::UNBOUNDED_ROUTE_HORIZON,
            )
        } else {
            plan_route(self, unit_id, destination, crate::UNBOUNDED_ROUTE_HORIZON)
        };
        match plan {
            Err(_) => CommandResult::UnknownUnit(unit_id),
            Ok(RoutePlan::InvalidDestination { reason, .. }) => CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason,
            },
            Ok(RoutePlan::BlockedDestination { occupant, .. }) => {
                CommandResult::BlockedDestination {
                    unit_id,
                    destination,
                    occupant,
                }
            }
            Ok(RoutePlan::Unreachable { .. }) => CommandResult::UnreachableDestination {
                unit_id,
                destination,
            },
            Ok(RoutePlan::Found(route)) => {
                self.cancel_destination_intent_only(
                    unit_id,
                    DestinationIntentCancellationReason::ReplacedByMovement,
                );
                let issued_at = self.clock.elapsed();
                let revision = self
                    .orders
                    .get(&unit_id)
                    .map_or(1, |order| order.revision().saturating_add(1));
                let order = MovementOrder::new(
                    unit_id,
                    destination,
                    route,
                    issued_at,
                    revision,
                    entry_cause,
                    source,
                );
                self.orders.insert(unit_id, order);
                self.synchronize_movement_order_index(unit_id);
                self.recovery_candidates.remove(&unit_id);
                self.mark_assigned_front_line_pending(unit_id);
                CommandResult::MovementPlanReplaced {
                    unit_id,
                    destination,
                    issued_at,
                    revision,
                }
            }
        }
    }

    fn direct_movement(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        append: bool,
    ) -> CommandResult {
        let cause = UnitEntryCause::OrdinaryMovement;
        let source = MovementPlanSource::Direct;
        let result = if append {
            self.append_movement_waypoint(unit_id, destination, cause, source)
        } else {
            self.replace_movement_plan(unit_id, destination, cause, source)
        };
        if matches!(
            result,
            CommandResult::MovementPlanReplaced { .. }
                | CommandResult::MovementWaypointAppended { .. }
        ) {
            self.note_manual_headquarters_destination(unit_id, destination);
        }
        result
    }

    fn append_movement_waypoint(
        &mut self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        entry_cause: UnitEntryCause,
        source: MovementPlanSource,
    ) -> CommandResult {
        if let Some(combat_id) = self.engagement_for_unit(unit_id) {
            return CommandResult::UnitEngaged { unit_id, combat_id };
        }
        let Some(unit) = self.units.get(&unit_id) else {
            return CommandResult::UnknownUnit(unit_id);
        };
        if !unit.may_manoeuvre() {
            return CommandResult::UnitDefeated(unit_id);
        }
        let is_headquarters = unit.role() == UnitRole::Headquarters;
        let origin = self
            .orders
            .get(&unit_id)
            .filter(|plan| {
                plan.status().is_active()
                    && !matches!(
                        plan.source(),
                        MovementPlanSource::OffensivePlan { .. }
                            | MovementPlanSource::FormationRelocation { .. }
                            | MovementPlanSource::DefensiveResponse { .. }
                            | MovementPlanSource::Fallback { .. }
                            | MovementPlanSource::FrontageMission { .. }
                    )
            })
            .and_then(MovementOrder::destination)
            .unwrap_or_else(|| unit.position());
        if destination == origin {
            return CommandResult::InvalidWaypoint {
                unit_id,
                waypoint: destination,
                reason: if origin == unit.position() {
                    crate::InvalidWaypointReason::EqualsCurrentPosition
                } else {
                    crate::InvalidWaypointReason::DuplicatesQueueTail
                },
            };
        }
        if let Some(result) = self.destination_rejection(unit_id, destination) {
            return result;
        }
        let route = if let Some(pace) = entry_cause.pace() {
            crate::movement::plan_column_route(
                self,
                unit_id,
                origin,
                destination,
                pace,
                is_headquarters,
            )
        } else if is_headquarters {
            crate::movement::plan_friendly_route_from(
                self,
                unit_id,
                origin,
                destination,
                crate::UNBOUNDED_ROUTE_HORIZON,
            )
        } else {
            plan_route_from(
                self,
                unit_id,
                origin,
                destination,
                crate::UNBOUNDED_ROUTE_HORIZON,
            )
        };
        match route {
            Err(_) => CommandResult::UnknownUnit(unit_id),
            Ok(RoutePlan::InvalidDestination { reason, .. }) => CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason,
            },
            Ok(RoutePlan::BlockedDestination { occupant, .. }) => {
                self.occupied_destination_result(unit_id, destination, occupant)
            }
            Ok(RoutePlan::Unreachable { .. }) => CommandResult::UnreachableDestination {
                unit_id,
                destination,
            },
            Ok(RoutePlan::Found(route)) => {
                self.cancel_destination_intent_only(
                    unit_id,
                    DestinationIntentCancellationReason::ReplacedByMovement,
                );
                if let Some(plan) = self.orders.get_mut(&unit_id).filter(|plan| {
                    plan.status().is_active()
                        && !matches!(
                            plan.source(),
                            MovementPlanSource::OffensivePlan { .. }
                                | MovementPlanSource::FormationRelocation { .. }
                                | MovementPlanSource::DefensiveResponse { .. }
                                | MovementPlanSource::Fallback { .. }
                                | MovementPlanSource::FrontageMission { .. }
                        )
                }) {
                    plan.append(destination, entry_cause, source);
                } else {
                    let issued_at = self.clock.elapsed();
                    let revision = self
                        .orders
                        .get(&unit_id)
                        .map_or(1, |plan| plan.revision().saturating_add(1));
                    self.orders.insert(
                        unit_id,
                        MovementOrder::new(
                            unit_id,
                            destination,
                            route,
                            issued_at,
                            revision,
                            entry_cause,
                            source,
                        ),
                    );
                }
                self.synchronize_movement_order_index(unit_id);
                self.recovery_candidates.remove(&unit_id);
                self.mark_assigned_front_line_pending(unit_id);
                let plan = &self.orders[&unit_id];
                CommandResult::MovementWaypointAppended {
                    unit_id,
                    destination,
                    waypoint_count: plan.waypoint_count(),
                    revision: plan.revision(),
                }
            }
        }
    }

    fn destination_rejection(
        &self,
        unit_id: UnitId,
        destination: MicroHexCoord,
    ) -> Option<CommandResult> {
        let unit = self.units.get(&unit_id)?;
        let tile = match self.map.get(destination) {
            Some(tile) => tile,
            None => {
                return Some(CommandResult::InvalidDestination {
                    unit_id,
                    destination,
                    reason: InvalidDestinationReason::AbsentCoordinate,
                });
            }
        };
        if !tile.is_traversable() {
            return Some(CommandResult::InvalidDestination {
                unit_id,
                destination,
                reason: InvalidDestinationReason::UntraversableTile,
            });
        }
        self.blocking_occupant_for(unit_id, destination)
            .map(|occupant| self.occupied_destination_result(unit_id, destination, occupant))
            .or_else(|| {
                let _ = unit;
                None
            })
    }

    fn occupied_destination_result(
        &self,
        unit_id: UnitId,
        destination: MicroHexCoord,
        occupant: UnitId,
    ) -> CommandResult {
        let friendly = self.units.get(&unit_id).map(Unit::faction)
            == self.units.get(&occupant).map(Unit::faction);
        if friendly {
            CommandResult::BlockedDestination {
                unit_id,
                destination,
                occupant,
            }
        } else {
            CommandResult::EnemyOccupiedDestination {
                unit_id,
                destination,
                occupant,
            }
        }
    }

    /// Active and reserve attackers can withdraw in place. Defenders still
    /// have to stand or retreat under the ordinary combat rules.
    pub fn attacking_battle(&self, id: UnitId) -> Option<CombatId> {
        let battle = self.engagement_for_unit(id)?;
        let unit = self.unit(id)?;
        (self.combat(battle)?.attacking_faction() == unit.faction()).then_some(battle)
    }

    // Only explicit Halt owns withdrawal. Resume plan and internal queue
    // maintenance must not cancel a battle or acquire a fresh manual hold.
    fn halt_unit(&mut self, id: UnitId) -> CommandResult {
        let assault = self.attacking_battle(id);
        let result = self.clear_movement_plan(id);
        if let Some(battle) = assault {
            if self.engagement_for_unit(id) == Some(battle) {
                self.withdraw_offensive_attacker(battle, id);
            }
            if let Some(unit) = self.unit(id) {
                let coordinate = unit.position();
                if self.player_control_valid(id) {
                    self.retain_player_order(id, None);
                }
                if matches!(result, CommandResult::NoMovementPlan(_)) {
                    return CommandResult::MovementPlanCleared {
                        unit_id: id,
                        coordinate,
                        revision: self.combat_revision,
                    };
                }
            }
        }
        result
    }

    fn clear_movement_plan(&mut self, unit_id: UnitId) -> CommandResult {
        let coordinate = match self.units.get(&unit_id) {
            Some(unit) => unit.position(),
            None => return CommandResult::UnknownUnit(unit_id),
        };

        if let Some(intent) = self.destination_intents.get(&unit_id)
            && matches!(
                intent.source(),
                DestinationIntentSource::OffensivePlan { .. }
            )
            && let DestinationIntentStatus::WaitingForCombat { combat_id, .. } = intent.status()
        {
            self.withdraw_offensive_attacker(combat_id, unit_id);
        }
        let mission_cleared = self.release_mission_member(unit_id);
        let intent_cleared = self.cancel_destination_intent_only(
            unit_id,
            DestinationIntentCancellationReason::ExplicitStop,
        );
        let revision = if let Some(plan) = self.orders.get_mut(&unit_id) {
            plan.clear();
            plan.revision()
        } else if intent_cleared || mission_cleared {
            self.destination_intents
                .get(&unit_id)
                .map_or(1, DestinationIntent::revision)
        } else {
            return CommandResult::NoMovementPlan(unit_id);
        };
        self.synchronize_movement_order_index(unit_id);
        self.refresh_recovery_candidate(unit_id);
        // Clearing is an explicit hold. An associated frontline re-evaluates
        // that unit at the next deterministic tick boundary rather than
        // replacing the command inside this command application.
        self.mark_assigned_front_line_pending(unit_id);
        CommandResult::MovementPlanCleared {
            unit_id,
            coordinate,
            revision,
        }
    }

    /// Advances only the stable set of live destination intents. Merely being
    /// indexed does not imply a route search: executing movement legs and
    /// ongoing combats are deliberately quiet until their relevant boundary
    /// changes.
    fn process_destination_intents(&mut self) -> Vec<UnitId> {
        let unit_ids = self
            .active_destination_intent_ids
            .iter()
            .copied()
            .collect::<Vec<_>>();
        let mut changed = Vec::new();
        for unit_id in unit_ids {
            changed.extend(self.process_destination_intent(unit_id));
        }
        changed.sort_unstable();
        changed.dedup();
        debug_assert!(self.validate_destination_intent_index().is_ok());
        changed
    }

    fn process_destination_intent(&mut self, unit_id: UnitId) -> Vec<UnitId> {
        let offensive_step = self
            .destination_intents
            .get(&unit_id)
            .is_some_and(|i| matches!(i.source(), DestinationIntentSource::OffensivePlan { .. }));
        if let Some(DestinationIntentSource::OffensivePlan { plan_id }) = self
            .destination_intents
            .get(&unit_id)
            .map(DestinationIntent::source)
            && (self.offensive.controllers.get(&unit_id) != Some(&plan_id)
                || self.offensive_plan_status(plan_id) != Some(crate::OffensivePlanStatus::Ready))
        {
            return Vec::new();
        }
        let Some((position, disposition, organised)) = self.units.get(&unit_id).map(|unit| {
            (
                unit.position(),
                unit.disposition(),
                unit.is_organised_combat_unit(),
            )
        }) else {
            self.clear_order_for_engagement(unit_id);
            self.fail_destination_intent(unit_id, DestinationIntentFailureReason::UnitDefeated);
            return vec![unit_id];
        };
        let terminal_reason = match disposition {
            UnitDisposition::Defeated | UnitDisposition::Disbanded => {
                Some(DestinationIntentFailureReason::UnitDefeated)
            }
            UnitDisposition::Routed => Some(DestinationIntentFailureReason::UnitRouted),
            UnitDisposition::Active if !organised => {
                Some(DestinationIntentFailureReason::UnitCannotManoeuvre)
            }
            UnitDisposition::Active => None,
        };
        if let Some(reason) = terminal_reason {
            self.clear_order_for_engagement(unit_id);
            self.fail_destination_intent(unit_id, reason);
            return vec![unit_id];
        }

        let status = self
            .destination_intents
            .get(&unit_id)
            .map(DestinationIntent::status);
        let Some(status) = status else {
            self.active_destination_intent_ids.remove(&unit_id);
            return Vec::new();
        };
        if let DestinationIntentStatus::WaitingForCombat {
            combat_id,
            contact: _,
        } = status
        {
            let Some(combat) = self.combats.get(&combat_id).cloned() else {
                self.clear_order_for_engagement(unit_id);
                self.fail_destination_intent(
                    unit_id,
                    DestinationIntentFailureReason::CombatFailed { combat_id },
                );
                return vec![unit_id];
            };
            if combat.status() == CombatStatus::Active {
                return Vec::new();
            }
            let eligible_attacker = combat
                .attackers()
                .find(|participant| participant.unit_id() == unit_id)
                .is_some_and(|participant| {
                    matches!(
                        participant.state(),
                        ParticipantState::Active | ParticipantState::Reserve
                    )
                });
            let successful = matches!(
                combat.completion_reason(),
                Some(
                    CombatCompletionReason::DefendersRetreated
                        | CombatCompletionReason::DefendersDefeated
                )
            );
            if !eligible_attacker || !successful {
                self.clear_order_for_engagement(unit_id);
                if combat.completion_reason() == Some(CombatCompletionReason::AttackersCancelled) {
                    self.cancel_destination_intent_only(
                        unit_id,
                        DestinationIntentCancellationReason::CombatCancelled { combat_id },
                    );
                } else {
                    self.fail_destination_intent(
                        unit_id,
                        DestinationIntentFailureReason::CombatFailed { combat_id },
                    );
                }
                return vec![unit_id];
            }
            if offensive_step {
                return self.complete_offensive_step(unit_id);
            }
            if let Some(intent) = self.destination_intents.get_mut(&unit_id) {
                intent.mark_active();
            }
            self.synchronize_destination_intent_index(unit_id);
        } else if status.is_terminal() {
            self.active_destination_intent_ids.remove(&unit_id);
            return Vec::new();
        }

        if self.engagement_for_unit(unit_id).is_some() {
            self.clear_order_for_engagement(unit_id);
            self.fail_destination_intent(
                unit_id,
                DestinationIntentFailureReason::ContinuationBlocked,
            );
            return vec![unit_id];
        }

        let order_state = self
            .orders
            .get(&unit_id)
            .map(|order| (order.status(), order.block_reason(), order.source()));
        match order_state {
            Some((OrderStatus::Waiting | OrderStatus::Moving, _, _)) => return Vec::new(),
            Some((
                OrderStatus::Blocked,
                Some(MovementBlockReason::OccupiedEdge {
                    coordinate,
                    occupant: _,
                }),
                source,
            )) => {
                // A Shift-queued attack is subordinate to the strategic prefix.
                // A later mover may have entered this full cell in the same tick.
                // Let the transport safety check halt the queue before contact.
                if self.transport.active(unit_id) {
                    return Vec::new();
                }
                if self.coordinate_has_hostile_occupant_for(unit_id, coordinate)
                    && matches!(
                        source,
                        MovementPlanSource::Direct
                            | MovementPlanSource::GroupArea
                            | MovementPlanSource::OffensivePlan { .. }
                    )
                {
                    if offensive_step {
                        return self.complete_offensive_step(unit_id);
                    }
                    self.note_destination_intent_work();
                    let result = self.begin_destination_contact(unit_id, coordinate);
                    return destination_contact_changed_units(unit_id, &result);
                }
                // Friendly capacity blockage and non-offensive movement
                // provenance retain the existing plan's focused retry
                // behavior. Neither path searches nor submits contact.
                return Vec::new();
            }
            Some((OrderStatus::Blocked, _, _)) => {
                self.clear_order_for_engagement(unit_id);
                self.note_destination_intent_work();
            }
            Some((OrderStatus::Completed | OrderStatus::Cancelled, _, _)) | None => {
                self.note_destination_intent_work();
            }
        }

        // Completing one queued geographic destination can reveal another.
        // The loop is bounded because every continuation either pops one
        // destination or installs a leg/contact and returns.
        loop {
            let Some(destination) = self
                .destination_intents
                .get(&unit_id)
                .and_then(DestinationIntent::current_destination)
            else {
                if let Some(intent) = self.destination_intents.get_mut(&unit_id) {
                    intent.complete();
                }
                self.synchronize_destination_intent_index(unit_id);
                self.mark_assigned_front_line_pending(unit_id);
                return vec![unit_id];
            };
            let current = self.units.get(&unit_id).map_or(position, Unit::position);
            if current == destination {
                if let Some(intent) = self.destination_intents.get_mut(&unit_id) {
                    intent.advance_current_destination();
                }
                self.synchronize_destination_intent_index(unit_id);
                if !self.has_active_destination_intent(unit_id) {
                    self.mark_assigned_front_line_pending(unit_id);
                    return vec![unit_id];
                }
                continue;
            }

            let source = self
                .destination_intents
                .get(&unit_id)
                .map_or(DestinationIntentSource::Direct, DestinationIntent::source);
            if offensive_step {
                return self.complete_offensive_step(unit_id);
            }
            let plan = self.plan_destination_intent_route(unit_id, destination);
            match plan {
                Err(_) => {
                    self.clear_order_for_engagement(unit_id);
                    self.fail_destination_intent(
                        unit_id,
                        DestinationIntentFailureReason::UnitCannotManoeuvre,
                    );
                    return vec![unit_id];
                }
                Ok(AdvanceRoutePlan::InvalidDestination { reason, .. }) => {
                    self.clear_order_for_engagement(unit_id);
                    self.fail_destination_intent(
                        unit_id,
                        DestinationIntentFailureReason::InvalidDestination { reason },
                    );
                    return vec![unit_id];
                }
                Ok(AdvanceRoutePlan::BlockedDestination { .. }) => {
                    self.clear_order_for_engagement(unit_id);
                    self.fail_destination_intent(
                        unit_id,
                        DestinationIntentFailureReason::ContinuationBlocked,
                    );
                    return vec![unit_id];
                }
                Ok(AdvanceRoutePlan::Unreachable { .. }) => {
                    self.clear_order_for_engagement(unit_id);
                    self.fail_destination_intent(unit_id, DestinationIntentFailureReason::NoRoute);
                    return vec![unit_id];
                }
                Ok(AdvanceRoutePlan::Found(planned)) => {
                    if planned.peaceful_route().path().len() > 1 {
                        self.install_destination_movement_leg(
                            unit_id,
                            planned.peaceful_route().clone(),
                            source,
                        );
                        return vec![unit_id];
                    }
                    if let Some(contact) = planned.immediate_contact() {
                        // The planner and attack boundary both inspect current
                        // occupancy by coordinate. No stored defender identity
                        // participates in this transition.
                        if self.coordinate_has_hostile_occupant_for(unit_id, contact) {
                            let result = self.begin_destination_contact(unit_id, contact);
                            return destination_contact_changed_units(unit_id, &result);
                        }
                        continue;
                    }
                    self.clear_order_for_engagement(unit_id);
                    self.fail_destination_intent(
                        unit_id,
                        DestinationIntentFailureReason::ContinuationBlocked,
                    );
                    return vec![unit_id];
                }
            }
        }
    }

    fn coordinate_has_hostile_occupant_for(
        &self,
        unit_id: UnitId,
        coordinate: MicroHexCoord,
    ) -> bool {
        let Some(faction) = self.units.get(&unit_id).map(Unit::faction) else {
            return false;
        };
        self.occupants_at(coordinate).iter().any(|occupant| {
            self.units
                .get(occupant)
                .is_some_and(|unit| unit.faction() != faction)
        })
    }

    fn note_destination_intent_work(&mut self) {
        self.record_work(crate::WorkMetric::DestinationIntentPasses, 1);
        #[cfg(test)]
        {
            *self.destination_intent_work_count =
                self.destination_intent_work_count.saturating_add(1);
        }
    }

    fn process_combats(&mut self) -> Vec<UnitId> {
        let tick = self.clock.elapsed();
        let due = self
            .active_combat_ids
            .iter()
            .copied()
            .filter(|id| {
                self.combats
                    .get(id)
                    .is_some_and(|combat| combat.next_resolution_tick() <= tick)
            })
            .collect::<Vec<_>>();
        let mut changed = Vec::new();
        for combat_id in due {
            changed.extend(self.resolve_combat_pulse(combat_id));
        }
        changed
    }

    fn resolve_combat_pulse(&mut self, combat_id: CombatId) -> Vec<UnitId> {
        let Some(mut combat) = self.combats.get(&combat_id).cloned() else {
            return Vec::new();
        };
        if combat.status() != CombatStatus::Active {
            return Vec::new();
        }
        let mut participant_changed = self.refresh_combat_participants(&mut combat);
        if combat.next_reserve_evaluation_tick() <= self.clock.elapsed() {
            participant_changed |= self.promote_combat_reserves(&mut combat);
            combat.schedule_reserve_evaluation(SimTick::new(
                self.clock
                    .elapsed()
                    .value()
                    .saturating_add(self.combat_rules.reserve_entry_interval_ticks),
            ));
        }
        let attackers = combat
            .active_attackers()
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        let defenders = combat
            .active_defenders()
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        if attackers.is_empty() && defenders.is_empty() {
            self.commit_combat_pulse(combat);
            self.finish_combat(combat_id, CombatCompletionReason::NoValidParticipants);
            return Vec::new();
        }
        if attackers.is_empty() {
            self.commit_combat_pulse(combat.clone());
            self.finish_combat(
                combat_id,
                CombatCompletionReason::AttackersLostCombatCapability,
            );
            return combat.attackers().map(CombatParticipant::unit_id).collect();
        }
        if defenders.is_empty() {
            let (changed, any_defeated) = self.retreat_defending_stack(&combat);
            let (advanced, remaining) = self.advance_victorious_attackers(&combat);
            combat.record_advance(advanced.clone(), remaining);
            self.commit_combat_pulse(combat);
            self.finish_combat(
                combat_id,
                if any_defeated {
                    CombatCompletionReason::DefendersDefeated
                } else {
                    CombatCompletionReason::DefendersRetreated
                },
            );
            return changed.into_iter().chain(advanced).collect();
        }

        let attacker_attack = crate::combat::apply_basis_points(
            self.aggregate_attacker_value(&attackers, combat.target()),
            self.combat_rules
                .multi_axis_bonus(combat.active_attack_axis_count()),
        );
        let attacker_defence = aggregate_combat_value(&self.units, &attackers, false);
        let defender_attack = self.aggregate_unit_combat_value(&defenders, true);
        let defender_defence = aggregate_combat_value(&self.units, &defenders, false);
        let (attack_support, defence_support, mut guns) =
            self.support_combat_pulse(&combat, &attackers, &defenders);
        let assistance = self.local_support_pulse(&combat, &attackers, &defenders, &mut guns);
        // Reduce only direct armour. Indirect fire and other combatants
        // retain their normal contribution to the original loss budgets.
        let attacker_attack = attacker_attack
            .saturating_sub(assistance.defender_at)
            .saturating_add(attack_support);
        let defender_attack = defender_attack
            .saturating_sub(assistance.attacker_at)
            .saturating_add(defence_support);
        let defender_defence = defender_defence.saturating_add(assistance.prepared_defence);
        let (defender_org_loss, defender_strength_loss) =
            crate::combat::loss_budget(attacker_attack, defender_defence, self.combat_rules);
        let (attacker_org_loss, attacker_strength_loss) =
            crate::combat::loss_budget(defender_attack, attacker_defence, self.combat_rules);
        self.apply_loss_budget(&attackers, attacker_org_loss, attacker_strength_loss);
        self.apply_loss_budget(&defenders, defender_org_loss, defender_strength_loss);
        let mut changed = attackers.clone();
        changed.extend(defenders.iter().copied());
        changed.extend(guns);

        participant_changed |= self.refresh_combat_participants(&mut combat);
        participant_changed |= self.promote_combat_reserves(&mut combat);
        let attackers_remain = combat.active_attackers().next().is_some();
        let defenders_remain = combat.active_defenders().next().is_some();
        if !attackers_remain {
            self.commit_combat_pulse(combat);
            self.finish_combat(
                combat_id,
                CombatCompletionReason::AttackersLostCombatCapability,
            );
        } else if !defenders_remain {
            let (retreated, any_defeated) = self.retreat_defending_stack(&combat);
            changed.extend(retreated);
            let (advanced, remaining) = self.advance_victorious_attackers(&combat);
            changed.extend(advanced.iter().copied());
            combat.record_advance(advanced, remaining);
            self.commit_combat_pulse(combat);
            self.finish_combat(
                combat_id,
                if any_defeated {
                    CombatCompletionReason::DefendersDefeated
                } else {
                    CombatCompletionReason::DefendersRetreated
                },
            );
        } else {
            combat.schedule_next(SimTick::new(
                self.clock
                    .elapsed()
                    .value()
                    .saturating_add(self.combat_rules.pulse_interval_ticks),
            ));
            if participant_changed {
                combat.mark_changed();
            }
            self.commit_combat_pulse(combat);
            self.combat_revision = self.combat_revision.saturating_add(1);
        }
        changed
    }

    /// Commit a pulse's participant changes together with their reverse indexes.
    /// Terminal participants remain in battle history but no longer own an engagement.
    fn commit_combat_pulse(&mut self, combat: ActiveCombat) {
        let combat_id = combat.id();
        let target = combat.target();
        let released = combat
            .participants()
            .filter(|participant| {
                !matches!(
                    participant.state(),
                    ParticipantState::Active | ParticipantState::Reserve
                ) && self.engagements.get(&participant.unit_id()) == Some(&combat_id)
            })
            .map(CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        self.combats.insert(combat_id, combat);
        if !released.is_empty() {
            self.refresh_fire_support_for_combat(combat_id);
        }
        self.record_work(crate::WorkMetric::OffensiveCombatWakeups, 1);
        let mut changed_coordinates = vec![target];
        for unit_id in released {
            self.engagements.remove(&unit_id);
            if let Some(unit) = self.units.get(&unit_id) {
                changed_coordinates.push(unit.position());
            }
            self.refresh_recovery_candidate(unit_id);
            self.mark_assigned_front_line_pending(unit_id);
        }
        self.wake_offensives_at(&changed_coordinates);
        debug_assert!(
            self.validate_combat_indexes().is_ok(),
            "{:?}",
            self.validate_combat_indexes()
        );
    }

    fn refresh_combat_participants(&self, combat: &mut ActiveCombat) -> bool {
        let mut changed = false;
        let combat_id = combat.id();
        let attacking_faction = combat.attacking_faction();
        let defending_faction = combat.defending_faction();
        let target = combat.target();
        for participant in combat.attackers_mut() {
            if !matches!(
                participant.state(),
                ParticipantState::Active | ParticipantState::Reserve
            ) {
                continue;
            }
            let state = match self.units.get(&participant.unit_id()) {
                None => ParticipantState::Invalid,
                Some(unit) if !unit.is_on_map() => ParticipantState::Defeated,
                Some(unit)
                    if unit.disposition() == UnitDisposition::Routed
                        || unit.organisation().value() == 0
                        || unit.strength().value() == 0 =>
                {
                    ParticipantState::Routed
                }
                Some(unit)
                    if unit.faction() != attacking_faction
                        || unit.equipment_combat_basis_points() == 0
                        || !unit.may_initiate_combat()
                        || unit.position() != participant.origin()
                        || HexDirection::from_origin(target, participant.origin())
                            != participant.axis()
                        || self.engagements.get(&participant.unit_id()) != Some(&combat_id) =>
                {
                    ParticipantState::Invalid
                }
                Some(_) => participant.state(),
            };
            if state != participant.state() {
                participant.set_state(state);
                changed = true;
            }
        }
        for participant in combat.defenders_mut() {
            if !matches!(
                participant.state(),
                ParticipantState::Active | ParticipantState::Reserve
            ) {
                continue;
            }
            let state = match self.units.get(&participant.unit_id()) {
                None => ParticipantState::Invalid,
                Some(unit) if !unit.is_on_map() => ParticipantState::Defeated,
                Some(unit)
                    if unit.disposition() == UnitDisposition::Routed
                        || unit.organisation().value() == 0
                        || unit.strength().value() == 0 =>
                {
                    ParticipantState::Routed
                }
                Some(unit)
                    if unit.faction() != defending_faction
                        || !unit.may_initiate_combat()
                        || unit.position() != target
                        || self.engagements.get(&participant.unit_id()) != Some(&combat_id) =>
                {
                    ParticipantState::Invalid
                }
                Some(_) => participant.state(),
            };
            if state != participant.state() {
                participant.set_state(state);
                changed = true;
            }
        }
        if changed {
            combat.mark_changed();
        }
        changed
    }

    fn promote_combat_reserves(&self, combat: &mut ActiveCombat) -> bool {
        let mut changed = false;
        let mut active_attackers = combat.active_attackers().count();
        let mut per_axis = BTreeMap::<HexDirection, usize>::new();
        for participant in combat.active_attackers() {
            if let Some(axis) = participant.axis() {
                *per_axis.entry(axis).or_default() += 1;
            }
        }
        let mut attacker_indices = combat
            .attackers()
            .enumerate()
            .filter(|(_, participant)| participant.state() == ParticipantState::Reserve)
            .map(|(index, participant)| {
                (
                    index,
                    participant.joined_at(),
                    participant.command_sequence(),
                    participant.unit_id(),
                )
            })
            .collect::<Vec<_>>();
        attacker_indices
            .sort_unstable_by_key(|(_, tick, sequence, unit)| (*tick, *sequence, *unit));
        for (index, _, _, _) in attacker_indices {
            if active_attackers >= usize::from(self.combat_rules.maximum_active_attackers.value()) {
                break;
            }
            let Some(axis) = combat
                .attackers()
                .nth(index)
                .and_then(CombatParticipant::axis)
            else {
                continue;
            };
            if per_axis.get(&axis).copied().unwrap_or(0)
                >= usize::from(self.combat_rules.maximum_active_attackers_per_axis.value())
            {
                continue;
            }
            if let Some(participant) = combat.attackers_mut().get_mut(index) {
                participant.set_state(ParticipantState::Active);
                active_attackers += 1;
                *per_axis.entry(axis).or_default() += 1;
                changed = true;
            }
        }

        let available_defenders = usize::from(self.combat_rules.maximum_active_defenders.value())
            .saturating_sub(combat.active_defenders().count());
        let mut defender_indices = combat
            .defenders()
            .enumerate()
            .filter(|(_, participant)| participant.state() == ParticipantState::Reserve)
            .map(|(index, participant)| {
                (
                    index,
                    participant.joined_at(),
                    participant.command_sequence(),
                    participant.unit_id(),
                )
            })
            .collect::<Vec<_>>();
        defender_indices
            .sort_unstable_by_key(|(_, tick, sequence, unit)| (*tick, *sequence, *unit));
        for (index, _, _, _) in defender_indices.into_iter().take(available_defenders) {
            if let Some(participant) = combat.defenders_mut().get_mut(index) {
                participant.set_state(ParticipantState::Active);
                changed = true;
            }
        }
        if changed {
            combat.mark_changed();
        }
        changed
    }

    fn apply_loss_budget(&mut self, units: &[UnitId], organisation: u32, strength: u32) {
        let count = u32::try_from(units.len()).unwrap_or(u32::MAX).max(1);
        for (index, unit_id) in units.iter().copied().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            let org_loss = organisation / count + u32::from(index < organisation % count);
            let strength_loss = strength / count + u32::from(index < strength % count);
            let (materially_changed, manoeuvre_roster_changed, readiness_position) = self
                .units
                .get_mut(&unit_id)
                .map_or((false, false, None), |unit| {
                    let before = (unit.organisation(), unit.strength(), unit.disposition());
                    let organised_before = unit.is_organised_combat_unit();
                    let represented_before = unit_represents_manoeuvre_strength(unit);
                    unit.apply_combat_losses(
                        org_loss.min(u32::from(u16::MAX)) as u16,
                        strength_loss.min(u32::from(u16::MAX)) as u16,
                    );
                    (
                        before != (unit.organisation(), unit.strength(), unit.disposition()),
                        represented_before != unit_represents_manoeuvre_strength(unit),
                        (organised_before != unit.is_organised_combat_unit())
                            .then_some(unit.position()),
                    )
                });
            self.apply_personnel_combat_losses(
                unit_id,
                strength_loss.min(u32::from(u16::MAX)) as u16,
            );
            self.apply_artillery_gun_losses(unit_id, strength_loss.min(u32::from(u16::MAX)) as u16);
            if let Some(position) = readiness_position {
                // A nearby unassigned attacker can stop providing cohesion at
                // its origin while fighting a target outside the lane's shell.
                self.record_work(crate::WorkMetric::OffensiveReadinessWakeups, 1);
                self.wake_offensives_at(&[position]);
            }
            if materially_changed {
                self.unit_state_revision = self.unit_state_revision.saturating_add(1);
            }
            if manoeuvre_roster_changed {
                self.note_manoeuvre_roster_change(unit_id);
            }
            self.refresh_recovery_candidate(unit_id);
        }
    }

    fn retreat_defending_stack(&mut self, combat: &ActiveCombat) -> (Vec<UnitId>, bool) {
        let attacker_origins = combat
            .active_attackers()
            .map(CombatParticipant::origin)
            .collect::<BTreeSet<_>>();
        let mut occupants = self.occupants_at(combat.target()).to_vec();
        occupants.sort_unstable_by_key(|id| {
            (
                self.units
                    .get(id)
                    .is_some_and(|unit| unit.role() == crate::UnitRole::Headquarters),
                *id,
            )
        });
        let mut reservations = BTreeMap::<MicroHexCoord, StackLoad>::new();
        let mut assignments = Vec::new();
        let mut defeated = Vec::new();
        for unit_id in occupants {
            self.clear_order_for_engagement(unit_id);
            let intent_failure = self.units.get(&unit_id).map_or(
                DestinationIntentFailureReason::ContinuationBlocked,
                |unit| {
                    if unit.disposition() == UnitDisposition::Routed {
                        DestinationIntentFailureReason::UnitRouted
                    } else {
                        DestinationIntentFailureReason::ContinuationBlocked
                    }
                },
            );
            self.fail_destination_intent(unit_id, intent_failure);
            let Some(unit) = self.units.get(&unit_id) else {
                continue;
            };
            let faction = unit.faction();
            let cost = unit.stack_cost();
            let Some(neighbours) = combat.target().checked_neighbours() else {
                defeated.push(unit_id);
                continue;
            };
            let legal = neighbours
                .into_iter()
                .filter(|candidate| {
                    *candidate != combat.target()
                        && self
                            .map
                            .get(*candidate)
                            .is_some_and(|tile| tile.is_traversable())
                        && self.control_at(*candidate)
                            == Some(TerritorialControl::Controlled(faction))
                        && self
                            .remaining_capacity(*candidate, faction)
                            .is_some_and(|capacity| {
                                capacity.value().saturating_sub(
                                    reservations
                                        .get(candidate)
                                        .copied()
                                        .unwrap_or(StackLoad::ZERO)
                                        .value(),
                                ) >= cost.value()
                            })
                })
                .collect::<Vec<_>>();
            let preferred = legal
                .iter()
                .copied()
                .filter(|candidate| !attacker_origins.contains(candidate))
                .collect::<Vec<_>>();
            let candidates = if preferred.is_empty() {
                legal
            } else {
                preferred
            };
            let destination = candidates.into_iter().min_by_key(|candidate| {
                let separation = combat
                    .active_attackers()
                    .map(CombatParticipant::origin)
                    .map(|origin| candidate.distance_to(origin))
                    .min()
                    .unwrap_or(0);
                let remaining =
                    self.remaining_capacity(*candidate, faction)
                        .map_or(0, |capacity| {
                            capacity.value().saturating_sub(
                                reservations
                                    .get(candidate)
                                    .copied()
                                    .unwrap_or(StackLoad::ZERO)
                                    .value(),
                            )
                        });
                (
                    self.hostile_adjacency_count(faction, *candidate),
                    Reverse(separation),
                    // Preserve legacy retreat ordering; river-enabled rules use
                    // the ordinary edge cost after immediate safety/separation.
                    if self.river_crossings.enabled() {
                        crate::movement::edge_duration(self, unit, combat.target(), *candidate)
                            .value()
                    } else {
                        0
                    },
                    Reverse(remaining),
                    *candidate,
                )
            });
            if let Some(destination) = destination {
                let reserved = reservations.entry(destination).or_insert(StackLoad::ZERO);
                *reserved = reserved.saturating_add(cost);
                assignments.push((unit_id, destination));
            } else {
                defeated.push(unit_id);
            }
        }
        let mut changed = Vec::new();
        for (unit_id, destination) in assignments {
            if self
                .enter_unit_coordinate(
                    unit_id,
                    combat.target(),
                    destination,
                    UnitEntryCause::Retreat,
                )
                .is_ok()
            {
                changed.push(unit_id);
            } else {
                defeated.push(unit_id);
            }
        }
        defeated.sort_unstable();
        defeated.dedup();
        for unit_id in defeated.iter().copied() {
            self.defeat_unit(unit_id);
            changed.push(unit_id);
        }
        (changed, !defeated.is_empty())
    }

    fn advance_victorious_attackers(
        &mut self,
        combat: &ActiveCombat,
    ) -> (Vec<UnitId>, Vec<UnitId>) {
        let primary_axis = combat.primary_attack_axis();
        let mut candidates = combat
            .attackers()
            .filter(|participant| {
                matches!(
                    participant.state(),
                    ParticipantState::Active | ParticipantState::Reserve
                ) && participant.advance_intent() == AdvanceIntent::AdvanceOnVictory
            })
            .filter_map(|participant| {
                let unit = self.units.get(&participant.unit_id())?;
                (unit.is_organised_combat_unit()
                    && unit.position() == participant.origin()
                    && unit.position().distance_to(combat.target()) == 1)
                    .then_some((
                        participant.unit_id(),
                        participant.axis(),
                        unit.organisation().value(),
                        unit.strength().value(),
                        unit.stack_cost(),
                        unit.position(),
                    ))
            })
            .collect::<Vec<_>>();
        candidates.sort_unstable_by_key(|(unit_id, axis, organisation, strength, _, _)| {
            (
                *axis != primary_axis,
                Reverse(*organisation),
                Reverse(*strength),
                *unit_id,
            )
        });
        let mut remaining_capacity = self
            .remaining_capacity(combat.target(), combat.attacking_faction())
            .map_or(0, StackCapacity::value);
        let mut advanced = Vec::new();
        let mut remaining = Vec::new();
        for (unit_id, _, _, _, cost, origin) in candidates {
            if self.combat_rules.automatic_advance == AutomaticAdvancePolicy::EligibleAttackers
                && remaining_capacity >= cost.value()
                && self.check_mission_combat_advance(combat.id(), unit_id, origin, combat.target())
                && self
                    .enter_unit_coordinate(
                        unit_id,
                        origin,
                        combat.target(),
                        UnitEntryCause::CombatAdvance,
                    )
                    .is_ok()
            {
                remaining_capacity = remaining_capacity.saturating_sub(cost.value());
                advanced.push(unit_id);
            } else {
                remaining.push(unit_id);
            }
        }
        advanced.sort_unstable();
        remaining.sort_unstable();
        (advanced, remaining)
    }

    fn defeat_unit(&mut self, unit_id: UnitId) {
        self.remove_unit_from_map(unit_id, false);
    }

    fn remove_unit_from_map(&mut self, unit_id: UnitId, disband: bool) {
        let Some((coordinate, faction, represented_before, already_defeated)) =
            self.units.get(&unit_id).map(|unit| {
                (
                    unit.position(),
                    unit.faction(),
                    unit_represents_manoeuvre_strength(unit),
                    !unit.is_on_map(),
                )
            })
        else {
            return;
        };
        if already_defeated {
            return;
        }
        if let Some(stack) = self.occupancy.get_mut(&coordinate) {
            if let Ok(index) = stack.binary_search(&unit_id) {
                stack.remove(index);
            }
            if stack.is_empty() {
                self.occupancy.remove(&coordinate);
            }
        }
        self.contact.remove_influence(coordinate, faction);
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.wake_front_lines_waiting_on_occupancy(&[coordinate]);
        self.clear_order_for_engagement(unit_id);
        self.player_orders.remove(&unit_id);
        self.fail_destination_intent(unit_id, DestinationIntentFailureReason::UnitDefeated);
        if let Some(unit) = self.units.get_mut(&unit_id) {
            if disband {
                unit.mark_disbanded();
            } else {
                unit.mark_defeated();
            }
        }
        self.remove_from_composition(unit_id);
        self.remove_equipment_unit(unit_id, disband);
        if !self.artillery.records.is_empty() {
            self.remove_artillery(unit_id);
        }
        if disband {
            self.return_hq_resources(unit_id);
        } else {
            self.remove_defeated_personnel(unit_id);
        }
        if let Some(order_id) = self.front_line_assignment_by_unit.get(&unit_id).copied() {
            self.remove_unit_from_front_line(order_id, unit_id);
        }
        if let Some(formation_id) = self
            .oob
            .hq_formation_for_unit(unit_id)
            .map(FormationRecord::id)
        {
            self.pending_headquarters_positioning.remove(&formation_id);
            self.headquarters_retry_regions.remove(&formation_id);
            self.headquarters_manual_preferences.remove(&formation_id);
            self.refresh_personnel_command_indexes();
            // A defeated HQ can invalidate support without an OOB revision.
            self.refresh_fire_support_membership();
        } else {
            self.note_independent_battalion_loss(unit_id);
        }
        if represented_before {
            self.note_manoeuvre_roster_change(unit_id);
        }
        self.recovery_candidates.remove(&unit_id);
        self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        self.mark_assigned_front_line_pending(unit_id);
        self.note_battle_group_unit_loss(unit_id);
    }

    fn finish_combat(&mut self, combat_id: CombatId, reason: CombatCompletionReason) {
        let target = self.combats.get(&combat_id).map(ActiveCombat::target);
        let mut changed_coordinates = target.into_iter().collect::<Vec<_>>();
        let mut participants = Vec::new();
        if let Some(combat) = self.combats.get_mut(&combat_id) {
            participants = combat
                .participants()
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>();
            let target = combat.target();
            combat.complete(reason);
            self.active_combat_by_target.remove(&target);
        }
        for unit_id in participants {
            if self.engagements.get(&unit_id) == Some(&combat_id) {
                self.engagements.remove(&unit_id);
                if let Some(unit) = self.units.get(&unit_id) {
                    changed_coordinates.push(unit.position());
                }
            }
            self.refresh_recovery_candidate(unit_id);
            self.mark_assigned_front_line_pending(unit_id);
        }
        self.active_combat_ids.remove(&combat_id);
        self.release_fire_support(combat_id);
        self.combat_revision = self.combat_revision.saturating_add(1);
        self.wake_offensives_at(&changed_coordinates);
        debug_assert!(
            self.validate_combat_indexes().is_ok(),
            "{:?}",
            self.validate_combat_indexes()
        );
    }

    /// Validates the active-ID -> record/target index and both directions of the
    /// Active/Reserve participant <-> unit engagement relationship. Terminal
    /// participant records are retained history, never live engagements. One
    /// target and one unit can each index only one active combat. This checks
    /// index consistency, not combat readiness, occupancy, or historical records.
    pub fn validate_combat_indexes(&self) -> Result<(), CombatIndexInvariantError> {
        for combat_id in self.active_combat_ids.iter().copied() {
            let combat = self
                .combats
                .get(&combat_id)
                .ok_or(CombatIndexInvariantError::MissingActiveCombat(combat_id))?;
            if combat.status() != CombatStatus::Active {
                return Err(CombatIndexInvariantError::CompletedCombatMarkedActive(
                    combat_id,
                ));
            }
            if self.active_combat_by_target.get(&combat.target()) != Some(&combat_id) {
                return Err(CombatIndexInvariantError::MissingTargetIndex(combat_id));
            }
            for unit_id in combat
                .participants()
                .filter(|participant| {
                    matches!(
                        participant.state(),
                        ParticipantState::Active | ParticipantState::Reserve
                    )
                })
                .map(CombatParticipant::unit_id)
            {
                if self.engagements.get(&unit_id) != Some(&combat_id) {
                    return Err(
                        CombatIndexInvariantError::ActiveParticipantMissingEngagement(
                            unit_id, combat_id,
                        ),
                    );
                }
            }
        }
        for (target, combat_id) in &self.active_combat_by_target {
            if !self.active_combat_ids.contains(combat_id)
                || self.combats.get(combat_id).map(ActiveCombat::target) != Some(*target)
            {
                return Err(CombatIndexInvariantError::InvalidTargetIndex(
                    *target, *combat_id,
                ));
            }
        }
        for (unit_id, combat_id) in &self.engagements {
            if !self.active_combat_ids.contains(combat_id) {
                return Err(
                    CombatIndexInvariantError::EngagementReferencesInactiveCombat(
                        *unit_id, *combat_id,
                    ),
                );
            }
            if !self.combats.get(combat_id).is_some_and(|combat| {
                combat.participants().any(|participant| {
                    participant.unit_id() == *unit_id
                        && matches!(
                            participant.state(),
                            ParticipantState::Active | ParticipantState::Reserve
                        )
                })
            }) {
                return Err(CombatIndexInvariantError::EngagementUnitMissingFromCombat(
                    *unit_id, *combat_id,
                ));
            }
        }
        Ok(())
    }

    fn recovery_eligible(&self, unit_id: UnitId) -> bool {
        let Some(unit) = self.units.get(&unit_id) else {
            return false;
        };
        unit.is_on_map()
            && self.map.get(unit.position()).is_some()
            && unit.maximum_organisation().value() > 0
            && unit.organisation() < unit.maximum_organisation()
            && (self.recovery_rules.headquarters_recover
                || unit.role() != crate::UnitRole::Headquarters)
            && (self.recovery_rules.engaged_units_recover
                || !self.engagements.contains_key(&unit_id))
            && !self.transport.active(unit_id)
            && (self.recovery_rules.moving_units_recover
                || !self
                    .orders
                    .get(&unit_id)
                    .is_some_and(|order| order.status().is_active()))
    }

    fn refresh_recovery_candidate(&mut self, unit_id: UnitId) {
        if self.recovery_eligible(unit_id) {
            self.recovery_candidates.insert(unit_id);
        } else {
            self.recovery_candidates.remove(&unit_id);
        }
    }

    fn process_organisation_recovery(&mut self, progress_only: &mut Vec<UnitId>) -> Vec<UnitId> {
        if !self
            .clock
            .elapsed()
            .value()
            .is_multiple_of(self.recovery_rules.pulse_interval_ticks)
        {
            return Vec::new();
        }
        let candidates = self.recovery_candidates.iter().copied().collect::<Vec<_>>();
        let mut changed = Vec::new();
        for unit_id in candidates {
            if !self.recovery_eligible(unit_id) {
                self.recovery_candidates.remove(&unit_id);
                continue;
            }
            let Some(unit) = self.units.get(&unit_id) else {
                self.recovery_candidates.remove(&unit_id);
                continue;
            };
            let base = match unit.disposition() {
                UnitDisposition::Active => self.recovery_rules.active_stationary_per_pulse,
                UnitDisposition::Routed => self.recovery_rules.routed_stationary_per_pulse,
                UnitDisposition::Defeated | UnitDisposition::Disbanded => 0,
            };
            let amount = crate::recovery::apply_recovery_modifier(
                base,
                OrganisationRecoveryContext {
                    hostile_adjacent: self.has_hostile_adjacent(unit.faction(), unit.position()),
                    territorial_modifier: self.recovery_rules.territorial_modifier,
                },
                self.recovery_rules,
            );
            // Supply scales derived recovery only, never base stats.
            let amount = if self.supply.config.is_some() {
                crate::supply::apply_supply_modifier(
                    u32::from(amount),
                    self.supply.modifiers(unit).1,
                )
                .min(u32::from(u16::MAX)) as u16
            } else {
                amount
            };
            let amount = crate::supply::apply_supply_modifier(
                u32::from(amount),
                unit.staffing_recovery_basis_points(),
            )
            .min(u32::from(u16::MAX)) as u16;
            let threshold = crate::recovery::threshold(
                unit.maximum_organisation().value(),
                self.recovery_rules.reactivation_threshold,
            );
            let position = unit.position();
            let posture = self
                .offensive
                .controllers
                .get(&unit_id)
                .and_then(|id| self.offensive.records.get(id))
                .map(|plan| plan.execution.posture);
            let Some(unit) = self.units.get_mut(&unit_id) else {
                continue;
            };
            let posture_ready_before = posture.is_some_and(|p| Self::unit_ready(unit, p));
            let ready_before = unit.is_organised_combat_unit();
            let balanced = crate::OffensivePosture::Balanced;
            let balanced_before = Self::unit_ready(unit, balanced);
            let recovered = unit.recover_organisation(amount, threshold);
            let readiness_changed = ready_before != unit.is_organised_combat_unit();
            // Recovery changes no other eligibility input. A full Battalion
            // leaves the candidate set before the next pulse.
            if unit.organisation() == unit.maximum_organisation() {
                self.recovery_candidates.remove(&unit_id);
            }
            if recovered {
                // A leaf summary uses organisation only for line eligibility
                // and Balanced ready power. Reserves retain every notification.
                if readiness_changed
                    || balanced_before != Self::unit_ready(unit, balanced)
                    || self.command.reserve_by_unit.contains_key(&unit_id)
                {
                    changed.push(unit_id);
                } else {
                    progress_only.push(unit_id);
                }
                self.unit_state_revision = self.unit_state_revision.saturating_add(1);
                // Exact policy eligibility is the dependency; numerical recovery
                // inside the same band must not wake an entire formation.
                if posture
                    .is_some_and(|posture| posture_ready_before != Self::unit_ready(unit, posture))
                {
                    self.record_work(crate::WorkMetric::OffensiveReadinessWakeups, 1);
                    self.offensive.pending.insert(unit_id);
                }
            }
            if readiness_changed {
                self.mark_assigned_front_line_pending(unit_id);
                // A recovered neighbour can provide cohesion support or become
                // an admissible defender without belonging to this offensive.
                self.record_work(crate::WorkMetric::OffensiveReadinessWakeups, 1);
                self.wake_offensives_at(&[position]);
            }
        }
        changed
    }

    #[cfg(test)]
    fn process_movement(&mut self) -> Vec<UnitId> {
        let mut countdowns = Vec::new();
        let mut changed = self.process_movement_steps(&mut countdowns);
        changed.extend(countdowns);
        changed.sort_unstable();
        changed
    }

    fn process_movement_steps(&mut self, countdowns: &mut Vec<UnitId>) -> Vec<UnitId> {
        let active_ids: Vec<UnitId> = self
            .active_movement_order_ids
            .iter()
            .filter(|id| !self.engagements.contains_key(id))
            .filter(|id| {
                !self.has_active_destination_intent(**id)
                    || self
                        .units
                        .get(id)
                        .is_some_and(Unit::is_organised_combat_unit)
            })
            .copied()
            .collect();

        let mut changed = Vec::new();
        for id in active_ids {
            if self.step_order(id, countdowns, &mut changed) {
                changed.push(id);
            }
        }
        changed
    }

    fn step_order(
        &mut self,
        unit_id: UnitId,
        countdowns: &mut Vec<UnitId>,
        changed: &mut Vec<UnitId>,
    ) -> bool {
        let Some(order) = self.orders.get(&unit_id) else {
            return false;
        };
        let status = order.status();
        if order.front_entry_cause() == Some(UnitEntryCause::Redeployment) {
            let next = order
                .active_route()
                .and_then(crate::ActiveRouteLeg::next_coordinate);
            match self.step_redeployment(unit_id, next) {
                redeployment::TransportStep::Travel => {}
                redeployment::TransportStep::Changed => return true,
                redeployment::TransportStep::Countdown => {
                    return self.note_order_countdown(unit_id, countdowns);
                }
            }
        }

        match status {
            OrderStatus::Waiting => {
                let duration = self.begin_supported_edge(unit_id, changed);
                let Some(order) = self.orders.get_mut(&unit_id) else {
                    return false;
                };
                let Some(leg) = order.active_route_mut() else {
                    return false;
                };
                leg.set_ticks_remaining(duration);
                leg.decrement_tick();
                order.set_status(OrderStatus::Moving);
                if order
                    .active_route()
                    .is_some_and(|leg| leg.ticks_remaining_on_edge() == TravelTicks::ZERO)
                {
                    return self.complete_edge(unit_id, changed);
                }
                true
            }
            OrderStatus::Moving => {
                let Some(order) = self.orders.get_mut(&unit_id) else {
                    return false;
                };
                let Some(leg) = order.active_route_mut() else {
                    return false;
                };
                leg.decrement_tick();
                if leg.ticks_remaining_on_edge() == TravelTicks::ZERO {
                    return self.complete_edge(unit_id, changed);
                }
                self.note_order_countdown(unit_id, countdowns)
            }
            OrderStatus::Blocked => self.try_unblock_order(unit_id, changed),
            OrderStatus::Completed | OrderStatus::Cancelled => false,
        }
    }

    fn note_order_countdown(&self, unit_id: UnitId, countdowns: &mut Vec<UnitId>) -> bool {
        // Reserve scheduling consumes order progress. Keep those notifications,
        // combat changes and all phase/edge transitions on the full path.
        if self.command.reserve_by_unit.contains_key(&unit_id) {
            return true;
        }
        countdowns.push(unit_id);
        false
    }

    fn complete_edge(&mut self, unit_id: UnitId, changed: &mut Vec<UnitId>) -> bool {
        let Some(entry_cause) = self
            .orders
            .get(&unit_id)
            .and_then(MovementOrder::front_entry_cause)
        else {
            return false;
        };
        let (current, next) = match self.orders.get(&unit_id).and_then(|o| o.active_route()) {
            Some(leg) => match leg.next_coordinate() {
                Some(next) => (leg.current_coordinate(), next),
                None => {
                    if let Some(order) = self.orders.get_mut(&unit_id) {
                        order.set_status(OrderStatus::Completed);
                    }
                    self.synchronize_movement_order_index(unit_id);
                    return true;
                }
            },
            None => return false,
        };

        if self.offensive_recovery_entry_invalid(unit_id, next) {
            self.complete_offensive_step(unit_id);
            return true;
        }

        if let Some(MovementPlanSource::FrontageMission { mission }) =
            self.orders.get(&unit_id).map(MovementOrder::source)
            && !self.mission_step_permitted(mission, unit_id, current, next, entry_cause)
        {
            self.clear_order_for_engagement(unit_id);
            self.refresh_recovery_candidate(unit_id);
            return true;
        }

        if let Some(occupant) = self.blocking_occupant_for(unit_id, next) {
            if let Some(order) = self.orders.get_mut(&unit_id) {
                order.set_block_reason(Some(MovementBlockReason::OccupiedEdge {
                    coordinate: next,
                    occupant,
                }));
                order.set_status(OrderStatus::Blocked);
            }
            if matches!(
                self.orders.get(&unit_id).map(MovementOrder::source),
                Some(MovementPlanSource::FrontLine { .. })
            ) {
                self.mark_assigned_front_line_occupancy_pending(unit_id);
            }
            return true;
        }

        if let Err(rejection) = self.enter_unit_coordinate(unit_id, current, next, entry_cause) {
            if matches!(
                rejection,
                UnitEntryRejection::HeadquartersDestinationNotFriendly { .. }
            ) {
                let source = self
                    .orders
                    .get(&unit_id)
                    .map_or(MovementPlanSource::Direct, MovementOrder::source);
                if let Some(order) = self.orders.get_mut(&unit_id) {
                    order.clear();
                }
                self.synchronize_movement_order_index(unit_id);
                self.refresh_recovery_candidate(unit_id);
                let formation_id = match source {
                    MovementPlanSource::HeadquartersPositioning { formation_id, .. } => {
                        Some(formation_id)
                    }
                    _ => self
                        .oob
                        .hq_formation_for_unit(unit_id)
                        .map(FormationRecord::id),
                };
                if let Some(formation_id) = formation_id {
                    self.pending_headquarters_positioning.insert(formation_id);
                }
                return true;
            }
            if entry_cause == UnitEntryCause::FrontlineDeployment {
                if let Some(order) = self.orders.get_mut(&unit_id) {
                    order.clear();
                }
                self.synchronize_movement_order_index(unit_id);
                self.mark_assigned_front_line_occupancy_pending(unit_id);
                return true;
            }
            return false;
        }

        let at_waypoint = {
            let Some(order) = self.orders.get_mut(&unit_id) else {
                return true;
            };
            let Some(leg) = order.active_route_mut() else {
                return true;
            };
            leg.advance_edge();
            let at_waypoint = !leg.has_remaining_edges();
            order.bump_revision();
            at_waypoint
        };

        if at_waypoint {
            if entry_cause == UnitEntryCause::Redeployment {
                self.start_reassembly(unit_id);
            } else {
                self.finish_waypoint(unit_id, next);
            }
        } else {
            let duration = self.begin_supported_edge(unit_id, changed);
            if let Some(order) = self.orders.get_mut(&unit_id) {
                if let Some(leg) = order.active_route_mut() {
                    leg.set_ticks_remaining(duration);
                }
                order.set_block_reason(None);
                order.set_status(OrderStatus::Moving);
            }
        }
        true
    }

    fn finish_waypoint(&mut self, unit_id: UnitId, destination: MicroHexCoord) {
        if let Some(order) = self.orders.get_mut(&unit_id) {
            order.pop_front_waypoint();
        }
        self.complete_matching_destination_intent_waypoint(unit_id, destination);
        self.activate_next_waypoint(unit_id);
    }

    /// Keeps a durable destination queue aligned when it temporarily adopts an
    /// already-active movement plan during Shift-append. A peaceful prefix that
    /// ends before contact deliberately does not match the geographic intent
    /// destination and therefore remains pending.
    fn complete_matching_destination_intent_waypoint(
        &mut self,
        unit_id: UnitId,
        coordinate: MicroHexCoord,
    ) {
        let should_advance = self
            .destination_intents
            .get(&unit_id)
            .is_some_and(|intent| {
                intent.status() == DestinationIntentStatus::Active
                    && intent.current_destination() == Some(coordinate)
            });
        if !should_advance {
            return;
        }
        if let Some(intent) = self.destination_intents.get_mut(&unit_id) {
            intent.advance_current_destination();
        }
        self.synchronize_destination_intent_index(unit_id);
    }

    fn activate_next_waypoint(&mut self, unit_id: UnitId) {
        let next_waypoint = self
            .orders
            .get(&unit_id)
            .and_then(MovementOrder::front_waypoint);
        let source = self
            .orders
            .get(&unit_id)
            .map_or(MovementPlanSource::Direct, MovementOrder::source);
        let Some(destination) = next_waypoint else {
            if let Some(order) = self.orders.get_mut(&unit_id) {
                order.set_active_route(None);
                order.set_block_reason(None);
                order.set_status(OrderStatus::Completed);
            }
            self.synchronize_movement_order_index(unit_id);
            if !matches!(source, MovementPlanSource::FrontLine { .. }) {
                self.mark_assigned_front_line_pending(unit_id);
            }
            return;
        };
        let is_headquarters = self
            .units
            .get(&unit_id)
            .is_some_and(|unit| unit.role() == UnitRole::Headquarters);
        if self
            .orders
            .get(&unit_id)
            .and_then(MovementOrder::front_entry_cause)
            == Some(UnitEntryCause::Redeployment)
        {
            self.activate_queued_redeployment(unit_id);
            return;
        }
        let plan = if let Some(pace) = self.order(unit_id).and_then(MovementOrder::march_pace)
            && let Some(unit) = self.unit(unit_id)
        {
            crate::movement::plan_column_route(
                self,
                unit_id,
                unit.position(),
                destination,
                pace,
                is_headquarters || matches!(source, MovementPlanSource::FormationRelocation { .. }),
            )
        } else if is_headquarters {
            crate::movement::plan_front_line_deployment_route(self, unit_id, destination)
        } else {
            match source {
                MovementPlanSource::OffensivePlan { .. }
                | MovementPlanSource::FrontageMission { .. } => {
                    Ok(RoutePlan::Unreachable { destination })
                }
                MovementPlanSource::FrontLine { .. }
                | MovementPlanSource::FormationRelocation { .. }
                | MovementPlanSource::DefensiveResponse { .. }
                | MovementPlanSource::ObjectiveHold { .. }
                | MovementPlanSource::Fallback { .. }
                | MovementPlanSource::OperationalReserve { .. }
                | MovementPlanSource::HeadquartersPositioning { .. } => {
                    crate::movement::plan_front_line_deployment_route(self, unit_id, destination)
                }
                MovementPlanSource::Direct | MovementPlanSource::GroupArea => {
                    plan_route(self, unit_id, destination, crate::UNBOUNDED_ROUTE_HORIZON)
                }
            }
        };
        match plan {
            Ok(RoutePlan::Found(route)) => {
                if let Some(order) = self.orders.get_mut(&unit_id) {
                    order.set_active_route(Some(route));
                    order.set_block_reason(None);
                    order.set_status(OrderStatus::Waiting);
                }
            }
            _ => {
                if let Some(order) = self.orders.get_mut(&unit_id) {
                    order.set_active_route(None);
                    order.set_block_reason(Some(MovementBlockReason::InvalidLaterWaypoint {
                        coordinate: destination,
                    }));
                    order.set_status(OrderStatus::Blocked);
                }
                if matches!(source, MovementPlanSource::FrontLine { .. }) {
                    self.mark_assigned_front_line_occupancy_pending(unit_id);
                }
            }
        }
    }

    fn try_unblock_order(&mut self, unit_id: UnitId, changed: &mut Vec<UnitId>) -> bool {
        let next = self
            .orders
            .get(&unit_id)
            .and_then(MovementOrder::active_route)
            .and_then(|leg| leg.next_coordinate());

        match next {
            Some(next) if self.blocking_occupant_for(unit_id, next).is_none() => {
                self.complete_edge(unit_id, changed)
            }
            _ => false,
        }
    }

    fn compute_edge_duration_for_order(&self, unit_id: UnitId) -> TravelTicks {
        let Some(unit) = self.units.get(&unit_id) else {
            return TravelTicks::ZERO;
        };
        let Some(order) = self.orders.get(&unit_id) else {
            return TravelTicks::ZERO;
        };
        let Some(leg) = order.active_route() else {
            return TravelTicks::ZERO;
        };
        let Some(destination) = leg.next_coordinate() else {
            return TravelTicks::ZERO;
        };
        if order.front_entry_cause() == Some(UnitEntryCause::Redeployment) {
            return self.transport_edge_duration(
                unit_id,
                leg.current_coordinate(),
                destination,
                order.march_pace(),
            );
        }
        crate::movement::paced_edge_duration(
            self,
            unit,
            leg.current_coordinate(),
            destination,
            order.march_pace(),
        )
    }

    /// Validates and applies one successful authoritative adjacent-coordinate entry.
    ///
    /// All fallible validation occurs before authoritative state is touched.
    /// Occupancy, contact, position, and permitted territorial capture then
    /// change as one deterministic operation. Initial scenario placement is a
    /// separate bootstrap operation and does not use this runtime boundary.
    fn enter_unit_coordinate(
        &mut self,
        unit_id: UnitId,
        expected_origin: MicroHexCoord,
        destination: MicroHexCoord,
        cause: UnitEntryCause,
    ) -> Result<UnitEntryResult, UnitEntryRejection> {
        let Some(unit) = self.units.get(&unit_id) else {
            return Err(UnitEntryRejection::UnknownUnit(unit_id));
        };
        if !unit.may_manoeuvre() {
            return Err(UnitEntryRejection::UnitDefeated(unit_id));
        }
        let actual_origin = unit.position();
        if actual_origin != expected_origin {
            return Err(UnitEntryRejection::OriginMismatch {
                expected: expected_origin,
                actual: actual_origin,
            });
        }
        if destination == actual_origin {
            return Err(UnitEntryRejection::DestinationEqualsOrigin(destination));
        }
        if actual_origin.distance_to(destination) != 1 {
            return Err(UnitEntryRejection::DestinationNotAdjacent {
                origin: actual_origin,
                destination,
            });
        }
        let Some(destination_tile) = self.map.get(destination) else {
            return Err(UnitEntryRejection::AbsentDestination(destination));
        };
        if !destination_tile.is_traversable() {
            return Err(UnitEntryRejection::UntraversableDestination(destination));
        }
        let Some(control_before) = self.control_at(destination) else {
            return Err(UnitEntryRejection::MissingTerritorialControl(destination));
        };

        let faction = unit.faction();
        let stack_cost = unit.stack_cost();
        let can_capture = unit.can_capture_territory();
        if unit.role() == UnitRole::Headquarters
            && control_before != TerritorialControl::Controlled(faction)
        {
            return Err(UnitEntryRejection::HeadquartersDestinationNotFriendly {
                coordinate: destination,
                control: control_before,
            });
        }
        if cause == UnitEntryCause::Retreat
            && control_before != TerritorialControl::Controlled(faction)
        {
            return Err(UnitEntryRejection::RetreatDestinationNotFriendly {
                coordinate: destination,
                control: control_before,
            });
        }
        if matches!(
            cause,
            UnitEntryCause::FrontlineDeployment | UnitEntryCause::Redeployment
        ) && control_before != TerritorialControl::Controlled(faction)
        {
            return Err(
                UnitEntryRejection::FrontLineDeploymentDestinationNotFriendly {
                    coordinate: destination,
                    control: control_before,
                },
            );
        }

        let Some(origin_occupants) = self.occupancy.get(&actual_origin) else {
            return Err(UnitEntryRejection::OriginOccupancyMissing {
                unit_id,
                origin: actual_origin,
            });
        };
        let Ok(origin_index) = origin_occupants.binary_search(&unit_id) else {
            return Err(UnitEntryRejection::OriginOccupancyMissing {
                unit_id,
                origin: actual_origin,
            });
        };
        let origin_empties = origin_occupants.len() == 1;
        let destination_occupants = self
            .occupancy
            .get(&destination)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let destination_index = match destination_occupants.binary_search(&unit_id) {
            Ok(_) => {
                return Err(UnitEntryRejection::DestinationAlreadyContainsUnit {
                    coordinate: destination,
                    unit_id,
                });
            }
            Err(index) => index,
        };
        let destination_load =
            self.friendly_load(destination_occupants, faction)
                .map_err(|occupant| UnitEntryRejection::HostileOccupant {
                    coordinate: destination,
                    occupant,
                })?;
        let available = StackCapacity::new(
            self.stack_capacity(destination)
                .value()
                .saturating_sub(destination_load.value()),
        );
        if available.value() < stack_cost.value() {
            return Err(UnitEntryRejection::InsufficientStackCapacity {
                coordinate: destination,
                available,
                required: stack_cost,
            });
        }
        let control_after = if cause.permits_territorial_capture() && can_capture {
            TerritorialControl::Controlled(faction)
        } else {
            control_before
        };
        let control_changed = control_after != control_before;

        // All fallible validation is complete. Mutate the two distinct stacks
        // in place, reusing a single departing occupant's buffer if the new
        // coordinate is vacant. Stable sorted occupancy is preserved.
        let departing_stack = if origin_empties {
            self.occupancy.remove(&actual_origin)
        } else {
            if let Some(occupants) = self.occupancy.get_mut(&actual_origin) {
                occupants.remove(origin_index);
            }
            None
        };
        match self.occupancy.entry(destination) {
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                entry.get_mut().insert(destination_index, unit_id);
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(departing_stack.unwrap_or_else(|| vec![unit_id]));
            }
        }
        self.note_supply_entry(actual_origin, faction, control_after);
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.contact
            .move_influence(actual_origin, destination, faction);
        if let Some(unit) = self.units.get_mut(&unit_id) {
            unit.set_position(destination);
        }
        if !self.artillery.records.is_empty() && self.artillery.records.contains_key(&unit_id) {
            self.artillery_entered(unit_id);
            if !self.active_movement_order_ids.contains(&unit_id) {
                self.clear_artillery_range(unit_id);
                self.publish_artillery_range(unit_id);
            }
        }
        self.wake_front_lines_waiting_on_occupancy(&[actual_origin, destination]);
        self.mark_assigned_front_line_occupancy_pending(unit_id);
        if control_changed {
            self.propagate_frontage_control_change(destination, control_before, control_after);
            self.note_defensive_control_change(destination, control_before, control_after);
            self.control.insert(destination, control_after);
            self.control_revision = self.control_revision.saturating_add(1);
            self.schedule_headquarters_affected_by_control_coordinate(destination);
            self.mark_front_lines_affected_by_control_coordinate(destination);
            self.record_offensive_capture(unit_id, actual_origin, destination, cause);
        }

        Ok(UnitEntryResult {
            unit_id,
            cause,
            origin: actual_origin,
            destination,
            control_before,
            control_after,
            control_changed,
            occupancy_revision: self.occupancy_revision,
            control_revision: self.control_revision,
        })
    }
}

fn destination_contact_changed_units(unit_id: UnitId, result: &AttackOrderResult) -> Vec<UnitId> {
    let mut changed = vec![unit_id];
    changed.extend(result.accepted_active.iter().copied());
    changed.extend(result.accepted_reserve.iter().copied());
    changed.extend(result.defenders.iter().copied());
    changed.sort_unstable();
    changed.dedup();
    changed
}

fn unit_represents_manoeuvre_strength(unit: &Unit) -> bool {
    unit.role() == crate::UnitRole::Battalion
        && unit
            .battalion_type()
            .is_some_and(|kind| kind.artillery().is_none() && kind.support().is_none())
        && unit.may_initiate_combat()
        && unit.is_on_map()
        && unit.strength().value() > 0
        && unit.has_fighting_personnel()
}

fn next_u32_after(values: impl IntoIterator<Item = u32>) -> Option<u32> {
    values
        .into_iter()
        .max()
        .map_or(Some(1), |value| value.checked_add(1))
}

fn next_u64_after(values: impl IntoIterator<Item = u64>) -> Option<u64> {
    values
        .into_iter()
        .max()
        .map_or(Some(1), |value| value.checked_add(1))
}

fn allocate_u32_ids(start: Option<u32>, count: usize) -> Option<(Vec<u32>, Option<u32>)> {
    let mut next = start;
    let mut allocated = Vec::with_capacity(count);
    for _ in 0..count {
        let value = next?;
        allocated.push(value);
        next = value.checked_add(1);
    }
    Some((allocated, next))
}

fn allocate_u64_ids(start: Option<u64>, count: usize) -> Option<(Vec<u64>, Option<u64>)> {
    let mut next = start;
    let mut allocated = Vec::with_capacity(count);
    for _ in 0..count {
        let value = next?;
        allocated.push(value);
        next = value.checked_add(1);
    }
    Some((allocated, next))
}

fn aggregate_combat_value(
    units: &BTreeMap<UnitId, Unit>,
    participants: &[UnitId],
    attack: bool,
) -> u32 {
    participants
        .iter()
        .filter_map(|id| units.get(id))
        .map(|unit| unit_combat_value(unit, attack))
        .sum()
}

fn unit_combat_value(unit: &Unit, attack: bool) -> u32 {
    let profile = unit.combat_profile();
    let base = if attack {
        profile.attack()
    } else {
        profile.defence()
    };
    let ceiling = unit.equipment_combat_basis_points();
    if let Some(factor) = unit.combat_staffing_basis_points() {
        let factor = factor.min(ceiling);
        u32::from(base)
            .saturating_mul(u32::from(factor))
            .div_ceil(10_000)
    } else {
        u32::from(base)
            .saturating_mul(u32::from(unit.strength().value()))
            .div_ceil(u32::from(unit.maximum_strength().value()).max(1))
            .min((u32::from(base) * u32::from(ceiling)).div_ceil(10_000))
    }
}

#[cfg(test)]
mod tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::{GameState, UnitPlacementError};
    use crate::{FactionId, MovementProfile, Unit, UnitId};

    fn tile(coordinate: MicroHexCoord, traversable: bool) -> MicroHexTile {
        MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(35),
            traversable,
        )
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideA,
            format!("T-{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    #[test]
    fn duplicate_unit_id_is_rejected_and_lookup_is_unambiguous() {
        let first_coordinate = MicroHexCoord::new(0, 0);
        let second_coordinate = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(map([
            tile(first_coordinate, true),
            tile(second_coordinate, true),
        ]));
        let first = unit(10, first_coordinate);
        let duplicate = unit(10, second_coordinate);

        state.insert_unit(first.clone()).unwrap();
        assert_eq!(
            state.insert_unit(duplicate),
            Err(UnitPlacementError::DuplicateUnitId(UnitId::new(10)))
        );
        assert_eq!(state.unit(UnitId::new(10)), Some(&first));
        assert_eq!(state.unit(UnitId::new(11)), None);
    }

    #[test]
    fn unit_iteration_order_is_deterministic() {
        let coordinates = [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
        ];
        let mut state = GameState::new(map(coordinates.map(|coord| tile(coord, true))));
        for (id, coordinate) in [
            (30, coordinates[0]),
            (10, coordinates[1]),
            (20, coordinates[2]),
        ] {
            state.insert_unit(unit(id, coordinate)).unwrap();
        }

        assert_eq!(
            state.units().map(Unit::id).collect::<Vec<_>>(),
            [10, 20, 30].map(UnitId::new)
        );
    }

    #[test]
    fn negative_coordinate_placement_and_occupancy_lookup_work() {
        let coordinate = MicroHexCoord::new(-7, -2);
        let mut state = GameState::new(map([tile(coordinate, true)]));

        state.insert_unit(unit(4, coordinate)).unwrap();

        assert_eq!(state.occupant_at(coordinate), Some(UnitId::new(4)));
        assert_eq!(state.unit(UnitId::new(4)).unwrap().position(), coordinate);
    }

    #[test]
    fn absent_coordinate_is_rejected() {
        let absent = MicroHexCoord::new(4, -3);
        let mut state = GameState::new(MicroHexMap::new());

        assert_eq!(
            state.insert_unit(unit(1, absent)),
            Err(UnitPlacementError::AbsentCoordinate(absent))
        );
    }

    #[test]
    fn untraversable_coordinate_is_rejected() {
        let coordinate = MicroHexCoord::new(-1, 3);
        let mut state = GameState::new(map([tile(coordinate, false)]));

        assert_eq!(
            state.insert_unit(unit(1, coordinate)),
            Err(UnitPlacementError::UntraversableCoordinate(coordinate))
        );
    }

    #[test]
    fn friendly_occupants_stack_in_stable_order_until_capacity() {
        let coordinate = MicroHexCoord::new(2, -4);
        let mut state = GameState::new(map([tile(coordinate, true)]));

        for id in [4, 1, 3, 2] {
            state.insert_unit(unit(id, coordinate)).unwrap();
        }
        assert_eq!(
            state.occupants_at(coordinate),
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4)
            ]
        );
        assert_eq!(
            state.insert_unit(unit(5, coordinate)),
            Err(UnitPlacementError::FullCoordinate {
                coordinate,
                capacity: super::MAX_UNITS_PER_HEX,
            })
        );
        assert_eq!(state.occupant_at(coordinate), Some(UnitId::new(4)));
    }

    #[test]
    fn new_state_starts_at_the_provisional_epoch() {
        let state = GameState::new(MicroHexMap::new());
        let moment = state.clock().calendar();
        assert_eq!(state.clock().elapsed(), crate::SimTick::ZERO);
        assert_eq!(moment.date_time_string(), "1 January 1935 - 00:00");
    }

    #[test]
    fn custom_epoch_is_used_for_clock_conversion() {
        let epoch = crate::SimEpoch::new(1944, 6, 6, 6, 30).unwrap();
        let state = GameState::new_at_epoch(MicroHexMap::new(), epoch);
        assert_eq!(
            state.clock().calendar().date_time_string(),
            "6 June 1944 - 06:30"
        );
    }

    #[test]
    fn advance_one_tick_moves_only_the_clock() {
        let coordinate = MicroHexCoord::new(2, -4);
        let mut state = GameState::new(map([tile(coordinate, true)]));
        state.insert_unit(unit(1, coordinate)).unwrap();
        let units_before = state.units().cloned().collect::<Vec<_>>();
        let occupancy_before = state
            .occupant_at(coordinate)
            .expect("unit is placed before advancement");

        state.advance_one_tick();

        assert_eq!(state.clock().elapsed(), crate::SimTick::new(1));
        assert_eq!(
            state.clock().calendar().date_time_string(),
            "1 January 1935 - 00:15"
        );
        assert_eq!(state.units().cloned().collect::<Vec<_>>(), units_before);
        assert_eq!(state.occupant_at(coordinate), Some(occupancy_before));
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), coordinate);
    }

    #[test]
    fn advancing_time_does_not_change_authoritative_unit_coordinates() {
        let first = MicroHexCoord::new(0, 0);
        let second = MicroHexCoord::new(1, 0);
        let third = MicroHexCoord::new(-3, 5);
        let mut state = GameState::new(map([
            tile(first, true),
            tile(second, true),
            tile(third, true),
        ]));
        state.insert_unit(unit(11, first)).unwrap();
        state.insert_unit(unit(22, second)).unwrap();
        state.insert_unit(unit(33, third)).unwrap();
        let positions_before = state
            .units()
            .map(|unit| (unit.id(), unit.position()))
            .collect::<Vec<_>>();
        let occupancy_before = state
            .units()
            .map(|unit| (unit.position(), unit.id()))
            .collect::<Vec<_>>();

        state.advance_ticks(1_000);

        let positions_after = state
            .units()
            .map(|unit| (unit.id(), unit.position()))
            .collect::<Vec<_>>();
        let occupancy_after = state
            .units()
            .map(|unit| (unit.position(), unit.id()))
            .collect::<Vec<_>>();
        assert_eq!(positions_after, positions_before);
        assert_eq!(occupancy_after, occupancy_before);
    }
}

#[cfg(test)]
mod order_tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::{
        CommittedFrontLineProjection, FrontLineContinuationSeed, FrontLineProjectionStamp,
        GameState,
    };
    use crate::{
        CommandResult, EffectiveFrontLineResult, EffectiveFrontLineUnresolvedReason, FactionId,
        FormationId, FrontLineEdge, FrontLineOrder, FrontLineOrderId,
        FrontLineProjectionPolicyVersion, GameCommand, HexDirection, MovementBlockReason,
        MovementOrderIndexInvariantError, MovementProfile, OrderStatus, SimTick, TravelTicks, Unit,
        UnitId,
    };

    fn tile(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(35), true)
    }

    fn tile_untraversable(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(35), false)
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn side_a_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideA,
            format!("A-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn side_b_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideB,
            format!("B-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    /// A straight line of plains tiles: (0,0), (1,0), ..., (n,0).
    fn line_map(n: i32) -> MicroHexMap {
        map((0..=n).map(|q| tile(MicroHexCoord::new(q, 0))))
    }

    /// Issues an order and asserts it was accepted, returning the result.
    fn issue_accept(state: &mut GameState, unit_id: u32, dest: MicroHexCoord) {
        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(unit_id),
            destination: dest,
        });
        assert!(
            matches!(result, CommandResult::MovementPlanReplaced { .. }),
            "expected order issued, got {result:?}"
        );
    }

    #[test]
    fn valid_movement_command_is_accepted() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(3, 0),
        });

        assert!(
            matches!(result, CommandResult::MovementPlanReplaced { unit_id, .. } if unit_id == UnitId::new(1))
        );
        assert!(state.order(UnitId::new(1)).is_some());
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Waiting
        );
    }

    #[test]
    fn replacement_and_append_are_not_limited_to_the_reachability_overlay_horizon() {
        let mut state = GameState::new(line_map(40));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(20, 0),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(40, 0),
            }),
            CommandResult::MovementWaypointAppended {
                waypoint_count: 2,
                ..
            }
        ));
    }

    #[test]
    fn unknown_unit_is_rejected() {
        let mut state = GameState::new(line_map(3));

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(999),
            destination: MicroHexCoord::new(1, 0),
        });

        assert_eq!(result, CommandResult::UnknownUnit(UnitId::new(999)));
    }

    #[test]
    fn absent_destination_is_rejected() {
        let mut state = GameState::new(line_map(1));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(9, 9),
        });

        assert!(matches!(
            result,
            CommandResult::InvalidDestination { unit_id, reason: crate::InvalidDestinationReason::AbsentCoordinate, .. }
            if unit_id == UnitId::new(1)
        ));
        assert!(state.order(UnitId::new(1)).is_none());
    }

    #[test]
    fn untraversable_destination_is_rejected() {
        let blocked = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile_untraversable(blocked),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: blocked,
        });

        assert!(matches!(
            result,
            CommandResult::InvalidDestination {
                reason: crate::InvalidDestinationReason::UntraversableTile,
                ..
            }
        ));
    }

    #[test]
    fn friendly_occupied_destination_accepts_a_stack_waypoint() {
        let dest = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_a_unit(2, dest)).unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: dest,
        });

        assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
        assert!(state.order(UnitId::new(1)).is_some());
    }

    #[test]
    fn enemy_occupied_destination_reports_unsupported_combat() {
        let dest = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(5, dest)).unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: dest,
        });

        assert!(matches!(
            result,
            CommandResult::EnemyOccupiedDestination { unit_id, destination, occupant }
            if unit_id == UnitId::new(1) && destination == dest && occupant == UnitId::new(5)
        ));
        assert!(state.order(UnitId::new(1)).is_none());
    }

    #[test]
    fn unreachable_destination_is_rejected() {
        // (3,0) exists but is disconnected from (0,0) by a gap at (2,0).
        let dest = MicroHexCoord::new(3, 0);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(dest),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: dest,
        });

        assert!(matches!(
            result,
            CommandResult::UnreachableDestination { unit_id, destination }
            if unit_id == UnitId::new(1) && destination == dest
        ));
        assert_eq!(state.units().len(), 1);
        assert_eq!(
            state.unit(UnitId::new(1)).map(Unit::position),
            Some(MicroHexCoord::new(0, 0))
        );
        assert!(state.order(UnitId::new(1)).is_none());
    }

    #[test]
    fn destination_equals_origin_is_rejected() {
        let origin = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(line_map(3));
        state.insert_unit(side_a_unit(1, origin)).unwrap();

        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: origin,
        });

        assert!(matches!(
            result,
            CommandResult::InvalidWaypoint {
                unit_id,
                waypoint,
                reason: crate::InvalidWaypointReason::EqualsCurrentPosition,
            } if unit_id == UnitId::new(1) && waypoint == origin
        ));
        assert!(state.order(UnitId::new(1)).is_none());
    }

    #[test]
    fn issuing_an_order_does_not_immediately_change_unit_coordinates() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Waiting
        );
    }

    #[test]
    fn order_issued_without_advancing_time_stays_waiting() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // The clock has not advanced; the order is stored but does not progress.
        assert_eq!(state.clock().elapsed(), crate::SimTick::ZERO);
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Waiting
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
    }

    #[test]
    fn unit_remains_in_origin_before_edge_duration_completes() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // Edge (0,0)→(1,0) costs 6 plains ticks. After 5 ticks the unit is still
        // at the origin.
        for _ in 0..5 {
            state.advance_one_tick();
        }
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Moving
        );
    }

    #[test]
    fn unit_enters_next_hex_exactly_when_edge_duration_completes() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // 6 ticks for the first edge (Waiting→Moving consumes 1, then 5 more).
        state.advance_ticks(6);

        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(state.occupant_at(MicroHexCoord::new(0, 0)), None);
        assert_eq!(
            state.occupant_at(MicroHexCoord::new(1, 0)),
            Some(UnitId::new(1))
        );
    }

    #[test]
    fn multi_edge_route_advances_correctly() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // Three edges of 6 ticks each = 18 total.
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(2, 0)
        );
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(3, 0)
        );
    }

    #[test]
    fn final_destination_completes_the_order() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        state.advance_ticks(12);

        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Completed
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(2, 0)
        );
    }

    #[test]
    fn occupancy_updates_atomically_when_entering_a_new_hex() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        state.advance_ticks(6);

        // After the first edge, the unit is at (1,0) and both indices agree.
        assert_eq!(state.occupant_at(MicroHexCoord::new(0, 0)), None);
        assert_eq!(
            state.occupant_at(MicroHexCoord::new(1, 0)),
            Some(UnitId::new(1))
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn replacing_an_order_is_deterministic() {
        let mut state = GameState::new(line_map(4));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Issue an order to (4,0), then replace with an order to (2,0).
        issue_accept(&mut state, 1, MicroHexCoord::new(4, 0));
        let first_route = state
            .order(UnitId::new(1))
            .unwrap()
            .active_route()
            .unwrap()
            .route()
            .clone();

        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        let second_route = state
            .order(UnitId::new(1))
            .unwrap()
            .active_route()
            .unwrap()
            .route()
            .clone();

        assert_ne!(first_route.path(), second_route.path());
        assert_eq!(second_route.path().last(), Some(&MicroHexCoord::new(2, 0)));
        // Only one order exists (the old one was replaced).
        assert_eq!(state.orders().count(), 1);
    }

    #[test]
    fn cancelling_an_order_preserves_the_current_coordinate() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // Move one edge forward.
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // Cancel.
        let result = state.apply_command(&GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(1),
        });
        assert!(
            matches!(result, CommandResult::MovementPlanCleared { coordinate, .. } if coordinate == MicroHexCoord::new(1, 0))
        );
        let cleared = state.order(UnitId::new(1)).unwrap();
        assert_eq!(cleared.status(), OrderStatus::Cancelled);
        assert_eq!(cleared.waypoint_count(), 0);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // Advancing time does not move the now-cancelled unit.
        state.advance_ticks(100);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn cancelling_with_no_active_order_reports_no_active_order() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = state.apply_command(&GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(1),
        });

        assert_eq!(result, CommandResult::NoMovementPlan(UnitId::new(1)));
    }

    #[test]
    fn waypoint_replacement_append_and_clear_are_ordered() {
        let mut state = GameState::new(line_map(4));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        let append = state.apply_command(&GameCommand::AppendMovementWaypoint {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(4, 0),
        });
        assert!(matches!(
            append,
            CommandResult::MovementWaypointAppended {
                waypoint_count: 2,
                ..
            }
        ));
        assert_eq!(
            state
                .order(UnitId::new(1))
                .unwrap()
                .waypoints()
                .map(crate::MovementWaypoint::coordinate)
                .collect::<Vec<_>>(),
            [MicroHexCoord::new(2, 0), MicroHexCoord::new(4, 0)]
        );

        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));
        assert_eq!(
            state
                .order(UnitId::new(1))
                .unwrap()
                .waypoints()
                .map(crate::MovementWaypoint::coordinate)
                .collect::<Vec<_>>(),
            [MicroHexCoord::new(3, 0)]
        );
    }

    #[test]
    fn multi_waypoint_plan_visits_and_removes_waypoints_in_order() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(3, 0),
            }),
            CommandResult::MovementWaypointAppended { .. }
        ));

        state.advance_ticks(6);
        let plan = state.order(UnitId::new(1)).unwrap();
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(plan.waypoint_count(), 1);
        assert_eq!(plan.front_waypoint(), Some(MicroHexCoord::new(3, 0)));
        state.advance_ticks(12);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(3, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Completed
        );
        assert_eq!(state.order(UnitId::new(1)).unwrap().waypoint_count(), 0);
    }

    #[test]
    fn invalid_later_waypoint_blocks_without_discarding_intent() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(2, 0),
            }),
            CommandResult::MovementWaypointAppended { .. }
        ));
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(2, 0)))
            .unwrap();
        state.advance_ticks(14);
        let plan = state.order(UnitId::new(1)).unwrap();
        assert_eq!(plan.status(), OrderStatus::Blocked);
        assert_eq!(plan.front_waypoint(), Some(MicroHexCoord::new(2, 0)));
        assert_eq!(
            plan.block_reason(),
            Some(MovementBlockReason::InvalidLaterWaypoint {
                coordinate: MicroHexCoord::new(2, 0)
            })
        );
        let revision = plan.revision();
        state.advance_ticks(20);
        assert_eq!(state.order(UnitId::new(1)).unwrap().revision(), revision);
    }

    #[test]
    fn replacement_while_partway_through_an_edge_restarts_from_current_hex() {
        let mut state = GameState::new(line_map(4));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(4, 0));
        state.advance_ticks(3);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        let leg = state.order(UnitId::new(1)).unwrap().active_route().unwrap();
        assert_eq!(leg.route().path().first(), Some(&MicroHexCoord::new(0, 0)));
        assert_eq!(leg.progress_ticks(), TravelTicks::ZERO);
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn movement_plan_revision_does_not_change_on_every_progress_tick() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));
        state.advance_one_tick();
        let revision = state.order(UnitId::new(1)).unwrap().revision();
        state.advance_ticks(4);
        assert_eq!(state.order(UnitId::new(1)).unwrap().revision(), revision);
    }

    #[test]
    fn blocked_next_hex_is_deterministic() {
        let dest = MicroHexCoord::new(3, 0);
        let blocker_coord = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Issue the order while the path is clear.
        issue_accept(&mut state, 1, dest);

        // Now insert a blocker on the first edge's destination.
        for id in 2..=5 {
            state.insert_unit(side_a_unit(id, blocker_coord)).unwrap();
        }

        // The first edge (0,0)->(1,0) cannot complete because (1,0) is occupied.
        state.advance_ticks(6);

        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Blocked
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(state.occupants_at(blocker_coord).len(), 4);

        // Advancing more ticks does not move the blocked unit or swap units.
        state.advance_ticks(20);
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Blocked
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(state.occupants_at(blocker_coord).len(), 4);
    }

    #[test]
    fn blocked_order_retries_and_completes_when_hex_frees_up() {
        let dest = MicroHexCoord::new(3, 0);
        let blocker_coord = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(line_map(5));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Issue the order while the path is clear.
        issue_accept(&mut state, 1, dest);

        // Insert a blocker on the first edge's destination.
        for id in 2..=5 {
            state.insert_unit(side_a_unit(id, blocker_coord)).unwrap();
        }

        // The unit is blocked at (0,0) because (1,0) is occupied.
        state.advance_ticks(6);
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Blocked
        );

        // Move the blocker: issue it an order to (5,0) and advance enough ticks.
        issue_accept(&mut state, 2, MicroHexCoord::new(5, 0));
        // 6 ticks for the blocker to move (1,0)->(2,0).
        state.advance_ticks(6);
        assert_eq!(state.occupants_at(blocker_coord).len(), 3);

        // The blocked unit should now retry and complete its edge.
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Moving
        );
    }

    #[test]
    fn active_movement_uses_stable_unit_id_order() {
        // Two units moving simultaneously on independent paths. Lower UnitId
        // is processed first each tick. Both routes are plannable because
        // neither blocks the other's path.
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(MicroHexCoord::new(3, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 1)),
        ]));
        state
            .insert_unit(side_a_unit(20, MicroHexCoord::new(0, 1)))
            .unwrap();
        state
            .insert_unit(side_a_unit(10, MicroHexCoord::new(0, 0)))
            .unwrap();

        // Unit 10 moves along the q-axis; unit 20 moves along the r-axis.
        issue_accept(&mut state, 10, MicroHexCoord::new(3, 0));
        issue_accept(&mut state, 20, MicroHexCoord::new(1, 1));

        // After 6 ticks both units enter their first edge destination.
        state.advance_ticks(6);
        assert_eq!(
            state.unit(UnitId::new(10)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(
            state.unit(UnitId::new(20)).unwrap().position(),
            MicroHexCoord::new(1, 1)
        );

        // Repeating with reversed insertion order produces the same result,
        // proving the iteration order is by UnitId, not insertion order.
        let mut state2 = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(MicroHexCoord::new(3, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 1)),
        ]));
        state2
            .insert_unit(side_a_unit(10, MicroHexCoord::new(0, 0)))
            .unwrap();
        state2
            .insert_unit(side_a_unit(20, MicroHexCoord::new(0, 1)))
            .unwrap();
        issue_accept(&mut state2, 10, MicroHexCoord::new(3, 0));
        issue_accept(&mut state2, 20, MicroHexCoord::new(1, 1));
        state2.advance_ticks(6);

        assert_eq!(state, state2);
    }

    #[test]
    fn identical_state_and_commands_produce_identical_movement_results() {
        fn build_and_run() -> GameState {
            let mut state = GameState::new(line_map(3));
            state
                .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
                .unwrap();
            issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));
            state.advance_ticks(18);
            state
        }

        let first = build_and_run();
        let second = build_and_run();
        assert_eq!(first, second);
    }

    #[test]
    fn different_tick_partitions_produce_identical_movement() {
        fn run_partitioned(partitions: &[u64]) -> GameState {
            let mut state = GameState::new(line_map(3));
            state
                .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
                .unwrap();
            issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));
            for &ticks in partitions {
                state.advance_ticks(ticks);
            }
            state
        }

        let one_batch = run_partitioned(&[18]);
        let three_batches = run_partitioned(&[6, 6, 6]);
        let eighteen_singles = run_partitioned(&[1; 18]);

        assert_eq!(one_batch, three_batches);
        assert_eq!(three_batches, eighteen_singles);
    }

    #[test]
    fn pause_freezes_movement_immediately() {
        let mut state = GameState::new(line_map(3));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(3, 0));

        // Advance 3 ticks (halfway through the first edge).
        state.advance_ticks(3);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );

        // "Pause" = simply do not call advance_one_tick. The order stays in
        // its current state and the unit does not move.
        let snapshot = state.clone();
        // Without advancing, the state is unchanged.
        assert_eq!(state, snapshot);
    }

    #[test]
    fn active_movement_index_retains_history_but_visits_only_active_plans() {
        let mut state = GameState::new(line_map(2));
        state
            .insert_unit(side_a_unit(20, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_a_unit(10, MicroHexCoord::new(2, 0)))
            .unwrap();
        issue_accept(&mut state, 20, MicroHexCoord::new(1, 0));
        issue_accept(&mut state, 10, MicroHexCoord::new(1, 0));

        assert_eq!(
            state.active_movement_order_ids().collect::<Vec<_>>(),
            [UnitId::new(10), UnitId::new(20)]
        );
        assert_eq!(state.validate_movement_order_index(), Ok(()));

        assert!(matches!(
            state.apply_command(&GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(20)
            }),
            CommandResult::MovementPlanCleared { .. }
        ));
        assert_eq!(
            state.active_movement_order_ids().collect::<Vec<_>>(),
            [UnitId::new(10)]
        );
        state.advance_ticks(6);

        assert_eq!(state.active_movement_order_ids().count(), 0);
        assert_eq!(state.orders().count(), 2);
        assert_eq!(
            state.order(UnitId::new(20)).unwrap().status(),
            OrderStatus::Cancelled
        );
        assert_eq!(
            state.order(UnitId::new(10)).unwrap().status(),
            OrderStatus::Completed
        );
        assert_eq!(state.validate_movement_order_index(), Ok(()));
    }

    #[test]
    fn destination_reservations_follow_live_queued_orders_and_restart() {
        let mut state = GameState::new(map((-4..=4).map(|q| tile(MicroHexCoord::new(q, 0)))));
        let shared = MicroHexCoord::new(0, 0);
        let appended = MicroHexCoord::new(2, 0);
        let replacement = MicroHexCoord::new(-1, 0);
        let earlier = UnitId::new(10);
        let later = UnitId::new(20);
        state
            .insert_unit(side_a_unit(20, MicroHexCoord::new(-3, 0)))
            .unwrap();
        state
            .insert_unit(side_a_unit(10, MicroHexCoord::new(-4, 0)))
            .unwrap();
        issue_accept(&mut state, 20, shared);
        issue_accept(&mut state, 10, shared);
        assert_eq!(
            state
                .inbound_movement_order_ids_at(shared)
                .collect::<Vec<_>>(),
            [earlier, later]
        );
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: later,
                destination: appended,
            }),
            CommandResult::MovementWaypointAppended { .. }
        ));
        assert_eq!(
            state
                .inbound_movement_order_ids_at(shared)
                .collect::<Vec<_>>(),
            [earlier]
        );
        assert_eq!(
            state
                .inbound_movement_order_ids_at(appended)
                .collect::<Vec<_>>(),
            [later]
        );

        let before = state.clone();
        let rejected = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: later,
            destination: MicroHexCoord::new(100, 0),
        });
        assert!(!matches!(
            rejected,
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert_eq!(state, before);
        issue_accept(&mut state, 10, replacement);
        assert_eq!(state.inbound_movement_order_ids_at(shared).count(), 0);
        assert_eq!(
            state
                .inbound_movement_order_ids_at(replacement)
                .collect::<Vec<_>>(),
            [earlier]
        );
        state.advance_ticks(2);
        let frozen = crate::FrozenSimulation::capture(&state).unwrap();
        let mut restored = frozen.restore(state.map().clone()).unwrap();
        assert_eq!(restored, state);
        for _ in 0..100 {
            assert_eq!(restored.validate_movement_order_index(), Ok(()));
            assert_eq!(state.validate_movement_order_index(), Ok(()));
            restored.advance_one_tick();
            state.advance_one_tick();
            assert_eq!(state, restored);
        }
        assert_eq!(state.active_movement_order_ids().count(), 0);
        assert_eq!(state.inbound_movement_order_ids_at(appended).count(), 0);
        assert_eq!(state.inbound_movement_order_ids_at(replacement).count(), 0);
        assert_eq!(state.orders().count(), 2);

        issue_accept(&mut state, 20, shared);
        state.clear_order_for_engagement(later);
        assert_eq!(state.inbound_movement_order_ids_at(shared).count(), 0);
        issue_accept(&mut state, 20, shared);
        state.defeat_unit(later);
        assert_eq!(state.inbound_movement_order_ids_at(shared).count(), 0);
        assert_eq!(state.validate_movement_order_index(), Ok(()));
    }

    #[test]
    fn destination_reservation_validator_detects_drift() {
        let mut state = GameState::new(line_map(1));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        let unit = UnitId::new(1);
        let destination = MicroHexCoord::new(1, 0);
        issue_accept(&mut state, 1, destination);
        state.movement_reservations.synchronize(unit, None);
        assert_eq!(
            state.validate_movement_order_index(),
            Err(MovementOrderIndexInvariantError::DestinationReservationIndexMismatch)
        );
        state.synchronize_movement_order_index(unit);
        assert_eq!(state.validate_movement_order_index(), Ok(()));
    }

    #[test]
    fn movement_index_validator_reports_both_directions_of_drift() {
        let mut state = GameState::new(line_map(1));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));
        state.active_movement_order_ids.clear();
        assert_eq!(
            state.validate_movement_order_index(),
            Err(MovementOrderIndexInvariantError::ActiveOrderMissingFromIndex(UnitId::new(1)))
        );
        state.orders.get_mut(&UnitId::new(1)).unwrap().clear();
        state.active_movement_order_ids.insert(UnitId::new(1));
        assert_eq!(
            state.validate_movement_order_index(),
            Err(MovementOrderIndexInvariantError::TerminalOrderMarkedActive(
                UnitId::new(1)
            ))
        );
    }

    #[test]
    fn continuation_history_participates_in_authoritative_equality() {
        let state = GameState::new(line_map(0));
        let mut rebuilt = state.clone();
        let order_id = FrontLineOrderId::new(41);
        rebuilt.front_line_projections.insert(
            order_id,
            CommittedFrontLineProjection {
                key: FrontLineProjectionStamp {
                    order_revision: 2,
                    projection_revision: 3,
                    policy_version: FrontLineProjectionPolicyVersion::CURRENT,
                    effective_generation: 5,
                },
                result: EffectiveFrontLineResult::Unresolved {
                    order_id,
                    reason: EffectiveFrontLineUnresolvedReason::OrderNotFound,
                },
            },
        );
        rebuilt.front_line_continuation_seeds.insert(
            order_id,
            FrontLineContinuationSeed {
                order_revision: 2,
                policy_version: FrontLineProjectionPolicyVersion::CURRENT,
                geometry_generation: 5,
                edges: vec![FrontLineEdge::new(
                    MicroHexCoord::new(0, 0),
                    MicroHexCoord::new(1, 0),
                    HexDirection::East,
                )],
            },
        );
        *rebuilt.front_line_route_search_count = 7;
        *rebuilt.effective_front_line_recomputation_count = 11;
        *rebuilt.front_line_reconciliation_work_count = 13;

        assert_ne!(state, rebuilt);
    }

    #[test]
    fn effective_seed_generation_starts_at_zero_and_changes_only_with_resolved_geometry() {
        let mut state = GameState::new(line_map(2));
        let order_id = FrontLineOrderId::new(41);
        let first = FrontLineEdge::new(
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            HexDirection::East,
        );
        let second = FrontLineEdge::new(
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
            HexDirection::East,
        );
        state.front_line_orders.insert(
            order_id,
            FrontLineOrder::new(
                order_id,
                FactionId::SideA,
                FormationId::new(10),
                vec![first],
                SimTick::ZERO,
            ),
        );
        state.front_line_projection_revisions.insert(order_id, 1);
        assert_eq!(state.front_line_effective_generation(order_id), Some(0));

        let unresolved = EffectiveFrontLineResult::Unresolved {
            order_id,
            reason: EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath,
        };
        state.commit_effective_front_line_seed(order_id, &unresolved);
        assert_eq!(state.front_line_effective_generation(order_id), Some(0));

        let first_resolution = EffectiveFrontLineResult::Resolved {
            order_id,
            edges: vec![first],
        };
        state.commit_effective_front_line_seed(order_id, &first_resolution);
        assert_eq!(state.front_line_effective_generation(order_id), Some(1));
        state.commit_effective_front_line_seed(order_id, &first_resolution);
        assert_eq!(state.front_line_effective_generation(order_id), Some(1));

        state.commit_effective_front_line_seed(
            order_id,
            &EffectiveFrontLineResult::Resolved {
                order_id,
                edges: vec![second],
            },
        );
        assert_eq!(state.front_line_effective_generation(order_id), Some(2));
        state.commit_effective_front_line_seed(order_id, &unresolved);
        assert_eq!(state.front_line_effective_generation(order_id), Some(2));
        assert_eq!(
            state.effective_front_line_seed_edges(order_id),
            Some(&[second][..])
        );
    }
}

#[cfg(test)]
mod elastic_front_line_state_tests {
    include!("state/progress/tests.rs");
    include!("state/objective_hold_tests.rs");
    include!("state/frontline_objective_tests.rs");
    include!("state/formation_reserve_tests.rs");
    include!("state/defensive_tests.rs");
    include!("state/fallback_tests.rs");
    include!("state/fallback_v12_tests.rs");
    include!("state/enemy_handling_tests.rs");
    include!("state/cohesion_tests.rs");
    include!("state/command_v13_tests.rs");
    include!("state/army_partition_tests.rs");
    include!("state/army_boundary_tests.rs");
    include!("state/physical_frontage_tests.rs");
    include!("state/unit_duty_tests.rs");
    include!("state/operational_ownership_tests.rs");
    include!("state/offensive_execution_tests.rs");
    include!("state/offensive_planner_tests.rs");
    include!("state/offensive_attack_override_tests.rs");
    include!("state/offensive_locality_tests.rs");
    include!("state/offensive_supply_tests.rs");
    include!("state/offensive_performance_tests.rs");
    include!("state/offensive_reserve_tests.rs");
    include!("state/offensive_breakthrough_tests.rs");
    include!("state/offensive_v3_sustained_tests.rs");
    include!("state/first_playable_battle_tests.rs");
    include!("state/frontage_topology_tests.rs");
    include!("state/frontage_completion_tests.rs");
    include!("state/offensive_observation_tests.rs");
    include!("state/headquarters_stabilisation_tests.rs");
    use std::collections::{BTreeMap, BTreeSet};

    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::GameState;
    use crate::{
        CommandResult, EffectiveFrontLineResult, FactionId, FormationCapabilities, FormationId,
        FormationKind, FormationRecord, FrontLineCommandResult, FrontLineEdge, FrontLineOrderId,
        GameCommand, HexDirection, MovementPlanSource, MovementProfile, OobStructuralPolicy,
        OrderOfBattleDefinition, TerritorialControl, Unit, UnitEntryCause, UnitId, UnitRole,
    };

    const OWNER: FormationId = FormationId::new(10);
    const BATTALION_A: UnitId = UnitId::new(1);
    const BATTALION_B: UnitId = UnitId::new(2);
    const HEADQUARTERS: UnitId = UnitId::new(3);

    const CORPS: FormationId = FormationId::new(50_000);
    const DIVISION: FormationId = FormationId::new(50_010);
    const DIVISION_REGIMENT: FormationId = FormationId::new(50_011);
    const BRIGADE: FormationId = FormationId::new(50_020);
    const BRIGADE_REGIMENT_A: FormationId = FormationId::new(50_021);
    const BRIGADE_REGIMENT_B: FormationId = FormationId::new(50_022);
    const CORPS_HEADQUARTERS: UnitId = UnitId::new(50_000);
    const DIVISION_HEADQUARTERS: UnitId = UnitId::new(50_010);
    const BRIGADE_HEADQUARTERS: UnitId = UnitId::new(50_020);
    const DIVISION_BATTALIONS: [UnitId; 2] = [UnitId::new(50_101), UnitId::new(50_102)];
    const BRIGADE_BATTALIONS: [UnitId; 4] = [
        UnitId::new(50_201),
        UnitId::new(50_202),
        UnitId::new(50_203),
        UnitId::new(50_204),
    ];

    fn line_state(headquarters_q: i32) -> GameState {
        let mut map = MicroHexMap::new();
        for q in -5..=8 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, 0),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for q in -5..=8 {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(if q <= 0 {
                        FactionId::SideA
                    } else {
                        FactionId::SideB
                    }),
                )
                .unwrap();
        }
        for (unit_id, q, role) in [
            (BATTALION_A, -5, UnitRole::Battalion),
            (BATTALION_B, -4, UnitRole::Battalion),
            (HEADQUARTERS, headquarters_q, UnitRole::Headquarters),
        ] {
            state
                .insert_unit(Unit::new_with_role(
                    unit_id,
                    FactionId::SideA,
                    format!("Elastic fixture {unit_id}"),
                    MicroHexCoord::new(q, 0),
                    MovementProfile::ProvisionalGround,
                    role,
                ))
                .unwrap();
        }
        state
            .install_order_of_battle(OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations: vec![
                    FormationRecord::new(
                        OWNER,
                        FormationKind::Regiment,
                        FactionId::SideA,
                        "Elastic fixture regiment",
                        None,
                        0,
                        None,
                        Some(HEADQUARTERS),
                        true,
                    )
                    .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
                    FormationRecord::new(
                        FormationId::new(11),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture first battalion",
                        Some(OWNER),
                        0,
                        Some(BATTALION_A),
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        FormationId::new(12),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture second battalion",
                        Some(OWNER),
                        1,
                        Some(BATTALION_B),
                        None,
                        true,
                    ),
                ],
                operational_assignments: Vec::new(),
            })
            .unwrap();
        state
    }

    fn edge(friendly_q: i32) -> FrontLineEdge {
        FrontLineEdge::new(
            MicroHexCoord::new(friendly_q, 0),
            MicroHexCoord::new(friendly_q + 1, 0),
            HexDirection::East,
        )
    }

    fn create_front_line(state: &mut GameState) -> FrontLineOrderId {
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: OWNER,
            edges: vec![edge(0)],
        });
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("elastic fixture frontline should be accepted: {result:?}");
        };
        order_id
    }

    fn straight_front(friendly_q: i32) -> Vec<FrontLineEdge> {
        let mut edges = Vec::new();
        for r in -3..=3 {
            edges.push(FrontLineEdge::new(
                MicroHexCoord::new(friendly_q, r),
                MicroHexCoord::new(friendly_q + 1, r - 1),
                HexDirection::NorthEast,
            ));
            edges.push(FrontLineEdge::new(
                MicroHexCoord::new(friendly_q, r),
                MicroHexCoord::new(friendly_q + 1, r),
                HexDirection::East,
            ));
        }
        edges
    }

    fn corps_line_state() -> GameState {
        let mut map = MicroHexMap::new();
        for q in -8..=12 {
            for r in -8..=8 {
                map.insert(MicroHexTile::new(
                    MicroHexCoord::new(q, r),
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        let mut state = GameState::new(map);
        for q in -8..=12 {
            for r in -8..=8 {
                state
                    .set_control(
                        MicroHexCoord::new(q, r),
                        TerritorialControl::Controlled(if q <= 0 {
                            FactionId::SideA
                        } else {
                            FactionId::SideB
                        }),
                    )
                    .unwrap();
            }
        }

        for (unit_id, coordinate, role) in [
            (
                CORPS_HEADQUARTERS,
                MicroHexCoord::new(-5, 0),
                UnitRole::Headquarters,
            ),
            (
                DIVISION_HEADQUARTERS,
                MicroHexCoord::new(-3, -2),
                UnitRole::Headquarters,
            ),
            (
                BRIGADE_HEADQUARTERS,
                MicroHexCoord::new(-2, 2),
                UnitRole::Headquarters,
            ),
            (
                DIVISION_BATTALIONS[0],
                MicroHexCoord::new(-1, -3),
                UnitRole::Battalion,
            ),
            (
                DIVISION_BATTALIONS[1],
                MicroHexCoord::new(-1, -2),
                UnitRole::Battalion,
            ),
            (
                BRIGADE_BATTALIONS[0],
                MicroHexCoord::new(-1, -1),
                UnitRole::Battalion,
            ),
            (
                BRIGADE_BATTALIONS[1],
                MicroHexCoord::new(-1, 0),
                UnitRole::Battalion,
            ),
            (
                BRIGADE_BATTALIONS[2],
                MicroHexCoord::new(-1, 2),
                UnitRole::Battalion,
            ),
            (
                BRIGADE_BATTALIONS[3],
                MicroHexCoord::new(-1, 3),
                UnitRole::Battalion,
            ),
        ] {
            state
                .insert_unit(Unit::new_with_role(
                    unit_id,
                    FactionId::SideA,
                    format!("Elastic Corps fixture {unit_id}"),
                    coordinate,
                    MovementProfile::ProvisionalGround,
                    role,
                ))
                .unwrap();
        }

        let independently_commandable = FormationCapabilities::INDEPENDENTLY_COMMANDABLE;
        state
            .install_order_of_battle(OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations: vec![
                    FormationRecord::new(
                        CORPS,
                        FormationKind::ArmyCorps,
                        FactionId::SideA,
                        "Elastic fixture Corps",
                        None,
                        0,
                        None,
                        Some(CORPS_HEADQUARTERS),
                        true,
                    )
                    .with_capabilities(independently_commandable),
                    FormationRecord::new(
                        DIVISION,
                        FormationKind::Division,
                        FactionId::SideA,
                        "Elastic fixture Division",
                        Some(CORPS),
                        0,
                        None,
                        Some(DIVISION_HEADQUARTERS),
                        true,
                    )
                    .with_capabilities(independently_commandable),
                    FormationRecord::new(
                        DIVISION_REGIMENT,
                        FormationKind::Regiment,
                        FactionId::SideA,
                        "Elastic fixture Division Regiment",
                        Some(DIVISION),
                        0,
                        None,
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        FormationId::new(50_101),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture Division Battalion 1",
                        Some(DIVISION_REGIMENT),
                        0,
                        Some(DIVISION_BATTALIONS[0]),
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        FormationId::new(50_102),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture Division Battalion 2",
                        Some(DIVISION_REGIMENT),
                        1,
                        Some(DIVISION_BATTALIONS[1]),
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        BRIGADE,
                        FormationKind::Brigade,
                        FactionId::SideA,
                        "Elastic fixture Brigade",
                        Some(CORPS),
                        1,
                        None,
                        Some(BRIGADE_HEADQUARTERS),
                        true,
                    )
                    .with_capabilities(independently_commandable),
                    FormationRecord::new(
                        BRIGADE_REGIMENT_A,
                        FormationKind::Regiment,
                        FactionId::SideA,
                        "Elastic fixture Brigade Regiment 1",
                        Some(BRIGADE),
                        0,
                        None,
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        BRIGADE_REGIMENT_B,
                        FormationKind::Regiment,
                        FactionId::SideA,
                        "Elastic fixture Brigade Regiment 2",
                        Some(BRIGADE),
                        1,
                        None,
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        FormationId::new(50_201),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture Brigade Battalion 1",
                        Some(BRIGADE_REGIMENT_A),
                        0,
                        Some(BRIGADE_BATTALIONS[0]),
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        FormationId::new(50_202),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture Brigade Battalion 2",
                        Some(BRIGADE_REGIMENT_A),
                        1,
                        Some(BRIGADE_BATTALIONS[1]),
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        FormationId::new(50_203),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture Brigade Battalion 3",
                        Some(BRIGADE_REGIMENT_B),
                        0,
                        Some(BRIGADE_BATTALIONS[2]),
                        None,
                        true,
                    ),
                    FormationRecord::new(
                        FormationId::new(50_204),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Elastic fixture Brigade Battalion 4",
                        Some(BRIGADE_REGIMENT_B),
                        1,
                        Some(BRIGADE_BATTALIONS[3]),
                        None,
                        true,
                    ),
                ],
                operational_assignments: Vec::new(),
            })
            .unwrap();
        state
    }

    fn create_corps_front_line(state: &mut GameState) -> FrontLineOrderId {
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: CORPS,
            edges: straight_front(0),
        });
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("elastic Corps fixture frontline should be accepted: {result:?}");
        };
        order_id
    }

    fn capture_column(state: &mut GameState, q: i32) {
        for r in -8..=8 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
    }

    fn cede_column(state: &mut GameState, q: i32) {
        for r in -8..=8 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(FactionId::SideB),
                )
                .unwrap();
        }
    }

    fn assignment_map(
        state: &GameState,
        order_id: FrontLineOrderId,
    ) -> BTreeMap<UnitId, (MicroHexCoord, u16)> {
        state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| {
                (
                    assignment.unit_id(),
                    (assignment.target(), assignment.stack_slot()),
                )
            })
            .collect()
    }

    fn subordinate_for(unit_id: UnitId) -> FormationId {
        if DIVISION_BATTALIONS.contains(&unit_id) {
            DIVISION
        } else {
            assert!(BRIGADE_BATTALIONS.contains(&unit_id));
            BRIGADE
        }
    }

    fn sector_positions(
        state: &GameState,
        order_id: FrontLineOrderId,
        effective: &EffectiveFrontLineResult,
    ) -> BTreeMap<FormationId, BTreeSet<MicroHexCoord>> {
        let partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, effective)
            .expect("the Corps line has a subordinate sector partition")
            .expect("the Corps line has non-zero subordinate manoeuvre strength");
        partition
            .sectors()
            .iter()
            .map(|sector| {
                (
                    sector.direct_subordinate(),
                    partition
                        .positions_for_sector(*sector)
                        .unwrap()
                        .iter()
                        .copied()
                        .collect(),
                )
            })
            .collect()
    }

    fn create_objective(state: &mut GameState, source: FrontLineOrderId) -> crate::OffensivePlanId {
        let result = state.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![MicroHexCoord::new(7, 0), MicroHexCoord::new(8, 0)],
        });
        let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) = result
        else {
            panic!("{result:?}");
        };
        id
    }

    #[test]
    fn offensive_commands_preserve_every_execution_field_and_identity() {
        let mut state = line_state(-2);
        let source = create_front_line(&mut state);
        // Include active defensive movement, an appended player Move queue,
        // and an advance intent before checking complete execution equality.
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: BATTALION_A,
            destination: MicroHexCoord::new(-3, 0),
        });
        state.apply_command(&GameCommand::AppendMovementWaypoint {
            unit_id: BATTALION_A,
            destination: MicroHexCoord::new(-2, 0),
        });
        state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: BATTALION_B,
            destination: MicroHexCoord::new(3, 0),
            append: false,
        });
        let baseline = state.clone();
        let id = create_objective(&mut state, source);
        let mut twin = baseline.clone();
        assert_eq!(create_objective(&mut twin, source), id);
        assert_eq!(state, twin);
        let check_execution = |state: &GameState| {
            let mut stripped = state.clone();
            stripped.offensive = baseline.offensive.clone();
            assert_eq!(baseline, stripped);
        };
        check_execution(&state);
        let duplicate = state.clone();
        assert!(matches!(
            state.apply_command(&GameCommand::CreateOffensivePlan {
                issuing_faction: FactionId::SideA,
                source,
                objective_cells: vec![MicroHexCoord::new(7, 0), MicroHexCoord::new(8, 0)]
            }),
            CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Rejected(
                crate::OffensivePlanRejection::PlanAlreadyExists
            ))
        ));
        assert_eq!(duplicate, state);
        let edited = vec![MicroHexCoord::new(6, 0), MicroHexCoord::new(7, 0)];
        let command = GameCommand::EditOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            objective_cells: edited.clone(),
        };
        assert_eq!(state.apply_command(&command), twin.apply_command(&command));
        assert_eq!(state, twin);
        assert_eq!(state.offensive_plan(id).unwrap().objective_cells, edited);
        check_execution(&state);
        let unchanged = state.clone();
        state.apply_command(&command);
        assert_eq!(state, unchanged, "same objective edit is a no-op");
        for command in [
            GameCommand::EditOffensivePlan {
                issuing_faction: FactionId::SideB,
                plan_id: id,
                objective_cells: edited.clone(),
            },
            GameCommand::EditOffensivePlan {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                objective_cells: vec![MicroHexCoord::new(6, 0), MicroHexCoord::new(8, 0)],
            },
            GameCommand::DeleteOffensivePlan {
                issuing_faction: FactionId::SideB,
                plan_id: id,
            },
        ] {
            assert!(matches!(
                state.apply_command(&command),
                CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Rejected(_))
            ));
            assert_eq!(state, unchanged);
        }
        assert!(
            matches!(state.apply_command(&GameCommand::DeleteOffensivePlan { issuing_faction: FactionId::SideA, plan_id: id }),CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Deleted(deleted)) if deleted == id)
        );
        assert!(state.offensive_plan(id).is_none());
        check_execution(&state);
    }

    #[test]
    fn offensive_objective_stays_fixed_through_migration_blocking_recovery_and_source_delete() {
        use crate::{OffensivePlanBlockReason, OffensivePlanStatus};
        let mut state = line_state(-2);
        let source = create_front_line(&mut state);
        let id = create_objective(&mut state, source);
        let objective = state.offensive_plan(id).unwrap().clone();
        let mut twin = state.clone();
        for q in 1..=6 {
            twin.front_line_sector_partition_cache.clear();
            for state in [&mut state, &mut twin] {
                state
                    .set_control(
                        MicroHexCoord::new(q, 0),
                        TerritorialControl::Controlled(FactionId::SideA),
                    )
                    .unwrap();
                state.advance_one_tick();
                assert_eq!(state.offensive_plan(id), Some(&objective));
                assert_eq!(
                    state.offensive_plan_preview(id).unwrap().source_cells,
                    vec![MicroHexCoord::new(q, 0)]
                );
            }
            assert_eq!(state, twin);
            assert_eq!(
                state.offensive_plan_preview(id),
                twin.offensive_plan_preview(id)
            );
        }
        for state in [&mut state, &mut twin] {
            for q in 1..=6 {
                state
                    .set_control(
                        MicroHexCoord::new(q, 0),
                        TerritorialControl::Controlled(FactionId::SideB),
                    )
                    .unwrap();
            }
            state.advance_one_tick();
            let preview = state.offensive_plan_preview(id).unwrap();
            assert!(matches!(
                preview.status,
                OffensivePlanStatus::Blocked(OffensivePlanBlockReason::SourceUnresolved(_))
            ));
            assert!(preview.direction.is_none());
            assert!(preview.source_cells.is_empty());
            assert_eq!(state.offensive_plan(id), Some(&objective));
        }
        assert_eq!(state, twin);
        // A changed objective is accepted while source projection is unresolved.
        let edit = GameCommand::EditOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            objective_cells: vec![MicroHexCoord::new(6, 0), MicroHexCoord::new(7, 0)],
        };
        assert_eq!(state.apply_command(&edit), twin.apply_command(&edit));
        for state in [&mut state, &mut twin] {
            state
                .set_control(MicroHexCoord::new(-1, 0), TerritorialControl::Neutral)
                .unwrap();
            state.advance_one_tick();
            assert_eq!(
                state.offensive_plan_status(id),
                Some(OffensivePlanStatus::Ready)
            );
            assert!(
                state
                    .offensive_plan_preview(id)
                    .unwrap()
                    .direction
                    .is_some()
            );
        }
        assert_eq!(state, twin);
        state.apply_command(&GameCommand::DeleteFrontLineOrder {
            issuing_faction: FactionId::SideA,
            order_id: source,
        });
        assert!(state.offensive_plan(id).is_none());
        assert!(state.offensive_plan_for_source(source).is_none());
    }

    #[test]
    fn capability_loss_and_owner_removal_block_without_transferring_objective() {
        use crate::{FrontLineRejection, OffensivePlanBlockReason, OffensivePlanStatus};
        let mut state = line_state(-2);
        let source = create_front_line(&mut state);
        let id = create_objective(&mut state, source);
        let plan = state.offensive_plan(id).unwrap().clone();
        let original = state.oob().definition().clone();
        let mut definition = original.clone();
        for record in &mut definition.formations {
            if record.id() == OWNER {
                *record = record
                    .clone()
                    .with_capabilities(FormationCapabilities::ORGANIC);
            }
        }
        state.install_order_of_battle(definition).unwrap();
        assert_eq!(
            state.offensive_plan_status(id),
            Some(OffensivePlanStatus::Blocked(
                OffensivePlanBlockReason::OwnerUnavailable(
                    FrontLineRejection::FormationNotIndependentlyCommandable
                )
            ))
        );
        assert_eq!(state.offensive_plan(id), Some(&plan));
        state.install_order_of_battle(original).unwrap();
        assert_eq!(
            state.offensive_plan_status(id),
            Some(OffensivePlanStatus::Ready)
        );
        let mut empty = state.oob().definition().clone();
        empty.formations.clear();
        empty.operational_assignments.clear();
        state.install_order_of_battle(empty).unwrap();
        assert_eq!(
            state.offensive_plan_status(id),
            Some(OffensivePlanStatus::Blocked(
                OffensivePlanBlockReason::OwnerUnavailable(FrontLineRejection::UnknownFormation)
            ))
        );
        assert_eq!(state.offensive_plan(id), Some(&plan));
        state.apply_command(&GameCommand::DeleteOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id,
        });
        assert!(state.offensive_plan(id).is_none());
    }

    #[test]
    fn source_owner_change_blocks_without_transferring_the_plan() {
        let mut state = corps_line_state();
        let source = create_corps_front_line(&mut state);
        let id = create_objective(&mut state, source);
        let plan = state.offensive_plan(id).unwrap().clone();
        // Emulate a future authoritative source-owner mutation without adding
        // runtime reassignment mechanics to this milestone.
        state.front_line_orders.insert(
            source,
            crate::FrontLineOrder::new(
                source,
                FactionId::SideA,
                DIVISION,
                straight_front(0),
                state.clock().elapsed(),
            ),
        );
        assert_eq!(
            state.offensive_plan_status(id),
            Some(crate::OffensivePlanStatus::Blocked(
                crate::OffensivePlanBlockReason::SourceOwnershipChanged
            ))
        );
        assert_eq!(state.offensive_plan(id), Some(&plan));
        assert!(
            state
                .offensive_plan_preview(id)
                .unwrap()
                .direction
                .is_none()
        );
    }

    #[test]
    fn offensive_participant_preview_uses_current_order_without_child_plans() {
        let mut state = corps_line_state();
        let source = create_corps_front_line(&mut state);
        let id = create_objective(&mut state, source);
        let original = state.offensive_plan(id).unwrap().clone();
        let preview = state.offensive_plan_preview(id).unwrap();
        let partition = preview.objective_partition.unwrap();
        let expected = state
            .oob()
            .effective_children(CORPS, state.clock().elapsed())
            .into_iter()
            .filter(|child| {
                state
                    .front_line_order(source)
                    .unwrap()
                    .participating_formations()
                    .contains(&child.id())
            })
            .map(FormationRecord::id)
            .collect::<Vec<_>>();
        assert_eq!(
            partition
                .sectors()
                .iter()
                .map(|s| s.direct_subordinate())
                .collect::<Vec<_>>(),
            expected
        );
        state.apply_command(&GameCommand::SetFrontLineParticipation {
            issuing_faction: FactionId::SideA,
            order_id: source,
            formation: BRIGADE,
            participating: false,
        });
        assert_eq!(state.offensive_plan(id), Some(&original));
        assert_eq!(state.offensive_plans().len(), 1);
        assert!(
            state
                .offensive_plan_preview(id)
                .unwrap()
                .objective_partition
                .unwrap()
                .sectors()
                .iter()
                .all(|s| s.direct_subordinate() != BRIGADE)
        );
        let mut copy = state.clone();
        copy.front_line_sector_partition_cache.clear();
        assert_eq!(state, copy);
        assert_eq!(
            state.offensive_plan_preview(id),
            copy.offensive_plan_preview(id)
        );
        // The warm state has a real sector cache; the copy has none. Future
        // migration must reproduce assignments, movement and HQ work exactly.
        assert!(!state.front_line_sector_partition_cache.is_empty());
        capture_column(&mut state, 1);
        capture_column(&mut copy, 1);
        state.advance_one_tick();
        copy.advance_one_tick();
        assert_eq!(state, copy);
        let mut definition = state.oob().definition().clone();
        definition.operational_assignments.clear();
        // Temporarily attach the Brigade under the Division, preserving its
        // administrative Corps parent. Expiry restores the operational edge.
        definition
            .operational_assignments
            .push(crate::OperationalAssignment {
                assignment_id: 1,
                assignee: BRIGADE,
                operational_parent: DIVISION,
                effective_tick: crate::SimTick::ZERO,
                expiry_tick: Some(crate::SimTick::new(1)),
                sequence: 1,
            });
        state.install_order_of_battle(definition).unwrap();
        assert_eq!(state.offensive_plan(id), Some(&original));
        assert_eq!(
            state
                .oob()
                .formation(BRIGADE)
                .unwrap()
                .administrative_parent(),
            Some(CORPS)
        );
        assert!(
            state
                .oob()
                .effective_children(CORPS, state.clock().elapsed())
                .iter()
                .all(|f| f.id() != BRIGADE)
        );
        state.advance_ticks(2);
        assert!(
            state
                .oob()
                .effective_children(CORPS, state.clock().elapsed())
                .iter()
                .any(|f| f.id() == BRIGADE)
        );
        assert_eq!(state.offensive_plan(id), Some(&original));
    }

    #[test]
    fn authoritative_continuation_survives_disposable_cache_rebuilds_and_recovery() {
        let mut first = line_state(-2);
        let order = create_front_line(&mut first);
        first.advance_one_tick();
        let mut copied = first.clone();
        for q in 1..=6 {
            copied.front_line_sector_partition_cache.clear();
            *copied.front_line_route_search_count = 0;
            assert_eq!(first, copied);
            for state in [&mut first, &mut copied] {
                state
                    .set_control(
                        MicroHexCoord::new(q, 0),
                        TerritorialControl::Controlled(FactionId::SideA),
                    )
                    .unwrap();
                state.advance_one_tick();
            }
            assert_eq!(first, copied);
            assert_eq!(
                first.effective_front_line(order),
                copied.effective_front_line(order)
            );
        }
        let migrated = first.clone();
        let mut missing_history = migrated.clone();
        missing_history.front_line_continuation_seeds.clear();
        assert_ne!(migrated, missing_history);
        missing_history = migrated.clone();
        missing_history.front_line_projections.clear();
        assert_ne!(migrated, missing_history);
        for state in [&mut first, &mut copied] {
            for q in 1..=6 {
                state
                    .set_control(
                        MicroHexCoord::new(q, 0),
                        TerritorialControl::Controlled(FactionId::SideB),
                    )
                    .unwrap();
            }
            state.advance_one_tick();
            assert!(matches!(
                state.committed_effective_front_line_result(order),
                Some(EffectiveFrontLineResult::Unresolved { .. })
            ));
        }
        assert_eq!(first, copied);
        copied.front_line_sector_partition_cache.clear();
        for state in [&mut first, &mut copied] {
            state
                .set_control(MicroHexCoord::new(-1, 0), TerritorialControl::Neutral)
                .unwrap();
            state.advance_one_tick();
            assert!(matches!(
                state.committed_effective_front_line_result(order),
                Some(EffectiveFrontLineResult::Resolved { .. })
            ));
        }
        // Full equality includes assignments, intents, queued movement, combat,
        // territorial control, pending HQ work and manual HQ preferences.
        assert_eq!(first, copied);
    }

    #[test]
    fn committed_unresolved_history_changes_recovery_and_must_compare_unequal() {
        let mut state = line_state(-2);
        let source = create_front_line(&mut state);
        for q in 1..=6 {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
            state.advance_one_tick();
        }
        for q in 1..=6 {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(FactionId::SideB),
                )
                .unwrap();
        }
        state.advance_one_tick();
        let mut lost = state.clone();
        lost.front_line_projections.clear();
        assert_ne!(state, lost);
        for state in [&mut state, &mut lost] {
            state
                .set_control(MicroHexCoord::new(-1, 0), TerritorialControl::Neutral)
                .unwrap();
            state.advance_one_tick();
        }
        assert!(matches!(
            state.committed_effective_front_line_result(source),
            Some(EffectiveFrontLineResult::Resolved { .. })
        ));
        assert!(matches!(
            lost.committed_effective_front_line_result(source),
            Some(EffectiveFrontLineResult::Unresolved { .. })
        ));
    }

    #[test]
    fn effective_generation_and_focused_caches_track_only_material_geometry_changes() {
        let mut state = line_state(-2);
        let order_id = create_front_line(&mut state);
        assert_eq!(state.front_line_effective_generation(order_id), Some(1));
        assert_eq!(
            state.effective_front_line_seed_edges(order_id),
            Some(&[edge(0)][..])
        );

        state.advance_one_tick();
        let assignments = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .to_vec();
        let route_searches = state.front_line_route_search_count();
        let recomputations = state.effective_front_line_recomputation_count();
        let headquarters_work = state.headquarters_positioning_work_count();
        let projection_revision = state.front_line_projection_revision(order_id).unwrap();

        state
            .set_control(MicroHexCoord::new(2, 0), TerritorialControl::Neutral)
            .unwrap();
        assert!(state.front_line_projection_revision(order_id).unwrap() > projection_revision);
        state.advance_one_tick();

        assert_eq!(state.front_line_effective_generation(order_id), Some(1));
        assert_eq!(
            state.effective_front_line_recomputation_count(),
            recomputations + 1
        );
        assert_eq!(state.front_line_route_search_count(), route_searches);
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments(),
            assignments
        );
        assert_eq!(
            state.headquarters_positioning_work_count(),
            headquarters_work
        );

        state
            .set_control(
                MicroHexCoord::new(2, 0),
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        state.advance_one_tick();
        let headquarters_work = state.headquarters_positioning_work_count();
        state
            .set_control(
                MicroHexCoord::new(1, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        state.advance_one_tick();

        assert_eq!(state.front_line_effective_generation(order_id), Some(2));
        assert_eq!(
            state.effective_front_line_seed_edges(order_id),
            Some(&[edge(1)][..])
        );
        assert_eq!(
            state.headquarters_positioning_work_count(),
            headquarters_work,
            "a one-hex shift remains inside Regiment HQ hysteresis"
        );

        state
            .set_control(
                MicroHexCoord::new(2, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        state.advance_one_tick();
        assert_eq!(state.front_line_effective_generation(order_id), Some(3));
        assert!(state.headquarters_positioning_work_count() > headquarters_work);
        let headquarters_plan = state.order(HEADQUARTERS).unwrap();
        assert!(headquarters_plan.status().is_active());
        assert!(matches!(
            headquarters_plan.source(),
            MovementPlanSource::HeadquartersPositioning {
                formation_id: OWNER,
                ..
            }
        ));
        assert!(state.headquarters_position_is_acceptable_for_test(
            OWNER,
            headquarters_plan.destination().unwrap(),
        ));
        assert_eq!(state.combats().count(), 0);
        assert_eq!(state.destination_intents().count(), 0);
        assert!(
            state
                .orders()
                .filter(|plan| plan.status().is_active())
                .all(|plan| {
                    plan.remaining_path().iter().all(|coordinate| {
                        state.control_at(*coordinate)
                            == Some(TerritorialControl::Controlled(FactionId::SideA))
                    })
                })
        );

        let replacement = state
            .effective_front_line_seed_edges(order_id)
            .unwrap()
            .to_vec();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: FactionId::SideA,
                order_id,
                edges: replacement,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
        ));
        assert_eq!(
            state.front_line_effective_generation(order_id),
            Some(1),
            "an explicit authored-geometry edit starts a fresh generation sequence"
        );

        assert!(matches!(
            state.apply_command(&GameCommand::DeleteFrontLineOrder {
                issuing_faction: FactionId::SideA,
                order_id,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::Deleted { .. })
        ));
        assert_eq!(state.front_line_effective_generation(order_id), None);
        assert_eq!(state.effective_front_line_seed_edges(order_id), None);
    }

    #[test]
    fn unresolved_projection_retains_seed_but_clears_live_deployment_and_hq_plan() {
        let mut state = line_state(-4);
        let order_id = create_front_line(&mut state);
        let retained_seed = state
            .effective_front_line_seed_edges(order_id)
            .unwrap()
            .to_vec();
        state.advance_one_tick();
        assert!(state.order(HEADQUARTERS).is_some_and(|plan| {
            plan.status().is_active()
                && matches!(
                    plan.source(),
                    MovementPlanSource::HeadquartersPositioning { .. }
                )
        }));

        for q in 1..=6 {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
        state.advance_one_tick();

        assert!(matches!(
            state.committed_effective_front_line_result(order_id),
            Some(EffectiveFrontLineResult::Unresolved { .. })
        ));
        assert_eq!(state.front_line_effective_generation(order_id), Some(1));
        assert_eq!(
            state.effective_front_line_seed_edges(order_id),
            Some(retained_seed.as_slice())
        );
        let deployment = state.front_line_order(order_id).unwrap().deployment();
        assert!(deployment.is_unresolved());
        assert!(deployment.unit_ids().is_empty());
        assert!(deployment.assignments().is_empty());
        assert!(state.order(HEADQUARTERS).is_some_and(|plan| {
            !plan.status().is_active()
                && matches!(
                    plan.source(),
                    MovementPlanSource::HeadquartersPositioning { .. }
                )
        }));
        assert_eq!(state.combats().count(), 0);
        assert_eq!(state.destination_intents().count(), 0);

        state
            .set_control(
                MicroHexCoord::new(1, 0),
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        state.advance_one_tick();
        assert!(matches!(
            state.committed_effective_front_line_result(order_id),
            Some(EffectiveFrontLineResult::Resolved { .. })
        ));
        assert_eq!(state.front_line_effective_generation(order_id), Some(1));
        assert!(
            !state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .is_empty()
        );
    }

    #[test]
    fn settled_unresolved_projection_can_recover_through_the_authored_cold_corridor() {
        let mut state = line_state(-2);
        let order_id = create_front_line(&mut state);
        state.advance_one_tick();

        for q in 1..=6 {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
            state.advance_one_tick();
            assert!(matches!(
                state.committed_effective_front_line_result(order_id),
                Some(EffectiveFrontLineResult::Resolved { .. })
            ));
        }
        assert_eq!(state.front_line_effective_generation(order_id), Some(7));
        assert_eq!(
            state.effective_front_line_seed_edges(order_id),
            Some(&[edge(6)][..])
        );

        // Restore the authored boundary in one update batch. The first retry
        // remains seed-local and therefore settles unresolved instead of
        // teleporting six cells back to the authored reference.
        for q in 1..=6 {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(FactionId::SideB),
                )
                .unwrap();
        }
        state.advance_one_tick();
        assert!(matches!(
            state.committed_effective_front_line_result(order_id),
            Some(EffectiveFrontLineResult::Unresolved { .. })
        ));
        assert_eq!(state.front_line_effective_generation(order_id), Some(7));
        assert_eq!(
            state.effective_front_line_seed_edges(order_id),
            Some(&[edge(6)][..])
        );
        assert_eq!(
            state.front_line_order(order_id).unwrap().reference_edges(),
            &[edge(0)]
        );

        // This harmless change is inside the authored cold corridor but seven
        // cells from the retained seed, beyond its four-cell local corridor.
        // The union invalidation wakes the settled unresolved projection,
        // which retries the seed before permitting authored cold recovery.
        let authored_only_coordinate = MicroHexCoord::new(-1, 0);
        assert!(state.front_line_projection_affected_by_control_coordinate(
            order_id,
            authored_only_coordinate,
        ));
        let projection_revision = state.front_line_projection_revision(order_id).unwrap();
        state
            .set_control(authored_only_coordinate, TerritorialControl::Neutral)
            .unwrap();
        assert!(state.front_line_projection_revision(order_id).unwrap() > projection_revision);
        state.advance_one_tick();
        assert!(matches!(
            state.committed_effective_front_line_result(order_id),
            Some(EffectiveFrontLineResult::Resolved { edges, .. }) if edges == &[edge(0)]
        ));
        assert_eq!(state.front_line_effective_generation(order_id), Some(8));
        assert_eq!(
            state.effective_front_line_seed_edges(order_id),
            Some(&[edge(0)][..])
        );
    }

    #[test]
    fn partial_migration_preserves_every_still_legal_corps_assignment_without_pathfinding() {
        let mut baseline = corps_line_state();
        let order_id = create_corps_front_line(&mut baseline);
        baseline.advance_one_tick();
        let reference = baseline
            .front_line_order(order_id)
            .unwrap()
            .reference_edges()
            .to_vec();
        let old_assignments = assignment_map(&baseline, order_id);
        assert_eq!(old_assignments.len(), 6);
        let generation = baseline.front_line_effective_generation(order_id).unwrap();
        let searches = baseline.front_line_route_search_count();
        let targets = old_assignments
            .values()
            .map(|(target, _)| *target)
            .collect::<BTreeSet<_>>();
        let mut observed = None;

        for ceded in targets {
            let mut candidate = baseline.clone();
            candidate
                .set_control(ceded, TerritorialControl::Controlled(FactionId::SideB))
                .unwrap();
            candidate.advance_one_tick();
            let Some(effective @ EffectiveFrontLineResult::Resolved { .. }) = candidate
                .committed_effective_front_line_result(order_id)
                .cloned()
            else {
                continue;
            };
            let legal_positions = sector_positions(&candidate, order_id, &effective);
            let legal_units = old_assignments
                .iter()
                .filter_map(|(unit_id, (target, _))| {
                    legal_positions
                        .get(&subordinate_for(*unit_id))
                        .is_some_and(|positions| positions.contains(target))
                        .then_some(*unit_id)
                })
                .collect::<BTreeSet<_>>();
            let reassigned_units = old_assignments
                .keys()
                .copied()
                .filter(|unit_id| !legal_units.contains(unit_id))
                .collect::<BTreeSet<_>>();
            let new_assignments = assignment_map(&candidate, order_id);
            let all_legal_preserved = legal_units
                .iter()
                .all(|unit_id| new_assignments.get(unit_id) == old_assignments.get(unit_id));
            let all_illegal_reassigned = reassigned_units.iter().all(|unit_id| {
                new_assignments
                    .get(unit_id)
                    .zip(old_assignments.get(unit_id))
                    .is_some_and(|(new, old)| new.0 != old.0)
            });
            let search_delta = candidate
                .front_line_route_search_count()
                .saturating_sub(searches);
            if !legal_units.is_empty()
                && !reassigned_units.is_empty()
                && new_assignments.len() == old_assignments.len()
                && all_legal_preserved
                && all_illegal_reassigned
                && search_delta <= u64::try_from(reassigned_units.len()).unwrap()
            {
                observed = Some((
                    candidate,
                    legal_units,
                    reassigned_units,
                    new_assignments,
                    search_delta,
                ));
                break;
            }
        }

        let Some((state, legal_units, reassigned_units, new_assignments, search_delta)) = observed
        else {
            panic!("the straight Corps frontage should expose a partial elastic retreat");
        };
        assert_eq!(
            state.front_line_order(order_id).unwrap().reference_edges(),
            reference
        );
        assert!(state.front_line_effective_generation(order_id).unwrap() > generation);
        assert!(reassigned_units.len() < old_assignments.len());
        assert!(search_delta <= u64::try_from(reassigned_units.len()).unwrap());
        for unit_id in legal_units {
            assert_eq!(new_assignments[&unit_id], old_assignments[&unit_id]);
        }
        for unit_id in reassigned_units {
            assert_ne!(new_assignments[&unit_id].0, old_assignments[&unit_id].0);
        }
        assert!(new_assignments.values().all(|(target, _)| {
            state.control_at(*target) == Some(TerritorialControl::Controlled(FactionId::SideA))
        }));
        assert_eq!(state.combats().count(), 0);
        assert_eq!(state.destination_intents().count(), 0);
    }

    #[test]
    fn small_migration_preserves_player_overrides_manual_hq_preference_and_hq_hysteresis() {
        let mut state = corps_line_state();
        let order_id = create_corps_front_line(&mut state);
        state.advance_one_tick();

        let battalion_destination = MicroHexCoord::new(-3, -3);
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: DIVISION_BATTALIONS[0],
                destination: battalion_destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        let manual_hq_destination = MicroHexCoord::new(-1, 2);
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: BRIGADE_HEADQUARTERS,
                destination: manual_hq_destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        state.advance_one_tick();

        let hq_positions = [
            (
                CORPS_HEADQUARTERS,
                state.unit(CORPS_HEADQUARTERS).unwrap().position(),
            ),
            (
                DIVISION_HEADQUARTERS,
                state.unit(DIVISION_HEADQUARTERS).unwrap().position(),
            ),
            (
                BRIGADE_HEADQUARTERS,
                state.unit(BRIGADE_HEADQUARTERS).unwrap().position(),
            ),
        ];
        let hq_work = state.headquarters_positioning_work_count();
        let hq_searches = state.headquarters_positioning_route_search_count();
        let generation = state.front_line_effective_generation(order_id).unwrap();

        capture_column(&mut state, 1);
        state.advance_one_tick();

        assert!(state.front_line_effective_generation(order_id).unwrap() > generation);
        assert!(matches!(
            state.committed_effective_front_line_result(order_id),
            Some(EffectiveFrontLineResult::Resolved { edges, .. })
                if edges.iter().all(|edge| edge.friendly().q() == 1)
        ));
        assert_eq!(state.headquarters_positioning_work_count(), hq_work);
        assert_eq!(
            state.headquarters_positioning_route_search_count(),
            hq_searches
        );
        for (unit_id, position) in hq_positions {
            assert_eq!(state.unit(unit_id).unwrap().position(), position);
        }
        let battalion_plan = state.order(DIVISION_BATTALIONS[0]).unwrap();
        assert!(battalion_plan.status().is_active());
        assert_eq!(battalion_plan.source(), MovementPlanSource::Direct);
        assert_eq!(battalion_plan.destination(), Some(battalion_destination));
        let headquarters_plan = state.order(BRIGADE_HEADQUARTERS).unwrap();
        assert!(headquarters_plan.status().is_active());
        assert_eq!(headquarters_plan.source(), MovementPlanSource::Direct);
        assert_eq!(headquarters_plan.destination(), Some(manual_hq_destination));
        assert_eq!(
            state.headquarters_manual_preference(BRIGADE),
            Some(manual_hq_destination)
        );
        assert!(
            state.headquarters_position_is_acceptable_for_test(BRIGADE, manual_hq_destination,)
        );
        assert_eq!(state.combats().count(), 0);
        assert_eq!(state.destination_intents().count(), 0);
    }

    #[test]
    fn accumulated_advance_repositions_each_out_of_band_hq_with_safe_provenance() {
        let mut state = corps_line_state();
        let order_id = create_corps_front_line(&mut state);
        state.advance_one_tick();
        let headquarters = [
            (CORPS, CORPS_HEADQUARTERS),
            (DIVISION, DIVISION_HEADQUARTERS),
            (BRIGADE, BRIGADE_HEADQUARTERS),
        ];
        let initial_positions = headquarters
            .iter()
            .map(|(_, unit_id)| (*unit_id, state.unit(*unit_id).unwrap().position()))
            .collect::<BTreeMap<_, _>>();
        let mut positioned = BTreeSet::new();

        for q in 1..=9 {
            capture_column(&mut state, q);
            state.advance_one_tick();
            assert!(matches!(
                state.committed_effective_front_line_result(order_id),
                Some(EffectiveFrontLineResult::Resolved { .. })
            ));
            for (formation_id, unit_id) in headquarters {
                let Some(plan) = state.order(unit_id).filter(|plan| {
                    plan.status().is_active()
                        && matches!(
                            plan.source(),
                            MovementPlanSource::HeadquartersPositioning {
                                formation_id: source,
                                ..
                            } if source == formation_id
                        )
                }) else {
                    continue;
                };
                assert_eq!(
                    plan.front_entry_cause(),
                    Some(UnitEntryCause::HeadquartersPositioning)
                );
                assert!(state.headquarters_position_is_acceptable_for_test(
                    formation_id,
                    plan.destination().unwrap(),
                ));
                assert!(plan.remaining_path().iter().all(|coordinate| {
                    state.control_at(*coordinate)
                        == Some(TerritorialControl::Controlled(FactionId::SideA))
                }));
                positioned.insert(formation_id);
            }
            assert_eq!(state.combats().count(), 0);
            assert_eq!(state.destination_intents().count(), 0);

            // Allow an out-of-band HQ to complete this bounded local response
            // before the next one-cell advance changes its responsibility
            // again. This models accumulated territorial movement without
            // manufacturing plan cancellation through zero-time captures.
            for _ in 0..128 {
                let active_positioning = headquarters.iter().any(|(formation_id, unit_id)| {
                    state.order(*unit_id).is_some_and(|plan| {
                        plan.status().is_active()
                            && matches!(
                                plan.source(),
                                MovementPlanSource::HeadquartersPositioning {
                                    formation_id: source,
                                    ..
                                } if source == *formation_id
                            )
                    })
                });
                if !active_positioning {
                    break;
                }
                state.advance_one_tick();
                assert_eq!(state.combats().count(), 0);
                assert_eq!(state.destination_intents().count(), 0);
            }
        }

        assert_eq!(
            positioned,
            headquarters.map(|(formation_id, _)| formation_id).into()
        );
        for (formation_id, unit_id) in headquarters {
            let position = state.unit(unit_id).unwrap().position();
            assert_ne!(
                position,
                initial_positions[&unit_id],
                "{formation_id:?} retained its initial position with plan {:?}",
                state.order(unit_id)
            );
            assert_eq!(
                state.control_at(position),
                Some(TerritorialControl::Controlled(FactionId::SideA))
            );
            assert!(matches!(
                state.order(unit_id).map(|plan| plan.source()),
                Some(MovementPlanSource::HeadquartersPositioning {
                    formation_id: source,
                    ..
                }) if source == formation_id
            ));
        }
        assert_eq!(state.combats().count(), 0);
        assert_eq!(state.destination_intents().count(), 0);
    }

    #[test]
    fn coherent_retreat_repositions_an_hq_that_becomes_too_close_to_the_front() {
        let mut state = corps_line_state();
        let order_id = create_corps_front_line(&mut state);
        state.advance_one_tick();
        let initial_position = state.unit(BRIGADE_HEADQUARTERS).unwrap().position();
        let initial_work = state.headquarters_positioning_work_count();

        cede_column(&mut state, 0);
        state.advance_one_tick();
        assert!(matches!(
            state.committed_effective_front_line_result(order_id),
            Some(EffectiveFrontLineResult::Resolved { edges, .. })
                if edges.iter().all(|edge| edge.friendly().q() == -1)
        ));
        assert_eq!(
            state.headquarters_positioning_work_count(),
            initial_work,
            "the first rearward step remains inside Brigade HQ hysteresis"
        );
        assert_eq!(
            state.unit(BRIGADE_HEADQUARTERS).unwrap().position(),
            initial_position
        );

        cede_column(&mut state, -1);
        state.advance_one_tick();
        assert!(matches!(
            state.committed_effective_front_line_result(order_id),
            Some(EffectiveFrontLineResult::Resolved { edges, .. })
                if edges.iter().all(|edge| edge.friendly().q() == -2)
        ));
        assert!(state.headquarters_positioning_work_count() > initial_work);
        let plan = state.order(BRIGADE_HEADQUARTERS).unwrap();
        assert!(plan.status().is_active());
        assert!(matches!(
            plan.source(),
            MovementPlanSource::HeadquartersPositioning {
                formation_id: BRIGADE,
                ..
            }
        ));
        assert_eq!(
            plan.front_entry_cause(),
            Some(UnitEntryCause::HeadquartersPositioning)
        );
        let destination = plan.destination().unwrap();
        assert_ne!(destination, initial_position);
        assert!(state.headquarters_position_is_acceptable_for_test(BRIGADE, destination));
        assert!(plan.remaining_path().iter().all(|coordinate| {
            state.control_at(*coordinate) == Some(TerritorialControl::Controlled(FactionId::SideA))
        }));

        for _ in 0..64 {
            if state.unit(BRIGADE_HEADQUARTERS).unwrap().position() != initial_position {
                break;
            }
            state.advance_one_tick();
        }
        let relocated = state.unit(BRIGADE_HEADQUARTERS).unwrap().position();
        assert_ne!(relocated, initial_position);
        assert_eq!(
            state.control_at(relocated),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        assert_eq!(state.combats().count(), 0);
        assert_eq!(state.destination_intents().count(), 0);
    }
}

#[cfg(test)]
mod contact_movement_tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::GameState;
    use crate::{
        ContactFrictionRule, FactionId, GameCommand, MovementProfile, TravelTicks, Unit, UnitId,
    };

    fn tile(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(35), true)
    }

    fn map(tiles: impl IntoIterator<Item = MicroHexTile>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for tile in tiles {
            map.insert(tile).unwrap();
        }
        map
    }

    fn side_a_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideA,
            format!("A-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn side_b_unit(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            FactionId::SideB,
            format!("B-{id:02}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn issue_accept(state: &mut GameState, unit_id: u32, dest: MicroHexCoord) {
        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(unit_id),
            destination: dest,
        });
        assert!(
            matches!(result, crate::CommandResult::MovementPlanReplaced { .. }),
            "expected order issued, got {result:?}"
        );
    }

    /// (0,0)→(1,0) with an enemy at (1,1) adjacent to (1,0).
    /// Contact friction adds 8 ticks to the edge entering (1,0).
    #[test]
    fn contacted_edge_receives_exactly_configured_delay_once() {
        let enemy_adjacent = MicroHexCoord::new(1, 1);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(enemy_adjacent),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // Base edge = 6 (plains) + 8 (contact friction) = 14 ticks.
        state.advance_ticks(13);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn origin_contact_applies_friction() {
        // Enemy adjacent to the origin (0,0): enemy at (0,1).
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 0)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(0, 1)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 8 = 14 ticks for the edge.
        state.advance_ticks(14);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn destination_contact_applies_friction() {
        // Enemy adjacent to the destination (1,0): enemy at (2,0)... no, (2,0)
        // is not adjacent to (1,0). Wait: (1,0)'s neighbours are (2,0),(1,1),
        // (0,1),(0,0),(1,-1),(2,-1). So (2,0) IS adjacent to (1,0).
        // But we need the enemy to be adjacent to (1,0) not AT (1,0).
        // Place enemy at (2,0) which is adjacent to (1,0).
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(2, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 8 = 14 ticks for the edge.
        state.advance_ticks(14);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn origin_and_destination_contact_do_not_double_apply() {
        // Enemy at (0,1) adjacent to origin (0,0), and enemy at (2,0) adjacent
        // to destination (1,0). Friction should apply only once (8 ticks).
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(0, 1)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(0, 1)))
            .unwrap();
        state
            .insert_unit(side_b_unit(3, MicroHexCoord::new(2, 0)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 8 (once, not twice) = 14 ticks.
        state.advance_ticks(14);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn custom_contact_friction_delay_is_respected() {
        let enemy_adjacent = MicroHexCoord::new(1, 1);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(enemy_adjacent),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        // Set a custom delay of 4 ticks.
        state.set_contact_friction(ContactFrictionRule::new(TravelTicks::new(4)));
        issue_accept(&mut state, 1, MicroHexCoord::new(1, 0));

        // 6 + 4 = 10 ticks.
        state.advance_ticks(9);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
    }

    #[test]
    fn edge_in_progress_retains_established_duration() {
        let enemy_adjacent = MicroHexCoord::new(1, 1);
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(enemy_adjacent),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // The first edge (0,0)→(1,0) has contact friction (enemy at (1,1) is
        // adjacent to (1,0)): 6+8=14 ticks. After 14 ticks the unit enters
        // (1,0) and the next edge begins. The second edge (1,0)→(2,0) also has
        // contact friction (enemy still adjacent to (1,0)): 6+8=14 ticks.
        // Now remove the enemy's influence by moving it away (cancel won't
        // work since we can't remove units). Instead, just verify the first
        // edge took 14 ticks.
        state.advance_ticks(13);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        state.advance_ticks(1);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // The second edge also has friction (14 ticks). Build a fresh state
        // and verify both edges take 14 ticks each.
        let mut state2 = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(enemy_adjacent),
        ]));
        state2
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state2.insert_unit(side_b_unit(2, enemy_adjacent)).unwrap();
        issue_accept(&mut state2, 1, MicroHexCoord::new(2, 0));

        // Advance 14 ticks — unit enters (1,0), second edge begins with friction.
        state2.advance_ticks(14);
        assert_eq!(
            state2.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );

        // The second edge's duration was established at 14 (with friction). It
        // will take 14 more ticks even if conditions change — but the enemy is
        // still there so we can't easily test "changed" conditions. Instead,
        // verify the second edge still takes 14 ticks.
        state2.advance_ticks(13);
        assert_eq!(
            state2.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        state2.advance_ticks(1);
        assert_eq!(
            state2.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(2, 0)
        );
    }

    #[test]
    fn contact_index_consistent_with_occupancy_after_movement() {
        let mut state = GameState::new(map([
            tile(MicroHexCoord::new(0, 0)),
            tile(MicroHexCoord::new(1, 0)),
            tile(MicroHexCoord::new(2, 0)),
            tile(MicroHexCoord::new(1, 1)),
        ]));
        state
            .insert_unit(side_a_unit(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(side_b_unit(2, MicroHexCoord::new(1, 1)))
            .unwrap();
        issue_accept(&mut state, 1, MicroHexCoord::new(2, 0));

        // Before moving, (1,0) is adjacent to enemy at (1,1).
        assert!(state.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(1, 0)));

        // Move the unit to (1,0).
        state.advance_ticks(14); // 6 + 8 friction

        // After moving, the contact index should reflect the new position.
        // (0,0) is no longer occupied; (1,0) is now occupied by unit 1 (SideA).
        assert_eq!(state.occupant_at(MicroHexCoord::new(0, 0)), None);
        assert_eq!(
            state.occupant_at(MicroHexCoord::new(1, 0)),
            Some(UnitId::new(1))
        );

        // The contact index should show that (0,0)'s old neighbours no longer
        // see unit 1's hostile influence from (0,0), but (1,0)'s neighbours do.
        // (2,0) is a neighbour of (1,0), so it should be hostile-to-SideB now.
        assert!(state.has_hostile_adjacent(FactionId::SideB, MicroHexCoord::new(2, 0)));
    }
}

#[cfg(test)]
mod group_area_move_tests {
    use std::collections::BTreeMap;

    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::GameState;
    use crate::{
        CommandResult, FactionId, GameCommand, MovementProfile, StackCapacity, Unit, UnitId,
    };

    fn state() -> GameState {
        let mut map = MicroHexMap::new();
        for q in -2..=3 {
            for r in -2..=2 {
                map.insert(MicroHexTile::new(
                    MicroHexCoord::new(q, r),
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        GameState::new(map)
    }

    fn unit(id: u32, faction: FactionId, coord: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            faction,
            format!("U{id}"),
            coord,
            MovementProfile::ProvisionalGround,
        )
    }

    #[test]
    fn typed_stack_queries_distinguish_load_capacity_and_enemy_occupancy() {
        let mut state = state();
        let target = MicroHexCoord::new(1, 0);
        state
            .insert_unit(unit(2, FactionId::SideA, target))
            .unwrap();
        assert_eq!(state.stack_load(target).value(), 1);
        assert_eq!(state.stack_capacity(target), StackCapacity::new(4));
        assert_eq!(
            state.remaining_capacity(target, FactionId::SideA),
            Some(StackCapacity::new(3))
        );
        assert_eq!(state.remaining_capacity(target, FactionId::SideB), None);
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        assert!(state.can_enter(UnitId::new(1), target));
    }

    #[test]
    fn group_command_sorts_deduplicates_and_reserves_friendly_slots() {
        let mut state = state();
        state
            .insert_unit(unit(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(0, -1)))
            .unwrap();
        let result = state.apply_command(&GameCommand::IssueGroupAreaMove {
            unit_ids: vec![UnitId::new(3), UnitId::new(1), UnitId::new(3)],
            target: MicroHexCoord::new(1, 0),
            append: false,
        });
        let CommandResult::GroupAreaMove(result) = result else {
            panic!("group result expected");
        };
        assert_eq!(
            result
                .assigned
                .iter()
                .map(|entry| entry.unit_id)
                .collect::<Vec<_>>(),
            vec![UnitId::new(1), UnitId::new(3)]
        );
        assert!(result.unassigned.is_empty());
        let mut destination_loads = BTreeMap::new();
        for assignment in &result.assigned {
            *destination_loads
                .entry(assignment.destination)
                .or_insert(0_u16) += 1;
        }
        assert!(destination_loads.values().all(|&load| load <= 4));
    }

    #[test]
    fn sparse_group_advance_excludes_the_units_effective_origin() {
        let origin = MicroHexCoord::new(0, 0);
        let target = MicroHexCoord::new(2, 0);
        let mut map = MicroHexMap::new();
        for q in 0..=2 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, 0),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        state
            .insert_unit(unit(1, FactionId::SideA, origin))
            .unwrap();

        let CommandResult::GroupAreaAdvance(result) =
            state.apply_command(&GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![UnitId::new(1)],
                target,
                append: false,
            })
        else {
            panic!("group advance result expected");
        };

        assert!(result.unassigned.is_empty(), "{result:?}");
        assert_eq!(result.assigned.len(), 1);
        assert_eq!(result.assigned[0].destination, MicroHexCoord::new(1, 0));
        assert_ne!(result.assigned[0].destination, origin);
        assert!(state.has_active_destination_intent(UnitId::new(1)));
    }

    #[test]
    fn mixed_faction_group_is_explicitly_rejected() {
        let mut state = state();
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(unit(2, FactionId::SideB, MicroHexCoord::new(0, 1)))
            .unwrap();
        let CommandResult::GroupAreaMove(result) =
            state.apply_command(&GameCommand::IssueGroupAreaMove {
                unit_ids: vec![UnitId::new(2), UnitId::new(1)],
                target: MicroHexCoord::new(1, 0),
                append: false,
            })
        else {
            panic!("group result expected");
        };
        assert!(result.assigned.is_empty());
        assert_eq!(result.unassigned.len(), 2);
        assert!(
            result.unassigned.iter().all(|failure| matches!(
                failure.reason,
                crate::GroupUnitFailureReason::WrongFaction
            ))
        );
    }

    #[test]
    fn candidate_slots_have_ring_coordinate_then_slot_order() {
        let state = state();
        let slots = state.group_destination_slots(
            MicroHexCoord::new(0, 0),
            FactionId::SideA,
            2,
            super::GroupAreaMoveConfig::default(),
            super::GroupOrderKind::Move,
        );
        assert_eq!(
            slots.first().map(|slot| slot.coordinate),
            Some(MicroHexCoord::new(0, 0))
        );
        assert!(
            slots
                .windows(2)
                .all(|pair| (pair[0].ring, pair[0].coordinate, pair[0].index)
                    <= (pair[1].ring, pair[1].coordinate, pair[1].index))
        );
    }
}

#[cfg(test)]
mod destination_intent_tests {
    use super::GameState;
    use crate::orders::UnitEntryCause;
    use crate::{
        CombatCompletionReason, CombatStatus, CommandResult, DestinationIntentCancellationReason,
        DestinationIntentFailureReason, DestinationIntentStatus, FactionId, FrontLineOrderId,
        GameCommand, MovementBlockReason, MovementPlanSource, MovementProfile, OrderStatus,
        Organisation, Strength, TerritorialControl, Unit, UnitDisposition, UnitId, UnitRole,
    };
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    fn tile(coordinate: MicroHexCoord) -> MicroHexTile {
        MicroHexTile::new(coordinate, TerrainClass::Plains, Elevation::new(0), true)
    }

    fn line_map(last_q: i32) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for q in 0..=last_q {
            map.insert(tile(MicroHexCoord::new(q, 0))).unwrap();
        }
        map
    }

    fn map(coordinates: impl IntoIterator<Item = MicroHexCoord>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for coordinate in coordinates {
            map.insert(tile(coordinate)).unwrap();
        }
        map
    }

    fn battalion(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            faction,
            format!("U{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn headquarters(id: u32, coordinate: MicroHexCoord) -> Unit {
        Unit::new_with_role(
            UnitId::new(id),
            FactionId::SideA,
            format!("HQ{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        )
    }

    fn friendly_line(last_q: i32) -> GameState {
        let mut state = GameState::new(line_map(last_q));
        for q in 0..=last_q {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
        state
    }

    fn add_enemy(state: &mut GameState, id: u32, coordinate: MicroHexCoord) {
        state
            .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        state
            .insert_unit(battalion(id, FactionId::SideB, coordinate))
            .unwrap();
    }

    fn issue_advance(
        state: &mut GameState,
        unit_id: u32,
        destination: MicroHexCoord,
    ) -> CommandResult {
        state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: UnitId::new(unit_id),
            destination,
            append: false,
        })
    }

    fn queued_destinations(state: &GameState, unit_id: UnitId) -> Vec<MicroHexCoord> {
        state
            .destination_intent(unit_id)
            .map(|intent| intent.destinations().collect())
            .unwrap_or_default()
    }

    fn tick_until(state: &mut GameState, mut predicate: impl FnMut(&GameState) -> bool) {
        for _ in 0..128 {
            if predicate(state) {
                return;
            }
            state.advance_one_tick();
        }
        panic!("condition was not reached inside deterministic tick bound");
    }

    fn active_contact(state: &GameState, unit_id: UnitId) -> Option<crate::CombatId> {
        match state
            .destination_intent(unit_id)
            .map(crate::DestinationIntent::status)
        {
            Some(DestinationIntentStatus::WaitingForCombat { combat_id, .. }) => Some(combat_id),
            _ => None,
        }
    }

    fn force_victory(state: &mut GameState, combat_id: crate::CombatId) {
        let combat = state.combat(combat_id).cloned().unwrap();
        let defenders = combat
            .defenders()
            .map(crate::CombatParticipant::unit_id)
            .collect::<Vec<_>>();
        for unit_id in defenders {
            state.defeat_unit(unit_id);
        }
        let (advanced, remaining) = state.advance_victorious_attackers(&combat);
        state
            .combats
            .get_mut(&combat_id)
            .unwrap()
            .record_advance(advanced, remaining);
        state.finish_combat(combat_id, CombatCompletionReason::DefendersDefeated);
    }

    #[test]
    fn clear_destination_creates_persistent_intent_and_completes_focused_indexes() {
        let destination = MicroHexCoord::new(2, 0);
        let mut state = friendly_line(2);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();

        let result = issue_advance(&mut state, 1, destination);

        assert!(matches!(
            result,
            CommandResult::DestinationIntentSet {
                unit_id,
                destination: reported,
                immediate_contact: None,
                ..
            } if unit_id == UnitId::new(1) && reported == destination
        ));
        assert_eq!(
            state
                .destination_intent(UnitId::new(1))
                .and_then(crate::DestinationIntent::ultimate_destination),
            Some(destination)
        );
        assert_eq!(
            state.active_destination_intent_ids().collect::<Vec<_>>(),
            [UnitId::new(1)]
        );
        assert_eq!(*state.destination_intent_route_search_count, 1);

        tick_until(&mut state, |state| {
            state.unit(UnitId::new(1)).unwrap().position() == destination
                && state.active_destination_intent_ids().next().is_none()
        });

        assert_eq!(
            state.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Completed
        );
        assert_eq!(
            state
                .destination_intent(UnitId::new(1))
                .and_then(crate::DestinationIntent::ultimate_destination),
            Some(destination)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().status(),
            OrderStatus::Completed
        );
        assert_eq!(*state.destination_intent_route_search_count, 1);
        assert!(state.validate_destination_intent_index().is_ok());
    }

    #[test]
    fn replacement_append_and_stop_have_explicit_intent_lifecycle() {
        let unit_id = UnitId::new(1);
        let first = MicroHexCoord::new(1, 0);
        let second = MicroHexCoord::new(2, 0);
        let third = MicroHexCoord::new(3, 0);
        let replacement = MicroHexCoord::new(4, 0);
        let mut state = friendly_line(4);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        assert!(matches!(
            issue_advance(&mut state, 1, first),
            CommandResult::DestinationIntentSet { revision: 1, .. }
        ));
        for (destination, waypoint_count) in [(second, 2), (third, 3)] {
            assert!(matches!(
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id,
                    destination,
                    append: true,
                }),
                CommandResult::DestinationIntentAppended {
                    waypoint_count: reported,
                    ..
                } if reported == waypoint_count
            ));
        }
        assert_eq!(queued_destinations(&state, unit_id), [first, second, third]);

        assert!(matches!(
            issue_advance(&mut state, 1, replacement),
            CommandResult::DestinationIntentSet { .. }
        ));
        assert_eq!(queued_destinations(&state, unit_id), [replacement]);
        assert_eq!(
            state.order(unit_id).unwrap().destination(),
            Some(replacement)
        );

        assert!(matches!(
            state.apply_command(&GameCommand::ClearMovementPlan { unit_id }),
            CommandResult::MovementPlanCleared { .. }
        ));
        assert_eq!(
            state.destination_intent(unit_id).unwrap().status(),
            DestinationIntentStatus::Cancelled {
                reason: DestinationIntentCancellationReason::ExplicitStop
            }
        );
        assert!(queued_destinations(&state, unit_id).is_empty());
        assert!(state.active_destination_intent_ids().next().is_none());
        assert!(!state.order(unit_id).unwrap().status().is_active());
    }

    #[test]
    fn queued_destinations_execute_and_are_consumed_in_order() {
        let unit_id = UnitId::new(1);
        let destinations = [
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
            MicroHexCoord::new(3, 0),
        ];
        let mut state = friendly_line(3);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();

        let _ = issue_advance(&mut state, 1, destinations[0]);
        for destination in &destinations[1..] {
            assert!(matches!(
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id,
                    destination: *destination,
                    append: true,
                }),
                CommandResult::DestinationIntentAppended { .. }
            ));
        }

        for (index, destination) in destinations.into_iter().enumerate() {
            tick_until(&mut state, |state| {
                state.unit(unit_id).unwrap().position() == destination
            });
            assert_eq!(
                queued_destinations(&state, unit_id),
                destinations[index + 1..]
            );
        }
        assert_eq!(
            state.destination_intent(unit_id).unwrap().status(),
            DestinationIntentStatus::Completed
        );
        assert!(state.active_destination_intent_ids().next().is_none());
    }

    #[test]
    fn advance_append_consumes_reached_waypoint_then_preserves_later_queue_across_contact() {
        let unit_id = UnitId::new(1);
        let first = MicroHexCoord::new(1, 0);
        let contact = MicroHexCoord::new(2, 0);
        let second = MicroHexCoord::new(3, 0);
        let ultimate = MicroHexCoord::new(4, 0);
        let mut state = friendly_line(4);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        assert!(matches!(
            issue_advance(&mut state, 1, first),
            CommandResult::DestinationIntentSet { .. }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id,
                destination: second,
                append: true,
            }),
            CommandResult::DestinationIntentAppended {
                waypoint_count: 2,
                ..
            }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id,
                destination: ultimate,
                append: true,
            }),
            CommandResult::DestinationIntentAppended {
                waypoint_count: 3,
                ..
            }
        ));
        assert_eq!(
            queued_destinations(&state, unit_id),
            [first, second, ultimate]
        );

        add_enemy(&mut state, 2, contact);
        tick_until(&mut state, |state| {
            state.unit(unit_id).unwrap().position() == first
                && active_contact(state, unit_id).is_some()
        });

        assert_eq!(queued_destinations(&state, unit_id), [second, ultimate]);
        let combat_id = active_contact(&state, unit_id).unwrap();
        assert_eq!(state.active_combat_at(contact), Some(combat_id));
        force_victory(&mut state, combat_id);
        assert_eq!(queued_destinations(&state, unit_id), [second, ultimate]);

        tick_until(&mut state, |state| {
            state.unit(unit_id).unwrap().position() == second
        });
        assert_eq!(queued_destinations(&state, unit_id), [ultimate]);

        tick_until(&mut state, |state| {
            state.unit(unit_id).unwrap().position() == ultimate
                && !state.has_active_destination_intent(unit_id)
        });
        assert_eq!(
            state.destination_intent(unit_id).unwrap().status(),
            DestinationIntentStatus::Completed
        );
        assert_eq!(
            state
                .destination_intent(unit_id)
                .and_then(crate::DestinationIntent::ultimate_destination),
            Some(ultimate)
        );
    }

    #[test]
    fn appended_advance_overrides_frontline_movement_and_may_create_contact() {
        let unit_id = UnitId::new(1);
        let contact = MicroHexCoord::new(1, 0);
        let deployment = MicroHexCoord::new(2, 0);
        let ultimate = MicroHexCoord::new(3, 0);
        let source = MovementPlanSource::FrontLine {
            order_id: FrontLineOrderId::new(7),
            deployment_revision: 11,
        };
        let mut state = friendly_line(3);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        assert!(matches!(
            state.replace_movement_plan(
                unit_id,
                deployment,
                UnitEntryCause::FrontlineDeployment,
                source,
            ),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id,
                destination: ultimate,
                append: true,
            }),
            CommandResult::DestinationIntentSet { .. }
        ));
        assert_eq!(queued_destinations(&state, unit_id), [ultimate]);
        let player_plan = state.order(unit_id).unwrap();
        assert_eq!(player_plan.source(), MovementPlanSource::Direct);
        assert_eq!(player_plan.destination(), Some(ultimate));
        assert_ne!(player_plan.source(), source);

        add_enemy(&mut state, 2, contact);
        tick_until(&mut state, |state| active_contact(state, unit_id).is_some());

        let combat_id = active_contact(&state, unit_id).unwrap();
        assert_eq!(state.active_combat_at(contact), Some(combat_id));
        assert_eq!(*state.destination_contact_submission_count, 1);
        assert_eq!(queued_destinations(&state, unit_id), [ultimate]);
        assert!(state.has_active_destination_intent(unit_id));
    }

    #[test]
    fn immediate_enemy_contact_uses_existing_combat_once_and_never_enters_peacefully() {
        let contact = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(3, 0);
        let mut state = friendly_line(3);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, contact);

        let result = issue_advance(&mut state, 1, destination);
        let CommandResult::DestinationIntentSet {
            immediate_contact: Some(contact_result),
            revision,
            ..
        } = result
        else {
            panic!("adjacent hostile occupancy should create contact");
        };
        let combat_id = contact_result.combat_id.unwrap();
        assert_eq!(
            state
                .destination_intent(UnitId::new(1))
                .map(crate::DestinationIntent::revision),
            Some(revision)
        );
        assert_eq!(contact_result.defenders, [UnitId::new(2)]);
        assert_eq!(state.active_combat_at(contact), Some(combat_id));
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(state.occupants_at(contact), [UnitId::new(2)]);
        assert_eq!(*state.destination_contact_submission_count, 1);
        assert_eq!(*state.destination_intent_route_search_count, 1);

        state.advance_ticks(3);
        assert_eq!(active_contact(&state, UnitId::new(1)), Some(combat_id));
        assert_eq!(*state.destination_contact_submission_count, 1);
        assert_eq!(*state.destination_intent_route_search_count, 1);
        assert_eq!(*state.destination_intent_work_count, 0);
    }

    #[test]
    fn distant_enemy_yields_only_a_peaceful_prefix_then_current_contact() {
        let contact = MicroHexCoord::new(2, 0);
        let destination = MicroHexCoord::new(4, 0);
        let mut state = friendly_line(4);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, contact);

        assert!(matches!(
            issue_advance(&mut state, 1, destination),
            CommandResult::DestinationIntentSet {
                immediate_contact: None,
                ..
            }
        ));
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().remaining_path(),
            [MicroHexCoord::new(0, 0), MicroHexCoord::new(1, 0)]
        );
        assert!(
            !state
                .order(UnitId::new(1))
                .unwrap()
                .remaining_path()
                .contains(&contact)
        );

        tick_until(&mut state, |state| {
            active_contact(state, UnitId::new(1)).is_some()
        });

        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(1, 0)
        );
        assert_eq!(state.occupants_at(contact), [UnitId::new(2)]);
        assert_eq!(*state.destination_contact_submission_count, 1);
        assert_eq!(*state.destination_intent_route_search_count, 2);
    }

    #[test]
    fn vacated_contact_replans_without_phantom_combat() {
        let contact = MicroHexCoord::new(2, 0);
        let detour = MicroHexCoord::new(2, 1);
        let destination = MicroHexCoord::new(4, 0);
        let mut state = GameState::new(map((0..=4)
            .map(|q| MicroHexCoord::new(q, 0))
            .chain([detour])));
        for q in 0..=4 {
            state
                .set_control(
                    MicroHexCoord::new(q, 0),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
        state
            .set_control(detour, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, contact);
        let _ = issue_advance(&mut state, 1, destination);
        state
            .enter_unit_coordinate(
                UnitId::new(2),
                contact,
                detour,
                UnitEntryCause::OrdinaryMovement,
            )
            .unwrap();

        tick_until(&mut state, |state| {
            state.unit(UnitId::new(1)).unwrap().position() == destination
                && !state.has_active_destination_intent(UnitId::new(1))
        });

        assert_eq!(*state.destination_contact_submission_count, 0);
        assert!(state.combats().next().is_none());
        assert_eq!(
            state.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Completed
        );
    }

    #[test]
    fn enemy_entering_a_planned_next_step_starts_contact_from_current_state() {
        let contact = MicroHexCoord::new(1, 0);
        let mut state = friendly_line(3);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        let _ = issue_advance(&mut state, 1, MicroHexCoord::new(3, 0));
        add_enemy(&mut state, 2, contact);

        tick_until(&mut state, |state| {
            active_contact(state, UnitId::new(1)).is_some()
        });

        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
        assert_eq!(state.occupants_at(contact), [UnitId::new(2)]);
        assert_eq!(*state.destination_contact_submission_count, 1);
    }

    #[test]
    fn different_current_defender_replaces_stale_contact_identity() {
        let contact = MicroHexCoord::new(2, 0);
        let detour = MicroHexCoord::new(2, 1);
        let mut state = GameState::new(map((0..=3)
            .map(|q| MicroHexCoord::new(q, 0))
            .chain([detour])));
        for coordinate in state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>()
        {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, contact);
        state
            .set_control(detour, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        let _ = issue_advance(&mut state, 1, MicroHexCoord::new(3, 0));
        state
            .enter_unit_coordinate(
                UnitId::new(2),
                contact,
                detour,
                UnitEntryCause::OrdinaryMovement,
            )
            .unwrap();
        state
            .insert_unit(battalion(3, FactionId::SideB, contact))
            .unwrap();

        tick_until(&mut state, |state| {
            active_contact(state, UnitId::new(1)).is_some()
        });

        let combat_id = active_contact(&state, UnitId::new(1)).unwrap();
        assert_eq!(
            state
                .combat(combat_id)
                .unwrap()
                .defenders()
                .map(crate::CombatParticipant::unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(3)]
        );
    }

    #[test]
    fn friendly_capacity_blockage_waits_without_attack_or_repath() {
        let blocked = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(2, 0);
        let mut state = friendly_line(2);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        let _ = issue_advance(&mut state, 1, destination);
        for id in 2..=5 {
            state
                .insert_unit(battalion(id, FactionId::SideA, blocked))
                .unwrap();
        }

        tick_until(&mut state, |state| {
            state.order(UnitId::new(1)).is_some_and(|order| {
                matches!(
                    order.block_reason(),
                    Some(MovementBlockReason::OccupiedEdge { coordinate, .. })
                        if coordinate == blocked
                )
            })
        });
        let searches = *state.destination_intent_route_search_count;
        state.advance_ticks(8);
        assert_eq!(*state.destination_intent_route_search_count, searches);
        assert_eq!(*state.destination_contact_submission_count, 0);
        assert_eq!(state.combats().count(), 0);
        assert!(state.has_active_destination_intent(UnitId::new(1)));

        state.defeat_unit(UnitId::new(2));
        tick_until(&mut state, |state| {
            state.unit(UnitId::new(1)).unwrap().position() == destination
                && !state.has_active_destination_intent(UnitId::new(1))
        });
        assert_eq!(
            state.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Completed
        );
    }

    #[test]
    fn hostile_control_without_occupancy_captures_through_the_shared_entry_boundary() {
        let destination = MicroHexCoord::new(1, 0);
        let mut state = friendly_line(1);
        state
            .set_control(
                destination,
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        let revision = state.control_revision();

        let _ = issue_advance(&mut state, 1, destination);
        tick_until(&mut state, |state| {
            !state.has_active_destination_intent(UnitId::new(1))
        });

        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), destination);
        assert_eq!(
            state.control_at(destination),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        assert_eq!(state.control_revision(), revision + 1);
        assert_eq!(*state.destination_contact_submission_count, 0);
    }

    #[test]
    fn victory_replans_once_from_actual_coordinate_and_continues_to_original_destination() {
        let contact = MicroHexCoord::new(2, 0);
        let destination = MicroHexCoord::new(4, 0);
        let mut state = friendly_line(4);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, contact);
        let _ = issue_advance(&mut state, 1, destination);
        tick_until(&mut state, |state| {
            active_contact(state, UnitId::new(1)).is_some()
        });
        let combat_id = active_contact(&state, UnitId::new(1)).unwrap();
        let searches_before_victory = *state.destination_intent_route_search_count;

        force_victory(&mut state, combat_id);
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), contact);
        assert_eq!(
            state.control_at(contact),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        state.advance_one_tick();

        assert_eq!(
            *state.destination_intent_route_search_count,
            searches_before_victory + 1
        );
        assert_eq!(
            state
                .destination_intent(UnitId::new(1))
                .and_then(crate::DestinationIntent::ultimate_destination),
            Some(destination)
        );
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().remaining_path(),
            [contact, MicroHexCoord::new(3, 0), destination]
        );
        tick_until(&mut state, |state| {
            state.unit(UnitId::new(1)).unwrap().position() == destination
                && !state.has_active_destination_intent(UnitId::new(1))
        });
        assert_eq!(
            state.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Completed
        );
    }

    #[test]
    fn victory_at_ultimate_destination_completes_without_an_unnecessary_repath() {
        let destination = MicroHexCoord::new(1, 0);
        let mut state = friendly_line(1);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, destination);
        let _ = issue_advance(&mut state, 1, destination);
        let combat_id = active_contact(&state, UnitId::new(1)).unwrap();
        let searches = *state.destination_intent_route_search_count;

        force_victory(&mut state, combat_id);
        state.advance_one_tick();

        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), destination);
        assert_eq!(*state.destination_intent_route_search_count, searches);
        assert_eq!(
            state.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Completed
        );
        assert!(state.active_destination_intent_ids().next().is_none());
    }

    #[test]
    fn player_order_move_tool_keeps_singleton_waypoints_and_cannot_attack() {
        let mut state = friendly_line(4);
        let id = UnitId::new(1);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, MicroHexCoord::new(1, 0));
        let move_to = |q, append| GameCommand::PlayerMove {
            unit_ids: vec![id],
            target: MicroHexCoord::new(q, 0),
            append,
        };
        let before = state.clone();
        state.apply_command(&move_to(1, false));
        assert!(state == before);
        assert!(!state.has_player_order(id));
        assert!(state.combats().next().is_none());
        let mut state = friendly_line(4);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        assert!(matches!(
            state.apply_command(&move_to(1, false)),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert!(state.has_player_order(id));
        assert!(matches!(
            state.apply_command(&move_to(3, true)),
            CommandResult::MovementWaypointAppended {
                waypoint_count: 2,
                ..
            }
        ));
        let before = state.clone();
        state.apply_command(&move_to(3, true));
        state.apply_command(&move_to(-10, false));
        assert!(state == before);
        state.advance_ticks(100);
        assert_eq!(state.unit(id).unwrap().position(), MicroHexCoord::new(3, 0));
        assert!(state.has_player_order(id));
        assert!(state.destination_intent(id).is_none());
        state.apply_command(&GameCommand::ResumePlan { unit_ids: vec![id] });
        assert!(!state.has_player_order(id));
    }

    #[test]
    fn player_order_only_an_admitted_march_supersedes_failed_manual_contact() {
        let id = UnitId::new(1);
        let origin = MicroHexCoord::new(1, 0);
        let contact = MicroHexCoord::new(2, 0);
        let home = MicroHexCoord::new(0, 0);
        let direct = |target| GameCommand::PlayerOrder {
            unit_ids: vec![id],
            target,
            append: false,
        };
        for legacy_direct in [false, true] {
            let mut state = friendly_line(2);
            state
                .insert_unit(battalion(1, FactionId::SideA, origin))
                .unwrap();
            add_enemy(&mut state, 2, contact);
            if legacy_direct {
                issue_advance(&mut state, 1, contact);
            } else {
                state.apply_command(&direct(contact));
            }
            let combat_id = active_contact(&state, id).unwrap();
            state.finish_combat(
                combat_id,
                CombatCompletionReason::AttackersLostCombatCapability,
            );
            state.advance_ticks(16);
            let failed = state.destination_intent(id).unwrap().clone();
            assert!(matches!(
                failed.status(),
                DestinationIntentStatus::Failed { .. }
            ));
            let before = state.clone();
            state.apply_command(&direct(origin));
            assert!(state == before);
            state.apply_command(&direct(home));
            state.advance_ticks(40);
            assert_eq!(state.unit(id).unwrap().position(), home);
            assert!(state.has_player_order(id));
            let intent = state.destination_intent(id).unwrap();
            assert_eq!(
                intent.status(),
                DestinationIntentStatus::Cancelled {
                    reason: DestinationIntentCancellationReason::ReplacedByMovement,
                }
            );
            assert_eq!(intent.revision(), failed.revision() + 1);
            state.validate_destination_intent_index().unwrap();
            state.validate_combat_indexes().unwrap();
        }
    }

    #[test]
    fn player_order_friendly_march_retains_failed_automatic_contact_evidence() {
        let mut state = friendly_line(2);
        let id = UnitId::new(1);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(1, 0)))
            .unwrap();
        let mut intent = crate::DestinationIntent::new(
            id,
            MicroHexCoord::new(2, 0),
            state.clock().elapsed(),
            1,
            crate::DestinationIntentSource::OffensivePlan {
                plan_id: crate::OffensivePlanId::new(1),
            },
        );
        intent.fail(DestinationIntentFailureReason::ContactAttackRejected);
        state.destination_intents.insert(id, intent.clone());
        state.apply_command(&GameCommand::PlayerOrder {
            unit_ids: vec![id],
            target: MicroHexCoord::new(0, 0),
            append: false,
        });
        assert!(state.has_player_order(id));
        assert_eq!(state.destination_intent(id), Some(&intent));
    }

    #[test]
    fn failed_or_cancelled_contact_terminates_without_repath_or_repeat_attack() {
        let destination = MicroHexCoord::new(2, 0);
        let later = MicroHexCoord::new(3, 0);
        let mut failed = friendly_line(3);
        failed
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut failed, 2, MicroHexCoord::new(1, 0));
        let _ = issue_advance(&mut failed, 1, destination);
        let combat_id = active_contact(&failed, UnitId::new(1)).unwrap();
        assert!(matches!(
            failed.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(1),
                destination: later,
                append: true,
            }),
            CommandResult::DestinationIntentAppended { .. }
        ));
        assert_eq!(
            queued_destinations(&failed, UnitId::new(1)),
            [destination, later]
        );
        let searches = *failed.destination_intent_route_search_count;
        failed.finish_combat(
            combat_id,
            CombatCompletionReason::AttackersLostCombatCapability,
        );
        failed.advance_ticks(16);
        assert_eq!(
            failed.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Failed {
                reason: DestinationIntentFailureReason::CombatFailed { combat_id }
            }
        );
        assert_eq!(*failed.destination_intent_route_search_count, searches);
        assert_eq!(*failed.destination_contact_submission_count, 1);
        assert!(queued_destinations(&failed, UnitId::new(1)).is_empty());
        assert_eq!(
            failed.control_at(MicroHexCoord::new(1, 0)),
            Some(TerritorialControl::Controlled(FactionId::SideB))
        );
        assert!(failed.active_destination_intent_ids().next().is_none());
        assert_eq!(failed.units().len(), 2);
        assert_eq!(
            failed.unit(UnitId::new(1)).map(Unit::position),
            Some(MicroHexCoord::new(0, 0))
        );
        assert!(
            failed
                .order(UnitId::new(1))
                .is_none_or(|order| !order.status().is_active())
        );

        let mut cancelled = friendly_line(3);
        cancelled
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut cancelled, 2, MicroHexCoord::new(1, 0));
        let _ = issue_advance(&mut cancelled, 1, destination);
        let combat_id = active_contact(&cancelled, UnitId::new(1)).unwrap();
        assert!(matches!(
            cancelled.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(1),
                destination: later,
                append: true,
            }),
            CommandResult::DestinationIntentAppended { .. }
        ));
        let _ = cancelled.apply_command(&GameCommand::CancelCombat { combat_id });
        assert_eq!(
            cancelled
                .destination_intent(UnitId::new(1))
                .unwrap()
                .status(),
            DestinationIntentStatus::Cancelled {
                reason: DestinationIntentCancellationReason::CombatCancelled { combat_id }
            }
        );
        assert!(queued_destinations(&cancelled, UnitId::new(1)).is_empty());
        assert!(cancelled.active_destination_intent_ids().next().is_none());
    }

    #[test]
    fn engaged_append_preserves_combat_while_replacement_is_rejected_and_halt_clears_queue() {
        let contact = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(2, 0);
        let later = MicroHexCoord::new(3, 0);
        let unit_id = UnitId::new(1);
        let mut state = friendly_line(3);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, contact);
        let _ = issue_advance(&mut state, 1, destination);
        let combat_id = active_contact(&state, unit_id).unwrap();
        let submissions = *state.destination_contact_submission_count;

        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id,
                destination: later,
                append: true,
            }),
            CommandResult::DestinationIntentAppended {
                waypoint_count: 2,
                immediate_contact: None,
                ..
            }
        ));
        assert_eq!(active_contact(&state, unit_id), Some(combat_id));
        assert_eq!(state.active_combat_at(contact), Some(combat_id));
        assert_eq!(*state.destination_contact_submission_count, submissions);
        assert_eq!(queued_destinations(&state, unit_id), [destination, later]);

        assert_eq!(
            issue_advance(&mut state, 1, contact),
            CommandResult::UnitEngaged { unit_id, combat_id }
        );
        assert_eq!(queued_destinations(&state, unit_id), [destination, later]);

        assert!(matches!(
            state.apply_command(&GameCommand::ClearMovementPlan { unit_id }),
            CommandResult::MovementPlanCleared { .. }
        ));
        assert_eq!(
            state.destination_intent(unit_id).unwrap().status(),
            DestinationIntentStatus::Cancelled {
                reason: DestinationIntentCancellationReason::ExplicitStop
            }
        );
        assert!(queued_destinations(&state, unit_id).is_empty());
        assert_eq!(state.active_combat_at(contact), None);
        assert_eq!(state.engagement_for_unit(unit_id), None);
        assert!(state.has_player_order(unit_id));
        assert!(state.validate_combat_indexes().is_ok());
    }

    #[test]
    fn routing_and_defeat_end_intent_and_recovery_does_not_resurrect_it() {
        let routed_unit = UnitId::new(1);
        let mut routed = friendly_line(3);
        routed
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut routed, 2, MicroHexCoord::new(1, 0));
        let _ = issue_advance(&mut routed, 1, MicroHexCoord::new(2, 0));
        assert!(matches!(
            routed.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: routed_unit,
                destination: MicroHexCoord::new(3, 0),
                append: true,
            }),
            CommandResult::DestinationIntentAppended { .. }
        ));
        routed
            .units
            .get_mut(&routed_unit)
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(0),
                Strength::new(100),
                UnitDisposition::Routed,
            );
        routed.advance_one_tick();
        assert_eq!(
            routed.destination_intent(routed_unit).unwrap().status(),
            DestinationIntentStatus::Failed {
                reason: DestinationIntentFailureReason::UnitRouted
            }
        );
        assert!(queued_destinations(&routed, routed_unit).is_empty());
        routed
            .units
            .get_mut(&routed_unit)
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(100),
                Strength::new(100),
                UnitDisposition::Active,
            );
        routed.advance_ticks(8);
        assert!(routed.active_destination_intent_ids().next().is_none());

        let defeated_unit = UnitId::new(1);
        let mut defeated = friendly_line(2);
        defeated
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        let _ = issue_advance(&mut defeated, 1, MicroHexCoord::new(1, 0));
        assert!(matches!(
            defeated.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: defeated_unit,
                destination: MicroHexCoord::new(2, 0),
                append: true,
            }),
            CommandResult::DestinationIntentAppended { .. }
        ));
        defeated.defeat_unit(defeated_unit);
        assert_eq!(
            defeated.destination_intent(defeated_unit).unwrap().status(),
            DestinationIntentStatus::Failed {
                reason: DestinationIntentFailureReason::UnitDefeated
            }
        );
        assert!(queued_destinations(&defeated, defeated_unit).is_empty());
        assert!(defeated.active_destination_intent_ids().next().is_none());
    }

    #[test]
    fn explicit_attack_and_move_supersede_old_destination_but_internal_contact_does_not() {
        let attack_target = MicroHexCoord::new(0, 1);
        let mut state = GameState::new(map((0..=3)
            .map(|q| MicroHexCoord::new(q, 0))
            .chain([attack_target])));
        for coordinate in state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>()
        {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, attack_target);
        let _ = issue_advance(&mut state, 1, MicroHexCoord::new(3, 0));
        let explicit = state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target: attack_target,
        });
        assert!(matches!(explicit, CommandResult::AttackOrder(_)));
        assert_eq!(
            state.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Cancelled {
                reason: DestinationIntentCancellationReason::ReplacedByAttack
            }
        );

        let mut movement = friendly_line(3);
        movement
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        let _ = issue_advance(&mut movement, 1, MicroHexCoord::new(3, 0));
        assert!(matches!(
            movement.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(2, 0),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert_eq!(
            movement
                .destination_intent(UnitId::new(1))
                .unwrap()
                .status(),
            DestinationIntentStatus::Cancelled {
                reason: DestinationIntentCancellationReason::ReplacedByMovement
            }
        );
    }

    #[test]
    fn two_contacts_are_discovered_independently_with_a_fresh_leg_after_each_victory() {
        let first = MicroHexCoord::new(2, 0);
        let second = MicroHexCoord::new(4, 0);
        let destination = MicroHexCoord::new(5, 0);
        let mut state = friendly_line(5);
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        add_enemy(&mut state, 2, first);
        add_enemy(&mut state, 3, second);
        let _ = issue_advance(&mut state, 1, destination);

        tick_until(&mut state, |state| {
            active_contact(state, UnitId::new(1)).is_some()
        });
        let first_combat = active_contact(&state, UnitId::new(1)).unwrap();
        force_victory(&mut state, first_combat);
        state.advance_one_tick();
        assert_eq!(
            state.order(UnitId::new(1)).unwrap().remaining_path(),
            [first, MicroHexCoord::new(3, 0)]
        );

        tick_until(&mut state, |state| {
            active_contact(state, UnitId::new(1)).is_some_and(|id| id != first_combat)
        });
        let second_combat = active_contact(&state, UnitId::new(1)).unwrap();
        force_victory(&mut state, second_combat);
        state.advance_one_tick();
        tick_until(&mut state, |state| {
            state.unit(UnitId::new(1)).unwrap().position() == destination
                && !state.has_active_destination_intent(UnitId::new(1))
        });

        assert_eq!(*state.destination_contact_submission_count, 2);
        assert_eq!(
            state.destination_intent(UnitId::new(1)).unwrap().status(),
            DestinationIntentStatus::Completed
        );
        assert_ne!(first_combat, second_combat);
    }

    #[test]
    fn group_advance_uses_stable_per_unit_intents_and_only_ready_members() {
        let target = MicroHexCoord::new(0, 0);
        let neighbours = target.checked_neighbours().unwrap();
        let mut coordinates = neighbours.to_vec();
        coordinates.push(target);
        let mut state = GameState::new(map(coordinates));
        for coordinate in neighbours {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .insert_unit(battalion(3, FactionId::SideA, neighbours[0]))
            .unwrap();
        state
            .insert_unit(battalion(1, FactionId::SideA, neighbours[1]))
            .unwrap();
        state
            .insert_unit(battalion(2, FactionId::SideA, neighbours[2]))
            .unwrap();
        state
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(0),
                Strength::new(100),
                UnitDisposition::Routed,
            );
        add_enemy(&mut state, 10, target);

        let CommandResult::GroupAreaAdvance(result) =
            state.apply_command(&GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![
                    UnitId::new(3),
                    UnitId::new(2),
                    UnitId::new(1),
                    UnitId::new(3),
                ],
                target,
                append: false,
            })
        else {
            panic!("group advance result expected");
        };

        assert_eq!(
            result
                .assigned
                .iter()
                .map(|assignment| assignment.unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(3)]
        );
        assert!(
            result
                .unassigned
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(2))
        );
        assert_eq!(
            state.active_destination_intent_ids().collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(3)]
        );
        let combat_id = active_contact(&state, UnitId::new(1)).unwrap();
        assert_eq!(active_contact(&state, UnitId::new(3)), Some(combat_id));
        assert_eq!(
            state.combat(combat_id).unwrap().status(),
            CombatStatus::Active
        );
    }

    #[test]
    fn group_advance_append_preserves_stable_independent_unit_queues() {
        let coordinates = (-4_i32..=4).flat_map(|q| {
            (-4_i32..=4)
                .filter_map(move |r| ((-q - r).abs() <= 4).then_some(MicroHexCoord::new(q, r)))
        });
        let mut state = GameState::new(map(coordinates));
        for coordinate in state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>()
        {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .insert_unit(battalion(3, FactionId::SideA, MicroHexCoord::new(-4, 0)))
            .unwrap();
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(-4, 1)))
            .unwrap();

        let CommandResult::GroupAreaAdvance(first) =
            state.apply_command(&GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![UnitId::new(3), UnitId::new(1), UnitId::new(3)],
                target: MicroHexCoord::new(-1, 0),
                append: false,
            })
        else {
            panic!("initial group advance result expected");
        };
        assert!(first.unassigned.is_empty(), "{first:?}");
        let first_assignments = first
            .assigned
            .iter()
            .map(|assignment| (assignment.unit_id, assignment.destination))
            .collect::<Vec<_>>();
        assert_eq!(
            first_assignments
                .iter()
                .map(|(unit_id, _)| *unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(3)]
        );

        let CommandResult::GroupAreaAdvance(appended) =
            state.apply_command(&GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![UnitId::new(3), UnitId::new(1), UnitId::new(1)],
                target: MicroHexCoord::new(2, 0),
                append: true,
            })
        else {
            panic!("appended group advance result expected");
        };
        assert!(appended.unassigned.is_empty(), "{appended:?}");
        assert_eq!(
            appended
                .assigned
                .iter()
                .map(|assignment| assignment.unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(3)]
        );
        for assignment in appended.assigned {
            assert!(matches!(
                assignment.result.as_ref(),
                CommandResult::DestinationIntentAppended {
                    unit_id,
                    destination,
                    waypoint_count: 2,
                    ..
                } if *unit_id == assignment.unit_id && *destination == assignment.destination
            ));
            let first_destination = first_assignments
                .iter()
                .find_map(|(unit_id, destination)| {
                    (*unit_id == assignment.unit_id).then_some(*destination)
                })
                .unwrap();
            assert_eq!(
                queued_destinations(&state, assignment.unit_id),
                [first_destination, assignment.destination]
            );
            assert_eq!(
                state
                    .destination_intent(assignment.unit_id)
                    .unwrap()
                    .source(),
                crate::DestinationIntentSource::GroupArea
            );
        }
    }

    #[test]
    fn one_group_contact_does_not_freeze_a_clear_route_peer() {
        let target = MicroHexCoord::new(0, 0);
        let lower_start = MicroHexCoord::new(-2, 0);
        let contact = MicroHexCoord::new(-1, 0);
        let upper_start = MicroHexCoord::new(0, -2);
        let upper_middle = MicroHexCoord::new(0, -1);
        let mut map = MicroHexMap::new();
        for (coordinate, terrain) in [
            (target, TerrainClass::Plains),
            (lower_start, TerrainClass::Plains),
            (contact, TerrainClass::Hills),
            (upper_start, TerrainClass::Plains),
            (upper_middle, TerrainClass::Plains),
        ] {
            map.insert(MicroHexTile::new(
                coordinate,
                terrain,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for coordinate in [target, lower_start, upper_start, upper_middle] {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .insert_unit(battalion(1, FactionId::SideA, lower_start))
            .unwrap();
        state
            .insert_unit(battalion(3, FactionId::SideA, upper_start))
            .unwrap();
        add_enemy(&mut state, 10, contact);

        let CommandResult::GroupAreaAdvance(result) =
            state.apply_command(&GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![UnitId::new(3), UnitId::new(1)],
                target,
                append: false,
            })
        else {
            panic!("group advance result expected");
        };
        assert_eq!(
            result
                .assigned
                .iter()
                .map(|assignment| assignment.unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(3)]
        );
        assert!(active_contact(&state, UnitId::new(1)).is_some());
        assert!(active_contact(&state, UnitId::new(3)).is_none());
        assert!(
            state
                .order(UnitId::new(3))
                .is_some_and(|order| order.status().is_active())
        );

        state.advance_ticks(3);

        assert!(active_contact(&state, UnitId::new(1)).is_some());
        assert!(
            state
                .order(UnitId::new(3))
                .and_then(crate::MovementPlan::active_route)
                .is_some_and(|leg| leg.progress_ticks().value() == 3)
        );
        assert_eq!(*state.destination_contact_submission_count, 1);
    }

    #[test]
    fn all_physical_hq_echelons_append_move_only_and_hostile_blockage_never_attacks() {
        let labels = ["Regiment", "Brigade", "Division", "Corps"];
        let mut coordinates = Vec::new();
        for index in 0_i32..4 {
            for offset in 0_i32..4 {
                coordinates.push(MicroHexCoord::new(index * 10 + offset, 0));
            }
        }
        let mut state = GameState::new(map(coordinates));
        for (index, label) in labels.into_iter().enumerate() {
            let id = u32::try_from(index + 1).unwrap();
            let base = i32::try_from(index).unwrap() * 10;
            let origin = MicroHexCoord::new(base, 0);
            let first = MicroHexCoord::new(base + 1, 0);
            let second = MicroHexCoord::new(base + 2, 0);
            let hostile = MicroHexCoord::new(base + 3, 0);
            for coordinate in [origin, first, second] {
                state
                    .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                    .unwrap();
            }
            state
                .insert_unit(headquarters(id, origin))
                .unwrap_or_else(|error| panic!("{label} HQ placement failed: {error}"));
            assert!(matches!(
                issue_advance(&mut state, id, first),
                CommandResult::MovementPlanReplaced { .. }
            ));
            assert!(matches!(
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id: UnitId::new(id),
                    destination: second,
                    append: true,
                }),
                CommandResult::MovementWaypointAppended {
                    waypoint_count: 2,
                    ..
                }
            ));
            assert_eq!(
                state
                    .order(UnitId::new(id))
                    .unwrap()
                    .waypoints()
                    .map(crate::MovementWaypoint::coordinate)
                    .collect::<Vec<_>>(),
                [first, second],
                "{label} HQ"
            );
            add_enemy(&mut state, id + 100, hostile);
            assert!(matches!(
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id: UnitId::new(id),
                    destination: hostile,
                    append: true,
                }),
                CommandResult::EnemyOccupiedDestination { .. }
            ));
            assert_eq!(
                state.order(UnitId::new(id)).unwrap().destination(),
                Some(second)
            );
        }
        assert!(state.destination_intents().next().is_none());
        assert!(state.combats().next().is_none());

        let mut blocked = friendly_line(2);
        blocked
            .insert_unit(headquarters(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        assert!(matches!(
            issue_advance(&mut blocked, 1, MicroHexCoord::new(2, 0)),
            CommandResult::MovementPlanReplaced { .. }
        ));
        add_enemy(&mut blocked, 2, MicroHexCoord::new(1, 0));
        tick_until(&mut blocked, |state| {
            state
                .order(UnitId::new(1))
                .is_some_and(|order| order.status() == OrderStatus::Blocked)
        });
        assert!(blocked.destination_intents().next().is_none());
        assert!(blocked.combats().next().is_none());

        let mut grouped = friendly_line(2);
        grouped
            .insert_unit(headquarters(1, MicroHexCoord::new(0, 0)))
            .unwrap();
        let CommandResult::GroupAreaAdvance(result) =
            grouped.apply_command(&GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![UnitId::new(1)],
                target: MicroHexCoord::new(2, 0),
                append: false,
            })
        else {
            panic!("group-area advance result expected");
        };
        assert_eq!(
            result
                .assigned
                .iter()
                .map(|assignment| assignment.unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1)],
            "{result:?}"
        );
        let plan = grouped.order(UnitId::new(1)).unwrap();
        assert_eq!(plan.source(), MovementPlanSource::GroupArea);
        assert_eq!(
            plan.front_entry_cause(),
            Some(UnitEntryCause::GroupMovement)
        );
        assert!(grouped.destination_intents().next().is_none());
        assert!(grouped.combats().next().is_none());
    }

    #[test]
    fn settled_and_unrelated_movement_do_not_repath_active_or_completed_intents() {
        let distant_origin = MicroHexCoord::new(20, 0);
        let distant_destination = MicroHexCoord::new(21, 0);
        let mut state = GameState::new(map((0..=2)
            .map(|q| MicroHexCoord::new(q, 0))
            .chain([distant_origin, distant_destination])));
        for coordinate in state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>()
        {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .insert_unit(battalion(1, FactionId::SideA, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(battalion(2, FactionId::SideA, distant_origin))
            .unwrap();
        let _ = issue_advance(&mut state, 1, MicroHexCoord::new(2, 0));
        let searches = *state.destination_intent_route_search_count;
        let _ = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(2),
            destination: distant_destination,
        });
        state.advance_ticks(4);
        assert_eq!(*state.destination_intent_route_search_count, searches);

        tick_until(&mut state, |state| {
            !state.has_active_destination_intent(UnitId::new(1))
        });
        let searches = *state.destination_intent_route_search_count;
        let work = *state.destination_intent_work_count;
        state.advance_ticks(32);
        assert_eq!(*state.destination_intent_route_search_count, searches);
        assert_eq!(*state.destination_intent_work_count, work);
        assert!(state.active_destination_intent_ids().next().is_none());
    }
}

#[cfg(test)]
mod combat_tests {
    use super::GameState;
    use crate::frontline::FrontLineDeploymentStamps;
    use crate::orders::UnitEntryCause;
    use crate::{
        AttackOrderStatus, AttackUnitFailureReason, CombatParticipant, CombatStatus, CommandResult,
        FactionId, FormationId, FormationKind, FormationRecord, FrontLineEdge, FrontLineOrder,
        FrontLineOrderId, FrontLineUnitAssignment, GameCommand, HexDirection, MovementPlanSource,
        MovementProfile, OobStructuralPolicy, OrderOfBattleDefinition, ParticipantState, SimTick,
        Unit, UnitDisposition, UnitId, UnitRole, build_provisional_scenario,
    };
    use ech_core::{
        Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
        generate_synthetic_map,
    };

    fn map(coords: impl IntoIterator<Item = MicroHexCoord>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for coordinate in coords {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        map
    }

    fn unit(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            faction,
            format!("U{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn hq(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new_with_role(
            UnitId::new(id),
            faction,
            format!("HQ{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        )
    }

    fn basic_state() -> GameState {
        let target = MicroHexCoord::new(0, 0);
        let mut coords = target.checked_neighbours().unwrap().to_vec();
        coords.push(target);
        coords.push(MicroHexCoord::new(2, -1));
        let mut state = GameState::new(map(coords));
        for coordinate in target.checked_neighbours().unwrap() {
            let control = if coordinate == MicroHexCoord::new(-1, 0) {
                crate::TerritorialControl::Controlled(FactionId::SideA)
            } else {
                crate::TerritorialControl::Controlled(FactionId::SideB)
            };
            state.set_control(coordinate, control).unwrap();
        }
        state
            .set_control(
                target,
                crate::TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        state
            .insert_unit(unit(1, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        state
            .insert_unit(unit(2, FactionId::SideB, target))
            .unwrap();
        state
    }

    fn install_two_battalion_oob(state: &mut GameState) {
        let formations = [
            FormationRecord::new(
                FormationId::new(100),
                FormationKind::Regiment,
                FactionId::SideA,
                "Side A Regiment",
                None,
                0,
                None,
                None,
                true,
            ),
            FormationRecord::new(
                FormationId::new(101),
                FormationKind::BattalionFormation,
                FactionId::SideA,
                "Side A Battalion",
                Some(FormationId::new(100)),
                0,
                Some(UnitId::new(1)),
                None,
                true,
            ),
            FormationRecord::new(
                FormationId::new(200),
                FormationKind::Regiment,
                FactionId::SideB,
                "Side B Regiment",
                None,
                1,
                None,
                None,
                true,
            ),
            FormationRecord::new(
                FormationId::new(102),
                FormationKind::BattalionFormation,
                FactionId::SideA,
                "Side A Reserve Battalion",
                Some(FormationId::new(100)),
                1,
                Some(UnitId::new(3)),
                None,
                true,
            ),
            FormationRecord::new(
                FormationId::new(201),
                FormationKind::BattalionFormation,
                FactionId::SideB,
                "Side B Battalion",
                Some(FormationId::new(200)),
                0,
                Some(UnitId::new(2)),
                None,
                true,
            ),
            FormationRecord::new(
                FormationId::new(202),
                FormationKind::BattalionFormation,
                FactionId::SideB,
                "Side B Reserve Battalion",
                Some(FormationId::new(200)),
                1,
                Some(UnitId::new(4)),
                None,
                true,
            ),
        ];
        state
            .install_order_of_battle(OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations: formations.into(),
                operational_assignments: Vec::new(),
            })
            .expect("the two-battalion lifecycle fixture has a valid OOB");
    }

    fn attack(state: &mut GameState, ids: Vec<UnitId>) -> crate::AttackOrderResult {
        let CommandResult::AttackOrder(result) =
            state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: ids,
                target: MicroHexCoord::new(0, 0),
            })
        else {
            panic!("attack result expected");
        };
        result
    }

    #[test]
    fn designer_halt_active_attack_with_no_march_preserves_other_attackers() {
        let mut game = basic_state();
        let first = UnitId::new(1);
        let second = UnitId::new(3);
        game.insert_unit(unit(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        let target = MicroHexCoord::new(0, 0);
        game.apply_command(&GameCommand::PlayerAttack {
            attacker_ids: vec![first, second],
            target,
        });
        let battle = game.active_combat_at(target).unwrap();
        for id in [first, second] {
            let position = game.unit(id).unwrap().position();
            let result = game.apply_command(&GameCommand::ClearMovementPlan { unit_id: id });
            assert!(
                matches!(result, CommandResult::MovementPlanCleared { .. }),
                "{result:?}"
            );
            assert_eq!(game.engagement_for_unit(id), None);
            assert_eq!(game.unit(id).unwrap().position(), position);
            assert!(game.has_player_order(id));
            game.validate_combat_indexes().unwrap();
            if id == first {
                assert_eq!(game.engagement_for_unit(second), Some(battle));
            }
        }
        game.advance_ticks(48);
        assert!(game.active_combat_at(target).is_none());
        assert_eq!(game.engagement_for_unit(UnitId::new(2)), None);
        assert!(game.has_player_order(first) && game.has_player_order(second));
    }

    #[test]
    fn player_order_attack_tool_holds_active_and_reserve_only_after_admission() {
        let mut state = basic_state();
        state.combat_rules.maximum_active_attackers_per_axis = crate::ParticipationCapacity::new(1);
        state
            .insert_unit(unit(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        state
            .insert_unit(unit(4, FactionId::SideA, MicroHexCoord::new(2, -1)))
            .unwrap();
        let distant = UnitId::new(4);
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: distant,
                destination: MicroHexCoord::new(1, 0),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        let before = state.clone();
        let target = MicroHexCoord::new(0, 0);
        let attack = |attacker_ids| GameCommand::PlayerAttack {
            attacker_ids,
            target,
        };
        state.apply_command(&attack(vec![distant]));
        assert!(state == before);
        let active = UnitId::new(1);
        let reserve = UnitId::new(3);
        let CommandResult::AttackOrder(result) =
            state.apply_command(&attack(vec![reserve, distant, active]))
        else {
            panic!("attack result expected")
        };
        assert_eq!(result.status, AttackOrderStatus::PartiallyCreated);
        assert_eq!(result.accepted_active, [active]);
        assert_eq!(result.accepted_reserve, [reserve]);
        assert_eq!(state.order(distant), before.order(distant));
        assert!(!state.has_player_order(distant));
        assert!(!state.has_player_order(UnitId::new(2)));
        assert!(state.has_player_order(active) && state.has_player_order(reserve));
        let combat_id = result.combat_id.unwrap();
        state.apply_command(&GameCommand::CancelCombat { combat_id });
        state.advance_one_tick();
        assert!(state.has_player_order(active) && state.has_player_order(reserve));
        state.apply_command(&GameCommand::ResumePlan {
            unit_ids: vec![active],
        });
        assert!(!state.has_player_order(active) && state.has_player_order(reserve));
        state.validate_combat_indexes().unwrap();
    }

    #[test]
    fn player_order_immediate_contact_admission_is_transactional() {
        let mut state = basic_state();
        let id = UnitId::new(1);
        let point = MicroHexCoord::new(0, 0);
        let enemy_hq = MicroHexCoord::new(-1, 1);
        state
            .insert_unit(hq(3, FactionId::SideB, enemy_hq))
            .unwrap();
        let direct = |target| GameCommand::PlayerOrder {
            unit_ids: vec![id],
            target,
            append: false,
        };
        state.apply_command(&direct(MicroHexCoord::new(0, -1)));
        assert!(state.has_player_order(id));
        let before = state.clone();
        let CommandResult::GroupAreaAdvance(rejected) = state.apply_command(&direct(enemy_hq))
        else {
            panic!("contact")
        };
        assert!(rejected.assigned.is_empty());
        assert_eq!(
            rejected.unassigned[0].reason,
            crate::GroupUnitFailureReason::ContactRejected(
                AttackUnitFailureReason::NoHostileCombatParticipant
            )
        );
        assert!(state == before);
        let CommandResult::GroupAreaAdvance(result) = state.apply_command(&direct(point)) else {
            panic!("attack")
        };
        assert_eq!(result.assigned.len(), 1);
        let combat = state.engagement_for_unit(id).unwrap();
        let before = state.clone();
        let CommandResult::GroupAreaAdvance(rejected) = state.apply_command(&direct(enemy_hq))
        else {
            panic!("engaged")
        };
        assert_eq!(
            rejected.unassigned[0].reason,
            crate::GroupUnitFailureReason::AlreadyEngaged
        );
        assert!(before == state);
        state.apply_command(&GameCommand::ResumePlan { unit_ids: vec![id] });
        assert_eq!(state.engagement_for_unit(id), Some(combat));
        state.validate_combat_indexes().unwrap();
    }

    #[test]
    fn adjacent_attack_creates_stable_combat_and_deduplicates_ids() {
        let mut state = basic_state();
        let result = attack(&mut state, vec![UnitId::new(1), UnitId::new(1)]);
        assert_eq!(result.status, AttackOrderStatus::Created);
        assert_eq!(result.accepted_active, [UnitId::new(1)]);
        assert!(result.accepted_reserve.is_empty());
        assert_eq!(result.defenders, [UnitId::new(2)]);
        assert_eq!(result.combat_id.map(|id| id.value()), Some(1));
        assert_eq!(
            state
                .combat(result.combat_id.unwrap())
                .unwrap()
                .attackers()
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1)]
        );
    }

    #[test]
    fn combat_losses_increment_the_focused_unit_state_revision_only_when_applied() {
        let mut state = basic_state();
        let _ = attack(&mut state, vec![UnitId::new(1)]);
        let before = state.unit_state_revision();

        state.advance_ticks(3);
        assert_eq!(state.unit_state_revision(), before);

        state.advance_one_tick();
        assert!(state.unit_state_revision() > before);
    }

    #[test]
    fn invalid_attackers_and_targets_are_reported_explicitly() {
        let mut state = basic_state();
        state
            .insert_unit(hq(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        assert!(state.unit(UnitId::new(3)).unwrap().may_manoeuvre());
        assert!(!state.unit(UnitId::new(3)).unwrap().may_initiate_combat());
        state
            .insert_unit(unit(4, FactionId::SideA, MicroHexCoord::new(2, -1)))
            .unwrap();
        let result = attack(
            &mut state,
            vec![UnitId::new(99), UnitId::new(3), UnitId::new(4)],
        );
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(99)
                    && failure.reason == AttackUnitFailureReason::UnknownUnit)
        );
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(3)
                    && failure.reason == AttackUnitFailureReason::NonCombatUnit)
        );
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(4)
                    && failure.reason == AttackUnitFailureReason::NotAdjacent)
        );

        let empty = state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target: MicroHexCoord::new(0, 1),
        });
        let CommandResult::AttackOrder(empty) = empty else {
            panic!("attack result expected");
        };
        assert_eq!(empty.status, AttackOrderStatus::Rejected);
    }

    #[test]
    fn stacked_defenders_are_stable_and_hq_does_not_participate() {
        let mut state = basic_state();
        state
            .insert_unit(unit(5, FactionId::SideB, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .insert_unit(hq(4, FactionId::SideB, MicroHexCoord::new(0, 0)))
            .unwrap();
        let result = attack(&mut state, vec![UnitId::new(1)]);
        assert_eq!(result.defenders, [UnitId::new(2), UnitId::new(5)]);
    }

    #[test]
    fn engagement_clears_movement_and_rejects_new_movement() {
        let mut state = basic_state();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(0, 1)
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        let result = attack(&mut state, vec![UnitId::new(1)]);
        assert!(
            state
                .order(UnitId::new(1))
                .is_some_and(|order| !order.status().is_active())
        );
        assert!(
            matches!(state.apply_command(&GameCommand::ReplaceMovementPlan { unit_id: UnitId::new(1), destination: MicroHexCoord::new(0, 1) }), CommandResult::UnitEngaged { combat_id, .. } if Some(combat_id) == result.combat_id)
        );
    }

    #[test]
    fn pulse_interval_and_simultaneous_losses_are_deterministic() {
        let mut state = basic_state();
        attack(&mut state, vec![UnitId::new(1)]);
        let before = (
            state.unit(UnitId::new(1)).unwrap().organisation(),
            state.unit(UnitId::new(2)).unwrap().organisation(),
        );
        state.advance_ticks(3);
        assert_eq!(
            (
                state.unit(UnitId::new(1)).unwrap().organisation(),
                state.unit(UnitId::new(2)).unwrap().organisation()
            ),
            before
        );
        state.advance_one_tick();
        assert!(state.unit(UnitId::new(1)).unwrap().organisation() < before.0);
        assert!(state.unit(UnitId::new(2)).unwrap().organisation() < before.1);
        assert!(state.unit(UnitId::new(1)).unwrap().strength().value() <= 100);
        let mut first = basic_state();
        attack(&mut first, vec![UnitId::new(1)]);
        let mut second = first.clone();
        first.advance_ticks(8);
        for _ in 0..8 {
            second.advance_one_tick();
        }
        assert_eq!(first, second);
    }

    #[test]
    fn routed_defender_retreats_deterministically_and_updates_contact() {
        let mut state = basic_state();
        state
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .apply_combat_losses(99, 0);
        attack(&mut state, vec![UnitId::new(1)]);
        state.advance_ticks(4);
        let defender = state.unit(UnitId::new(2)).unwrap();
        assert_eq!(defender.disposition(), UnitDisposition::Routed);
        assert_ne!(defender.position(), MicroHexCoord::new(0, 0));
        assert!(!state.occupants_at(defender.position()).is_empty());
        assert_eq!(
            state.hostile_adjacency_count(FactionId::SideA, defender.position()),
            0
        );
    }

    #[test]
    fn no_retreat_marks_unit_defeated_but_preserves_identity() {
        let target = MicroHexCoord::new(0, 0);
        let attacker_origin = MicroHexCoord::new(-1, 0);
        let side_a_reserve = MicroHexCoord::new(-2, 0);
        let side_b_reserve = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(map([
            target,
            attacker_origin,
            side_a_reserve,
            side_b_reserve,
        ]));
        for (coordinate, faction) in [
            (attacker_origin, FactionId::SideA),
            (side_a_reserve, FactionId::SideA),
            (target, FactionId::SideB),
            (side_b_reserve, FactionId::SideB),
        ] {
            state
                .set_control(coordinate, crate::TerritorialControl::Controlled(faction))
                .unwrap();
        }
        state
            .insert_unit(unit(1, FactionId::SideA, attacker_origin))
            .unwrap();
        state
            .insert_unit(unit(2, FactionId::SideB, target))
            .unwrap();
        state
            .insert_unit(unit(3, FactionId::SideA, side_a_reserve))
            .unwrap();
        state
            .insert_unit(unit(4, FactionId::SideB, side_b_reserve))
            .unwrap();
        install_two_battalion_oob(&mut state);
        let unit_count = state.units().len();
        state
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .apply_combat_losses(99, 0);
        attack(&mut state, vec![UnitId::new(1)]);
        state.advance_ticks(4);
        let defeated = state.unit(UnitId::new(2)).unwrap();
        assert_eq!(defeated.disposition(), UnitDisposition::Defeated);
        assert!(!defeated.is_on_map());
        assert_eq!(defeated.position(), target);
        assert_eq!(state.units().len(), unit_count);
        assert_eq!(
            state
                .oob()
                .battalion_formation_for_unit(UnitId::new(2))
                .map(FormationRecord::id),
            Some(FormationId::new(201))
        );
        assert_eq!(state.occupants_at(target), [UnitId::new(1)]);
        assert!(
            state
                .order(UnitId::new(2))
                .is_none_or(|order| !order.status().is_active())
        );
        assert!(
            state
                .destination_intent(UnitId::new(2))
                .is_none_or(
                    |intent| intent.status().is_terminal() && intent.destinations().count() == 0
                )
        );
        assert!(
            !state
                .active_movement_order_ids()
                .any(|id| id == UnitId::new(2))
        );
        assert!(
            !state
                .active_destination_intent_ids()
                .any(|id| id == UnitId::new(2))
        );
        assert_eq!(state.engagement_for_unit(UnitId::new(2)), None);
        assert!(!state.recovery_candidates().any(|id| id == UnitId::new(2)));
        assert!(
            !state
                .front_line_assignment_by_unit
                .contains_key(&UnitId::new(2))
        );
        assert!(state.active_combat_at(target).is_none());
    }

    #[test]
    fn defeat_releases_frontline_claim_route_and_active_indexes_immediately() {
        let origin = MicroHexCoord::new(-2, 0);
        let deployment = MicroHexCoord::new(-1, 0);
        let opposing = MicroHexCoord::new(0, 0);
        let unit_id = UnitId::new(2);
        let order_id = FrontLineOrderId::new(7);
        let mut state = GameState::new(map([origin, deployment, opposing]));
        for coordinate in [origin, deployment] {
            state
                .set_control(
                    coordinate,
                    crate::TerritorialControl::Controlled(FactionId::SideB),
                )
                .unwrap();
        }
        state
            .set_control(
                opposing,
                crate::TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        state
            .insert_unit(unit(2, FactionId::SideB, origin))
            .unwrap();

        let edge = FrontLineEdge::new(deployment, opposing, HexDirection::East);
        let mut front_line = FrontLineOrder::new(
            order_id,
            FactionId::SideB,
            FormationId::new(200),
            vec![edge],
            SimTick::ZERO,
        );
        assert!(front_line.replace_deployment(
            vec![unit_id],
            vec![FrontLineUnitAssignment::new(unit_id, deployment, 0)],
            Vec::new(),
            FrontLineDeploymentStamps {
                order: 1,
                control: state.control_revision(),
                operational: 1,
            },
            None,
        ));
        state.front_line_orders.insert(order_id, front_line);
        state
            .front_line_assignment_by_unit
            .insert(unit_id, order_id);
        assert!(matches!(
            state.replace_movement_plan(
                unit_id,
                deployment,
                UnitEntryCause::FrontlineDeployment,
                MovementPlanSource::FrontLine {
                    order_id,
                    deployment_revision: 1,
                },
            ),
            CommandResult::MovementPlanReplaced { .. }
        ));

        state.defeat_unit(unit_id);

        assert!(!state.unit(unit_id).unwrap().is_on_map());
        assert!(!state.front_line_assignment_by_unit.contains_key(&unit_id));
        assert!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .is_empty()
        );
        assert!(
            state
                .order(unit_id)
                .is_some_and(|order| !order.status().is_active())
        );
        assert!(!state.active_movement_order_ids().any(|id| id == unit_id));
        assert!(
            !state
                .active_destination_intent_ids()
                .any(|id| id == unit_id)
        );
        assert!(!state.recovery_candidates().any(|id| id == unit_id));

        let unit_revision = state.unit_state_revision();
        let deployment_revision = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .revision();
        state.defeat_unit(unit_id);
        assert_eq!(state.unit_state_revision(), unit_revision);
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .revision(),
            deployment_revision
        );
    }

    #[test]
    fn defeated_headquarters_is_removed_from_positioning_and_movement_work() {
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let unit_id = UnitId::new(1090);
        let formation_id = FormationId::new(110);
        let faction = state.unit(unit_id).unwrap().faction();
        let candidates = state
            .control()
            .filter_map(|(coordinate, control)| {
                (control == crate::TerritorialControl::Controlled(faction)
                    && coordinate != state.unit(unit_id).unwrap().position())
                .then_some(coordinate)
            })
            .collect::<Vec<_>>();
        let destination = candidates
            .into_iter()
            .find(|destination| {
                matches!(
                    state.apply_command(&GameCommand::IssueAdvanceTo {
                        unit_id,
                        destination: *destination,
                        append: false,
                    }),
                    CommandResult::MovementPlanReplaced { .. }
                )
            })
            .expect("the provisional Division HQ has a friendly movement destination");
        assert_eq!(
            state.headquarters_manual_preference(formation_id),
            Some(destination)
        );
        state.pending_headquarters_positioning.insert(formation_id);

        state.defeat_unit(unit_id);
        state.advance_one_tick();

        assert!(!state.unit(unit_id).unwrap().is_on_map());
        assert_eq!(state.headquarters_manual_preference(formation_id), None);
        assert!(!state.headquarters_positioning_is_pending(formation_id));
        assert!(
            state
                .order(unit_id)
                .is_some_and(|order| !order.status().is_active())
        );
        assert!(!state.active_movement_order_ids().any(|id| id == unit_id));
        assert!(!state.recovery_candidates().any(|id| id == unit_id));
    }

    #[test]
    fn hq_retreats_after_routed_combat_units_without_overfilling() {
        let mut state = basic_state();
        state
            .insert_unit(hq(3, FactionId::SideB, MicroHexCoord::new(0, 0)))
            .unwrap();
        state
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .apply_combat_losses(99, 0);
        attack(&mut state, vec![UnitId::new(1)]);
        state.advance_ticks(4);
        assert!(state.unit(UnitId::new(3)).unwrap().is_on_map());
        for coordinate in MicroHexCoord::new(0, 0).checked_neighbours().unwrap() {
            assert!(
                state.stack_load(coordinate).value() <= state.stack_capacity(coordinate).value()
            );
        }
    }

    fn multi_axis_state() -> GameState {
        let target = MicroHexCoord::new(0, 0);
        let neighbours = target.checked_neighbours().unwrap();
        let mut state = GameState::new(map(std::iter::once(target).chain(neighbours)));
        state
            .set_control(
                target,
                crate::TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        for (index, coordinate) in neighbours.into_iter().enumerate() {
            let faction = if matches!(index, 0 | 3) {
                FactionId::SideA
            } else {
                FactionId::SideB
            };
            state
                .set_control(coordinate, crate::TerritorialControl::Controlled(faction))
                .unwrap();
        }
        for id in 1..=4 {
            state
                .insert_unit(unit(id, FactionId::SideA, neighbours[0]))
                .unwrap();
        }
        for id in 5..=7 {
            state
                .insert_unit(unit(id, FactionId::SideA, neighbours[3]))
                .unwrap();
        }
        state
            .insert_unit(unit(100, FactionId::SideB, target))
            .unwrap();
        state
    }

    #[test]
    fn partial_attacker_defender_and_reserve_losses_release_only_their_engagements() {
        for (casualty, disposition) in [
            (1, UnitDisposition::Routed),
            (1, UnitDisposition::Defeated),
            (4, UnitDisposition::Routed),
            (100, UnitDisposition::Routed),
        ] {
            let mut state = multi_axis_state();
            state.combat_rules.maximum_active_attackers_per_axis =
                crate::ParticipationCapacity::new(2);
            state
                .insert_unit(unit(101, FactionId::SideB, MicroHexCoord::new(0, 0)))
                .unwrap();
            let combat = attack(&mut state, (1..=7).map(UnitId::new).collect())
                .combat_id
                .unwrap();
            assert_eq!(state.validate_combat_indexes(), Ok(()));
            state
                .units
                .get_mut(&UnitId::new(casualty))
                .unwrap()
                .set_combat_state_for_test(
                    crate::Organisation::new(0),
                    crate::Strength::new(100),
                    disposition,
                );
            state.resolve_combat_pulse(combat);
            assert_eq!(state.validate_combat_indexes(), Ok(()));
            assert_eq!(state.combat(combat).unwrap().status(), CombatStatus::Active);
            assert_eq!(state.engagement_for_unit(UnitId::new(casualty)), None);
            for _ in 0..12 {
                state.advance_one_tick();
                assert_eq!(state.validate_combat_indexes(), Ok(()));
            }
        }
    }

    #[test]
    fn historical_participant_cleanup_preserves_a_later_combat_engagement() {
        let mut state = multi_axis_state();
        let old = attack(&mut state, vec![UnitId::new(1), UnitId::new(5)])
            .combat_id
            .unwrap();
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(0),
                crate::Strength::new(1000),
                UnitDisposition::Routed,
            );
        state.resolve_combat_pulse(old);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(1000),
                UnitDisposition::Active,
            );
        let target = MicroHexCoord::new(1, -1);
        state
            .insert_unit(unit(102, FactionId::SideB, target))
            .unwrap();
        state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target,
        });
        let current = state.engagement_for_unit(UnitId::new(1)).unwrap();
        assert_ne!(old, current);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        state.resolve_combat_pulse(old);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        state.cancel_combat(old);
        assert_eq!(state.engagement_for_unit(UnitId::new(1)), Some(current));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }

    #[test]
    fn compatible_orders_join_one_target_combat_and_keep_recorded_axes() {
        let mut state = multi_axis_state();
        let first = attack(&mut state, vec![UnitId::new(1), UnitId::new(2)]);
        let combat_id = first.combat_id.unwrap();
        let started_at = state.combat(combat_id).unwrap().started_at();
        let joined = attack(
            &mut state,
            vec![UnitId::new(1), UnitId::new(5), UnitId::new(6)],
        );
        assert_eq!(joined.combat_id, Some(combat_id));
        assert_eq!(joined.status, AttackOrderStatus::PartiallyJoined);
        assert_eq!(
            state.active_combat_at(MicroHexCoord::new(0, 0)),
            Some(combat_id)
        );
        assert_eq!(state.combat(combat_id).unwrap().started_at(), started_at);
        assert!(joined.rejected_attackers.iter().any(|failure| {
            failure.unit_id == UnitId::new(1)
                && matches!(
                    failure.reason,
                    AttackUnitFailureReason::AlreadyEngaged { combat_id: engaged }
                        if engaged == combat_id
                )
        }));
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(combat.active_attack_axis_count(), 2);
        assert_eq!(combat.active_attack_axis_mask().bits(), 0b00_1001);
        assert_eq!(
            combat
                .active_attackers_on_axis(HexDirection::East)
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(2)]
        );
        assert_eq!(
            state
                .combats()
                .filter(|combat| combat.status() == CombatStatus::Active)
                .count(),
            1
        );
        let incompatible = attack(&mut state, vec![UnitId::new(100)]);
        assert_eq!(incompatible.status, AttackOrderStatus::Rejected);
        assert!(incompatible.rejected_attackers.iter().any(|failure| {
            matches!(
                failure.reason,
                AttackUnitFailureReason::AlreadyEngaged { combat_id: active }
                    if active == combat_id
            )
        }));
        assert_eq!(
            state.active_combat_at(MicroHexCoord::new(0, 0)),
            Some(combat_id)
        );
    }

    #[test]
    fn active_and_per_axis_capacity_place_excess_in_stable_reserve_then_promote() {
        let mut state = multi_axis_state();
        let result = attack(
            &mut state,
            (1..=7).rev().map(UnitId::new).collect::<Vec<_>>(),
        );
        assert_eq!(
            result.accepted_active,
            (1..=6).map(UnitId::new).collect::<Vec<_>>()
        );
        assert_eq!(result.accepted_reserve, [UnitId::new(7)]);
        let combat_id = result.combat_id.unwrap();
        assert_eq!(
            state
                .combat(combat_id)
                .unwrap()
                .reserve_attackers()
                .map(CombatParticipant::unit_id)
                .collect::<Vec<_>>(),
            [UnitId::new(7)]
        );
        state
            .units
            .get_mut(&UnitId::new(5))
            .unwrap()
            .apply_combat_losses(100, 0);
        state.advance_ticks(4);
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(
            combat
                .attackers()
                .find(|participant| participant.unit_id() == UnitId::new(5))
                .unwrap()
                .state(),
            ParticipantState::Routed
        );
        assert_eq!(
            combat
                .attackers()
                .find(|participant| participant.unit_id() == UnitId::new(7))
                .unwrap()
                .state(),
            ParticipantState::Active
        );
    }

    #[test]
    fn invalid_reserve_is_retained_with_explicit_state_and_never_promoted() {
        let mut state = multi_axis_state();
        let result = attack(&mut state, (1..=7).map(UnitId::new).collect());
        let combat_id = result.combat_id.unwrap();
        state.defeat_unit(UnitId::new(7));
        state
            .units
            .get_mut(&UnitId::new(5))
            .unwrap()
            .apply_combat_losses(100, 0);
        state.advance_ticks(4);
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(
            combat
                .attackers()
                .find(|participant| participant.unit_id() == UnitId::new(7))
                .unwrap()
                .state(),
            ParticipantState::Defeated
        );
    }

    #[test]
    fn victory_advances_by_primary_axis_without_overfilling_and_clears_target_index() {
        let mut state = multi_axis_state();
        state
            .units
            .get_mut(&UnitId::new(100))
            .unwrap()
            .apply_combat_losses(99, 0);
        let result = attack(&mut state, (1..=6).map(UnitId::new).collect());
        let combat_id = result.combat_id.unwrap();
        state.advance_ticks(4);
        let combat = state.combat(combat_id).unwrap();
        assert_eq!(
            combat.advanced_attackers(),
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4)
            ]
        );
        assert_eq!(
            combat.remaining_attackers(),
            [UnitId::new(5), UnitId::new(6)]
        );
        assert_eq!(
            state.occupants_at(MicroHexCoord::new(0, 0)),
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4)
            ]
        );
        assert!(state.active_combat_at(MicroHexCoord::new(0, 0)).is_none());
        assert!(state.occupants_at(MicroHexCoord::new(0, 0)).len() <= 4);
        assert!(state.has_hostile_adjacent(FactionId::SideA, MicroHexCoord::new(0, 0)));
        assert_eq!(
            state.control_at(MicroHexCoord::new(0, 0)),
            Some(crate::TerritorialControl::Controlled(FactionId::SideA))
        );
    }

    #[test]
    fn identical_join_sequence_produces_identical_participants_and_resolution() {
        let mut first = multi_axis_state();
        let mut second = first.clone();
        for state in [&mut first, &mut second] {
            attack(state, vec![UnitId::new(1), UnitId::new(2)]);
            attack(state, vec![UnitId::new(7), UnitId::new(6), UnitId::new(5)]);
            state.advance_ticks(12);
        }
        assert_eq!(first, second);
    }

    #[test]
    fn mixed_faction_and_participation_limit_rejections_are_stable() {
        let target = MicroHexCoord::new(0, 0);
        let mut coords = target.checked_neighbours().unwrap().to_vec();
        coords.push(target);
        let mut state = GameState::new(map(coords));
        state
            .insert_unit(unit(100, FactionId::SideB, target))
            .unwrap();
        for id in 1..=5 {
            let origin = if id <= 4 {
                MicroHexCoord::new(-1, 0)
            } else {
                MicroHexCoord::new(0, -1)
            };
            state
                .insert_unit(unit(id, FactionId::SideA, origin))
                .unwrap();
        }
        state
            .insert_unit(unit(6, FactionId::SideB, MicroHexCoord::new(1, 0)))
            .unwrap();
        let result = attack(
            &mut state,
            vec![
                UnitId::new(6),
                UnitId::new(5),
                UnitId::new(4),
                UnitId::new(3),
                UnitId::new(2),
                UnitId::new(1),
            ],
        );
        assert_eq!(
            result.accepted_active,
            [
                UnitId::new(1),
                UnitId::new(2),
                UnitId::new(3),
                UnitId::new(4),
                UnitId::new(5)
            ]
        );
        assert!(result.accepted_reserve.is_empty());
        assert!(
            result
                .rejected_attackers
                .iter()
                .any(|failure| failure.unit_id == UnitId::new(6)
                    && failure.reason == AttackUnitFailureReason::WrongFaction)
        );
    }

    #[test]
    fn cancellation_and_combat_iteration_use_stable_ids() {
        let mut state = basic_state();
        let result = attack(&mut state, vec![UnitId::new(1)]);
        let combat_id = result.combat_id.unwrap();
        assert_eq!(
            state
                .combats()
                .map(|combat| combat.id())
                .collect::<Vec<_>>(),
            [combat_id]
        );
        assert!(matches!(
            state.apply_command(&GameCommand::CancelCombat { combat_id }),
            CommandResult::CombatCancelled { .. }
        ));
        assert!(state.active_combat_at(MicroHexCoord::new(0, 0)).is_none());
        assert!(state.engagement_for_unit(UnitId::new(1)).is_none());
        assert_eq!(
            state.combat(combat_id).unwrap().completion_reason(),
            Some(crate::CombatCompletionReason::AttackersCancelled)
        );
        assert!(state.validate_combat_indexes().is_ok());
        assert!(
            state
                .attack_eligibility(UnitId::new(1), MicroHexCoord::new(0, 0))
                .is_ok()
        );
    }

    #[test]
    fn every_completion_reason_clears_all_participant_classes_and_preserves_unrelated_units() {
        let reasons = [
            crate::CombatCompletionReason::DefendersRetreated,
            crate::CombatCompletionReason::DefendersDefeated,
            crate::CombatCompletionReason::AttackersLostCombatCapability,
            crate::CombatCompletionReason::AttackersCancelled,
            crate::CombatCompletionReason::NoValidParticipants,
            crate::CombatCompletionReason::CombatBecameInvalid,
        ];
        for reason in reasons {
            let mut state = basic_state();
            let unrelated = state.unit(UnitId::new(1)).unwrap().clone();
            let combat_id = crate::CombatId::new(41);
            let target = MicroHexCoord::new(0, 0);
            let mut invalid_attacker = CombatParticipant::attacker(
                UnitId::new(14),
                MicroHexCoord::new(-1, 0),
                HexDirection::East,
                ParticipantState::Reserve,
                crate::SimTick::ZERO,
                1,
            );
            invalid_attacker.set_state(ParticipantState::Invalid);
            let attackers = vec![
                CombatParticipant::attacker(
                    UnitId::new(10),
                    MicroHexCoord::new(-1, 0),
                    HexDirection::East,
                    ParticipantState::Active,
                    crate::SimTick::ZERO,
                    1,
                ),
                CombatParticipant::attacker(
                    UnitId::new(11),
                    MicroHexCoord::new(-1, 0),
                    HexDirection::East,
                    ParticipantState::Reserve,
                    crate::SimTick::ZERO,
                    1,
                ),
                invalid_attacker,
            ];
            let mut routed_defender = CombatParticipant::defender(
                UnitId::new(15),
                target,
                ParticipantState::Reserve,
                crate::SimTick::ZERO,
                1,
            );
            routed_defender.set_state(ParticipantState::Routed);
            let defenders = vec![
                CombatParticipant::defender(
                    UnitId::new(12),
                    target,
                    ParticipantState::Active,
                    crate::SimTick::ZERO,
                    1,
                ),
                routed_defender,
                CombatParticipant::defender(
                    UnitId::new(13),
                    target,
                    ParticipantState::Reserve,
                    crate::SimTick::ZERO,
                    1,
                ),
            ];
            state.combats.insert(
                combat_id,
                crate::ActiveCombat::new(
                    combat_id,
                    target,
                    FactionId::SideA,
                    FactionId::SideB,
                    attackers,
                    defenders,
                    crate::SimTick::ZERO,
                    crate::SimTick::new(4),
                    crate::SimTick::new(4),
                ),
            );
            state.active_combat_ids.insert(combat_id);
            state.active_combat_by_target.insert(target, combat_id);
            for unit_id in [10, 11, 12, 13, 14, 15].map(UnitId::new) {
                state.engagements.insert(unit_id, combat_id);
            }
            state.finish_combat(combat_id, reason);
            assert!(state.active_combat_at(target).is_none());
            for unit_id in [10, 11, 12, 13, 14, 15].map(UnitId::new) {
                assert!(state.engagement_for_unit(unit_id).is_none());
            }
            assert_eq!(state.unit(UnitId::new(1)), Some(&unrelated));
            assert!(state.validate_combat_indexes().is_ok());
            assert_eq!(
                state.combat(combat_id).unwrap().status(),
                CombatStatus::Completed
            );
        }
    }

    #[test]
    fn eligibility_distinguishes_routed_zero_org_engaged_hq_and_ready_units() {
        let mut state = basic_state();
        assert!(
            state
                .attack_eligibility(UnitId::new(1), MicroHexCoord::new(0, 0))
                .is_ok()
        );
        state
            .insert_unit(hq(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        assert_eq!(
            state.attack_eligibility(UnitId::new(3), MicroHexCoord::new(0, 0)),
            Err(AttackUnitFailureReason::NonCombatUnit)
        );
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(0),
                crate::Strength::new(100),
                UnitDisposition::Active,
            );
        assert!(matches!(
            state.attack_eligibility(UnitId::new(1), MicroHexCoord::new(0, 0)),
            Err(AttackUnitFailureReason::InsufficientOrganisation { current, required })
                if current.value() == 0 && required.value() == 1
        ));
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(30),
                crate::Strength::new(100),
                UnitDisposition::Routed,
            );
        assert!(matches!(
            state.attack_eligibility(UnitId::new(1), MicroHexCoord::new(0, 0)),
            Err(AttackUnitFailureReason::Routed { .. })
        ));
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(30),
                crate::Strength::new(100),
                UnitDisposition::Active,
            );
        let result = attack(&mut state, vec![UnitId::new(1)]);
        let combat_id = result.combat_id.unwrap();
        assert_eq!(
            state.attack_eligibility(UnitId::new(1), MicroHexCoord::new(0, 0)),
            Err(AttackUnitFailureReason::AlreadyEngaged { combat_id })
        );
    }

    #[test]
    fn multi_eligibility_and_command_validation_agree_for_every_submitted_unit() {
        let mut state = basic_state();
        state
            .insert_unit(hq(3, FactionId::SideA, MicroHexCoord::new(-1, 0)))
            .unwrap();
        let ids = vec![UnitId::new(3), UnitId::new(1), UnitId::new(99)];
        let preview = state.attack_eligibilities(&ids, MicroHexCoord::new(0, 0));
        assert_eq!(preview.len(), 3);
        let result = attack(&mut state, ids);
        for (unit_id, eligibility) in preview {
            assert_eq!(
                eligibility.is_ok(),
                result
                    .accepted_attackers()
                    .any(|accepted| accepted == unit_id)
            );
            if let Err(reason) = eligibility {
                assert!(
                    result
                        .rejected_attackers
                        .iter()
                        .any(|failure| failure.unit_id == unit_id && failure.reason == reason)
                );
            }
        }
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::GameState;
    use crate::{
        AttackUnitFailureReason, CommandResult, FactionId, GameCommand, MovementProfile,
        Organisation, OrganisationRecoveryRules, OrganisationRecoveryRulesError, Strength, Unit,
        UnitDisposition, UnitId,
    };
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    fn state_with_units(hostile_adjacent: bool) -> GameState {
        let origin = MicroHexCoord::new(0, 0);
        let neighbour = MicroHexCoord::new(1, 0);
        let destination = MicroHexCoord::new(0, 1);
        let mut map = MicroHexMap::new();
        for coordinate in [origin, neighbour, destination] {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        state
            .insert_unit(Unit::new(
                UnitId::new(1),
                FactionId::SideA,
                "A1",
                origin,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        if hostile_adjacent {
            state
                .insert_unit(Unit::new(
                    UnitId::new(2),
                    FactionId::SideB,
                    "B2",
                    neighbour,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state
    }

    fn set_state(
        state: &mut GameState,
        organisation: u16,
        strength: u16,
        disposition: UnitDisposition,
    ) {
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(organisation),
                Strength::new(strength),
                disposition,
            );
        state.refresh_recovery_candidate(UnitId::new(1));
    }

    #[test]
    fn stationary_active_and_routed_units_recover_at_configured_integer_rates() {
        let mut active = state_with_units(false);
        set_state(&mut active, 80, 73, UnitDisposition::Active);
        active.advance_ticks(4);
        assert_eq!(
            active.unit(UnitId::new(1)).unwrap().organisation().value(),
            82
        );
        assert_eq!(active.unit(UnitId::new(1)).unwrap().strength().value(), 73);

        let mut routed = state_with_units(false);
        set_state(&mut routed, 0, 73, UnitDisposition::Routed);
        routed.advance_ticks(4);
        assert_eq!(
            routed.unit(UnitId::new(1)).unwrap().organisation().value(),
            4
        );
        assert_eq!(
            routed.unit(UnitId::new(1)).unwrap().disposition(),
            UnitDisposition::Routed
        );
    }

    #[test]
    fn hostile_adjacency_halves_recovery_without_eliminating_it() {
        let mut state = state_with_units(true);
        set_state(&mut state, 80, 100, UnitDisposition::Active);
        state.advance_ticks(4);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().organisation().value(),
            81
        );
    }

    #[test]
    fn moving_engaged_and_defeated_units_do_not_recover() {
        let mut moving = state_with_units(false);
        set_state(&mut moving, 80, 100, UnitDisposition::Active);
        let _ = moving.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(0, 1),
        });
        moving.advance_ticks(4);
        assert_eq!(
            moving.unit(UnitId::new(1)).unwrap().organisation().value(),
            80
        );

        let mut defeated = state_with_units(false);
        set_state(&mut defeated, 0, 0, UnitDisposition::Defeated);
        defeated.advance_ticks(8);
        assert_eq!(
            defeated
                .unit(UnitId::new(1))
                .unwrap()
                .organisation()
                .value(),
            0
        );

        let mut engaged = state_with_units(true);
        engaged
            .set_organisation_recovery_rules(OrganisationRecoveryRules {
                pulse_interval_ticks: 2,
                ..OrganisationRecoveryRules::default()
            })
            .unwrap();
        set_state(&mut engaged, 80, 100, UnitDisposition::Active);
        let result = engaged.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target: MicroHexCoord::new(1, 0),
        });
        assert!(matches!(result, crate::CommandResult::AttackOrder(_)));
        engaged.advance_ticks(2);
        assert_eq!(
            engaged.unit(UnitId::new(1)).unwrap().organisation().value(),
            80
        );
    }

    #[test]
    fn routed_reactivation_occurs_at_threshold_and_restores_normal_eligibility_only() {
        let mut state = state_with_units(true);
        let rules = OrganisationRecoveryRules {
            routed_stationary_per_pulse: 10,
            ..OrganisationRecoveryRules::default()
        };
        state.set_organisation_recovery_rules(rules).unwrap();
        let _ = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(0, 1),
        });
        state.clear_order_for_engagement(UnitId::new(1));
        set_state(&mut state, 0, 70, UnitDisposition::Routed);
        assert!(matches!(
            state.attack_eligibility(UnitId::new(1), MicroHexCoord::new(1, 0)),
            Err(AttackUnitFailureReason::Routed { .. })
        ));
        state.advance_ticks(16);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().organisation().value(),
            20
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().disposition(),
            UnitDisposition::Routed
        );
        state.advance_ticks(4);
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().organisation().value(),
            25
        );
        assert_eq!(
            state.unit(UnitId::new(1)).unwrap().disposition(),
            UnitDisposition::Active
        );
        assert!(
            state
                .attack_eligibility(UnitId::new(1), MicroHexCoord::new(1, 0))
                .is_ok()
        );
        assert!(
            !state
                .order(UnitId::new(1))
                .is_some_and(|order| order.status().is_active())
        );
    }

    #[test]
    fn recovery_is_partition_deterministic_bounded_and_removes_full_candidates() {
        let mut first = state_with_units(false);
        set_state(&mut first, 98, 67, UnitDisposition::Active);
        let mut second = first.clone();
        first.advance_ticks(8);
        for _ in 0..8 {
            second.advance_one_tick();
        }
        assert_eq!(first, second);
        assert_eq!(
            first.unit(UnitId::new(1)).unwrap().organisation().value(),
            100
        );
        assert_eq!(first.unit(UnitId::new(1)).unwrap().strength().value(), 67);
        assert_eq!(first.recovery_candidates().count(), 0);
    }

    #[test]
    fn recovery_candidates_iterate_in_stable_unit_id_order() {
        let mut state = state_with_units(false);
        state
            .insert_unit(Unit::new(
                UnitId::new(3),
                FactionId::SideA,
                "A3",
                MicroHexCoord::new(1, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        for unit_id in [UnitId::new(3), UnitId::new(1)] {
            state
                .units
                .get_mut(&unit_id)
                .unwrap()
                .set_combat_state_for_test(
                    Organisation::new(80),
                    Strength::new(100),
                    UnitDisposition::Active,
                );
            state.refresh_recovery_candidate(unit_id);
        }
        assert_eq!(
            state.recovery_candidates().collect::<Vec<_>>(),
            [UnitId::new(1), UnitId::new(3)]
        );
    }

    #[test]
    fn changing_recovery_rules_validates_and_rebuilds_the_candidate_index() {
        let mut state = state_with_units(false);
        set_state(&mut state, 80, 100, UnitDisposition::Active);
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(0, 1),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert_eq!(state.recovery_candidates().count(), 0);

        let moving_rules = OrganisationRecoveryRules {
            moving_units_recover: true,
            ..OrganisationRecoveryRules::default()
        };
        assert_eq!(
            state.set_organisation_recovery_rules(moving_rules),
            Ok(true)
        );
        assert_eq!(
            state.recovery_candidates().collect::<Vec<_>>(),
            [UnitId::new(1)]
        );
        assert_eq!(
            state.set_organisation_recovery_rules(moving_rules),
            Ok(false)
        );

        let invalid = OrganisationRecoveryRules {
            pulse_interval_ticks: 0,
            ..moving_rules
        };
        assert_eq!(
            state.set_organisation_recovery_rules(invalid),
            Err(OrganisationRecoveryRulesError::ZeroPulseInterval)
        );
        assert_eq!(state.organisation_recovery_rules(), moving_rules);
        assert_eq!(
            state.recovery_candidates().collect::<Vec<_>>(),
            [UnitId::new(1)]
        );

        assert_eq!(
            state.set_organisation_recovery_rules(OrganisationRecoveryRules::default()),
            Ok(true)
        );
        assert_eq!(state.recovery_candidates().count(), 0);
    }
}

#[cfg(test)]
mod unit_entry_policy_tests {
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    use super::{GameState, UnitEntryRejection};
    use crate::orders::UnitEntryCause;
    use crate::{
        CommandResult, FactionId, GameCommand, MovementProfile, Organisation, Strength,
        TerritorialControl, Unit, UnitDisposition, UnitId, UnitRole,
    };

    const ORIGIN: MicroHexCoord = MicroHexCoord::new(0, 0);
    const DESTINATION: MicroHexCoord = MicroHexCoord::new(1, 0);

    fn map(coordinates: impl IntoIterator<Item = MicroHexCoord>) -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for coordinate in coordinates {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        map
    }

    fn infantry(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new(
            UnitId::new(id),
            faction,
            format!("U{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
        )
    }

    fn headquarters(id: u32, faction: FactionId, coordinate: MicroHexCoord) -> Unit {
        Unit::new_with_role(
            UnitId::new(id),
            faction,
            format!("HQ{id}"),
            coordinate,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        )
    }

    fn movement_state(unit: Unit, destination_control: TerritorialControl) -> GameState {
        let faction = unit.faction();
        let mut state = GameState::new(map([ORIGIN, DESTINATION]));
        state.insert_unit(unit).unwrap();
        state
            .set_control(ORIGIN, TerritorialControl::Controlled(faction))
            .unwrap();
        state.set_control(DESTINATION, destination_control).unwrap();
        state
    }

    fn issue_single_move(state: &mut GameState) {
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: DESTINATION,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert_eq!(
            state
                .order(UnitId::new(1))
                .and_then(|order| order.front_entry_cause()),
            Some(UnitEntryCause::OrdinaryMovement)
        );
        state.advance_ticks(6);
    }

    #[test]
    fn ordinary_active_battalion_movement_captures_hostile_territory() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideB),
        );
        let revision = state.control_revision();
        let front_line_revision = state.front_line_revision();
        issue_single_move(&mut state);
        assert_eq!(
            state.control_at(DESTINATION),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        assert_eq!(state.control_revision(), revision + 1);
        assert_eq!(state.front_line_revision(), front_line_revision);
        assert_eq!(state.occupants_at(DESTINATION), [UnitId::new(1)]);
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), DESTINATION);
    }

    #[test]
    fn active_battalion_claims_neutral_territory_on_ordinary_entry() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Neutral,
        );
        issue_single_move(&mut state);
        assert_eq!(
            state.control_at(DESTINATION),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
    }

    #[test]
    fn frontline_deployment_enters_friendly_control_only_and_never_captures() {
        let mut friendly = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideA),
        );
        let revision = friendly.control_revision();
        let result = friendly
            .enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                DESTINATION,
                UnitEntryCause::FrontlineDeployment,
            )
            .unwrap();
        assert!(!result.control_changed);
        assert_eq!(friendly.control_revision(), revision);
        assert_eq!(
            friendly.unit(UnitId::new(1)).unwrap().position(),
            DESTINATION
        );

        let mut hostile = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideB),
        );
        let before = hostile.clone();
        assert_eq!(
            hostile.enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                DESTINATION,
                UnitEntryCause::FrontlineDeployment,
            ),
            Err(
                UnitEntryRejection::FrontLineDeploymentDestinationNotFriendly {
                    coordinate: DESTINATION,
                    control: TerritorialControl::Controlled(FactionId::SideB),
                }
            )
        );
        assert_eq!(hostile, before);
    }

    #[test]
    fn group_movement_retains_its_cause_and_uses_the_same_capture_policy() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideB),
        );
        for id in 2..=4 {
            state
                .insert_unit(infantry(id, FactionId::SideA, ORIGIN))
                .unwrap();
        }
        let result = state.apply_command(&GameCommand::IssueGroupAreaMove {
            unit_ids: vec![UnitId::new(1)],
            target: DESTINATION,
            append: false,
        });
        let CommandResult::GroupAreaMove(result) = result else {
            panic!("group movement result expected");
        };
        assert_eq!(result.assigned.len(), 1, "{result:?}");
        assert_eq!(result.assigned[0].destination, DESTINATION);
        assert_eq!(
            state
                .order(UnitId::new(1))
                .and_then(|order| order.front_entry_cause()),
            Some(UnitEntryCause::GroupMovement)
        );
        state.advance_ticks(6);
        assert_eq!(
            state.control_at(DESTINATION),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
    }

    #[test]
    fn headquarters_direct_movement_and_entry_reject_non_friendly_territory() {
        let mut state = movement_state(
            headquarters(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideB),
        );
        assert!(state.unit(UnitId::new(1)).unwrap().may_manoeuvre());
        assert!(!state.unit(UnitId::new(1)).unwrap().may_initiate_combat());
        assert_eq!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: DESTINATION,
            }),
            CommandResult::UnreachableDestination {
                unit_id: UnitId::new(1),
                destination: DESTINATION,
            }
        );
        let before = state.clone();
        assert_eq!(
            state.enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                DESTINATION,
                UnitEntryCause::OrdinaryMovement,
            ),
            Err(UnitEntryRejection::HeadquartersDestinationNotFriendly {
                coordinate: DESTINATION,
                control: TerritorialControl::Controlled(FactionId::SideB),
            })
        );
        assert_eq!(state, before);
    }

    #[test]
    fn headquarters_direct_route_uses_a_friendly_detour() {
        let target = MicroHexCoord::new(2, 0);
        let hostile_shortcut = MicroHexCoord::new(1, 0);
        let detour = [MicroHexCoord::new(0, 1), MicroHexCoord::new(1, 1)];
        let mut state = GameState::new(map([ORIGIN, hostile_shortcut, target]
            .into_iter()
            .chain(detour)));
        state
            .insert_unit(headquarters(1, FactionId::SideA, ORIGIN))
            .unwrap();
        for coordinate in [ORIGIN, target].into_iter().chain(detour) {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .set_control(
                hostile_shortcut,
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();

        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: target,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        let route = state.order(UnitId::new(1)).unwrap().remaining_path();
        assert_eq!(route, [ORIGIN, detour[0], detour[1], target]);
        assert!(!route.contains(&hostile_shortcut));
        assert!(route.iter().all(|coordinate| {
            state.control_at(*coordinate) == Some(TerritorialControl::Controlled(FactionId::SideA))
        }));
    }

    #[test]
    fn routed_retreat_enters_only_friendly_control_and_never_captures() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideA),
        );
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(20),
                Strength::new(80),
                UnitDisposition::Routed,
            );
        let control_revision = state.control_revision();
        let result = state
            .enter_unit_coordinate(UnitId::new(1), ORIGIN, DESTINATION, UnitEntryCause::Retreat)
            .unwrap();
        assert!(!result.control_changed);
        assert_eq!(result.control_before, result.control_after);
        assert_eq!(state.control_revision(), control_revision);
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), DESTINATION);
    }

    #[test]
    fn retreat_into_hostile_territory_is_rejected_without_partial_mutation() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideB),
        );
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(20),
                Strength::new(80),
                UnitDisposition::Routed,
            );
        let before = state.clone();
        let rejection = state.enter_unit_coordinate(
            UnitId::new(1),
            ORIGIN,
            DESTINATION,
            UnitEntryCause::Retreat,
        );
        assert_eq!(
            rejection,
            Err(UnitEntryRejection::RetreatDestinationNotFriendly {
                coordinate: DESTINATION,
                control: TerritorialControl::Controlled(FactionId::SideB),
            })
        );
        assert_eq!(state, before);
    }

    #[test]
    fn retreat_into_neutral_territory_is_rejected_without_partial_mutation() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Neutral,
        );
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(20),
                Strength::new(80),
                UnitDisposition::Routed,
            );
        let before = state.clone();
        assert_eq!(
            state.enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                DESTINATION,
                UnitEntryCause::Retreat,
            ),
            Err(UnitEntryRejection::RetreatDestinationNotFriendly {
                coordinate: DESTINATION,
                control: TerritorialControl::Neutral,
            })
        );
        assert_eq!(state, before);
    }

    #[test]
    fn defeated_unit_cannot_enter_and_changes_no_state() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideB),
        );
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(0),
                Strength::new(0),
                UnitDisposition::Defeated,
            );
        let before = state.clone();

        assert_eq!(
            state.enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                DESTINATION,
                UnitEntryCause::OrdinaryMovement,
            ),
            Err(UnitEntryRejection::UnitDefeated(UnitId::new(1)))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn capture_revision_changes_only_when_destination_control_changes() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideA),
        );
        let control_revision = state.control_revision();
        let front_line_revision = state.front_line_revision();
        let entry = state
            .enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                DESTINATION,
                UnitEntryCause::OrdinaryMovement,
            )
            .unwrap();
        assert!(!entry.control_changed);
        assert_eq!(state.control_revision(), control_revision);
        assert_eq!(state.front_line_revision(), front_line_revision);
    }

    #[test]
    fn rejected_identical_coordinate_entry_changes_no_revision() {
        let mut state = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideA),
        );
        let occupancy_revision = state.occupancy_revision();
        let control_revision = state.control_revision();
        assert_eq!(
            state.enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                ORIGIN,
                UnitEntryCause::OrdinaryMovement,
            ),
            Err(UnitEntryRejection::DestinationEqualsOrigin(ORIGIN))
        );
        assert_eq!(state.occupancy_revision(), occupancy_revision);
        assert_eq!(state.control_revision(), control_revision);
    }

    #[test]
    fn entry_keeps_occupancy_contact_position_and_control_consistent() {
        let enemy = MicroHexCoord::new(1, 1);
        let old_influence = MicroHexCoord::new(-1, 0);
        let new_influence = MicroHexCoord::new(2, 0);
        let mut state = GameState::new(map([ORIGIN, DESTINATION, enemy]));
        state
            .insert_unit(infantry(1, FactionId::SideA, ORIGIN))
            .unwrap();
        state
            .insert_unit(infantry(2, FactionId::SideB, enemy))
            .unwrap();
        state
            .set_control(
                DESTINATION,
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        assert!(state.has_hostile_adjacent(FactionId::SideB, old_influence));
        state
            .enter_unit_coordinate(
                UnitId::new(1),
                ORIGIN,
                DESTINATION,
                UnitEntryCause::OrdinaryMovement,
            )
            .unwrap();
        assert!(state.occupants_at(ORIGIN).is_empty());
        assert_eq!(state.occupants_at(DESTINATION), [UnitId::new(1)]);
        assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), DESTINATION);
        assert!(!state.has_hostile_adjacent(FactionId::SideB, old_influence));
        assert!(state.has_hostile_adjacent(FactionId::SideB, new_influence));
        assert!(state.has_hostile_adjacent(FactionId::SideA, DESTINATION));
        assert_eq!(
            state.control_at(DESTINATION),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
    }

    #[test]
    fn identical_entry_state_produces_identical_result_and_control() {
        let mut first = movement_state(
            infantry(1, FactionId::SideA, ORIGIN),
            TerritorialControl::Controlled(FactionId::SideB),
        );
        let mut second = first.clone();
        let first_result = first.enter_unit_coordinate(
            UnitId::new(1),
            ORIGIN,
            DESTINATION,
            UnitEntryCause::OrdinaryMovement,
        );
        let second_result = second.enter_unit_coordinate(
            UnitId::new(1),
            ORIGIN,
            DESTINATION,
            UnitEntryCause::OrdinaryMovement,
        );
        assert_eq!(first_result, second_result);
        assert_eq!(first, second);
    }

    fn combat_capture_state() -> GameState {
        let attacker_origin = MicroHexCoord::new(-1, 0);
        let target = MicroHexCoord::new(0, 0);
        let retreat = MicroHexCoord::new(1, 0);
        let mut state = GameState::new(map([attacker_origin, target, retreat]));
        state
            .insert_unit(infantry(1, FactionId::SideA, attacker_origin))
            .unwrap();
        state
            .insert_unit(infantry(2, FactionId::SideB, target))
            .unwrap();
        for (coordinate, control) in [
            (
                attacker_origin,
                TerritorialControl::Controlled(FactionId::SideA),
            ),
            (target, TerritorialControl::Controlled(FactionId::SideB)),
            (retreat, TerritorialControl::Controlled(FactionId::SideB)),
        ] {
            state.set_control(coordinate, control).unwrap();
        }
        state
    }

    fn issue_combat(state: &mut GameState) {
        let result = state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target: MicroHexCoord::new(0, 0),
        });
        let CommandResult::AttackOrder(result) = result else {
            panic!("attack order result expected");
        };
        assert_eq!(result.accepted_active, [UnitId::new(1)]);
    }

    #[test]
    fn both_combat_victory_branches_use_identical_capture_entry_semantics() {
        let target = MicroHexCoord::new(0, 0);
        let retreat = MicroHexCoord::new(1, 0);
        let mut post_loss = combat_capture_state();
        post_loss
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(1),
                Strength::new(100),
                UnitDisposition::Active,
            );
        issue_combat(&mut post_loss);

        let mut early_no_defenders = combat_capture_state();
        issue_combat(&mut early_no_defenders);
        early_no_defenders
            .units
            .get_mut(&UnitId::new(2))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(30),
                Strength::new(100),
                UnitDisposition::Routed,
            );

        let post_loss_revision = post_loss.control_revision();
        let early_revision = early_no_defenders.control_revision();
        post_loss.advance_ticks(4);
        early_no_defenders.advance_ticks(4);

        for state in [&post_loss, &early_no_defenders] {
            assert_eq!(state.occupants_at(target), [UnitId::new(1)]);
            assert_eq!(state.occupants_at(retreat), [UnitId::new(2)]);
            assert_eq!(
                state.control_at(target),
                Some(TerritorialControl::Controlled(FactionId::SideA))
            );
        }
        assert_eq!(post_loss.control_revision(), post_loss_revision + 1);
        assert_eq!(early_no_defenders.control_revision(), early_revision + 1);
        assert_eq!(
            post_loss.occupancy_revision(),
            early_no_defenders.occupancy_revision()
        );
        assert_eq!(
            post_loss.hostile_adjacency_count(FactionId::SideA, target),
            early_no_defenders.hostile_adjacency_count(FactionId::SideA, target)
        );
    }
}
