#![forbid(unsafe_code)]

//! Authoritative runtime simulation state for Project Echelon.

mod clock;
mod contact;
mod movement;
mod oob;
mod orders;
mod scenario;
mod state;
mod unit;

pub use clock::{
    CalendarMoment, InvalidEpochError, MINUTES_PER_SIMULATION_TICK, SimClock, SimEpoch, SimTick,
};
pub use contact::{ContactFrictionRule, ContactIndex, PROVISIONUAL_CONTACT_FRICTION_TICKS};
pub use movement::{
    DEFAULT_PLANNING_HORIZON, InvalidDestinationReason, MovementProfile, MovementQueryError,
    PlannedRoute, ReachableArea, RoutePlan, TravelTicks, UNBOUNDED_ROUTE_HORIZON, plan_route,
    plan_route_from, reachable_area,
};
pub use oob::{
    FormationCapabilities, FormationId, FormationKind, FormationRecord, HeadquartersRequirement,
    OobStructuralPolicy, OobValidationError, OperationalAssignment, OrderOfBattle,
    OrderOfBattleDefinition, headquarters_requirement,
};
pub use orders::{
    ActiveRouteLeg, CommandResult, GameCommand, InvalidWaypointReason, MovementBlockReason,
    MovementOrder, MovementPlan, MovementWaypoint, OrderStatus,
};
pub use scenario::{ProvisionalScenarioError, build_provisional_scenario};
pub use state::{GameState, MAX_UNITS_PER_HEX, TickOutcome, UnitPlacementError};
pub use unit::{FactionId, Unit, UnitId, UnitRole};

#[cfg(test)]
mod tests {
    #[test]
    fn simulation_manifest_has_no_bevy_dependency() {
        assert!(!include_str!("../Cargo.toml").contains("bevy"));
    }
}
