use std::{fmt, sync::Arc};

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{Error, SeqAccess, Visitor},
    ser::SerializeSeq,
};

use super::{
    TemplateChange, TemplateDraft, TemplateError, TemplateId, TemplateKey, TemplateSummary,
};
use crate::CountryId;

const MAX_REVISIONS: usize = 4096;
const MAX_LIBRARY_BYTES: u64 = 8 * 1024 * 1024;
const SEQUENCE_HEADER_BYTES: u64 = 8;

/// An immutable publication with a derived, never serialized quote.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormationTemplate {
    pub key: TemplateKey,
    pub owner: CountryId,
    pub draft: TemplateDraft,
    pub summary: TemplateSummary,
}

/// Append-only session library. IDs and versions start at one and are
/// contiguous. Snapshot clones share all immutable definitions and quotes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TemplateLibrary {
    histories: Vec<Vec<Arc<FormationTemplate>>>,
    revisions: usize,
    entry_bytes: u64,
}

impl TemplateLibrary {
    pub fn is_empty(&self) -> bool {
        self.histories.is_empty()
    }

    /// Changes only on successful publication. Useful for retained views.
    pub fn revision(&self) -> usize {
        self.revisions
    }

    pub fn latest(&self, owner: CountryId) -> impl Iterator<Item = &FormationTemplate> {
        self.histories
            .iter()
            .filter_map(|history| history.last())
            .map(Arc::as_ref)
            .filter(move |entry| entry.owner == owner)
    }

    pub fn get(&self, key: TemplateKey) -> Option<&FormationTemplate> {
        self.history(key.id)?
            .get(key.version.checked_sub(1)? as usize)
            .map(Arc::as_ref)
    }

    fn history(&self, id: TemplateId) -> Option<&[Arc<FormationTemplate>]> {
        self.histories
            .get(id.0.checked_sub(1)? as usize)
            .map(Vec::as_slice)
    }

    fn owned(
        &self,
        owner: CountryId,
        key: TemplateKey,
    ) -> Result<&FormationTemplate, TemplateError> {
        let entry = self.get(key).ok_or(TemplateError::UnknownTemplate)?;
        if entry.owner != owner {
            return Err(TemplateError::WrongOwner);
        }
        Ok(entry)
    }

    /// Structural checks run on every publication and on every decoded
    /// revision. The containing session supplies its own national registry.
    pub fn validate(&self, valid_owner: impl Fn(CountryId) -> bool) -> Result<(), TemplateError> {
        if self
            .histories
            .iter()
            .all(|history| history.first().is_some_and(|e| valid_owner(e.owner)))
        {
            Ok(())
        } else {
            Err(TemplateError::WrongOwner)
        }
    }

    /// Apply only after host admission. A stale edit never overwrites newer
    /// work. Duplication can intentionally reuse any pinned earlier version.
    pub fn apply(
        &mut self,
        owner: CountryId,
        change: &TemplateChange,
    ) -> Result<TemplateKey, TemplateError> {
        let fresh = TemplateKey {
            id: TemplateId(self.histories.len() as u32 + 1),
            version: 1,
        };
        let duplicate;
        let (key, draft) = match change {
            TemplateChange::Create(draft) => (fresh, draft),
            TemplateChange::Edit { base, draft } => {
                self.owned(owner, *base)?;
                (
                    TemplateKey {
                        id: base.id,
                        version: base.version + 1,
                    },
                    draft,
                )
            }
            TemplateChange::Duplicate { source, name } => {
                let original = self.owned(owner, *source)?;
                if name.len() > super::MAX_TEMPLATE_NAME_BYTES {
                    return Err(TemplateError::InvalidName);
                }
                duplicate = TemplateDraft {
                    name: name.clone(),
                    groups: original.draft.groups.clone(),
                };
                (fresh, &duplicate)
            }
        };
        self.append(key, owner, draft)?;
        Ok(key)
    }

    // Single construction boundary also used by the wire decoder. Neither
    // allocations nor cached costs survive a rejected command.
    fn append(
        &mut self,
        key: TemplateKey,
        owner: CountryId,
        draft: &TemplateDraft,
    ) -> Result<(), TemplateError> {
        if self.revisions >= MAX_REVISIONS {
            return Err(TemplateError::LibraryFull);
        }
        let index = key
            .id
            .0
            .checked_sub(1)
            .ok_or(TemplateError::InvalidHistory)? as usize;
        if index > self.histories.len() {
            return Err(TemplateError::InvalidHistory);
        }
        let history = self.histories.get_mut(index);
        if let Some(previous) = history.as_ref().and_then(|h| h.last()) {
            if previous.owner != owner {
                return Err(TemplateError::WrongOwner);
            }
            if key.version != previous.key.version + 1 {
                return Err(TemplateError::StaleVersion);
            }
        } else if key.version != 1 {
            return Err(TemplateError::InvalidHistory);
        }
        let summary = draft.summary()?;
        let size = bincode::serialized_size(&(key, owner, draft))
            .map_err(|_| TemplateError::LibraryFull)?;
        if self.entry_bytes + size + SEQUENCE_HEADER_BYTES > MAX_LIBRARY_BYTES {
            return Err(TemplateError::LibraryFull);
        }
        let entry = Arc::new(FormationTemplate {
            key,
            owner,
            draft: draft.clone(),
            summary,
        });
        if let Some(history) = history {
            history.push(entry);
        } else {
            self.histories.push(vec![entry]);
        }
        self.revisions += 1;
        self.entry_bytes += size;
        Ok(())
    }
}

impl Serialize for TemplateLibrary {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut entries = serializer.serialize_seq(Some(self.revisions))?;
        for entry in self.histories.iter().flatten() {
            entries.serialize_element(&(entry.key, entry.owner, &entry.draft))?;
        }
        entries.end()
    }
}

impl<'de> Deserialize<'de> for TemplateLibrary {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct LibraryVisitor;

        impl<'de> Visitor<'de> for LibraryVisitor {
            type Value = TemplateLibrary;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bounded formation template history in ID and revision order")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
                if entries.size_hint().is_some_and(|n| n > MAX_REVISIONS) {
                    return Err(A::Error::custom(TemplateError::LibraryFull));
                }
                let mut library = TemplateLibrary::default();
                while let Some((key, owner, draft)) =
                    entries.next_element::<(TemplateKey, CountryId, TemplateDraft)>()?
                {
                    if (key.id.0 as usize) < library.histories.len() {
                        return Err(A::Error::custom(TemplateError::InvalidHistory));
                    }
                    library
                        .append(key, owner, &draft)
                        .map_err(A::Error::custom)?;
                }
                Ok(library)
            }
        }
        deserializer.deserialize_seq(LibraryVisitor)
    }
}
