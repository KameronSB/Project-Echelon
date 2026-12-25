//! Immutable Battalion catalogue. Append new IDs and retain old definitions
//! when changing policy so earlier scenarios and saves replay identically.

use crate::PersonnelCounts;
use ech_core::TerrainClass;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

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
    LightArtillery = 6,
    MediumArtillery = 7,
    HeavyArtillery = 8,
    SuperHeavyArtillery = 9,
    LightAntiTank = 10,
    HeavyAntiTank = 11,
    LightAntiAir = 12,
    HeavyAntiAir = 13,
    CombatEngineer = 14,
}

/// Combat Support V2 establishment. Equipment counts guns or engineering
/// sets. Zero means the Battalion does not provide that capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SupportDefinition {
    pub authorised_equipment: u8,
    /// Maximum armoured attack points countered in one exchange.
    pub anti_tank: u16,
    /// Readiness-scaled rating reserved for a future air model.
    pub air_defence: u16,
    /// Full-strength engineering rating, on a scale of 0 to 100.
    pub engineering: u16,
    pub deployment_ticks: u64,
    pub recovery_ticks: u64,
}

/// Abstract support per Battalion. Ammunition uses whole supply points,
/// independent of the number of operational guns or personnel present.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArtilleryDefinition {
    pub authorised_guns: u8,
    pub batteries: u8,
    pub guns_per_battery: u8,
    pub firepower: u16,
    pub ammunition_capacity: u16,
    pub ammunition_per_pulse: u16,
    pub range_metres: u32,
    pub deployment_ticks: u64,
    pub recovery_ticks: u64,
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
    pub const MANOEUVRE: [Self; 6] = [
        Self::Infantry,
        Self::MotorisedInfantry,
        Self::CavalryRecon,
        Self::MotorisedRecon,
        Self::ArmouredCarRecon,
        Self::LightArmour,
    ];

    /// Local specialists introduced by Combat Support V2.
    pub const SUPPORT: [Self; 5] = [
        Self::LightAntiTank,
        Self::HeavyAntiTank,
        Self::LightAntiAir,
        Self::HeavyAntiAir,
        Self::CombatEngineer,
    ];

    pub const ALL: [Self; 15] = [
        Self::Infantry,
        Self::MotorisedInfantry,
        Self::CavalryRecon,
        Self::MotorisedRecon,
        Self::ArmouredCarRecon,
        Self::LightArmour,
        Self::LightArtillery,
        Self::MediumArtillery,
        Self::HeavyArtillery,
        Self::SuperHeavyArtillery,
        Self::LightAntiTank,
        Self::HeavyAntiTank,
        Self::LightAntiAir,
        Self::HeavyAntiAir,
        Self::CombatEngineer,
    ];

    /// Local capabilities are independent of indirect fire and ammunition.
    #[must_use]
    pub const fn support(self) -> Option<&'static SupportDefinition> {
        match self {
            Self::LightAntiTank => Some(&LIGHT_AT),
            Self::HeavyAntiTank => Some(&HEAVY_AT),
            Self::LightAntiAir => Some(&LIGHT_AA),
            Self::HeavyAntiAir => Some(&HEAVY_AA),
            Self::CombatEngineer => Some(&ENGINEERING),
            _ => None,
        }
    }

    /// Protection alone (for example, shielded guns) does not imply armour.
    #[must_use]
    pub const fn is_armoured(self) -> bool {
        matches!(self, Self::LightArmour | Self::ArmouredCarRecon)
    }

    /// Only artillery Battalions can provide indirect fire.
    #[must_use]
    pub const fn artillery(self) -> Option<&'static ArtilleryDefinition> {
        match self {
            Self::LightArtillery => Some(&LIGHT_SUPPORT),
            Self::MediumArtillery => Some(&MEDIUM_SUPPORT),
            Self::HeavyArtillery => Some(&HEAVY_SUPPORT),
            Self::SuperHeavyArtillery => Some(&SUPER_HEAVY_SUPPORT),
            _ => None,
        }
    }

    #[must_use]
    pub const fn definition(self) -> &'static BattalionDefinition {
        match self {
            Self::Infantry => &INFANTRY,
            Self::MotorisedInfantry => &MOTORISED_INFANTRY,
            Self::CavalryRecon => &CAVALRY_RECON,
            Self::MotorisedRecon => &MOTORISED_RECON,
            Self::ArmouredCarRecon => &ARMOURED_CAR_RECON,
            Self::LightArmour => &LIGHT_ARMOUR,
            Self::LightArtillery => &LIGHT_ARTILLERY,
            Self::MediumArtillery => &MEDIUM_ARTILLERY,
            Self::HeavyArtillery => &HEAVY_ARTILLERY,
            Self::SuperHeavyArtillery => &SUPER_HEAVY_ARTILLERY,
            Self::LightAntiTank => &LIGHT_ANTI_TANK,
            Self::HeavyAntiTank => &HEAVY_ANTI_TANK,
            Self::LightAntiAir => &LIGHT_ANTI_AIR,
            Self::HeavyAntiAir => &HEAVY_ANTI_AIR,
            Self::CombatEngineer => &COMBAT_ENGINEER,
        }
    }
}

