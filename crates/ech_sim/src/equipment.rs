//! Equipment and Production V1. Immutable, append-only catalogue identities.
//! Stocks use whole items or explicitly labelled kits. Ammunition stays in
//! the artillery and supply ledgers.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{BattalionType, CompanyKind, FormationTemplate, TemplateSlotId};

/// A model is a concrete stock item. Zero and unrecognised models cannot
/// supply any establishment. V1 issues one standard model per family.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct EquipmentModelId(pub u16);

macro_rules! catalogue {
    ($($name:ident = $id:literal => $label:literal),+ $(,)?) => {
        /// Stable requirement identity. Append entries without renumbering.
        #[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
        #[repr(u8)]
        pub enum EquipmentFamily {
            $($name = $id,)+
        }

        impl EquipmentFamily {
            pub const ALL: [Self; 23] = [$(Self::$name,)+];

            pub const fn label(self) -> &'static str {
                match self { $(Self::$name => $label,)+ }
            }

            /// The original V1 catalogue. Future models get distinct IDs.
            pub const fn model(self) -> EquipmentModelId {
                match self { $(Self::$name => EquipmentModelId($id + 1),)+ }
            }

            pub fn accepts(self, model: EquipmentModelId) -> bool {
                model.family() == Some(self)
            }
        }
        impl EquipmentModelId {
            pub const fn family(self) -> Option<EquipmentFamily> {
                match self.0.checked_sub(1) {
                    $(Some($id) => Some(EquipmentFamily::$name),)+
                    _ => None,
                }
            }
        }
    }
}

catalogue! {
    InfantryEquipment = 0 => "Infantry equipment",
    MachineGun = 1 => "Machine guns",
    Mortar = 2 => "Mortars",
    LightArtillery = 3 => "Light artillery",
    MediumArtillery = 4 => "Medium artillery",
    HeavyArtillery = 5 => "Heavy artillery",
    SuperHeavyArtillery = 6 => "Super-heavy artillery",
    LightAntiTank = 7 => "Light AT guns",
    HeavyAntiTank = 8 => "Heavy AT guns",
    LightAntiAir = 9 => "Light AA guns",
    HeavyAntiAir = 10 => "Heavy AA guns",
    LightTank = 11 => "Light tanks",
    ArmouredCar = 12 => "Armoured cars",
    Truck = 13 => "Trucks",
    Engineering = 14 => "Engineer sets",
    Communications = 15 => "Radio sets",
    Medical = 16 => "Aid stations",
    Maintenance = 17 => "Workshops",
    Logistics = 18 => "Supply kits",
    Headquarters = 19 => "HQ kits",
    Reconnaissance = 20 => "Scout kits",
    FieldRepair = 21 => "Repair kits",
    Observation = 22 => "Observation kits",
}

/// Physical holdings, including unavailable items awaiting future repairs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EquipmentQuantity {
    pub authorised: u16,
    pub held: u16,
    pub operational: u16,
}

impl EquipmentQuantity {
    pub fn missing(self) -> u16 {
        self.authorised.saturating_sub(self.held)
    }
    pub fn damaged(self) -> u16 {
        self.held.saturating_sub(self.operational)
    }
}

/// National totals for one family, including deployed holdings. Initial
/// items plus production must equal held, unissued and written-off items.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct EquipmentTotals {
    pub authorised: u64,
    pub held: u64,
    pub operational: u64,
    pub initial: u64,
    pub produced: u64,
    pub lost: u64,
    pub stockpile: u64,
}

impl EquipmentTotals {
    pub fn missing(self) -> u64 {
        self.authorised.saturating_sub(self.held)
    }
    pub fn damaged(self) -> u64 {
        self.held.saturating_sub(self.operational)
    }
}

