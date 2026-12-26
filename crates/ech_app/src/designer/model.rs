//! Client drafts and popup selections stay local until a version is admitted.
use super::*;
use ech_sim::{
    CompanyAllocation,
    FormationKind::{Brigade, Division, Regiment},
    FormationTemplate, MAX_TEMPLATE_NAME_BYTES, SupportCompany, TemplateBattalion, TemplateError,
    TemplateGroup, TemplateRules, TemplateScope, TemplateSummary,
};
pub(super) const LIBRARY: usize = 7;

/// Repeated groups get new IDs for every descendant. Allocation refers to the
/// recipient slots within each copy, never to a deployed unit or the original.
fn copy_group(
    draft: &mut TemplateDraft,
    source: TemplateSlotId,
    parent: TemplateSlotId,
) -> Option<TemplateSlotId> {
    let mut group = draft.groups.iter().find(|g| g.id == source)?.clone();
    let children: Vec<_> = draft
        .groups
        .iter()
        .filter(|g| g.parent == Some(source))
        .map(|g| g.id)
        .collect();
    let id = draft.next_slot();
    group.id = id;
    group.parent = Some(parent);
    // Remainders follow ascending IDs, independent of drag/reorder history.
    // Allocate in that same order, then restore the original display order.
    let mut slots: Vec<_> = std::mem::take(&mut group.battalions)
        .into_iter()
        .enumerate()
        .collect();
    slots.sort_unstable_by_key(|(_, slot)| slot.id);
    draft.groups.push(group);
    let mut display = std::collections::BTreeMap::new();
    for (index, mut slot) in slots {
        slot.id = draft.next_slot();
        display.insert(slot.id, index);
        draft.groups.last_mut()?.battalions.push(slot);
    }
    draft
        .groups
        .last_mut()?
        .battalions
        .sort_unstable_by_key(|slot| display.get(&slot.id));
    for child in children {
        copy_group(draft, child, id)?;
    }
    Some(id)
}

fn descendants(draft: &TemplateDraft, id: TemplateSlotId, ids: &mut Vec<TemplateSlotId>) {
    ids.push(id);
    for g in draft.groups.iter().filter(|g| g.parent == Some(id)) {
        descendants(draft, g.id, ids);
    }
}

fn page_after(page: usize, next: bool, len: usize, count: usize) -> usize {
    let new = if next {
        page.saturating_add(1)
    } else {
        page.saturating_sub(1)
    };
    new.min(len.saturating_sub(1) / count)
}

/// The picker and focused quote are independent of the draft. A popup may
/// be dismissed without losing the current command, inspection or draft.
#[derive(Default)]
pub(super) struct Editor {
    pub draft: Option<TemplateDraft>,
    pub base: Option<TemplateKey>,
    pub compare: Option<TemplateKey>,
    pub focus: Option<TemplateSlotId>,
    pub support: bool,
    pub expanded: Option<TemplateSlotId>,
    pub target: Option<usize>,
    pub popup: bool,
    pub collapsed: bool,
    pub column: bool,
    pub position: Option<Vec2>,
    pub revision: u64,
    pub renaming: Option<String>,
    pub changed: bool,
    pub summary: Option<TemplateSummary>,
    pub invalid: Option<TemplateError>,
    pub library_page: usize,
    pub report: Report,
    pub headquarters: bool,
    pub legacy: bool,
    pub converting: bool,
    pub conversion: Option<Result<TemplateDraft, TemplateError>>,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Report {
    #[default]
    Overview,
    Equipment,
    Allocation,
}

/// Slot indices in the support rail count abstract establishments first
/// followed by physical specialists. Neither can consume a combat column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Company(usize),
    Battalion(usize),
}

pub(super) fn physical(group: &TemplateGroup, kind: BattalionType) -> bool {
    group.kind == Division && TemplateBattalion::division_support(kind)
}

pub(super) fn battalions(
    group: &TemplateGroup,
    support: bool,
) -> impl Iterator<Item = (usize, &TemplateBattalion)> {
    group
        .battalions
        .iter()
        .enumerate()
        .filter(move |(_, b)| physical(group, b.kind) == support)
}

pub(super) fn target_at(group: &TemplateGroup, support: bool, index: usize) -> Option<Target> {
    let offset = if support { group.companies.len() } else { 0 };
    if index < offset {
        return Some(Target::Company(index));
    }
    battalions(group, support)
        .nth(index - offset)
        .map(|(i, _)| Target::Battalion(i))
}

