//! Immutable V1 regimental support establishments. Companies exist in a
//! design only. Distributed shares partition one bill of materials.
use crate::{BattalionType, PersonnelCounts};
use serde::{Deserialize, Serialize};

/// Append-only V1 catalogue identity. One equipment unit has the meaning
/// specified by this kind, never by a similarly named Battalion.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(u8)]
pub enum CompanyKind {
    AntiTank = 0,
    Mortar = 1,
    Reconnaissance = 2,
    Signals = 3,
    Medical = 4,
    Supply = 5,
    Transport = 6,
    Maintenance = 7,
    FieldRepair = 8,
    Engineers = 9,
    ArtilleryObservation = 10,
    HqStaff = 11,
}

/// Provisional game values for a whole company, including its officers.
/// Supply is additive in percentage points of ordinary Battalion demand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompanyDefinition {
    pub label: &'static str,
    pub personnel: PersonnelCounts,
    pub equipment: u16,
    pub equipment_label: &'static str,
    pub supply_percent: u16,
    pub effect: &'static str,
}

impl CompanyKind {
    pub const ALL: [Self; 12] = [
        Self::AntiTank,
        Self::Mortar,
        Self::Reconnaissance,
        Self::Signals,
        Self::Medical,
        Self::Supply,
        Self::Transport,
        Self::Maintenance,
        Self::FieldRepair,
        Self::Engineers,
        Self::ArtilleryObservation,
        Self::HqStaff,
    ];

    /// Shared immutable definitions. Future catalogue revisions must retain
    /// these prices for existing V1 designs.
    #[must_use]
    pub const fn definition(self) -> &'static CompanyDefinition {
        match self {
            Self::AntiTank => &ANTI_TANK,
            Self::Mortar => &MORTAR,
            Self::Reconnaissance => &RECONNAISSANCE,
            Self::Signals => &SIGNALS,
            Self::Medical => &MEDICAL,
            Self::Supply => &SUPPLY,
            Self::Transport => &TRANSPORT,
            Self::Maintenance => &MAINTENANCE,
            Self::FieldRepair => &FIELD_REPAIR,
            Self::Engineers => &ENGINEERS,
            Self::ArtilleryObservation => &ARTILLERY_OBSERVATION,
            Self::HqStaff => &HQ_STAFF,
        }
    }
}

const ANTI_TANK: CompanyDefinition = CompanyDefinition {
    label: "Anti-tank",
    personnel: PersonnelCounts::new(96, 20, 4),
    equipment: 12,
    equipment_label: "AT guns",
    supply_percent: 25,
    effect: "Preview up to 2 organic AT points per side when distributed to infantry or motorised infantry. Central guns give no field bonus.",
};
const MORTAR: CompanyDefinition = CompanyDefinition {
    label: "Mortar",
    personnel: PersonnelCounts::new(104, 20, 4),
    equipment: 12,
    equipment_label: "mortars",
    supply_percent: 25,
    effect: "Future mortar fire. No artillery mission or ammunition stock.",
};
const RECONNAISSANCE: CompanyDefinition = CompanyDefinition {
    label: "Reconnaissance",
    personnel: PersonnelCounts::new(76, 16, 4),
    equipment: 8,
    equipment_label: "scout kits",
    supply_percent: 15,
    effect: "Future scouting. Only reconnaissance Battalions extend the screen.",
};
const SIGNALS: CompanyDefinition = CompanyDefinition {
    label: "Signals",
    personnel: PersonnelCounts::new(64, 12, 4),
    equipment: 16,
    equipment_label: "radio sets",
    supply_percent: 10,
    effect: "Future communications. No change to command range.",
};
const MEDICAL: CompanyDefinition = CompanyDefinition {
    label: "Medical",
    personnel: PersonnelCounts::new(56, 10, 6),
    equipment: 6,
    equipment_label: "aid stations",
    supply_percent: 10,
    effect: "Future casualty care. No change to losses or recovery.",
};
const SUPPLY: CompanyDefinition = CompanyDefinition {
    label: "Supply",
    personnel: PersonnelCounts::new(94, 14, 4),
    equipment: 12,
    equipment_label: "supply kits",
    supply_percent: 15,
    effect: "Future distribution. The company consumes supplies and creates no stock.",
};
const TRANSPORT: CompanyDefinition = CompanyDefinition {
    label: "Transport",
    personnel: PersonnelCounts::new(106, 18, 4),
    equipment: 36,
    equipment_label: "trucks",
    supply_percent: 30,
    effect: "Future lift capacity. No speed or redeployment bonus.",
};
const MAINTENANCE: CompanyDefinition = CompanyDefinition {
    label: "Maintenance",
    personnel: PersonnelCounts::new(74, 18, 4),
    equipment: 8,
    equipment_label: "workshops",
    supply_percent: 15,
    effect: "Future servicing. No reduction in equipment losses.",
};
const FIELD_REPAIR: CompanyDefinition = CompanyDefinition {
    label: "Field repair",
    personnel: PersonnelCounts::new(60, 16, 4),
    equipment: 6,
    equipment_label: "repair kits",
    supply_percent: 20,
    effect: "Future repairs. No equipment recovery or replacement.",
};
const ENGINEERS: CompanyDefinition = CompanyDefinition {
    label: "Engineers",
    personnel: PersonnelCounts::new(122, 22, 6),
    equipment: 4,
    equipment_label: "engineer sets",
    supply_percent: 25,
    effect: "Future field works. Crossing and preparation duties require a combat engineer Battalion.",
};
const ARTILLERY_OBSERVATION: CompanyDefinition = CompanyDefinition {
    label: "Artillery observation",
    personnel: PersonnelCounts::new(48, 10, 6),
    equipment: 8,
    equipment_label: "observation kits",
    supply_percent: 10,
    effect: "Future spotting. No change to artillery range or power.",
};
const HQ_STAFF: CompanyDefinition = CompanyDefinition {
    label: "HQ staff",
    personnel: PersonnelCounts::new(42, 12, 10),
    equipment: 4,
    equipment_label: "staff kits",
    supply_percent: 10,
    effect: "Future staff capacity. Additional to the required HQ, with no command bonus.",
};

