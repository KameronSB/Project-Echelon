//! V2 command doctrine. Slot classification and limits are derived from the
//! roster so a draft cannot declare higher authority than it has funded.
use super::{TemplateBattalion, TemplateDraft, TemplateError, TemplateGroup, TemplateSlotId};
use crate::{BattalionType, CompanyAllocation, CompanyKind, FormationKind};

/// A column's first Battalion fixes the compatible organic catalogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum OrganicRole {
    Infantry,
    Motorised,
    Armour,
    Artillery,
    AntiTank,
    AntiAir,
    Recon,
    Engineer,
}

impl OrganicRole {
    pub const fn of(kind: BattalionType) -> Self {
        use BattalionType::*;
        match kind {
            Infantry => Self::Infantry,
            MotorisedInfantry => Self::Motorised,
            LightArmour => Self::Armour,
            LightArtillery | MediumArtillery | HeavyArtillery | SuperHeavyArtillery => {
                Self::Artillery
            }
            LightAntiTank | HeavyAntiTank => Self::AntiTank,
            LightAntiAir | HeavyAntiAir => Self::AntiAir,
            CavalryRecon | MotorisedRecon | ArmouredCarRecon => Self::Recon,
            CombatEngineer => Self::Engineer,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Infantry => "Infantry",
            Self::Motorised => "Motorised",
            Self::Armour => "Armour",
            Self::Artillery => "Artillery",
            Self::AntiTank => "Anti-tank",
            Self::AntiAir => "Anti-air",
            Self::Recon => "Reconnaissance",
            Self::Engineer => "Engineers",
        }
    }
}

impl TemplateBattalion {
    /// Only direct Division specialists use a physical support slot.
    pub const fn division_support(kind: BattalionType) -> bool {
        matches!(
            OrganicRole::of(kind),
            OrganicRole::Recon | OrganicRole::Engineer
        )
    }
}

/// Combat counts columns for Divisions and total Battalions elsewhere.
/// Support includes both physical specialists and abstract establishments.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TemplateCapacity {
    pub combat: usize,
    pub combat_limit: usize,
    pub support: usize,
    pub support_limit: usize,
}

impl TemplateDraft {
    fn node(&self, id: TemplateSlotId) -> Option<&TemplateGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    fn children(&self, id: TemplateSlotId) -> impl Iterator<Item = &TemplateGroup> {
        self.groups.iter().filter(move |g| g.parent == Some(id))
    }

    /// A Regiment inside a Brigade shares its role with its sibling, even
    /// when the selected Regiment is still empty. Divisions have no role.
    pub fn role(&self, id: TemplateSlotId) -> Option<OrganicRole> {
        let group = self.node(id)?;
        if group.kind == FormationKind::Division {
            return None;
        }
        let column = group
            .parent
            .and_then(|p| self.node(p))
            .filter(|p| p.kind == FormationKind::Brigade)
            .unwrap_or(group);
        let first = column
            .battalions
            .first()
            .or_else(|| self.children(column.id).find_map(|g| g.battalions.first()))?;
        Some(OrganicRole::of(first.kind))
    }

    /// Capacity for both incomplete drafts and finished designs. Publication
    /// separately verifies the staff establishment and the full hierarchy.
    pub fn capacity(&self, id: TemplateSlotId) -> Option<TemplateCapacity> {
        use FormationKind::{Brigade, Division, Regiment};
        let group = self.node(id)?;
        let expanded = group.companies.iter().any(|company| {
            company.kind == CompanyKind::HqStaff && company.allocation == CompanyAllocation::Central
        });
        let direct = group.battalions.len();
        let nested = group
            .parent
            .and_then(|p| self.node(p))
            .is_some_and(|p| p.kind == Brigade);
        let (combat, combat_limit, physical) = match group.kind {
            Division => {
                let physical = group
                    .battalions
                    .iter()
                    .filter(|b| TemplateBattalion::division_support(b.kind))
                    .count();
                (
                    direct - physical + self.children(id).count(),
                    if expanded { 5 } else { 3 },
                    physical,
                )
            }
            Brigade => (
                direct + self.children(id).map(|g| g.battalions.len()).sum::<usize>(),
                6,
                0,
            ),
            Regiment => (direct, if expanded && !nested { 4 } else { 3 }, 0),
            _ => return None,
        };
        Some(TemplateCapacity {
            combat,
            combat_limit,
            support: physical + group.companies.len(),
            support_limit: 5,
        })
    }

    // Run only after the common structural pass has proved strict descent.
    // Preview allows missing recipients while building a nested Brigade,
    // never a mixed hierarchy or an already excessive command span.
    pub(super) fn validate_command(
        &self,
        group: &TemplateGroup,
        publish: bool,
    ) -> Result<usize, TemplateError> {
        use FormationKind::{Brigade, Division};
        let id = group.id;
        let capacity = self.capacity(id).ok_or(TemplateError::InvalidHierarchy)?;
        if capacity.support > capacity.support_limit {
            return Err(TemplateError::SupportCapacity(id));
        }
        if capacity.combat > capacity.combat_limit {
            return Err(TemplateError::CombatCapacity(id));
        }
        if publish && group.kind == Division && capacity.combat == 0 {
            return Err(TemplateError::EmptyGroup(id));
        }
        if group.kind == Brigade {
            let children = self.children(id).count();
            if children > 0
                && (!group.battalions.is_empty()
                    || children > 2
                    || publish
                        && (children != 2
                            || self
                                .children(id)
                                .any(|c| !(2..=3).contains(&c.battalions.len()))))
            {
                return Err(TemplateError::BrigadeStructure(id));
            }
        }
        if publish
            && group
                .parent
                .and_then(|p| self.node(p))
                .is_some_and(|p| p.kind == Division)
            && capacity.combat == 1
        {
            return Err(TemplateError::StandaloneBattalion(id));
        }
        let role = self.role(id);
        if let Some(role) = role
            && group
                .battalions
                .iter()
                .any(|b| OrganicRole::of(b.kind) != role)
        {
            return Err(TemplateError::MixedRoles(id));
        }
        let nested = group
            .parent
            .and_then(|p| self.node(p))
            .is_some_and(|p| p.kind == Brigade);
        for (i, company) in group.companies.iter().enumerate() {
            // Distribution is always to direct organic Battalions. A Brigade
            // with two Regiments retains support centrally, avoiding a second
            // allocation to the same child recipients.
            if !company.allowed(group.kind, role)
                || (nested && company.kind == CompanyKind::HqStaff)
                || (company.allocation.is_distributed() && group.battalions.is_empty())
            {
                return Err(TemplateError::InvalidSupport(id));
            }
            if group
                .companies
                .iter()
                .take(i)
                .any(|c| c.kind == company.kind)
            {
                return Err(TemplateError::DuplicateSupport(id));
            }
        }
        Ok(capacity.combat)
    }
}