impl Editor {
    pub fn start(&mut self, kind: FormationKind) {
        let id = TemplateSlotId(1);
        *self = Self {
            revision: self.revision.wrapping_add(1),
            focus: Some(id),
            compare: self.compare,
            position: self.position,
            draft: Some(TemplateDraft {
                name: format!("1st {kind:?}"),
                groups: vec![TemplateGroup {
                    id,
                    parent: None,
                    kind,
                    battalions: vec![],
                    companies: vec![],
                }],
            }),
            ..default()
        };
        self.price();
    }

    pub fn load(&mut self, item: &FormationTemplate) {
        let legacy = item.rules == TemplateRules::LegacyV1;
        *self = Self {
            revision: self.revision.wrapping_add(1),
            draft: Some(item.draft.clone()),
            summary: Some(item.summary.clone()),
            base: Some(item.key),
            compare: self.compare,
            position: self.position,
            focus: item.draft.groups.first().map(|g| g.id),
            legacy,
            conversion: legacy.then(|| item.conversion_draft()),
            ..default()
        };
    }

    pub fn current(&self) -> Option<&TemplateGroup> {
        let id = self.focus?;
        self.draft.as_ref()?.groups.iter().find(|g| g.id == id)
    }

    pub fn scope(&self) -> Option<&TemplateGroup> {
        let draft = self.draft.as_ref()?;
        self.expanded
            .and_then(|id| draft.groups.iter().find(|g| g.id == id))
            .or_else(|| draft.groups.first())
    }

    pub fn select(&mut self, id: TemplateSlotId) {
        let Some(draft) = self.draft.as_ref() else {
            return;
        };
        let Some(group) = draft.groups.iter().find(|g| g.id == id) else {
            return;
        };
        if self.expanded != Some(id) {
            self.expanded = group
                .parent
                .filter(|p| draft.groups.first().is_some_and(|root| root.id != *p));
        }
        self.focus = Some(id);
        self.cancel_slot();
        self.headquarters = false;
        self.support = false;
        self.report = Report::Overview;
    }

    pub fn cancel_slot(&mut self) -> bool {
        let was = self.popup;
        self.target = None;
        self.popup = false;
        self.column = false;
        was
    }

    pub fn target_slot(&self) -> Option<Target> {
        target_at(self.current()?, self.support, self.target?)
    }

    pub fn quote_scope(&self) -> TemplateScope {
        if let Some(group) = self.current() {
            if self.headquarters {
                return TemplateScope::Headquarters(group.id);
            }
            match self.target_slot() {
                Some(Target::Company(i)) => return TemplateScope::Support(group.id, i),
                Some(Target::Battalion(i)) => {
                    if let Some(b) = group.battalions.get(i) {
                        return TemplateScope::Battalion(b.id);
                    }
                }
                None => {}
            }
            if group.parent.is_some() {
                return TemplateScope::Group(group.id);
            }
        }
        TemplateScope::Design
    }

    fn price(&mut self) {
        self.changed = true;
        if let Some(draft) = &self.draft {
            match draft.summary() {
                Ok(summary) => {
                    self.invalid = None;
                    self.summary = Some(summary);
                }
                Err(error) => {
                    self.invalid = Some(error);
                    self.summary = draft.preview().ok();
                }
            }
        }
    }

    pub fn commit_name(&mut self) {
        if let Some(name) = self.renaming.take()
            && !self.legacy
            && let Some(draft) = &mut self.draft
            && draft.name != name.trim()
        {
            draft.name = name.trim().to_owned();
            self.revision = self.revision.wrapping_add(1);
            self.price();
        }
    }

    pub fn change(&self, duplicate: bool) -> Option<TemplateChange> {
        let draft = self.draft.as_ref()?;
        if self.invalid.is_some() || self.legacy {
            return None;
        }
        if duplicate && !self.changed {
            let mut name = draft.name.clone();
            while name.len() + 7 > MAX_TEMPLATE_NAME_BYTES {
                name.pop()?;
            }
            Some(TemplateChange::Duplicate {
                source: self.base?,
                name: format!("{name} (copy)"),
            })
        } else if duplicate || !self.changed {
            None
        } else if self.converting {
            Some(TemplateChange::Convert {
                base: self.base?,
                draft: draft.clone(),
            })
        } else if let Some(base) = self.base {
            Some(TemplateChange::Edit {
                base,
                draft: draft.clone(),
            })
        } else {
            Some(TemplateChange::Create(draft.clone()))
        }
    }

