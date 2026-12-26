#![forbid(unsafe_code)]

//! Authoritative runtime simulation state for Project Echelon.

mod battle_group_supply_demo;
pub use battle_group_supply_demo::*;
mod battalion;
mod battle_groups;
pub use battalion::{ArtilleryDefinition, BattalionDefinition, BattalionType, SupportDefinition};
pub use state::artillery::{
    ArtilleryPhase, ArtilleryStatus, ArtilleryWork, FireSupportPolicy, FireSupportReport,
};
pub use state::engineering::AirDefenceStatus;
pub use state::support::{CombatSupportReport, SupportStatus};
mod breakthrough;
pub use battle_groups::*;
mod clock;
mod cohesion;
pub use cohesion::{
    CoverageAssignment, FrontageCoverageCondition, FrontageCoverageObservation,
    FrontageCoverageRules, FrontageCoverageWindow, OffensiveFrontageSafety,
    OperationalReintegrationDecision, OperationalUnitDiagnostic, PhysicalFrontageObservation,
    PhysicalFrontagePosition, PhysicalFrontageReason,
};
mod combat;
mod handoff;
pub use handoff::*;
mod commanders;
pub use commanders::*;
mod command_authority;
pub use command_authority::*;
mod contact;
mod containment;
pub use containment::{
    FrontageMission, FrontageMissionId, FrontageMissionKind, FrontageMissionPreview,
    FrontageMissionReason, FrontageMissionRejection, FrontageMissionRequest, FrontageMissionResult,
    FrontageMissionStatus,
};
pub use state::operation_recovery::{
    OffensiveRecoveryAction, OffensiveRecoveryBlocker, OffensiveRecoveryBlockerKind,
    OffensiveRecoveryPreview, OffensiveRecoveryRejection, OffensiveRecoveryResult,
    OffensiveRecoveryStamp, OffensiveRecoveryStatus,
};
mod control;
mod production;
pub use production::*;
mod countries;
pub use countries::*;
mod defensive;
mod defensive_encounter;
pub use defensive_encounter::{
    DefensiveEncounter, DefensiveEncounterCase, DefensiveEncounterObservation,
    EncounterUnitObservation, build_defensive_encounter, observe_defensive_encounter,
};
mod equipment;
pub use equipment::*;
pub use state::allocation::*;
mod formation_templates;
pub use formation_templates::*;
mod free_play;
pub use free_play::*;
mod fallback;
pub use fallback::*;
mod diagnostics;
mod frontline;
mod frontline_objective;
pub use frontline_objective::*;
pub use state::{
    FormationAdvanceReview, PlayerMarchBatch, TacticalAdvanceMode, TacticalCapability,
};
mod objective_observation;
pub use objective_observation::*;
mod objective_encounter;
pub use objective_encounter::*;
mod headquarters;
mod movement;
mod rivers;
pub use rivers::{AdjacentTravelCost, RiverCrossingRules, RiverCrossings};
mod offensive;
pub use offensive::{
    EnemyHandlingRules, OffensiveEnemyHandling, OffensiveEnemyHandlingSummary, OffensiveLocalTask,
    OffensiveLocalTaskId, OffensiveLocalTaskKind, OffensiveLocalTasks,
};
mod offensive_reserves;
mod oob;
mod operational_command;
pub use operational_command::*;
mod persistence;
pub use persistence::*;
mod personnel;
pub use personnel::*;
mod playable_encounter;
pub use playable_encounter::*;
mod v3_playable;
pub use v3_playable::*;
mod logistics_encounter;
pub use logistics_encounter::*;
mod orders;
mod recovery;
mod relocation;
pub use relocation::*;
mod personnel_command_demo;
mod scenario;
pub use personnel_command_demo::*;
mod state;
mod supply;
mod support_companies;
pub use support_companies::{
    CompanyAllocation, CompanyDefinition, CompanyKind, CompanyShare, SupportCompany, SupportSize,
};
mod unit;
mod unit_duty;
pub use unit_duty::{
    UnitDuty, UnitDutyExecution, UnitDutyRole, UnitFrontlineParticipation, UnitFrontlineSlotStatus,
};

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
pub use defensive::{
    ContinuityRisk, DefensiveCommandResult, DefensiveConflict, DefensiveCounterattackReason,
    DefensiveIntent, DefensiveOperation, DefensivePolicy, DefensivePosture, DefensiveReserve,
    DefensiveResponse, DefensiveResponseKind, DefensiveResponseStatus, DefensiveRules,
    DefensiveSeverity, DefensiveThreat, DefensiveThreatKind,
};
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
    ProvisionalScenarioError, build_northern_italy_river_scenario, build_northern_italy_scenario,
    build_northern_italy_supply_scenario, build_provisional_scenario,
    install_provisional_front_lines,
};
pub use state::intelligence::*;
pub use state::opponent::*;
pub use state::progress::{OperationalProgress, ProgressLane, ProgressReason};
pub use state::redeployment::{RedeploymentPhase, RedeploymentRules, RedeploymentStatus};
pub use state::strength::*;
pub use state::{
    CombatIndexInvariantError, CommandCreationFailure, CommandCreationNode, CommandCreationPreview,
    DestinationIntentIndexInvariantError, GameState, GroupAreaMoveConfig, MAX_UNITS_PER_HEX,
    MovementOrderIndexInvariantError, TickOutcome, UnitEntryRejection, UnitEntryResult,
    UnitPlacementError,
};
pub use supply::{
    FormationSupplySummary, SupplyAccessReason, SupplyConfig, SupplySource, SupplySourceId,
    SupplySourceStatus, SupplyState, SupplyWorkDiagnostics, UnitSupplyStatus, UnitSupplyStock,
};
pub use unit::{FactionId, StackCapacity, StackCost, StackLoad, Unit, UnitId, UnitRole};

/// Provisional symmetrical supply abstractions for the separate V3 supply sandbox.
#[must_use]
pub fn northern_italy_supply_config() -> SupplyConfig {
    northern_italy_depots(96, 16)
}

fn northern_italy_depots(output_per_cycle: u32, range_cost: u32) -> SupplyConfig {
    SupplyConfig::v1(vec![
        SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: ech_core::MicroHexCoord::new(-5, 1),
            output_per_cycle,
            range_cost,
        },
        SupplySource {
            id: SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: ech_core::MicroHexCoord::new(5, -1),
            output_per_cycle,
            range_cost,
        },
    ])
}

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

#[cfg(test)]
mod northern_italy_tests;
