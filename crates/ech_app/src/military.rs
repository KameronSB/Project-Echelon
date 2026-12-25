//! Presentation vocabulary shared by map, force browser and national command surfaces.
//! A profile describes a physical counter. A command's name never implies a profile.
use bevy::prelude::Color;
use ech_sim::{BattalionType, CommanderMode, FormationId, FormationKind, GameState, Unit};

pub(crate) fn symbol(kind: FormationKind) -> &'static str {
    crate::units::formation_echelon_marker(kind).unwrap_or(if kind == FormationKind::Force {
        "F"
    } else {
        "Grp"
    })
}

pub(crate) fn role(unit: &Unit) -> &'static str {
    match unit.battalion_type() {
        Some(BattalionType::Infantry) => "[X]",
        Some(kind) => kind.definition().short_label,
        None => "HQ",
    }
}

/// Bind help to a physical ID, not the retained browser slot. Only the
/// controlling country can inspect live staffing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BattalionHint {
    id: ech_sim::UnitId,
    kind: BattalionType,
    staff: Option<(u64, u64)>,
    equipment: Option<u8>,
}

impl BattalionHint {
    pub(crate) fn read(
        sim: &crate::simulation::SimulationResource,
        id: ech_sim::UnitId,
    ) -> Option<Self> {
        let state = sim.state();
        let unit = state.unit(id).filter(|unit| unit.is_on_map())?;
        let kind = unit.battalion_type()?;
        let staff = sim
            .can_inspect_unit_personnel(id)
            .then(|| state.unit_personnel_status(id))
            .flatten()
            .map(|status| (status.actual.total(), status.authorised.total()));
        let equipment = if kind.support().is_some() && sim.can_inspect_unit_personnel(id) {
            state.support_status(id).map(|s| s.operational_equipment)
        } else {
            None
        };
        Some(Self {
            id,
            kind,
            staff,
            equipment,
        })
    }

    pub(crate) fn compact(self) -> String {
        let profile = self.kind.definition();
        let [plain, hill, mountain] = profile.movement_ticks;
        let staff = self.staff.map_or_else(
            || format!("{} at establishment", profile.personnel.total()),
            |(current, total)| format!("{current}/{total} personnel"),
        );
        if let Some(guns) = self.kind.artillery() {
            return format!(
                "{}\n{staff} · Supply {}%\n{} guns authorised · Range {} m\nDeploy {} ticks · {} ammo per round",
                profile.label,
                profile.supply_percent,
                guns.authorised_guns,
                guns.range_metres,
                guns.deployment_ticks,
                guns.ammunition_per_pulse
            );
        }
        if let Some(def) = self.kind.support() {
            let gear = if def.engineering > 0 { "sets" } else { "guns" };
            let equipment = self.equipment.map_or_else(
                || format!("{} {gear} authorised", def.authorised_equipment),
                |count| format!("{count}/{} {gear}", def.authorised_equipment),
            );
            let role = if def.air_defence > 0 {
                "Air combat unavailable"
            } else if def.anti_tank > 0 {
                "Counters nearby armour"
            } else {
                "Crossings and defence"
            };
            return format!(
                "{}\n{staff} · Supply {}%\n{equipment} · Deploy {} ticks\n{role}",
                profile.label, profile.supply_percent, def.deployment_ticks
            );
        }
        format!(
            "{}\n{staff} · Supply {}%\nBase attack {} · Defence {}\nPlains / hills / mountains · {plain} / {hill} / {mountain} ticks",
            profile.label,
            profile.supply_percent,
            profile.attack,
            profile.protected_defence()
        )
    }

    pub(crate) fn text(self) -> String {
        format!("{}\n{}", self.compact(), self.kind.definition().purpose)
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
    fn specialised_battalion_hints_distinguish_staffing_from_establishment() {
        for kind in BattalionType::ALL {
            let profile = kind.definition();
            let staff = profile.personnel.total();
            let hint = BattalionHint {
                id: ech_sim::UnitId::new(41),
                kind,
                staff: Some((staff - 1, staff)),
                equipment: kind.support().map(|_| 1),
            };
            let text = hint.text();
            assert!(text.contains(profile.label) && text.contains(profile.purpose));
            assert!(text.contains(&format!("{}/{staff} personnel", staff - 1)));
            assert!(text.contains(&format!("Supply {}%", profile.supply_percent)));
            let hidden = BattalionHint {
                staff: None,
                equipment: None,
                ..hint
            }
            .text();
            assert!(
                hidden.contains("at establishment")
                    && !hidden.contains(&format!("{}/{staff}", staff - 1))
            );
            if let Some(def) = kind.support() {
                let count = format!("1/{} ", def.authorised_equipment);
                assert!(text.contains(&count));
                assert!(hidden.contains("authorised") && !hidden.contains(&count));
                assert_eq!(
                    hint.compact().contains("Air combat unavailable"),
                    def.air_defence > 0
                );
            }
        }
    }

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