    pub fn choices(&self) -> impl Iterator<Item = SupportCompany> + '_ {
        self.current().into_iter().flat_map(|g| {
            let role = self.draft.as_ref().and_then(|d| d.role(g.id));
            SupportCompany::choices(g.kind, role)
                .filter(move |c| !c.allocation.is_distributed() || !g.battalions.is_empty())
        })
    }

    fn company(&self, kind: CompanyKind) -> Result<SupportCompany, TemplateError> {
        let choices = || self.choices().filter(|c| c.kind == kind);
        choices()
            .find(|c| c.allocation == CompanyAllocation::Central)
            .or_else(|| choices().next())
            .ok_or(TemplateError::InvalidSlot)
    }

    /// Stage a change on a private copy. The same transition drives popup
    /// eligibility, the displayed HQ price delta and the committed local edit.
    fn candidate(
        &self,
        action: Action,
    ) -> Result<(TemplateDraft, Option<TemplateSlotId>), TemplateError> {
        use Action::*;
        use TemplateError::InvalidSlot;
        if action == Convert && self.legacy {
            let draft = self.conversion.clone().ok_or(InvalidSlot)??;
            let selected = draft.groups.first().map(|g| g.id);
            return Ok((draft, selected));
        }
        if self.legacy {
            return Err(InvalidSlot);
        }
        let mut draft = self.draft.clone().ok_or(InvalidSlot)?;
        let focus = self.focus.ok_or(InvalidSlot)?;
        let index = draft
            .groups
            .iter()
            .position(|g| g.id == focus)
            .ok_or(InvalidSlot)?;
        let next = draft.next_slot();
        let group = draft.groups.get_mut(index).ok_or(InvalidSlot)?;
        let mut select = None;
        let slot = self.target_slot();
        match action {
            Group(kind) => {
                draft.groups.push(TemplateGroup {
                    id: next,
                    parent: Some(focus),
                    kind,
                    battalions: vec![],
                    companies: vec![],
                });
                select = Some(next);
            }
            FormRegiment if group.kind == Division && !self.support => {
                let Some(Target::Battalion(i)) = slot else {
                    return Err(InvalidSlot);
                };
                let b = group.battalions.remove(i);
                draft.groups.push(TemplateGroup {
                    id: next,
                    parent: Some(focus),
                    kind: Regiment,
                    battalions: vec![b],
                    companies: vec![],
                });
                select = Some(next);
            }
            Upgrade if group.kind == Regiment => {
                group.kind = Brigade;
                group.companies.retain(|c| c.kind != CompanyKind::HqStaff);
                select = Some(focus);
            }
            RepeatGroup => {
                let parent = group.parent.ok_or(InvalidSlot)?;
                select = Some(copy_group(&mut draft, focus, parent).ok_or(InvalidSlot)?);
            }
            RemoveGroup => {
                let parent = group.parent.ok_or(InvalidSlot)?;
                let mut remove = vec![];
                descendants(&draft, focus, &mut remove);
                draft.groups.retain(|g| !remove.contains(&g.id));
                select = Some(parent);
            }
            MoveGroup(later) => {
                let parent = group.parent;
                let mut siblings = draft
                    .groups
                    .iter()
                    .enumerate()
                    .filter_map(|(i, g)| (g.parent == parent).then_some(i));
                let other = if later {
                    siblings.find(|&i| i > index)
                } else {
                    siblings.rev().find(|&i| i < index)
                }
                .ok_or(InvalidSlot)?;
                draft.groups.swap(index, other);
                select = Some(focus);
            }
            Add(kind) if self.support == physical(group, kind) => match slot {
                Some(Target::Battalion(i)) => {
                    group.battalions.get_mut(i).ok_or(InvalidSlot)?.kind = kind
                }
                other => {
                    if let Some(Target::Company(i)) = other {
                        group.companies.remove(i);
                    }
                    group.battalions.push(TemplateBattalion { id: next, kind });
                }
            },
            Company(kind) => {
                let item = self.company(kind)?;
                match slot {
                    Some(Target::Company(i)) => {
                        *group.companies.get_mut(i).ok_or(InvalidSlot)? = item
                    }
                    other => {
                        if let Some(Target::Battalion(i)) = other {
                            if !self.support {
                                return Err(InvalidSlot);
                            }
                            group.battalions.remove(i);
                        }
                        group.companies.push(item);
                    }
                }
            }
            Establish(mode) => {
                let Some(Target::Company(i)) = slot else {
                    return Err(InvalidSlot);
                };
                group.companies.get_mut(i).ok_or(InvalidSlot)?.allocation = mode;
            }
            Remove(i) => match target_at(group, self.support, i).ok_or(InvalidSlot)? {
                Target::Company(j) => {
                    group.companies.remove(j);
                }
                Target::Battalion(j) => {
                    group.battalions.remove(j);
                }
            },
            Move(i, later) => {
                let to = if later {
                    i.checked_add(1)
                } else {
                    i.checked_sub(1)
                }
                .ok_or(InvalidSlot)?;
                let at = |j| target_at(group, self.support, j);
                match (at(i), at(to)) {
                    (Some(Target::Company(a)), Some(Target::Company(b))) => {
                        group.companies.swap(a, b)
                    }
                    (Some(Target::Battalion(a)), Some(Target::Battalion(b))) => {
                        group.battalions.swap(a, b)
                    }
                    _ => return Err(InvalidSlot),
                }
            }
            _ => return Err(InvalidSlot),
        }
        Ok((draft, select))
    }

    pub fn preview(&self, action: Action) -> Result<TemplateSummary, TemplateError> {
        self.candidate(action)?.0.preview()
    }

    pub fn edit(&mut self, action: Action) -> Result<(), TemplateError> {
        use Action::*;
        if let Rebuild(root @ (Regiment | Brigade | Division)) = action
            && self.legacy
            && matches!(self.conversion, Some(Err(_)))
        {
            let base = self.base.ok_or(TemplateError::InvalidSlot)?;
            self.start(root);
            self.compare = Some(base);
            self.base = Some(base);
            self.converting = true;
            return Ok(());
        }
        let (draft, select) = self.candidate(action)?;
        // Preview enforces hard doctrine while publication additionally
        // requires a complete name, command structure and minimum staffing.
        let (quote, invalid) = match draft.summary() {
            Ok(quote) => (quote, None),
            Err(error) => (draft.preview()?, Some(error)),
        };
        if action == Convert {
            self.compare = self.base;
            self.converting = true;
            self.legacy = false;
            self.conversion = None;
        }
        let slot = self.target_slot();
        self.summary = Some(quote);
        self.revision = self.revision.wrapping_add(1);
        self.invalid = invalid;
        self.changed = true;
        self.draft = Some(draft);
        if let Some(id) = select {
            self.select(id);
        } else {
            match action {
                Company(_) => {
                    self.support = true;
                    self.target = match slot {
                        Some(Target::Company(i)) => Some(i),
                        _ => self
                            .current()
                            .and_then(|g| g.companies.len().checked_sub(1)),
                    };
                    self.popup = true;
                }
                Establish(_) => {
                    self.report = super::Report::Allocation;
                }
                Move(i, later) => {
                    self.target = if later {
                        i.checked_add(1)
                    } else {
                        i.checked_sub(1)
                    }
                }
                _ => {
                    self.cancel_slot();
                }
            }
        }
        Ok(())
    }

    pub fn navigate(&mut self, action: Action, library_count: usize) {
        use Action::*;
        match action {
            Collapse => self.collapsed = !self.collapsed,
            LibraryPage(next) => {
                self.library_page = page_after(self.library_page, next, library_count, LIBRARY)
            }
            Select(id) => self.select(id),
            Expand(id) => {
                if let Some(group) = self
                    .draft
                    .as_ref()
                    .and_then(|d| d.groups.iter().find(|g| g.id == id))
                    && group.kind == Brigade
                    && group.parent.is_some()
                {
                    self.expanded = (self.expanded != Some(id)).then_some(id);
                    self.select(id);
                }
            }
            Slot(id, support, index) => {
                if let Some(group) = self
                    .draft
                    .as_ref()
                    .and_then(|d| d.groups.iter().find(|g| g.id == id))
                {
                    let target = target_at(group, support, index).map(|_| index);
                    self.select(id);
                    self.support = support;
                    self.target = target;
                    self.popup = true;
                }
            }
            Column(id) => {
                self.select(id);
                self.popup = true;
                self.column = true;
            }
            Root => {
                if let Some(root) = self.draft.as_ref().and_then(|d| d.groups.first()) {
                    self.expanded = None;
                    self.select(root.id);
                }
            }
            Support | Battalions | Headquarters => {
                self.cancel_slot();
                self.support = action == Support;
                self.headquarters = action == Headquarters;
                self.report = super::Report::Overview;
            }
            Inspect => {
                self.popup = false;
                self.report = super::Report::Overview;
            }
            CloseChoices => {
                self.cancel_slot();
            }
            Report(view) => self.report = view,
            Rename if !self.legacy => self.renaming = self.draft.as_ref().map(|d| d.name.clone()),
            _ => {}
        }
    }
}
