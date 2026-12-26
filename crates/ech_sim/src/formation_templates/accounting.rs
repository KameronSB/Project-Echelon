use std::{collections::BTreeMap, fmt};

use crate::{
    BattalionType, CompanyAllocation, CompanyKind, EquipmentFamily, FormationKind, PersonnelCounts,
    SupportCompany,
};

use super::{TemplateDraft, TemplateError, TemplateGroup, TemplateSlotId};

#[cfg(test)]
mod tests;

/// Group includes descendants. HQ and Battalion quotes partition its
/// custodians. Support is an alternative breakdown of those same resources.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TemplateScope {
    #[default]
    Design,
    Group(TemplateSlotId),
    Headquarters(TemplateSlotId),
    Battalion(TemplateSlotId),
    /// Group ID and zero-based position in its ordered support slots.
    Support(TemplateSlotId, usize),
}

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
            Self::CommandSpan(id) => {
                write!(f, "Group {} exceeds the recommended span of five.", id.0)
            }
            Self::NoOrganicRecipient(id) => write!(
                f,
                "Group {} has no eligible infantry with organic AT guns.",
                id.0
            ),
        }
    }
}

/// Full-establishment quote. Specialist ratings use the strongest individual
/// provider. Catalogue totals confer no combat entitlement or deployment.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TemplateSummary {
    /// All required people, including HQs and support companies.
    pub personnel: PersonnelCounts,
    pub hq_personnel: PersonnelCounts,
    pub company_personnel: PersonnelCounts,
    pub battalions: u32,
    /// Occupied abstract support slots. One per-Battalion slot may buy several platoons.
    pub companies: u32,
    /// Legacy breakdown by source. Never add this to the family quantities.
    pub equipment: BTreeMap<TemplateEquipment, u32>,
    /// Whole items by the same production families as the pinned recruitment quote.
    pub families: BTreeMap<EquipmentFamily, u32>,
    /// Aggregate baseline direct attack and protected defence before combat modifiers.
    pub attack: u32,
    pub defence: u32,
    /// Installed indirect firepower. Actual missions have separate participation limits.
    pub firepower: u32,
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
    fn motorised_towing(&self) -> bool {
        self.companies.iter().any(|company| {
            company.kind == CompanyKind::Transport
                && company.allocation == CompanyAllocation::PerBattalion
        })
    }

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

impl TemplateDraft {
    /// Quote one selection using the same admissible draft and costs as the
    /// whole-design preview. Stale slot IDs never fall back to another row.
    pub fn quote(&self, scope: TemplateScope) -> Result<TemplateSummary, TemplateError> {
        let whole = self.preview()?;
        let find = |id| {
            self.groups
                .iter()
                .find(|g| g.id == id)
                .ok_or(TemplateError::InvalidSlot)
        };
        let mut quote = TemplateSummary::default();
        match scope {
            TemplateScope::Design => return Ok(whole),
            TemplateScope::Group(id) => {
                let group = find(id)?;
                if group.parent.is_none() {
                    return Ok(whole);
                }
                // A non-root subtree can only be a Regiment or a Brigade
                // with direct Regiment children, including out-of-order IDs.
                let mut span = group.battalions.len();
                for child in self.groups.iter().filter(|g| g.parent == Some(id)) {
                    span += child.battalions.len();
                    quote.add_group(child, child.battalions.len());
                }
                quote.add_group(group, span);
            }
            TemplateScope::Headquarters(id) => {
                let group = find(id)?;
                quote.add_hq(group);
                for &company in &group.companies {
                    if !company.allocation.is_distributed() || group.battalions.is_empty() {
                        quote.add_support(group, company);
                    }
                }
            }
            TemplateScope::Battalion(id) => {
                let (group, battalion) = self
                    .groups
                    .iter()
                    .find_map(|g| g.battalions.iter().find(|b| b.id == id).map(|b| (g, b)))
                    .ok_or(TemplateError::InvalidSlot)?;
                quote.add_battalion(battalion.kind, group.motorised_towing());
                for &company in &group.companies {
                    if !company.allocation.is_distributed() {
                        continue;
                    }
                    let share = group
                        .company_shares(company)
                        .into_iter()
                        .find(|s| s.recipient == Some(id))
                        .ok_or(TemplateError::InvalidSlot)?;
                    quote.companies += 1;
                    quote.charge(
                        company.kind,
                        share.personnel,
                        share.equipment,
                        share.supply_percent,
                    );
                    let power = share.organic_anti_tank(
                        battalion.kind,
                        u32::from(battalion.kind.definition().attack),
                    );
                    quote.organic_anti_tank = quote.organic_anti_tank.max(power);
                }
            }
            TemplateScope::Support(id, index) => {
                let group = find(id)?;
                let company = group
                    .companies
                    .get(index)
                    .ok_or(TemplateError::InvalidSlot)?;
                quote.add_support(group, *company);
            }
        }
        Ok(quote.finish())
    }
}

