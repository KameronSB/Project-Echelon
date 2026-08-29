use std::fmt;

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::MovementProfile;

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

/// Minimal authoritative role needed to distinguish spatial HQ units.
///
/// This does not imply combat strength, command effects, or presentation style.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum UnitRole {
    Battalion,
    Headquarters,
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

    /// Returns the opposing provisional faction.
    ///
    /// This is the single source of truth for "the other side" used by
    /// faction-relative rules such as hostile-adjacency indexing.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::SideA => Self::SideB,
            Self::SideB => Self::SideA,
        }
    }
}

impl fmt::Display for FactionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.technical_label())
    }
}

/// Minimal authoritative runtime unit state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unit {
    id: UnitId,
    faction: FactionId,
    technical_label: String,
    position: MicroHexCoord,
    movement_profile: MovementProfile,
    role: UnitRole,
}

impl Unit {
    /// Creates a unit with the supplied authoritative movement profile.
    #[must_use]
    pub fn new(
        id: UnitId,
        faction: FactionId,
        technical_label: impl Into<String>,
        position: MicroHexCoord,
        movement_profile: MovementProfile,
    ) -> Self {
        Self::new_with_role(
            id,
            faction,
            technical_label,
            position,
            movement_profile,
            UnitRole::Battalion,
        )
    }

    /// Creates a unit with an explicit authoritative role.
    #[must_use]
    pub fn new_with_role(
        id: UnitId,
        faction: FactionId,
        technical_label: impl Into<String>,
        position: MicroHexCoord,
        movement_profile: MovementProfile,
        role: UnitRole,
    ) -> Self {
        Self {
            id,
            faction,
            technical_label: technical_label.into(),
            position,
            movement_profile,
            role,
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
    pub const fn movement_profile(&self) -> MovementProfile {
        self.movement_profile
    }

    #[must_use]
    pub const fn role(&self) -> UnitRole {
        self.role
    }

    /// Sets the unit's authoritative position.
    ///
    /// This is crate-private: only [`crate::GameState`] movement execution calls
    /// it, and only when a route edge completes atomically. The application
    /// must never directly mutate a unit coordinate.
    pub(crate) fn set_position(&mut self, position: MicroHexCoord) {
        self.position = position;
    }
}

#[cfg(test)]
mod tests {
    use super::{FactionId, UnitId};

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

    #[test]
    fn opposite_faction_is_a_perfect_involution() {
        assert_eq!(FactionId::SideA.opposite(), FactionId::SideB);
        assert_eq!(FactionId::SideB.opposite(), FactionId::SideA);
        assert_eq!(FactionId::SideA.opposite().opposite(), FactionId::SideA);
    }
}
