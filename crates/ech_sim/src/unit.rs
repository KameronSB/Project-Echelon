use std::fmt;

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

/// Stable authoritative identity for a unit.
///
/// This value is independent of Bevy entities and collection positions, so it
/// can be used by future commands, logs, replays, and save data.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct UnitId(u32);

impl UnitId {
    /// Creates a unit identifier from its stable numeric value.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the stable numeric value.
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for UnitId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Minimal provisional scenario-side identity.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(u8)]
pub enum FactionId {
    SideA = 0,
    SideB = 1,
}

impl FactionId {
    /// Returns a short technical identifier suitable for development UI.
    #[must_use]
    pub const fn technical_label(self) -> &'static str {
        match self {
            Self::SideA => "A",
            Self::SideB => "B",
        }
    }
}

impl fmt::Display for FactionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.technical_label())
    }
}

/// Deterministic integer movement-point quantity.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct MovementPoints(u16);

impl MovementPoints {
    /// Creates a movement-point quantity.
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    /// Returns the integer movement-point value.
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

impl fmt::Display for MovementPoints {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Minimal authoritative runtime unit state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unit {
    id: UnitId,
    faction: FactionId,
    technical_label: String,
    position: MicroHexCoord,
    maximum_movement_points: MovementPoints,
    remaining_movement_points: MovementPoints,
}

impl Unit {
    /// Creates a unit with its movement points initially full.
    #[must_use]
    pub fn new(
        id: UnitId,
        faction: FactionId,
        technical_label: impl Into<String>,
        position: MicroHexCoord,
        maximum_movement_points: MovementPoints,
    ) -> Self {
        Self {
            id,
            faction,
            technical_label: technical_label.into(),
            position,
            maximum_movement_points,
            remaining_movement_points: maximum_movement_points,
        }
    }

    #[must_use]
    pub const fn id(&self) -> UnitId {
        self.id
    }

    #[must_use]
    pub const fn faction(&self) -> FactionId {
        self.faction
    }

    #[must_use]
    pub fn technical_label(&self) -> &str {
        &self.technical_label
    }

    #[must_use]
    pub const fn position(&self) -> MicroHexCoord {
        self.position
    }

    #[must_use]
    pub const fn maximum_movement_points(&self) -> MovementPoints {
        self.maximum_movement_points
    }

    #[must_use]
    pub const fn remaining_movement_points(&self) -> MovementPoints {
        self.remaining_movement_points
    }
}

#[cfg(test)]
mod tests {
    use super::UnitId;

    #[test]
    fn unit_id_ordering_and_equality_are_deterministic() {
        let first = UnitId::new(7);
        let same = UnitId::new(7);
        let later = UnitId::new(12);

        assert_eq!(first, same);
        assert_ne!(first, later);
        assert!(first < later);
        assert_eq!([later, first, same].into_iter().min(), Some(first));
    }
}
