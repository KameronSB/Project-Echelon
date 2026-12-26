//! Review proposals only. Historical definitions and physical bindings are
//! read-only. A successor is priced and admitted like any other V2 draft.
use std::collections::BTreeMap;

use super::{
    FormationTemplate, OrganicRole, TemplateBattalion, TemplateDraft, TemplateError, TemplateGroup,
    TemplateKey, TemplateRules, TemplateSlotId,
};
use crate::{
    BattalionType, CompanyAllocation, CompanyKind, CountryId,
    FormationKind::{Brigade, Division, Regiment},
    GameState, SimTick, SupportCompany,
};

const EXPANSION: SupportCompany = SupportCompany {
    kind: CompanyKind::HqStaff,
    allocation: CompanyAllocation::Central,
};

impl FormationTemplate {
    /// Propose a compatible organisation for review. Preserve every Battalion
    /// ID and establishment. Never discard or reassign support silently.
    pub fn conversion_draft(&self) -> Result<TemplateDraft, TemplateError> {
        if self.rules != TemplateRules::LegacyV1 {
            return Err(TemplateError::NotLegacy);
        }
        let mut draft = self.draft.clone();
        for group in &mut draft.groups {
            if group.kind == Regiment {
                match group.battalions.len() {
                    4 if !group.companies.contains(&EXPANSION) => group.companies.push(EXPANSION),
                    5 | 6 => group.kind = Brigade,
                    _ => {}
                }
            }
        }
        draft.expand_division();
        if draft.summary().is_ok() {
            return Ok(draft);
        }
        // A mixed legacy command may need several new columns. Guessing a
        // new recipient for paid support here would silently change its duty.
        if self.draft.groups.iter().any(|g| !g.companies.is_empty()) {
            return Err(TemplateError::ManualConversion);
        }
        let mut columns = BTreeMap::<OrganicRole, Vec<_>>::new();
        for b in self.draft.groups.iter().flat_map(|g| &g.battalions) {
            columns.entry(OrganicRole::of(b.kind)).or_default().push(*b);
        }
        let root = self
            .draft
            .groups
            .first()
            .ok_or(TemplateError::InvalidHierarchy)?
            .id;
        let mut division = TemplateGroup {
            id: root,
            parent: None,
            kind: Division,
            battalions: vec![],
            companies: vec![],
        };
        let mut children = Vec::new();
        for group in columns.values().flat_map(|column| column.chunks(6)) {
            if let [single] = group {
                division.battalions.push(*single);
            } else {
                children.push(group.to_vec());
            }
        }
        // Allocate new HQs against the whole roster, including groups which
        // haven't yet been inserted, so no retained Battalion ID can collide.
        let mut ids = self.draft.clone();
        let mut draft = TemplateDraft {
            name: self.draft.name.clone(),
            groups: vec![division],
        };
        for battalions in children {
            let group = TemplateGroup {
                id: ids.next_slot(),
                parent: Some(root),
                kind: if battalions.len() <= 3 {
                    Regiment
                } else {
                    Brigade
                },
                battalions,
                companies: vec![],
            };
            ids.groups.push(group.clone());
            draft.groups.push(group);
        }
        draft.expand_division();
        draft
            .summary()
            .map_err(|_| TemplateError::ManualConversion)?;
        Ok(draft)
    }
}

impl TemplateDraft {
    fn expand_division(&mut self) {
        if let Some(root) = self.groups.first()
            && root.kind == Division
            && self
                .capacity(root.id)
                .is_some_and(|c| c.combat > c.combat_limit)
            && let Some(root) = self.groups.first_mut()
        {
            root.companies.push(EXPANSION);
        }
    }
}

impl GameState {
    /// Fixed historical opening for the conversion lesson. No player-supplied
    /// roster can enter via this route and it creates no deployed units.
    pub fn seed_legacy_regiment(&mut self, owner: CountryId) -> Result<TemplateKey, TemplateError> {
        if self.country(owner).is_none() {
            return Err(TemplateError::WrongOwner);
        }
        if self.clock().elapsed() != SimTick::ZERO || !self.templates.is_empty() {
            return Err(TemplateError::InvalidHistory);
        }
        self.templates.import_legacy_opening(
            owner,
            &TemplateDraft {
                name: "Legacy Infantry Regiment".to_owned(),
                groups: vec![TemplateGroup {
                    id: TemplateSlotId(1),
                    parent: None,
                    kind: Regiment,
                    battalions: (2..=6)
                        .map(|id| TemplateBattalion {
                            id: TemplateSlotId(id),
                            kind: BattalionType::Infantry,
                        })
                        .collect(),
                    companies: vec![],
                }],
            },
        )
    }
}
