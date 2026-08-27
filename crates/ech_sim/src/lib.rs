#![forbid(unsafe_code)]

//! Authoritative runtime simulation state for Project Echelon.

mod clock;
mod contact;
mod movement;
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
    PlannedRoute, ReachableArea, RoutePlan, TravelTicks, plan_route, reachable_area,
};
pub use orders::{CommandResult, GameCommand, MovementOrder, OrderStatus};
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