impl TemplateSummary {
    // At most 256 Battalions and 64 HQs. V1 permits 1,536 companies
    // and V2 at most five support slots per group. Totals fit in u32.
    pub(super) fn add_group(&mut self, group: &TemplateGroup, span: usize) {
        if span > 5 {
            self.warnings.push(TemplateWarning::CommandSpan(group.id));
        }
        self.add_hq(group);
        let towing = group.motorised_towing();
        for battalion in &group.battalions {
            self.add_battalion(battalion.kind, towing);
        }
        for &company in &group.companies {
            self.add_support(group, company);
        }
    }

    fn add_hq(&mut self, group: &TemplateGroup) {
        self.hq_personnel.add(group.hq_personnel());
        *self
            .families
            .entry(EquipmentFamily::Headquarters)
            .or_default() += 1;
        *self
            .equipment
            .entry(TemplateEquipment::Headquarters(group.kind))
            .or_default() += 1;
        self.supply_percent += 50;
    }

    fn add_support(&mut self, group: &TemplateGroup, company: SupportCompany) {
        let def = company.definition();
        self.companies += 1;
        // An incomplete draft with no recipients still quotes one pool at HQ.
        let pools = if company.allocation == CompanyAllocation::PerBattalion {
            group.battalions.len().max(1)
        } else {
            1
        };
        for _ in 0..pools {
            self.charge(
                company.kind,
                def.personnel,
                def.equipment,
                def.supply_percent,
            );
        }
        if company.kind == CompanyKind::AntiTank && company.allocation.is_distributed() {
            let recipients: Vec<_> = group.battalions.iter().map(|b| (b.id, b.kind)).collect();
            let power = company.organic_anti_tank(&recipients);
            self.organic_anti_tank = self.organic_anti_tank.max(power);
            let warning = TemplateWarning::NoOrganicRecipient(group.id);
            if power == 0 && !self.warnings.contains(&warning) {
                self.warnings.push(warning);
            }
        }
    }

    fn charge(&mut self, kind: CompanyKind, people: PersonnelCounts, equipment: u16, supply: u16) {
        self.company_personnel.add(people);
        self.supply_percent += u32::from(supply);
        if equipment != 0 {
            *self
                .equipment
                .entry(TemplateEquipment::Company(kind))
                .or_default() += u32::from(equipment);
            *self.families.entry(kind.equipment_family()).or_default() += u32::from(equipment);
        }
    }

    fn add_battalion(&mut self, kind: BattalionType, towing: bool) {
        let definition = kind.definition();
        for (family, quantity) in kind.equipment_establishment() {
            *self.families.entry(family).or_default() += u32::from(quantity);
        }
        self.attack += u32::from(definition.attack);
        self.defence += u32::from(definition.protected_defence());
        self.battalions += 1;
        self.personnel.add(definition.personnel);
        self.supply_percent += u32::from(definition.supply_percent);
        self.observation_radius = self.observation_radius.max(definition.observation_radius);
        let movement = if towing && kind.artillery().is_some() {
            BattalionType::MotorisedInfantry.definition().movement_ticks
        } else {
            definition.movement_ticks
        };
        for (pace, ticks) in self.movement_ticks.iter_mut().zip(movement) {
            *pace = (*pace).max(ticks);
        }
        let quantity = if let Some(artillery) = kind.artillery() {
            self.firepower += u32::from(artillery.firepower);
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
