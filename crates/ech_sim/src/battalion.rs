//! Immutable V1 Battalion catalogue. Append new IDs and retain old definitions
//! when changing policy so earlier scenarios and saves replay identically.

use crate::PersonnelCounts;
use ech_core::TerrainClass;
use serde::{Deserialize, Serialize};

/// Stable simulation and scenario identity. Wire order is append-only.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(u8)]
pub enum BattalionType {
    Infantry = 0,
    MotorisedInfantry = 1,
    CavalryRecon = 2,
    MotorisedRecon = 3,
    ArmouredCarRecon = 4,
    LightArmour = 5,
}

/// Provisional full-establishment capabilities. Terrain arrays are always
/// plains, hills, mountains. Supply is relative to the scenario demand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BattalionDefinition {
    pub label: &'static str,
    pub short_label: &'static str,
    pub purpose: &'static str,
    pub personnel: PersonnelCounts,
    pub attack: u16,
    /// Base defence before protection.
    pub defence: u16,
    pub protection_percent: u16,
    pub max_organisation: u16,
    pub movement_ticks: [u16; 3],
    pub attack_percent: [u16; 3],
    pub supply_percent: u16,
    /// Zero means no additional screening ability.
    pub observation_radius: u8,
    pub observation_bonus: u8,
}

impl BattalionDefinition {
    #[must_use]
    pub const fn terrain_ticks(&self, terrain: TerrainClass) -> u64 {
        terrain_value(self.movement_ticks, terrain) as u64
    }

    #[must_use]
    pub const fn terrain_attack_percent(&self, terrain: TerrainClass) -> u16 {
        terrain_value(self.attack_percent, terrain)
    }

    /// Protection contributes once to defence, before ordinary staffing.
    #[must_use]
    pub const fn protected_defence(&self) -> u16 {
        self.defence + self.defence * self.protection_percent / 100
    }
}

const fn terrain_value([plains, hills, mountains]: [u16; 3], terrain: TerrainClass) -> u16 {
    match terrain {
        TerrainClass::Plains => plains,
        TerrainClass::Hills => hills,
        TerrainClass::Mountains => mountains,
    }
}

impl BattalionType {
    pub const ALL: [Self; 6] = [
        Self::Infantry,
        Self::MotorisedInfantry,
        Self::CavalryRecon,
        Self::MotorisedRecon,
        Self::ArmouredCarRecon,
        Self::LightArmour,
    ];

    #[must_use]
    pub const fn definition(self) -> &'static BattalionDefinition {
        match self {
            Self::Infantry => &BattalionDefinition {
                label: "Infantry",
                short_label: "Inf",
                purpose: "Holds ground reliably and attacks across difficult terrain.",
                personnel: PersonnelCounts::new(800, 80, 20),
                attack: 12,
                defence: 10,
                protection_percent: 0,
                max_organisation: 100,
                movement_ticks: [6, 9, 15],
                attack_percent: [100, 100, 100],
                supply_percent: 100,
                observation_radius: 0,
                observation_bonus: 0,
            },
            Self::MotorisedInfantry => &BattalionDefinition {
                label: "Motorised infantry",
                short_label: "Mot",
                purpose: "Moves infantry quickly on open ground at higher supply cost.",
                personnel: PersonnelCounts::new(720, 80, 20),
                attack: 12,
                defence: 10,
                protection_percent: 0,
                max_organisation: 95,
                movement_ticks: [4, 8, 18],
                attack_percent: [100, 90, 75],
                supply_percent: 150,
                observation_radius: 0,
                observation_bonus: 0,
            },
            Self::CavalryRecon => &BattalionDefinition {
                label: "Cavalry reconnaissance",
                short_label: "Cav",
                purpose: "Screens rough ground on little supply. Avoid sustained combat.",
                personnel: PersonnelCounts::new(440, 48, 12),
                attack: 6,
                defence: 6,
                protection_percent: 0,
                max_organisation: 80,
                movement_ticks: [5, 7, 12],
                attack_percent: [100, 100, 100],
                supply_percent: 50,
                observation_radius: 3,
                observation_bonus: 1,
            },
            Self::MotorisedRecon => &BattalionDefinition {
                label: "Motorised reconnaissance",
                short_label: "MRec",
                purpose: "Scouts ahead quickly on open ground. Vulnerable when engaged.",
                personnel: PersonnelCounts::new(342, 46, 12),
                attack: 5,
                defence: 4,
                protection_percent: 0,
                max_organisation: 75,
                movement_ticks: [3, 7, 18],
                attack_percent: [100, 85, 65],
                supply_percent: 100,
                observation_radius: 4,
                observation_bonus: 2,
            },
            Self::ArmouredCarRecon => &BattalionDefinition {
                label: "Armoured car reconnaissance",
                short_label: "AC",
                purpose: "Screens open flanks with light protection. Struggles in mountains.",
                personnel: PersonnelCounts::new(294, 44, 12),
                attack: 8,
                defence: 6,
                protection_percent: 34,
                max_organisation: 85,
                movement_ticks: [3, 8, 21],
                attack_percent: [100, 75, 50],
                supply_percent: 150,
                observation_radius: 4,
                observation_bonus: 2,
            },
            Self::LightArmour => &BattalionDefinition {
                label: "Light armour",
                short_label: "Arm",
                purpose: "Attacks strongly on plains. Needs ample supply and open routes.",
                personnel: PersonnelCounts::new(452, 78, 20),
                attack: 20,
                defence: 10,
                protection_percent: 50,
                max_organisation: 100,
                movement_ticks: [4, 10, 24],
                attack_percent: [100, 65, 35],
                supply_percent: 200,
                observation_radius: 0,
                observation_bonus: 0,
            },
        }
    }
}
