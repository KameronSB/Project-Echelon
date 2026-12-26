//! Reusable organic designs. Nothing here owns a physical unit, a national
//! balance, an operational attachment or a queue of deployment work.
use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use crate::{BattalionType, CompanyShare, FormationKind, SupportCompany};

mod accounting;
mod conversion;
mod library;
mod organisation;
#[cfg(test)]
mod tests;

pub use accounting::{TemplateEquipment, TemplateScope, TemplateSummary, TemplateWarning};
pub use library::{FormationTemplate, TemplateLibrary};

pub use organisation::{OrganicRole, TemplateCapacity};

pub const MAX_TEMPLATE_NAME_BYTES: usize = 64;
pub const MAX_TEMPLATE_GROUPS: usize = 64;
pub const MAX_TEMPLATE_BATTALIONS: usize = 256;
/// Storage bound retained for V1. V2 commands have five support slots.
pub const MAX_TEMPLATE_COMPANIES: usize = 24;

/// Unique across the session library, independent of deployed FormationId.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct TemplateId(pub u32);

/// Pin this pair when referring to an approved establishment.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct TemplateKey {
    pub id: TemplateId,
    pub version: u32,
}

/// Local identity within a design. Reordering never renumbers a slot.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct TemplateSlotId(pub u32);

/// One proposed Battalion. The immutable catalogue supplies its establishment.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TemplateBattalion {
    pub id: TemplateSlotId,
    pub kind: BattalionType,
}

impl TemplateBattalion {
    /// Existing Light AT Battalions retain their catalogue and deployed IDs.
    pub fn choices() -> impl Iterator<Item = BattalionType> {
        BattalionType::ALL
            .into_iter()
            .filter(|kind| *kind != BattalionType::LightAntiTank)
    }
}

/// A single organic command node. Direct Battalions are owned here only.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TemplateGroup {
    pub id: TemplateSlotId,
    pub parent: Option<TemplateSlotId>,
    pub kind: FormationKind,
    pub battalions: Vec<TemplateBattalion>,
    pub companies: Vec<SupportCompany>,
}

impl TemplateGroup {
    /// Inspect allocations on demand. The shares never enter the price a second time.
    pub fn company_shares(&self, company: SupportCompany) -> Vec<CompanyShare<TemplateSlotId>> {
        let recipients: Vec<_> = self.battalions.iter().map(|b| b.id).collect();
        company.distribute(&recipients)
    }
}

/// Authoring order is retained. The first group is the root. Parent IDs alone
/// determine membership, even if a child precedes its parent in the editor.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TemplateDraft {
    pub name: String,
    pub groups: Vec<TemplateGroup>,
}

/// Rules are pinned on immutable revisions. Commands cannot select old rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TemplateRules {
    LegacyV1,
    V2,
}

/// Country ownership comes from the host. Edits require the current revision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TemplateChange {
    Create(TemplateDraft),
    Edit {
        base: TemplateKey,
        draft: TemplateDraft,
    },
    Duplicate {
        source: TemplateKey,
        name: String,
    },
    /// Publish an explicitly reviewed successor to a historical design.
    Convert {
        base: TemplateKey,
        draft: TemplateDraft,
    },
}

/// Structural errors block publication. Advisory composition concerns never do.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TemplateError {
    InvalidName,
    InvalidSlot,
    InvalidHierarchy,
    EmptyGroup(TemplateSlotId),
    CompanyOutsideRegiment,
    LightAntiTank,
    DesignTooLarge,
    LibraryFull,
    UnknownTemplate,
    WrongOwner,
    StaleVersion,
    InvalidHistory,
    ConversionRequired,
    NotLegacy,
    CombatCapacity(TemplateSlotId),
    SupportCapacity(TemplateSlotId),
    InvalidSupport(TemplateSlotId),
    DuplicateSupport(TemplateSlotId),
    MixedRoles(TemplateSlotId),
    BrigadeStructure(TemplateSlotId),
    StandaloneBattalion(TemplateSlotId),
    ManualConversion,
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidName => {
                "Choose a nonblank name of at most 64 UTF-8 bytes without control characters."
            }
            Self::InvalidSlot => "Use unique, nonzero group and Battalion IDs.",
            Self::InvalidHierarchy => "Use one root and attach every group to a higher echelon.",
            Self::EmptyGroup(id) => {
                return write!(f, "Add a Battalion or subordinate to group {}.", id.0);
            }
            Self::CompanyOutsideRegiment => "Support companies belong to Regiments.",
            Self::LightAntiTank => "Choose heavy anti-tank or add an organic anti-tank company.",
            Self::DesignTooLarge => {
                "Design exceeds 64 groups, 256 Battalions or 24 companies per Regiment."
            }
            Self::LibraryFull => "Template library storage limit reached.",
            Self::UnknownTemplate => "Template version unavailable.",
            Self::WrongOwner => "Template belongs to another country.",
            Self::StaleVersion => "A newer version exists. Reopen it before editing.",
            Self::ConversionRequired => "Review a V2 conversion before editing or duplicating a legacy design.",
            Self::NotLegacy => "This design already uses current rules.",
            Self::ManualConversion => "Rebuild as a new design. The legacy roster cannot fit V2 without changing its support or splitting the force.",
            Self::CombatCapacity(id) => return write!(f, "Command {} exceeds its combat limit. Check HQ staff and subordinate size.", id.0),
            Self::SupportCapacity(id) => return write!(f, "Command {} has only five support slots, including expanded HQ staff.", id.0),
            Self::InvalidSupport(id) => return write!(f, "Choose support and allocation appropriate to command {} and its direct Battalions.", id.0),
            Self::DuplicateSupport(id) => return write!(f, "Use only one establishment of each support type in command {}.", id.0),
            Self::MixedRoles(id) => return write!(f, "Keep one organic role throughout command {}. Use a separate column for a different role.", id.0),
            Self::BrigadeStructure(id) => return write!(f, "Brigade {} needs direct Battalions or two Regiments of two to three Battalions each.", id.0),
            Self::StandaloneBattalion(id) => return write!(f, "Add a second Battalion to command {} or report directly to Division HQ.", id.0),
            Self::InvalidHistory => "Inconsistent template history.",
        })
    }
}

