use std::{collections::BTreeMap, fmt};

use crate::{BattalionType, CompanyAllocation, CompanyKind, FormationKind, PersonnelCounts};

use super::{TemplateGroup, TemplateSlotId};

/// Keep different kinds of equipment distinct. A generic kit means the
/// complete establishment of a class without individual equipment counts.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TemplateEquipment {
    Battalion(BattalionType),
    Company(CompanyKind),
    Headquarters(FormationKind),
}

impl fmt::Display for TemplateEquipment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Battalion(kind) => {
                let unit = if *kind == BattalionType::CombatEngineer {
                    "sets"
                } else if kind.artillery().is_some() || kind.support().is_some() {
                    "guns"
                } else {
                    "Battalion kits"
                };
                write!(f, "{} {unit}", kind.definition().label)
            }
            Self::Company(kind) => f.write_str(kind.definition().equipment_label),
            Self::Headquarters(kind) => write!(f, "{} HQ kits", kind.technical_label()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TemplateWarning {
    NoManoeuvre,
    HighSupply,
    LargeEstablishment,
    CommandSpan(TemplateSlotId),
    NoOrganicRecipient(TemplateSlotId),
}

impl fmt::Display for TemplateWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoManoeuvre => f.write_str("No manoeuvre Battalions to screen support troops."),
            Self::HighSupply => f.write_str("High supply demand. Check delivery capacity."),
            Self::LargeEstablishment => f.write_str("More than 10,000 personnel required."),
            Self::CommandSpan(id) => write!(
                f,
                "Group {} commands more than five direct subordinates.",
                id.0
            ),
            Self::NoOrganicRecipient(id) => write!(
                f,
                "Group {} has no eligible infantry with organic AT guns.",
                id.0
            ),
        }
    }
}

/// Full-establishment quote. Ratings show the strongest individual provider
/// at full readiness. They confer no combat entitlement or deployment.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TemplateSummary {
    /// All required people, including HQs and support companies.
    pub personnel: PersonnelCounts,
    pub hq_personnel: PersonnelCounts,
    pub company_personnel: PersonnelCounts,
    pub battalions: u32,
    pub companies: u32,
    pub equipment: BTreeMap<TemplateEquipment, u32>,
    /// Additive baseline. 100 represents one ordinary stationary Battalion.
    pub supply_percent: u32,
    /// Slowest Battalion entry in plains, hills and mountains.
    pub movement_ticks: [u16; 3],
    pub artillery_guns: u32,
    /// Total filling requirement in supply points.
    pub ammunition: u32,
    pub anti_tank: u32,
    pub organic_anti_tank: u32,
    pub engineering: u32,
    /// Reserved for future air warfare.
    pub air_defence: u32,
    pub observation_radius: u8,
    pub warnings: Vec<TemplateWarning>,
}

impl TemplateGroup {
    /// Provisional V1 staff prices. A dedicated artillery Regiment keeps
    /// the separate Artillery V1 establishment, including its support staff.
    pub fn hq_personnel(&self) -> PersonnelCounts {
        match self.kind {
            FormationKind::Regiment
                if !self.battalions.is_empty()
                    && self.battalions.iter().all(|b| b.kind.artillery().is_some()) =>
            {
                PersonnelCounts::new(260, 30, 10)
            }
            FormationKind::Regiment => PersonnelCounts::new(40, 8, 2),
            FormationKind::Brigade => PersonnelCounts::new(80, 16, 4),
            FormationKind::Division => PersonnelCounts::new(160, 32, 8),
            _ => PersonnelCounts::default(),
        }
    }
}

impl TemplateSummary {
    // At most 256 Battalions, 64 HQs and 1,536 companies, each with
    // immutable V1 values below 65,536 per field. Totals fit in u32.
    pub(super) fn add_group(&mut self, group: &TemplateGroup, span: usize) {
        if span > 5 {
            self.warnings.push(TemplateWarning::CommandSpan(group.id));
        }
        self.hq_personnel.add(group.hq_personnel());
        *self
            .equipment
            .entry(TemplateEquipment::Headquarters(group.kind))
            .or_default() += 1;
        self.supply_percent += 50;
        for battalion in &group.battalions {
            self.add_battalion(battalion.kind);
        }

        // Identical distributed AT slots share the same recipients and V2
        // allowance. Calculate the peak once, but charge every full company.
        let mut distributed_at = false;
        for company in &group.companies {
            let definition = company.kind.definition();
            self.companies += 1;
            self.company_personnel.add(definition.personnel);
            self.supply_percent += u32::from(definition.supply_percent);
            *self
                .equipment
                .entry(TemplateEquipment::Company(company.kind))
                .or_default() += u32::from(definition.equipment);
            if !distributed_at
                && company.kind == CompanyKind::AntiTank
                && company.allocation == CompanyAllocation::Distributed
            {
                distributed_at = true;
                let recipients: Vec<_> = group.battalions.iter().map(|b| (b.id, b.kind)).collect();
                let power = company.organic_anti_tank(&recipients);
                self.organic_anti_tank = self.organic_anti_tank.max(power);
                if power == 0 {
                    self.warnings
                        .push(TemplateWarning::NoOrganicRecipient(group.id));
                }
            }
        }
    }

    fn add_battalion(&mut self, kind: BattalionType) {
        let definition = kind.definition();
        self.battalions += 1;
        self.personnel.add(definition.personnel);
        self.supply_percent += u32::from(definition.supply_percent);
        self.observation_radius = self.observation_radius.max(definition.observation_radius);
        for (pace, ticks) in self
            .movement_ticks
            .iter_mut()
            .zip(definition.movement_ticks)
        {
            *pace = (*pace).max(ticks);
        }
        let quantity = if let Some(artillery) = kind.artillery() {
            self.artillery_guns += u32::from(artillery.authorised_guns);
            self.ammunition += u32::from(artillery.ammunition_capacity);
            artillery.authorised_guns
        } else if let Some(support) = kind.support() {
            self.anti_tank = self.anti_tank.max(u32::from(support.anti_tank));
            self.engineering = self.engineering.max(u32::from(support.engineering));
            self.air_defence = self.air_defence.max(u32::from(support.air_defence));
            support.authorised_equipment
        } else {
            1
        };
        *self
            .equipment
            .entry(TemplateEquipment::Battalion(kind))
            .or_default() += u32::from(quantity);
    }

    pub(super) fn finish(mut self) -> Self {
        self.personnel.add(self.hq_personnel);
        self.personnel.add(self.company_personnel);
        if self.battalions > 0
            && !BattalionType::MANOEUVRE.iter().any(|&kind| {
                self.equipment
                    .contains_key(&TemplateEquipment::Battalion(kind))
            })
        {
            self.warnings.push(TemplateWarning::NoManoeuvre);
        }
        if self.supply_percent > 2_000 || self.supply_percent > self.battalions.max(1) * 200 {
            self.warnings.push(TemplateWarning::HighSupply);
        }
        if self.personnel.total() > 10_000 {
            self.warnings.push(TemplateWarning::LargeEstablishment);
        }
        self
    }
}
