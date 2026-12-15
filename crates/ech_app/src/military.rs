//! Presentation vocabulary shared by map, force browser and national command surfaces.
//! A profile describes a physical counter. A command's name never implies a profile.
use bevy::prelude::Color;
use ech_sim::{CombatProfileId, CommanderMode, FormationId, FormationKind, GameState, Unit};

pub(crate) fn symbol(kind: FormationKind) -> &'static str {
    crate::units::formation_echelon_marker(kind).unwrap_or(if kind == FormationKind::Force {
        "F"
    } else {
        "Grp"
    })
}

pub(crate) fn role(unit: &Unit) -> &'static str {
    match unit.combat_profile_id() {
        CombatProfileId::InfantryBattalion => "[X]",
        CombatProfileId::Headquarters => "HQ",
    }
}

/// Small supplementary identity stripe, never a substitute for a name, status or side.
pub(crate) fn accent(id: FormationId) -> Color {
    const STRIPES: [[u8; 3]; 7] = [
        [132, 226, 215],
        [207, 178, 255],
        [221, 237, 159],
        [242, 186, 219],
        [157, 205, 244],
        [210, 197, 167],
        [183, 220, 198],
    ];
    let [r, g, b] = STRIPES[id.value() as usize % STRIPES.len()];
    Color::srgb_u8(r, g, b)
}

/// Read retained decisions only. Callers gate disclosure by the controlled country.
pub(crate) fn policy(state: &GameState, id: FormationId) -> &'static str {
    match state.commander_policy(id).mode {
        CommanderMode::Manual => "Manual",
        CommanderMode::Assisted
            if state
                .commander_decision(id)
                .is_some_and(|d| d.can_dismiss()) =>
        {
            "Assisted !"
        }
        CommanderMode::Assisted => "Assisted",
        CommanderMode::Delegated => "Delegated",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FormationKind::*;

    #[test]
    fn military_vocabulary_preserves_command_grade_and_special_cases() {
        for (kind, mark) in [
            (ArmyGroup, "XXXXX"),
            (Army, "XXXX"),
            (ArmyCorps, "XXX"),
            (Division, "XX"),
            (Brigade, "X"),
            (Regiment, "III"),
            (BattalionFormation, "II"),
            (Force, "F"),
            (AdHocGroup, "Grp"),
        ] {
            assert_eq!(symbol(kind), mark);
        }
        assert_ne!(accent(FormationId::new(1)), accent(FormationId::new(2)));
    }
}