const INFANTRY: BattalionDefinition = BattalionDefinition {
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
};

const MOTORISED_INFANTRY: BattalionDefinition = BattalionDefinition {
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
};

const CAVALRY_RECON: BattalionDefinition = BattalionDefinition {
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
};

const MOTORISED_RECON: BattalionDefinition = BattalionDefinition {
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
};

const ARMOURED_CAR_RECON: BattalionDefinition = BattalionDefinition {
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
};

const LIGHT_ARMOUR: BattalionDefinition = BattalionDefinition {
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
};

// Local direct combat remains deliberately weak. Indirect fire uses the
// separate, ammunition-limited support values below.
const LIGHT_ARTILLERY: BattalionDefinition = BattalionDefinition {
    label: "Light artillery",
    short_label: "Lt Art",
    purpose: "Mobile support for nearby units with a large ammunition reserve.",
    personnel: PersonnelCounts::new(508, 72, 20),
    attack: 3,
    defence: 5,
    protection_percent: 0,
    max_organisation: 80,
    movement_ticks: [6, 10, 18],
    attack_percent: [100, 80, 60],
    supply_percent: 150,
    observation_radius: 0,
};

const MEDIUM_ARTILLERY: BattalionDefinition = BattalionDefinition {
    label: "Medium artillery",
    short_label: "Med Art",
    purpose: "Stronger support at greater range with a longer deployment time.",
    personnel: PersonnelCounts::new(590, 86, 24),
    attack: 3,
    defence: 5,
    protection_percent: 20,
    max_organisation: 80,
    movement_ticks: [7, 12, 22],
    attack_percent: [100, 75, 45],
    supply_percent: 200,
    observation_radius: 0,
};

const HEAVY_ARTILLERY: BattalionDefinition = BattalionDefinition {
    label: "Heavy artillery",
    short_label: "Hvy Art",
    purpose: "Long-range support with limited ammunition and slow deployment.",
    personnel: PersonnelCounts::new(672, 100, 28),
    attack: 2,
    defence: 5,
    protection_percent: 40,
    max_organisation: 75,
    movement_ticks: [9, 15, 28],
    attack_percent: [100, 70, 40],
    supply_percent: 250,
    observation_radius: 0,
};

const SUPER_HEAVY_ARTILLERY: BattalionDefinition = BattalionDefinition {
    label: "Super-heavy artillery",
    short_label: "SH Art",
    purpose: "Strongest support, with very few full missions and the slowest deployment.",
    personnel: PersonnelCounts::new(924, 138, 38),
    attack: 2,
    defence: 5,
    protection_percent: 60,
    max_organisation: 70,
    movement_ticks: [12, 20, 36],
    attack_percent: [100, 60, 30],
    supply_percent: 300,
    observation_radius: 0,
};

const LIGHT_SUPPORT: ArtilleryDefinition = ArtilleryDefinition {
    authorised_guns: 12,
    batteries: 3,
    guns_per_battery: 4,
    firepower: 6,
    ammunition_capacity: 20,
    ammunition_per_pulse: 2,
    range_metres: 11_000,
    deployment_ticks: 2,
    recovery_ticks: 1,
};

const MEDIUM_SUPPORT: ArtilleryDefinition = ArtilleryDefinition {
    firepower: 9,
    ammunition_capacity: 18,
    ammunition_per_pulse: 3,
    range_metres: 15_000,
    deployment_ticks: 4,
    recovery_ticks: 2,
    ..LIGHT_SUPPORT
};

const HEAVY_SUPPORT: ArtilleryDefinition = ArtilleryDefinition {
    firepower: 12,
    ammunition_capacity: 16,
    ammunition_per_pulse: 4,
    range_metres: 23_000,
    deployment_ticks: 8,
    recovery_ticks: 3,
    ..LIGHT_SUPPORT
};

