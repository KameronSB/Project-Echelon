#![forbid(unsafe_code)]

//! Authoritative, engine-independent domain code for Project Echelon.

pub mod candidate_data;
pub mod candidate_places;
pub mod candidate_urban;
mod geography;
pub mod imported_map;
pub mod imported_rivers;
mod line_authoring;
mod macro_hex;
mod map;
mod micro_hex;

pub use line_authoring::loop_erased_path;
pub use macro_hex::MacroHexCoord;
pub use map::{
    DuplicateMicroHexTile, Elevation, MicroHexMap, MicroHexTile, SyntheticMapConfig,
    SyntheticMapGenerationError, TerrainClass, generate_synthetic_map,
};
pub use micro_hex::MicroHexCoord;

/// Returns the current `ech_core` package version.
#[must_use]
pub const fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn reports_package_version() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn core_manifest_has_no_bevy_dependency() {
        assert!(!include_str!("../Cargo.toml").contains("bevy"));
    }
}
