#![forbid(unsafe_code)]

//! Authoritative runtime simulation state for Project Echelon.

mod movement;
mod scenario;
mod state;
mod unit;

pub use movement::{
    DEFAULT_PLANNING_HORIZON, InvalidDestinationReason, MINUTES_PER_SIMULATION_TICK,
    MovementProfile, MovementQueryError, PlannedRoute, ReachableArea, RoutePlan, TravelTicks,
    plan_route, reachable_area,
};
pub use scenario::build_provisional_scenario;
pub use state::{GameState, UnitPlacementError};
pub use unit::{FactionId, Unit, UnitId};

#[cfg(test)]
mod tests {
    #[test]
    fn simulation_manifest_has_no_bevy_dependency() {
        assert!(!include_str!("../Cargo.toml").contains("bevy"));
    }
}