/// Retain all resources in the Regiment or divide them between its
/// direct organic Battalions. Operational attachments never receive a share.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum CompanyAllocation {
    Central,
    Distributed,
}

/// A priced slot in a design. There is no separate map unit or stock record.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct SupportCompany {
    pub kind: CompanyKind,
    pub allocation: CompanyAllocation,
}

/// One line of the allocation breakdown. An absent recipient denotes
/// central retention. Charges are already in the parent company's price.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompanyShare<T> {
    pub kind: CompanyKind,
    pub recipient: Option<T>,
    pub personnel: PersonnelCounts,
    pub equipment: u16,
    pub supply_percent: u16,
}

impl SupportCompany {
    /// Split each resource separately, awarding remainders in ascending
    /// stable ID order. An empty draft keeps the bill at the Regiment.
    #[must_use]
    pub fn distribute<T: Copy + Ord>(&self, recipients: &[T]) -> Vec<CompanyShare<T>> {
        if self.allocation == CompanyAllocation::Central || recipients.is_empty() {
            return vec![self.share(None, 0, 1)];
        }
        let mut ids = recipients.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let count = ids.len();
        ids.into_iter()
            .enumerate()
            .map(|(i, id)| self.share(Some(id), i, count))
            .collect()
    }

    fn share<T>(&self, recipient: Option<T>, index: usize, count: usize) -> CompanyShare<T> {
        let split = |value: u32| {
            let total = value as usize;
            (total / count + usize::from(index < total % count)) as u32
        };
        let definition = self.kind.definition();
        let people = definition.personnel;
        CompanyShare {
            kind: self.kind,
            recipient,
            personnel: PersonnelCounts::new(
                split(people.regular),
                split(people.ncos),
                split(people.officers),
            ),
            equipment: split(u32::from(definition.equipment)) as u16,
            supply_percent: split(u32::from(definition.supply_percent)) as u16,
        }
    }

    /// Peak organic allowance against sufficient armour at full readiness.
    /// The V2 side allowance is shared, so combining groups uses max, never sum.
    #[must_use]
    pub fn organic_anti_tank<T: Copy + Ord>(&self, recipients: &[(T, BattalionType)]) -> u32 {
        if self.kind != CompanyKind::AntiTank || self.allocation == CompanyAllocation::Central {
            return 0;
        }
        let mut members = recipients.to_vec();
        members.sort_unstable();
        members.dedup_by_key(|(id, _)| *id);
        let count = members.len();
        members
            .into_iter()
            .enumerate()
            .map(|(i, (id, role))| {
                self.share(Some(id), i, count)
                    .organic_anti_tank(role, u32::from(role.definition().attack))
            })
            .max()
            .unwrap_or_default()
    }
}

impl<T> CompanyShare<T> {
    /// Preview after ordinary readiness adjustments. One gun can cover at
    /// most one point. The battlefield caps actual relief by hostile armour.
    #[must_use]
    pub fn organic_anti_tank(&self, recipient: BattalionType, current_attack: u32) -> u32 {
        if self.kind != CompanyKind::AntiTank
            || self.recipient.is_none()
            || !organic_at_role(&recipient)
        {
            return 0;
        }
        organic_at_power(recipient, current_attack).min(u32::from(self.equipment))
    }
}

