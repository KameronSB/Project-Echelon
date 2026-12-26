//! Client drafts are independent copies. Only a successful receipt advances the saved key.
use super::*;
use ech_sim::{
    CompanyAllocation, FormationTemplate, MAX_TEMPLATE_NAME_BYTES, SupportCompany,
    TemplateBattalion, TemplateError, TemplateGroup, TemplateSummary,
};

pub(super) const SLOTS: usize = 5;
pub(super) const GROUPS: usize = 5;
pub(super) const LIBRARY: usize = 7;

#[derive(Default)]
pub(super) struct Editor {
    pub draft: Option<TemplateDraft>,
    pub base: Option<TemplateKey>,
    pub compare: Option<TemplateKey>,
    pub focus: Option<TemplateSlotId>,
    pub support: bool,
    /// The centre of the grid, when drilling into a Division's Brigade.
    pub expanded: Option<TemplateSlotId>,
    /// Index in the focused command's direct roster. None means append.
    pub target: Option<usize>,
    /// Repaint composition and costs only on a successful draft mutation.
    pub revision: u64,
    pub renaming: Option<String>,
    pub changed: bool,
    pub summary: Option<TemplateSummary>,
    pub invalid: Option<TemplateError>,
    pub slot_page: usize,
    pub group_page: usize,
    pub library_page: usize,
    pub report: Report,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Report {
    #[default]
    Overview,
    Equipment,
    Allocation,
}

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

pub(super) fn shift<T>(items: &mut [T], at: usize, later: bool) -> usize {
    let to = if later {
        at.saturating_add(1)
    } else {
        at.saturating_sub(1)
    };
    if at < items.len() && to < items.len() {
        items.swap(at, to);
        to
    } else {
        at
    }
}

impl Editor {
    pub fn start(&mut self, kind: FormationKind) {
        let id = TemplateSlotId(1);
        *self = Self {
            revision: self.revision.wrapping_add(1),
            focus: Some(id),
            changed: true,
            compare: self.compare,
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
        *self = Self {
            revision: self.revision.wrapping_add(1),
            draft: Some(item.draft.clone()),
            summary: Some(item.summary.clone()),
            base: Some(item.key),
            compare: self.compare,
            focus: item.draft.groups.first().map(|g| g.id),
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
        let root = draft.groups.first().map(|g| g.id);
        if self.expanded != Some(id) {
            self.expanded = group.parent.filter(|p| Some(*p) != root);
            self.group_page = draft
                .groups
                .iter()
                .filter(|g| g.parent == group.parent)
                .position(|g| g.id == id)
                .unwrap_or_default()
                / GROUPS;
        } else {
            let children = draft.groups.iter().filter(|g| g.parent == Some(id)).count();
            self.group_page = self.group_page.min(children.saturating_sub(1) / GROUPS);
        }
        self.focus = Some(id);
        self.slot_page = 0;
        self.target = None;
        self.support = false;
        self.report = Report::Overview;
    }

    pub fn cancel_slot(&mut self) -> bool {
        self.target.take().is_some()
    }

    pub fn slot_count(&self) -> usize {
        self.current().map_or(0, |g| {
            if self.support {
                g.companies.len()
            } else {
                g.battalions.len()
            }
        })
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
        if self.invalid.is_some() {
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
        } else if let Some(base) = self.base {
            Some(TemplateChange::Edit {
                base,
                draft: draft.clone(),
            })
        } else {
            Some(TemplateChange::Create(draft.clone()))
        }
    }

    /// Bounded transactional draft mutation. A rejected deep copy or oversized
    /// roster cannot strand the editor on a nonexistent group.
    pub fn edit(&mut self, action: Action) -> Result<(), TemplateError> {
        let Some(mut draft) = self.draft.clone() else {
            return Ok(());
        };
        let Some(focus) = self.focus else {
            return Ok(());
        };
        let index = draft
            .groups
            .iter()
            .position(|g| g.id == focus)
            .ok_or(TemplateError::InvalidSlot)?;
        let next = draft.next_slot();
        let Some(group) = draft.groups.get_mut(index) else {
            return Err(TemplateError::InvalidSlot);
        };
        let mut select = None;
        let mut page = self.slot_page;
        match action {
            Action::Group(_) | Action::Column(_) => {
                let parent = if let Action::Column(id) = action {
                    id
                } else {
                    focus
                };
                let kind = if let Action::Group(kind) = action {
                    kind
                } else {
                    FormationKind::Regiment
                };
                draft.groups.push(TemplateGroup {
                    id: next,
                    parent: Some(parent),
                    kind,
                    battalions: vec![],
                    companies: vec![],
                });
                select = Some(next);
            }
            Action::RepeatGroup => {
                if let Some(parent) = group.parent {
                    select = Some(
                        copy_group(&mut draft, focus, parent).ok_or(TemplateError::InvalidSlot)?,
                    );
                }
            }
            Action::RemoveGroup => {
                if let Some(parent) = group.parent {
                    let mut remove = vec![];
                    descendants(&draft, focus, &mut remove);
                    draft.groups.retain(|g| !remove.contains(&g.id));
                    select = Some(parent);
                }
            }
            Action::MoveGroup(later) => {
                let parent = group.parent;
                let siblings: Vec<_> = draft
                    .groups
                    .iter()
                    .enumerate()
                    .filter_map(|(i, g)| (g.parent == parent).then_some(i))
                    .collect();
                if let Some(&other) = siblings
                    .iter()
                    .find(|&&i| i > index)
                    .filter(|_| later)
                    .or_else(|| {
                        siblings
                            .iter()
                            .rev()
                            .find(|&&i| i < index)
                            .filter(|_| !later)
                    })
                {
                    draft.groups.swap(index, other);
                    select = Some(focus);
                }
            }
            Action::Add(kind) => {
                if let Some(i) = self.target.filter(|_| !self.support) {
                    // Replacing a role keeps the recipient identity and the
                    // allocation of all distributed company remainders.
                    group
                        .battalions
                        .get_mut(i)
                        .ok_or(TemplateError::InvalidSlot)?
                        .kind = kind;
                } else {
                    page = group.battalions.len() / SLOTS;
                    group.battalions.push(TemplateBattalion { id: next, kind });
                }
            }
            Action::Company(kind) => {
                if let Some(i) = self.target.filter(|_| self.support) {
                    group
                        .companies
                        .get_mut(i)
                        .ok_or(TemplateError::InvalidSlot)?
                        .kind = kind;
                } else {
                    page = group.companies.len() / SLOTS;
                    group.companies.push(SupportCompany {
                        kind,
                        allocation: CompanyAllocation::Central,
                    });
                }
            }
            Action::Allocate(i) => {
                let item = group
                    .companies
                    .get_mut(i)
                    .ok_or(TemplateError::InvalidSlot)?;
                item.allocation = match item.allocation {
                    CompanyAllocation::Central => CompanyAllocation::Distributed,
                    CompanyAllocation::Distributed => CompanyAllocation::Central,
                };
                self.report = Report::Allocation;
            }
            Action::Remove(i) => {
                if self.support && i < group.companies.len() {
                    group.companies.remove(i);
                } else if !self.support && i < group.battalions.len() {
                    group.battalions.remove(i);
                }
            }
            Action::Move(i, later) => {
                page = if self.support {
                    shift(&mut group.companies, i, later)
                } else {
                    shift(&mut group.battalions, i, later)
                } / SLOTS;
            }
            _ => return Ok(()),
        }
        let (quote, invalid) = match draft.summary() {
            Ok(quote) => (quote, None),
            Err(error @ (TemplateError::EmptyGroup(_) | TemplateError::InvalidName)) => {
                (draft.preview()?, Some(error))
            }
            Err(error) => return Err(error),
        };
        self.summary = Some(quote);
        self.revision = self.revision.wrapping_add(1);
        self.invalid = invalid;
        self.changed = true;
        self.draft = Some(draft);
        if let Some(id) = select {
            self.select(id);
        } else {
            self.slot_page = page.min(self.slot_count().saturating_sub(1) / SLOTS);
            self.target = match action {
                Action::Allocate(i) => self.target.filter(|&target| target == i),
                Action::Move(i, later) if self.target.is_some() => Some(if later {
                    i.saturating_add(1).min(self.slot_count().saturating_sub(1))
                } else {
                    i.saturating_sub(1)
                }),
                _ => None,
            };
        }
        Ok(())
    }

    pub fn navigate(&mut self, action: Action, library_count: usize) {
        match action {
            Action::SlotPage(next) => {
                self.target = None;
                self.slot_page = page_after(self.slot_page, next, self.slot_count(), SLOTS)
            }
            Action::GroupPage(next) => {
                if let Some(scope) = self.scope().map(|g| g.id)
                    && let Some(draft) = &self.draft
                {
                    let count = draft
                        .groups
                        .iter()
                        .filter(|g| g.parent == Some(scope))
                        .count();
                    let page = page_after(self.group_page, next, count, GROUPS);
                    self.select(scope);
                    self.group_page = page;
                }
            }
            Action::LibraryPage(next) => {
                self.library_page = page_after(self.library_page, next, library_count, LIBRARY)
            }
            Action::Select(id) => self.select(id),
            Action::Expand(id) => {
                if let Some(group) = self
                    .draft
                    .as_ref()
                    .and_then(|d| d.groups.iter().find(|g| g.id == id))
                    && group.kind == FormationKind::Brigade
                    && group.parent.is_some()
                {
                    self.expanded = (self.expanded != Some(id)).then_some(id);
                    self.group_page = 0;
                    self.select(id);
                }
            }
            Action::Slot(id, support, index) => {
                if let Some(group) = self
                    .draft
                    .as_ref()
                    .and_then(|d| d.groups.iter().find(|g| g.id == id))
                    && (!support || group.kind == FormationKind::Regiment)
                {
                    let count = if support {
                        group.companies.len()
                    } else {
                        group.battalions.len()
                    };
                    self.select(id);
                    self.support = support;
                    self.target = (index < count).then_some(index);
                    self.slot_page = index.min(count.saturating_sub(1)) / SLOTS;
                }
            }
            Action::Root => {
                if let Some(root) = self.draft.as_ref().and_then(|d| d.groups.first()) {
                    self.select(root.id);
                }
            }
            Action::Support | Action::Battalions => {
                self.target = None;
                self.support = action == Action::Support;
                self.slot_page = 0;
                self.report = Report::Overview;
            }
            Action::Report(view) => self.report = view,
            Action::Rename => self.renaming = self.draft.as_ref().map(|d| d.name.clone()),
            _ => {}
        }
    }
}