impl std::error::Error for TemplateError {}

impl TemplateDraft {
    fn slot_ids(&self) -> impl Iterator<Item = TemplateSlotId> + '_ {
        self.groups
            .iter()
            .flat_map(|g| std::iter::once(g.id).chain(g.battalions.iter().map(|b| b.id)))
    }

    /// A fresh slot in this draft, including when a supplied ID reaches u32::MAX.
    pub fn next_slot(&self) -> TemplateSlotId {
        let highest = self.slot_ids().map(|id| id.0).max().unwrap_or_default();
        if let Some(next) = highest.checked_add(1) {
            return TemplateSlotId(next);
        }
        (1..=u32::MAX)
            .map(TemplateSlotId)
            .find(|&candidate| !self.slot_ids().any(|id| id == candidate))
            .unwrap_or(TemplateSlotId(0))
    }

    /// Preview incomplete work including unnamed designs and empty nodes.
    pub fn preview(&self) -> Result<TemplateSummary, TemplateError> {
        self.evaluate(false, TemplateRules::V2)
    }

    /// Validate the same structure and prices required at publication.
    pub fn summary(&self) -> Result<TemplateSummary, TemplateError> {
        self.evaluate(true, TemplateRules::V2)
    }

    fn evaluate(
        &self,
        publish: bool,
        rules: TemplateRules,
    ) -> Result<TemplateSummary, TemplateError> {
        if publish
            && (self.name.len() > MAX_TEMPLATE_NAME_BYTES
                || self.name.trim().is_empty()
                || self.name.chars().any(char::is_control))
        {
            return Err(TemplateError::InvalidName);
        }
        if self.groups.len() > MAX_TEMPLATE_GROUPS {
            return Err(TemplateError::DesignTooLarge);
        }
        if self.groups.is_empty() {
            return Err(TemplateError::InvalidHierarchy);
        }
        let mut remaining = MAX_TEMPLATE_BATTALIONS;
        let mut groups = BTreeMap::new();
        for group in &self.groups {
            remaining = remaining
                .checked_sub(group.battalions.len())
                .ok_or(TemplateError::DesignTooLarge)?;
            if group.companies.len() > MAX_TEMPLATE_COMPANIES {
                return Err(TemplateError::DesignTooLarge);
            }
            if rules == TemplateRules::LegacyV1 {
                if group.kind != FormationKind::Regiment && !group.companies.is_empty() {
                    return Err(TemplateError::CompanyOutsideRegiment);
                }
                if !group.companies.iter().all(|c| c.is_legacy()) {
                    return Err(TemplateError::InvalidSupport(group.id));
                }
            }
            if group
                .battalions
                .iter()
                .any(|b| b.kind == BattalionType::LightAntiTank)
            {
                return Err(TemplateError::LightAntiTank);
            }
            groups.insert(group.id, (group.kind, group.battalions.len()));
        }
        let mut ids = std::collections::BTreeSet::new();
        if self.slot_ids().any(|id| id.0 == 0 || !ids.insert(id)) {
            return Err(TemplateError::InvalidSlot);
        }
        // Exactly one root plus strict descent proves connectivity and rules
        // out cycles, without following user-provided chains recursively.
        use FormationKind::{Brigade, Division, Regiment};
        for (index, group) in self.groups.iter().enumerate() {
            match (index, group.parent, group.kind) {
                (0, None, Division | Brigade | Regiment) => {}
                (1.., Some(parent), kind) => {
                    let (superior, count) = groups
                        .get_mut(&parent)
                        .ok_or(TemplateError::InvalidHierarchy)?;
                    if !matches!(
                        (*superior, kind),
                        (Division, Brigade | Regiment) | (Brigade, Regiment)
                    ) {
                        return Err(TemplateError::InvalidHierarchy);
                    }
                    *count += 1;
                }
                _ => return Err(TemplateError::InvalidHierarchy),
            }
        }
        let mut summary = TemplateSummary::default();
        for group in &self.groups {
            let &(_, span) = groups.get(&group.id).ok_or(TemplateError::InvalidSlot)?;
            if publish && span == 0 {
                return Err(TemplateError::EmptyGroup(group.id));
            }
            let span = match rules {
                TemplateRules::LegacyV1 => span,
                TemplateRules::V2 => self.validate_command(group, publish)?,
            };
            summary.add_group(group, span);
        }
        Ok(summary.finish())
    }
}
