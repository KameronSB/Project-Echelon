#![forbid(unsafe_code)]

//! Authoritative runtime simulation state for Project Echelon.

mod clock;
mod combat;
mod contact;
mod control;
mod frontline;
mod headquarters;
mod movement;
mod oob;
mod orders;
mod recovery;
mod scenario;
mod state;
mod unit;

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
    PhysicalBoundaryEdge, TerritorialBoundary, partition_front_line_frontage,
    validate_front_line_edges,
};
pub use headquarters::{HeadquartersDistanceBand, HeadquartersPositioningPolicy};
pub use movement::{
    DEFAULT_PLANNING_HORIZON, InvalidDestinationReason, MovementProfile, MovementQueryError,
    PlannedRoute, ReachableArea, RoutePlan, TravelTicks, UNBOUNDED_ROUTE_HORIZON, plan_route,
    plan_route_from, reachable_area,
};
pub use oob::{
    CorpsCreationRejection, CorpsCreationResult, FormationCapabilities, FormationId, FormationKind,
    FormationProvenance, FormationRecord, HeadquartersRequirement, OobStructuralPolicy,
    OobValidationError, OperationalAssignment, OrderOfBattle, OrderOfBattleDefinition,
    headquarters_requirement,
};
pub use orders::{
    ActiveRouteLeg, CommandResult, GameCommand, GroupAreaMoveResult, GroupUnitAssignment,
    GroupUnitFailure, GroupUnitFailureReason, InvalidWaypointReason, MovementBlockReason,
    MovementOrder, MovementPlan, MovementPlanSource, MovementWaypoint, OrderStatus, UnitEntryCause,
};
pub use recovery::{
    OrganisationRecoveryContext, OrganisationRecoveryRules, OrganisationRecoveryRulesError,
    RecoveryTerritorialModifier,
};
pub use scenario::{
    ProvisionalScenarioError, build_provisional_scenario, install_provisional_front_lines,
};
pub use state::{
    CombatIndexInvariantError, GameState, GroupAreaMoveConfig, MAX_UNITS_PER_HEX,
    MovementOrderIndexInvariantError, TickOutcome, UnitEntryRejection, UnitEntryResult,
    UnitPlacementError,
};
pub use unit::{FactionId, StackCapacity, StackCost, StackLoad, Unit, UnitId, UnitRole};

#[cfg(test)]
mod tests {
    #[test]
    fn simulation_manifest_has_no_bevy_dependency() {
        assert!(!include_str!("../Cargo.toml").contains("bevy"));
    }
}
