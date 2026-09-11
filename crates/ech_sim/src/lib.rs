#![forbid(unsafe_code)]

//! Authoritative runtime simulation state for Project Echelon.

mod breakthrough;
mod clock;
mod combat;
mod contact;
mod control;
mod diagnostics;
mod frontline;
mod headquarters;
mod movement;
mod offensive;
mod offensive_reserves;
mod oob;
mod orders;
mod recovery;
mod scenario;
mod state;
mod unit;

pub use breakthrough::{
    OffensiveBreach, OffensiveBreachId, OffensiveBreachPhase, OffensiveBreachReason,
    OffensiveBreakthroughs, OffensiveCommitmentObservation, OffensiveCommitmentReason,
    OffensiveExploitationCommitment, OffensiveExploitationHaltReason, OffensiveExploitationState,
};
pub use clock::{
    CalendarMoment, InvalidEpochError, MINUTES_PER_SIMULATION_TICK, SimClock, SimEpoch, SimTick,
};
pub use combat::{
    ActiveCombat, AdvanceIntent, AttackAxisMask, AttackEligibility, AttackOrderResult,
    AttackOrderStatus, AttackParticipation, AttackRejection, AttackUnitFailure,
    AttackUnitFailureReason, AutomaticAdvancePolicy, BasisPoints, CombatCompletionReason, CombatId,
    CombatParticipant, CombatProfile, CombatProfileId, CombatRules, CombatStatus, HexDirection,
    Organisation, ParticipantState, ParticipationCapacity, Strength, UnitDisposition,
};
pub use contact::{ContactFrictionRule, ContactIndex, PROVISIONUAL_CONTACT_FRICTION_TICKS};
pub use control::{AbsentControlCoordinate, TerritorialControl};
pub use diagnostics::SimulationWorkDiagnostics;
pub(crate) use diagnostics::WorkMetric;
pub use frontline::boundary_anchor::{FrontBoundaryAnchor, FrontSealingBoundary};
pub use frontline::component_validation::FrontComponentFailureReason;
pub use frontline::contact_audit::{
    FrontContactAudit, FrontContactObservation, FrontContactOmission,
};
pub use frontline::topology::{
    EffectiveFrontageTopology, FrontComponent, FrontComponentId, FrontComponentInterior,
    FrontComponentKind, FrontComponentSector, FrontTopologyChange,
};
pub use frontline::{
    BoundaryDeviation, BoundaryDisplacement, BoundaryEndpoint, EffectiveFrontLineResult,
    EffectiveFrontLineUnresolvedReason, FrontLineCommandResult, FrontLineCoverage,
    FrontLineCoverageLevel, FrontLineDeployment, FrontLineDeploymentPolicyVersion, FrontLineEdge,
    FrontLineOrder, FrontLineOrderId, FrontLineProjectionPolicy, FrontLineProjectionPolicyError,
    FrontLineProjectionPolicyVersion, FrontLineProjectionTieBreak, FrontLineRejection,
    FrontLineSectorIntent, FrontLineSectorPartition, FrontLineSectorPartitionError,
    FrontLineSectorPartitionPolicy, FrontLineSectorPartitionPolicyVersion,
    FrontLineSectorPartitionTieBreak, FrontLineSubordinateSector, FrontLineSubordinateStrength,
    FrontLineUnitAssignment, FrontLineUnitDeployment, FrontLineUnitDeploymentStatus,
    PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT_MICRO_HEXES,
    PROTOTYPE_FRONT_LINE_LOCAL_DISPLACEMENT_MICRO_HEXES, PhysicalBoundaryEdge, TerritorialBoundary,
    partition_front_line_frontage, validate_front_line_edges,
};
pub use headquarters::{
    HeadquartersDistanceBand, HeadquartersPositioningDecision, HeadquartersPositioningDiagnostic,
    HeadquartersPositioningOutcome, HeadquartersPositioningPolicy, HeadquartersResponsibility,
};
pub use movement::{
    AdvanceRoutePlan, DEFAULT_PLANNING_HORIZON, InvalidDestinationReason, MovementProfile,
    MovementQueryError, PlannedAdvanceRoute, PlannedRoute, ReachableArea, RoutePlan, TravelTicks,
    UNBOUNDED_ROUTE_HORIZON, plan_advance_route, plan_advance_route_from, plan_route,
    plan_route_from, reachable_area,
};
pub(crate) use movement::{
    projected_advance_reachable_area_from, reachable_area_from, reachable_friendly_area_from,
};
pub use oob::{
    CorpsCreationRejection, CorpsCreationResult, FormationCapabilities, FormationId, FormationKind,
    FormationProvenance, FormationRecord, HeadquartersRequirement, OobStructuralPolicy,
    OobValidationError, OperationalAssignment, OrderOfBattle, OrderOfBattleDefinition,
    headquarters_requirement,
};
pub use orders::{
    ActiveRouteLeg, CommandResult, DestinationIntent, DestinationIntentCancellationReason,
    DestinationIntentFailureReason, DestinationIntentSource, DestinationIntentStatus, GameCommand,
    GroupAreaMoveResult, GroupUnitAssignment, GroupUnitFailure, GroupUnitFailureReason,
    InvalidWaypointReason, MovementBlockReason, MovementOrder, MovementPlan, MovementPlanSource,
    MovementWaypoint, OrderStatus, UnitEntryCause,
};
pub use recovery::{
    OrganisationRecoveryContext, OrganisationRecoveryRules, OrganisationRecoveryRulesError,
    RecoveryTerritorialModifier,
};
pub use scenario::{
    ProvisionalScenarioError, build_provisional_scenario, install_provisional_front_lines,
};
pub use state::{
    CombatIndexInvariantError, DestinationIntentIndexInvariantError, GameState,
    GroupAreaMoveConfig, MAX_UNITS_PER_HEX, MovementOrderIndexInvariantError, TickOutcome,
    UnitEntryRejection, UnitEntryResult, UnitPlacementError,
};
pub use unit::{FactionId, StackCapacity, StackCost, StackLoad, Unit, UnitId, UnitRole};

pub use offensive::{
    EnemyStrengthEstimate, FriendlyAttackEstimate, OffensiveDecisionReason, OffensiveExecution,
    OffensiveExecutionAction, OffensiveExecutionPhase, OffensiveExposure, OffensiveLocalDecision,
    OffensiveLocalRole, OffensiveParticipant, OffensiveParticipantStatus, OffensivePlan,
    OffensivePlanBlockReason, OffensivePlanCommandResult, OffensivePlanId, OffensivePlanPreview,
    OffensivePlanRejection, OffensivePlanStatus, OffensivePlannerRules, OffensivePosture,
    validate_offensive_objective,
};
pub use offensive_reserves::{
    OffensiveExploitationPolicy, OffensiveOperationalRules, OffensiveReservePolicy,
    OffensiveReserves,
};

#[cfg(test)]
mod tests {
    #[test]
    fn simulation_manifest_has_no_bevy_dependency() {
        assert!(!include_str!("../Cargo.toml").contains("bevy"));
    }
}