/// V2 embedded support is already paid for inside existing infantry units.
/// Designer previews use the same readiness curve without changing their gear.
pub(crate) const ORGANIC_AT_LIMIT: u32 = 2;

pub(crate) const fn organic_at_role(kind: &BattalionType) -> bool {
    matches!(
        kind,
        BattalionType::Infantry | BattalionType::MotorisedInfantry
    )
}

pub(crate) fn organic_at_power(kind: BattalionType, current_attack: u32) -> u32 {
    let full = u32::from(kind.definition().attack).max(1);
    (current_attack.min(full) * ORGANIC_AT_LIMIT).div_ceil(full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use BattalionType::{Infantry, MotorisedInfantry};
    use CompanyAllocation::{Central, Distributed};

    const AT: SupportCompany = SupportCompany {
        kind: CompanyKind::AntiTank,
        allocation: Distributed,
    };

    #[test]
    fn every_v1_establishment_is_conserved_with_remainders_and_reordering() {
        for (id, kind) in CompanyKind::ALL.into_iter().enumerate() {
            let def = kind.definition();
            assert_eq!(kind as usize, id);
            assert!(def.personnel.total() > 0 && def.equipment > 0 && def.supply_percent > 0);
            for allocation in [Central, Distributed] {
                let company = SupportCompany { kind, allocation };
                for count in [0, 1, 3, 5, 25, 128] {
                    let mut slots: Vec<_> = (1..=count).collect();
                    let shares = company.distribute(&slots);
                    slots.reverse();
                    slots.extend_from_within(..);
                    assert_eq!(shares, company.distribute(&slots));
                    if allocation == Central || count == 0 {
                        assert_eq!(shares.len(), 1);
                        assert_eq!(shares.first().unwrap().recipient, None);
                    } else {
                        assert!(shares.iter().map(|s| s.recipient).eq((1..=count).map(Some)));
                    }
                    let mut personnel = PersonnelCounts::default();
                    for share in &shares {
                        personnel.add(share.personnel);
                    }
                    assert_eq!(personnel, def.personnel);
                    assert_eq!(
                        shares.iter().map(|s| s.equipment).sum::<u16>(),
                        def.equipment
                    );
                    assert_eq!(
                        shares.iter().map(|s| s.supply_percent).sum::<u16>(),
                        def.supply_percent
                    );
                }
            }
        }
    }

    #[test]
    fn at_guns_follow_stable_slots_and_only_eligible_recipients_can_use_them() {
        let shares = AT.distribute(&[91, 15, 24, 3, 1]);
        assert_eq!(
            shares
                .iter()
                .map(|s| (s.recipient, s.equipment))
                .collect::<Vec<_>>(),
            [
                (Some(1), 3),
                (Some(3), 3),
                (Some(15), 2),
                (Some(24), 2),
                (Some(91), 2)
            ]
        );
        for kind in CompanyKind::ALL {
            for role in BattalionType::ALL {
                let company = SupportCompany {
                    kind,
                    allocation: Distributed,
                };
                let central = SupportCompany {
                    kind,
                    allocation: Central,
                };
                let expected = if kind == CompanyKind::AntiTank
                    && matches!(role, Infantry | MotorisedInfantry)
                {
                    2
                } else {
                    0
                };
                assert_eq!(company.organic_anti_tank(&[(1, role)]), expected);
                assert_eq!(central.organic_anti_tank(&[(1, role)]), 0);
                assert_eq!(company.organic_anti_tank::<u32>(&[]), 0);
            }
        }
        let mut recipients: Vec<_> = (1..=12)
            .map(|i| (i, BattalionType::HeavyArtillery))
            .collect();
        recipients.push((13, Infantry));
        assert_eq!(AT.organic_anti_tank(&recipients), 0);
        recipients.push((0, MotorisedInfantry));
        assert_eq!(AT.organic_anti_tank(&recipients), 1);
    }

    #[test]
    fn organic_at_scales_once_with_readiness_and_never_stacks() {
        let share = AT.distribute(&[1, 2, 3]).pop().unwrap();
        for kind in [Infantry, MotorisedInfantry] {
            for (attack, power) in [(0, 0), (1, 1), (6, 1), (7, 2), (12, 2), (u32::MAX, 2)] {
                assert_eq!(share.organic_anti_tank(kind, attack), power);
            }
        }
        assert_eq!(
            AT.organic_anti_tank(&[(1, Infantry), (2, Infantry), (3, MotorisedInfantry)]),
            2
        );
    }
}