impl CompanyKind {
    /// Quantity and distribution remain properties of the original company.
    pub const fn equipment_family(self) -> EquipmentFamily {
        use EquipmentFamily as F;
        match self {
            Self::AntiTank => F::LightAntiTank,
            Self::Mortar => F::Mortar,
            Self::Reconnaissance => F::Reconnaissance,
            Self::Signals | Self::Telephone => F::Communications,
            Self::MilitaryPolice => F::InfantryEquipment,
            Self::HeavyMachineGun => F::MachineGun,
            Self::AntiAir => F::LightAntiAir,
            Self::Medical => F::Medical,
            Self::Supply => F::Logistics,
            Self::Transport => F::Truck,
            Self::Maintenance => F::Maintenance,
            Self::FieldRepair => F::FieldRepair,
            Self::Engineers => F::Engineering,
            Self::ArtilleryObservation => F::Observation,
            Self::HqStaff => F::Headquarters,
        }
    }
}

impl BattalionType {
    /// Dedicated guns or engineering sets already accounted for by Combat
    /// Support V2. Keep the original immutable quantities and physical records.
    pub(crate) fn dedicated_equipment(self) -> Option<(EquipmentFamily, u8)> {
        use EquipmentFamily as F;
        let family = match self {
            Self::LightArtillery => F::LightArtillery,
            Self::MediumArtillery => F::MediumArtillery,
            Self::HeavyArtillery => F::HeavyArtillery,
            Self::SuperHeavyArtillery => F::SuperHeavyArtillery,
            Self::LightAntiTank => F::LightAntiTank,
            Self::HeavyAntiTank => F::HeavyAntiTank,
            Self::LightAntiAir => F::LightAntiAir,
            Self::HeavyAntiAir => F::HeavyAntiAir,
            Self::CombatEngineer => F::Engineering,
            _ => return None,
        };
        let count = self
            .artillery()
            .map(|d| d.authorised_guns)
            .or_else(|| self.support().map(|d| d.authorised_equipment))?;
        Some((family, count))
    }

    /// Base equipment exclusive of company shares. The older implicit
    /// organic AT allowance is only charged to unbound V2 infantry.
    pub fn equipment_establishment(self) -> impl Iterator<Item = (EquipmentFamily, u16)> {
        use EquipmentFamily::*;
        let items: &'static [(EquipmentFamily, u16)] = match self {
            Self::Infantry => &[(InfantryEquipment, 800), (MachineGun, 36), (Mortar, 9)],
            Self::MotorisedInfantry => &[
                (InfantryEquipment, 720),
                (MachineGun, 36),
                (Mortar, 9),
                (Truck, 90),
            ],
            Self::CavalryRecon => &[
                (InfantryEquipment, 440),
                (MachineGun, 12),
                (Reconnaissance, 8),
            ],
            Self::MotorisedRecon => &[
                (InfantryEquipment, 342),
                (MachineGun, 12),
                (Truck, 48),
                (Reconnaissance, 8),
            ],
            Self::ArmouredCarRecon => &[(ArmouredCar, 36), (Reconnaissance, 8)],
            Self::LightArmour => &[(LightTank, 45)],
            _ => &[],
        };
        items
            .iter()
            .copied()
            .chain(self.dedicated_equipment().map(|(f, n)| (f, u16::from(n))))
    }
}

/// A quote grouped by organic custodian. Group slots hold HQs and central
/// companies. Battalion slots hold their own equipment and distributed shares.
pub type EquipmentEstablishment = BTreeMap<TemplateSlotId, BTreeMap<EquipmentFamily, u16>>;

impl FormationTemplate {
    /// Use this pinned publication for a recruitment quote. Only the shares
    /// enter the result, never the parent company's price a second time.
    pub fn equipment_establishment(&self) -> EquipmentEstablishment {
        let mut result = EquipmentEstablishment::new();
        for group in &self.draft.groups {
            result
                .entry(group.id)
                .or_default()
                .insert(EquipmentFamily::Headquarters, 1);
            for battalion in &group.battalions {
                result.insert(
                    battalion.id,
                    battalion.kind.equipment_establishment().collect(),
                );
            }
            for company in &group.companies {
                for share in group.company_shares(*company) {
                    if share.equipment == 0 {
                        continue;
                    }
                    let row = result
                        .entry(share.recipient.unwrap_or(group.id))
                        .or_default();
                    // Publications are bounded to 24 companies per Regiment.
                    *row.entry(company.kind.equipment_family()).or_default() += share.equipment;
                }
            }
        }
        result
    }
}

pub(crate) use crate::state::equipment::EquipmentState;
