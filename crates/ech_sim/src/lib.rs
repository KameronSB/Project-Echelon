#![forbid(unsafe_code)]

//! Authoritative runtime simulation state for Project Echelon.

mod scenario;
mod state;
mod unit;

pub use scenario::build_provisional_scenario;
pub use state::{GameState, UnitPlacementError};
pub use unit::{FactionId, MovementPoints, Unit, UnitId};

#[cfg(test)]
mod tests {
    #[test]
    fn simulation_manifest_has_no_bevy_dependency() {
        assert!(!include_str!("../Cargo.toml").contains("bevy"));
    }
}