const SUPER_HEAVY_SUPPORT: ArtilleryDefinition = ArtilleryDefinition {
    firepower: 16,
    ammunition_capacity: 12,
    ammunition_per_pulse: 6,
    range_metres: 18_000,
    deployment_ticks: 12,
    recovery_ticks: 4,
    ..LIGHT_SUPPORT
};

// See docs/combat-support-establishments.md for the personnel tables and
// which equipment and balance figures are abstractions for both countries.
const LIGHT_ANTI_TANK: BattalionDefinition = BattalionDefinition {
    label: "Light anti-tank",
    short_label: "Lt AT",
    purpose: "Counters armour in nearby battles. Limited against infantry.",
    personnel: PersonnelCounts::new(344, 123, 17),
    attack: 4,
    defence: 6,
    protection_percent: 0,
    max_organisation: 85,
    movement_ticks: [6, 10, 18],
    attack_percent: [100, 85, 60],
    supply_percent: 150,
    observation_radius: 0,
};

const HEAVY_ANTI_TANK: BattalionDefinition = BattalionDefinition {
    label: "Heavy anti-tank",
    short_label: "Hv AT",
    purpose: "Counters stronger armour. Slow to deploy and expensive to supply.",
    personnel: PersonnelCounts::new(632, 260, 23),
    attack: 4,
    defence: 7,
    protection_percent: 0,
    max_organisation: 80,
    movement_ticks: [8, 13, 25],
    attack_percent: [100, 70, 45],
    supply_percent: 250,
    observation_radius: 0,
};

const LIGHT_ANTI_AIR: BattalionDefinition = BattalionDefinition {
    label: "Light anti-air",
    short_label: "Lt AA",
    purpose: "Mobile air defence. Air warfare is reserved for a future version.",
    personnel: PersonnelCounts::new(524, 134, 19),
    attack: 3,
    defence: 5,
    protection_percent: 0,
    max_organisation: 80,
    movement_ticks: [6, 10, 18],
    attack_percent: [100, 80, 60],
    supply_percent: 150,
    observation_radius: 0,
};

const HEAVY_ANTI_AIR: BattalionDefinition = BattalionDefinition {
    label: "Heavy anti-air",
    short_label: "Hv AA",
    purpose: "Heavy guns need extra supply. Air defence has no combat effect yet.",
    personnel: PersonnelCounts::new(391, 104, 16),
    attack: 3,
    defence: 5,
    protection_percent: 0,
    max_organisation: 75,
    movement_ticks: [9, 15, 28],
    attack_percent: [100, 70, 40],
    supply_percent: 200,
    observation_radius: 0,
};

const COMBAT_ENGINEER: BattalionDefinition = BattalionDefinition {
    label: "Combat engineers",
    short_label: "Eng",
    purpose: "Helps friendly troops cross rivers and prepare defensive positions.",
    personnel: PersonnelCounts::new(510, 92, 18),
    attack: 8,
    defence: 8,
    protection_percent: 0,
    max_organisation: 90,
    movement_ticks: [6, 9, 15],
    attack_percent: [100, 95, 90],
    supply_percent: 150,
    observation_radius: 0,
};

const LIGHT_AT: SupportDefinition = SupportDefinition {
    authorised_equipment: 26,
    anti_tank: 5,
    air_defence: 0,
    engineering: 0,
    deployment_ticks: 2,
    recovery_ticks: 3,
};

const HEAVY_AT: SupportDefinition = SupportDefinition {
    authorised_equipment: 45,
    anti_tank: 9,
    deployment_ticks: 5,
    recovery_ticks: 4,
    ..LIGHT_AT
};

const LIGHT_AA: SupportDefinition = SupportDefinition {
    authorised_equipment: 57,
    anti_tank: 0,
    air_defence: 60,
    engineering: 0,
    deployment_ticks: 3,
    recovery_ticks: 3,
};

const HEAVY_AA: SupportDefinition = SupportDefinition {
    authorised_equipment: 24,
    air_defence: 100,
    deployment_ticks: 6,
    recovery_ticks: 4,
    ..LIGHT_AA
};

const ENGINEERING: SupportDefinition = SupportDefinition {
    authorised_equipment: 12,
    anti_tank: 0,
    air_defence: 0,
    engineering: 100,
    deployment_ticks: 2,
    recovery_ticks: 3,
};
