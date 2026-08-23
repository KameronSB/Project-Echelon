#![forbid(unsafe_code)]

//! Authoritative, engine-independent domain code for Project Echelon.

mod macro_hex;
mod micro_hex;

pub use macro_hex::MacroHexCoord;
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
}
