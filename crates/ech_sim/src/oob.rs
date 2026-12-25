use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use serde::{Deserialize, Serialize};

use crate::{FactionId, SimTick, Unit, UnitId, UnitRole};

/// Stable authoritative identity for an organisational formation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct FormationId(u32);

impl FormationId {
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for FormationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Provisional organisational levels. Kinds carry no gameplay behaviour.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum FormationKind {
    Force,
    ArmyGroup,
    Army,
    ArmyCorps,
    Division,
    Brigade,
    Regiment,
    BattalionFormation,
    AdHocGroup,
}

/// Stable origin of one authoritative formation record.
///
/// Runtime-created formations use the same IDs, hierarchy queries, command
/// capabilities, and frontline ownership rules as scenario formations. This
/// marker records provenance only; it does not grant gameplay behaviour.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
pub enum FormationProvenance {
    #[default]
    Scenario,
    RuntimeCreated,
}

/// Provisional command-node requirement derived from responsibility, not echelon alone.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum HeadquartersRequirement {
    None,
    OwnOrCommandHost,
    OwnHeadquarters,
}

/// Serializable formation capabilities that are independent of echelon.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct FormationCapabilities {
    independently_commandable: bool,
    #[serde(default)]
    container_only: bool,
}

impl FormationCapabilities {
    pub const ORGANIC: Self = Self {
        independently_commandable: false,
        container_only: false,
    };
    pub const INDEPENDENTLY_COMMANDABLE: Self = Self {
        independently_commandable: true,
        container_only: false,
    };

    /// An independent command context/HQ without ordinary operational execution.
    pub const COMMAND_CONTAINER: Self = Self {
        independently_commandable: true,
        container_only: true,
    };

    #[must_use]
    pub const fn can_execute_operations(self) -> bool {
        self.independently_commandable && !self.container_only
    }

    #[must_use]
    pub const fn is_independently_commandable(self) -> bool {
        self.independently_commandable
    }
}

impl FormationKind {
    #[must_use]
    pub const fn technical_label(self) -> &'static str {
        match self {
            Self::Force => "Force",
            Self::ArmyGroup => "Army Group",
            Self::Army => "Army",
            Self::ArmyCorps => "Army Corps",
            Self::Division => "Division",
            Self::Brigade => "Brigade",
            Self::Regiment => "Regiment",
            Self::BattalionFormation => "Battalion",
            Self::AdHocGroup => "Ad Hoc Group",
        }
    }
}

/// Serializable administrative formation record.
///
/// `display_slot` is ordering metadata only. `administrative_parent` is the
/// single canonical source of hierarchy truth. A battalion leaf references its
/// on-map unit through `unit`; it never duplicates that unit's state.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FormationRecord {
    id: FormationId,
    kind: FormationKind,
    faction: FactionId,
    technical_label: String,
    administrative_parent: Option<FormationId>,
    display_slot: u16,
    unit: Option<UnitId>,
    hq_unit: Option<UnitId>,
    #[serde(default)]
    command_host: Option<FormationId>,
    capabilities: FormationCapabilities,
    #[serde(default)]
    provenance: FormationProvenance,
    active: bool,
}

impl FormationRecord {
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn new(
        id: FormationId,
        kind: FormationKind,
        faction: FactionId,
        technical_label: impl Into<String>,
        administrative_parent: Option<FormationId>,
        display_slot: u16,
        unit: Option<UnitId>,
        hq_unit: Option<UnitId>,
        active: bool,
    ) -> Self {
        Self {
            id,
            kind,
            faction,
            technical_label: technical_label.into(),
            administrative_parent,
            display_slot,
            unit,
            hq_unit,
            command_host: None,
            capabilities: FormationCapabilities::ORGANIC,
            provenance: FormationProvenance::Scenario,
            active,
        }
    }

    #[must_use]
    pub const fn with_capabilities(mut self, capabilities: FormationCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Nominates an existing formation whose HQ hosts this formation's command.
    #[must_use]
    pub const fn with_command_host(mut self, command_host: FormationId) -> Self {
        self.command_host = Some(command_host);
        self
    }

    /// Marks how this formation entered authoritative state.
    #[must_use]
    pub const fn with_provenance(mut self, provenance: FormationProvenance) -> Self {
        self.provenance = provenance;
        self
    }

    #[must_use]
    pub const fn id(&self) -> FormationId {
        self.id
    }
    #[must_use]
    pub const fn kind(&self) -> FormationKind {
        self.kind
    }
    #[must_use]
    pub const fn faction(&self) -> FactionId {
        self.faction
    }
    #[must_use]
    pub fn technical_label(&self) -> &str {
        &self.technical_label
    }
    #[must_use]
    pub const fn administrative_parent(&self) -> Option<FormationId> {
        self.administrative_parent
    }
    #[must_use]
    pub const fn display_slot(&self) -> u16 {
        self.display_slot
    }
    #[must_use]
    pub const fn unit(&self) -> Option<UnitId> {
        self.unit
    }
    #[must_use]
    pub const fn hq_unit(&self) -> Option<UnitId> {
        self.hq_unit
    }
    #[must_use]
    pub const fn command_host(&self) -> Option<FormationId> {
        self.command_host
    }
    #[must_use]
    pub const fn capabilities(&self) -> FormationCapabilities {
        self.capabilities
    }
    #[must_use]
    pub const fn provenance(&self) -> FormationProvenance {
        self.provenance
    }
    #[must_use]
    pub const fn is_runtime_created(&self) -> bool {
        matches!(self.provenance, FormationProvenance::RuntimeCreated)
    }
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }
}

/// Centralised, serializable structural rules for one scenario OOB.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OobStructuralPolicy {
    pub regiment_min_battalions: u8,
    pub regiment_max_battalions: u8,
    pub brigade_min_regiments: u8,
    pub brigade_max_regiments: u8,
    pub division_max_manoeuvre_formations: u8,
    pub division_allows_mixed_regiments_and_brigades: bool,
    pub sibling_display_slots_must_be_unique: bool,
}

impl OobStructuralPolicy {
    #[must_use]
    pub const fn provisional() -> Self {
        Self {
            regiment_min_battalions: 2,
            regiment_max_battalions: 6,
            brigade_min_regiments: 2,
            brigade_max_regiments: 6,
            division_max_manoeuvre_formations: 6,
            division_allows_mixed_regiments_and_brigades: true,
            sibling_display_slots_must_be_unique: true,
        }
    }

    fn validate(self) -> Result<(), OobValidationError> {
        if self.regiment_min_battalions == 0
            || self.regiment_min_battalions > self.regiment_max_battalions
        {
            return Err(OobValidationError::InvalidPolicy(
                "regiment battalion bounds",
            ));
        }
        if self.brigade_min_regiments == 0
            || self.brigade_min_regiments > self.brigade_max_regiments
        {
            return Err(OobValidationError::InvalidPolicy("brigade regiment bounds"));
        }
        if self.division_max_manoeuvre_formations == 0 {
            return Err(OobValidationError::InvalidPolicy(
                "division direct manoeuvre maximum",
            ));
        }
        Ok(())
    }
}

impl Default for OobStructuralPolicy {
    fn default() -> Self {
        Self::provisional()
    }
}

/// Stable relationship for temporary operational command.
///
/// It does not replace administrative parentage. Authoritative commands may
/// add or replace assignments at deterministic tick boundaries, while expiry
/// preserves the prior relationship as history.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OperationalAssignment {
    pub assignment_id: u32,
    pub assignee: FormationId,
    pub operational_parent: FormationId,
    pub effective_tick: SimTick,
    pub expiry_tick: Option<SimTick>,
    pub sequence: u64,
}

/// Typed deterministic rejection from narrow runtime Corps creation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CorpsCreationRejection {
    OperationalConflict(FormationId),
    TooFewFormations {
        minimum: usize,
        actual: usize,
    },
    UnknownFormation(FormationId),
    WrongFaction {
        formation: FormationId,
        issuing_faction: FactionId,
    },
    InactiveFormation(FormationId),
    FormationNotIndependentlyCommandable(FormationId),
    AlreadyDirectlyCommandedByRuntimeCorps {
        formation: FormationId,
        corps: FormationId,
    },
    UnsupportedFormationKind {
        formation: FormationId,
        kind: FormationKind,
    },
    NoCommonAdministrativeCommand,
    MissingCommandHost,
    UnitIdExhausted,
    NoHeadquartersPlacement,
    FutureOperationalAssignment(FormationId),
    FormationIdExhausted,
    OperationalAssignmentIdExhausted,
    OperationalSequenceExhausted,
    AdministrativeDisplaySlotExhausted {
        parent: Option<FormationId>,
    },
    InvalidResultingOrderOfBattle,
    AmbiguousCountryOwner,
    CountryAuthorityRequired,
    // Keep serialized rejection discriminants for previous sessions.
    RequiresReviewedHandoff(FormationId),
    PendingHandoff(FormationId),
    TimedReporting(FormationId),
    IndependentMission(FormationId),
    AmbiguousEffectiveSelection,
}

/// Result of one authoritative Corps-creation command.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CorpsCreationResult {
    Created {
        corps_id: FormationId,
        headquarters_unit: UnitId,
        command_host: FormationId,
        direct_subordinates: Vec<FormationId>,
        structure_revision: u64,
        operational_revision: u64,
    },
    Rejected(CorpsCreationRejection),
}

impl CorpsCreationResult {
    #[must_use]
    pub const fn created_corps(&self) -> Option<FormationId> {
        match self {
            Self::Created { corps_id, .. } => Some(*corps_id),
            Self::Rejected(_) => None,
        }
    }
}

/// Serializable OOB snapshot boundary. Dense caches are rebuilt from this data.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OrderOfBattleDefinition {
    pub policy: OobStructuralPolicy,
    pub formations: Vec<FormationRecord>,
    pub operational_assignments: Vec<OperationalAssignment>,
}

/// Explicit OOB construction or structural-policy failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OobValidationError {
    InvalidPolicy(&'static str),
    DuplicateFormationId(FormationId),
    UnknownParent {
        formation: FormationId,
        parent: FormationId,
    },
    SelfParent(FormationId),
    AdministrativeCycle(FormationId),
    CrossFactionParent {
        formation: FormationId,
        parent: FormationId,
    },
    DuplicateSiblingDisplaySlot {
        parent: Option<FormationId>,
        slot: u16,
    },
    MissingBattalionUnit(FormationId),
    UnexpectedFormationUnit(FormationId),
    UnknownUnit {
        formation: FormationId,
        unit: UnitId,
    },
    CrossFactionUnit {
        formation: FormationId,
        unit: UnitId,
    },
    DuplicateBattalionUnit(UnitId),
    DuplicateHqUnit(UnitId),
    InvalidHqUnit {
        formation: FormationId,
        unit: UnitId,
    },
    CrossFactionHq {
        formation: FormationId,
        unit: UnitId,
    },
    InvalidHqRole {
        formation: FormationId,
        unit: UnitId,
        role: UnitRole,
    },
    UnknownCommandHost {
        formation: FormationId,
        host: FormationId,
    },
    SelfCommandHost(FormationId),
    CrossFactionCommandHost {
        formation: FormationId,
        host: FormationId,
    },
    CommandHostWithoutHq {
        formation: FormationId,
        host: FormationId,
    },
    MissingRequiredCommandNode(FormationId),
    RegimentBattalionCount {
        formation: FormationId,
        count: usize,
        minimum: u8,
        maximum: u8,
    },
    RegimentChildKind {
        formation: FormationId,
        child: FormationId,
        kind: FormationKind,
    },
    BrigadeRegimentCount {
        formation: FormationId,
        count: usize,
        minimum: u8,
        maximum: u8,
    },
    BrigadeChildKind {
        formation: FormationId,
        child: FormationId,
        kind: FormationKind,
    },
    DivisionManoeuvreCount {
        formation: FormationId,
        count: usize,
        maximum: u8,
    },
    DivisionChildKind {
        formation: FormationId,
        child: FormationId,
        kind: FormationKind,
    },
    DivisionMixedStructure(FormationId),
    InvalidAdministrativeChildKind {
        formation: FormationId,
        child: FormationId,
        kind: FormationKind,
    },
    InvalidOperationalAssignment(u32, &'static str),
}

impl fmt::Display for OobValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid order of battle: {self:?}")
    }
}
impl Error for OobValidationError {}

/// Flat authoritative OOB with private dense runtime indices.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrderOfBattle {
    definition: OrderOfBattleDefinition,
    id_to_index: BTreeMap<FormationId, usize>,
    parent_indices: Vec<Option<usize>>,
    child_offsets: Vec<usize>,
    child_indices: Vec<usize>,
    root_indices: Vec<usize>,
    unit_to_formation_index: BTreeMap<UnitId, usize>,
    hq_unit_to_formation_index: BTreeMap<UnitId, usize>,
    hq_supported_formation_indices: BTreeMap<UnitId, Vec<usize>>,
    assignment_offsets: Vec<usize>,
    assignment_indices: Vec<usize>,
    // Only non-organic destinations need additional candidates. Multiple
    // assignment intervals for one child share the same dense record.
    attached_children: BTreeMap<FormationId, BTreeSet<usize>>,
    independence: crate::handoff::Independence,
    operational_boundary_ticks: Vec<SimTick>,
}

impl Default for OrderOfBattle {
    fn default() -> Self {
        Self::new(
            OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations: Vec::new(),
                operational_assignments: Vec::new(),
            },
            std::iter::empty::<&Unit>(),
        )
        .expect("an empty OOB is structurally valid")
    }
}

impl OrderOfBattle {
    pub fn new<'a>(
        definition: OrderOfBattleDefinition,
        units: impl IntoIterator<Item = &'a Unit>,
    ) -> Result<Self, OobValidationError> {
        Self::with_independence(definition, units, &Default::default())
    }

    pub(crate) fn with_independence<'a>(
        mut definition: OrderOfBattleDefinition,
        units: impl IntoIterator<Item = &'a Unit>,
        independence: &crate::handoff::Independence,
    ) -> Result<Self, OobValidationError> {
        definition.policy.validate()?;
        definition.formations.sort_by_key(FormationRecord::id);
        definition
            .operational_assignments
            .sort_by_key(|assignment| (assignment.sequence, assignment.assignment_id));
        for pair in definition.formations.windows(2) {
            if pair[0].id == pair[1].id {
                return Err(OobValidationError::DuplicateFormationId(pair[0].id));
            }
        }

        let id_to_index = definition
            .formations
            .iter()
            .enumerate()
            .map(|(index, record)| (record.id, index))
            .collect::<BTreeMap<_, _>>();
        let units = units
            .into_iter()
            .map(|unit| (unit.id(), (unit.faction(), unit.role())))
            .collect::<BTreeMap<_, _>>();
        let mut parent_indices = Vec::with_capacity(definition.formations.len());
        let mut unit_to_formation_index = BTreeMap::new();
        let mut hq_unit_to_formation_index = BTreeMap::new();

        for (index, record) in definition.formations.iter().enumerate() {
            let parent_index = match record.administrative_parent {
                None => None,
                Some(parent) if parent == record.id => {
                    return Err(OobValidationError::SelfParent(record.id));
                }
                Some(parent) => {
                    let Some(&parent_index) = id_to_index.get(&parent) else {
                        return Err(OobValidationError::UnknownParent {
                            formation: record.id,
                            parent,
                        });
                    };
                    if definition.formations[parent_index].faction != record.faction {
                        return Err(OobValidationError::CrossFactionParent {
                            formation: record.id,
                            parent,
                        });
                    }
                    Some(parent_index)
                }
            };
            parent_indices.push(parent_index);

            match (record.kind, record.unit) {
                (FormationKind::BattalionFormation, None) => {
                    return Err(OobValidationError::MissingBattalionUnit(record.id));
                }
                (FormationKind::BattalionFormation, Some(unit)) => {
                    let Some(&(faction, _)) = units.get(&unit) else {
                        return Err(OobValidationError::UnknownUnit {
                            formation: record.id,
                            unit,
                        });
                    };
                    if faction != record.faction {
                        return Err(OobValidationError::CrossFactionUnit {
                            formation: record.id,
                            unit,
                        });
                    }
                    if unit_to_formation_index.insert(unit, index).is_some() {
                        return Err(OobValidationError::DuplicateBattalionUnit(unit));
                    }
                }
                (_, Some(_)) => return Err(OobValidationError::UnexpectedFormationUnit(record.id)),
                (_, None) => {}
            }
            if let Some(hq) = record.hq_unit {
                let Some(&(faction, role)) = units.get(&hq) else {
                    return Err(OobValidationError::InvalidHqUnit {
                        formation: record.id,
                        unit: hq,
                    });
                };
                if faction != record.faction {
                    return Err(OobValidationError::CrossFactionHq {
                        formation: record.id,
                        unit: hq,
                    });
                }
                if role != UnitRole::Headquarters {
                    return Err(OobValidationError::InvalidHqRole {
                        formation: record.id,
                        unit: hq,
                        role,
                    });
                }
                if hq_unit_to_formation_index.insert(hq, index).is_some() {
                    return Err(OobValidationError::DuplicateHqUnit(hq));
                }
            }
        }

        validate_cycles(&definition.formations, &parent_indices)?;

        let mut children = vec![Vec::<usize>::new(); definition.formations.len()];
        let mut roots = Vec::new();
        for (index, parent) in parent_indices.iter().copied().enumerate() {
            if let Some(parent) = parent {
                children[parent].push(index);
            } else {
                roots.push(index);
            }
        }
        let sort_key = |index: &usize| {
            let record = &definition.formations[*index];
            (record.display_slot, record.id)
        };
        roots.sort_by_key(sort_key);
        for child_list in &mut children {
            child_list.sort_by_key(sort_key);
        }

        if definition.policy.sibling_display_slots_must_be_unique {
            validate_display_slots(&definition.formations, &children, &roots)?;
        }
        validate_structure(&definition.formations, &children, definition.policy)?;
        validate_assignments(&definition, &id_to_index, &parent_indices, independence)?;
        validate_command_nodes(&definition, &id_to_index, &parent_indices)?;

        let mut assignments_by_formation = vec![Vec::<usize>::new(); definition.formations.len()];
        let mut attached_children = BTreeMap::<FormationId, BTreeSet<usize>>::new();
        let mut operational_boundary_ticks = independence
            .0
            .values()
            .flatten()
            .flat_map(|(start, end)| std::iter::once(*start).chain(*end))
            .collect::<Vec<_>>();
        for (assignment_index, assignment) in definition.operational_assignments.iter().enumerate()
        {
            let assignee = id_to_index[&assignment.assignee];
            assignments_by_formation[assignee].push(assignment_index);
            if definition.formations[assignee].administrative_parent
                != Some(assignment.operational_parent)
            {
                attached_children
                    .entry(assignment.operational_parent)
                    .or_default()
                    .insert(assignee);
            }
            operational_boundary_ticks.push(assignment.effective_tick);
            if let Some(expiry) = assignment.expiry_tick
                && expiry.value() < u64::MAX
            {
                operational_boundary_ticks.push(SimTick::new(expiry.value() + 1));
            }
        }
        for indices in &mut assignments_by_formation {
            indices.sort_by_key(|&index| {
                let assignment = &definition.operational_assignments[index];
                (
                    assignment.effective_tick,
                    assignment.sequence,
                    assignment.assignment_id,
                )
            });
        }
        operational_boundary_ticks.sort_unstable();
        operational_boundary_ticks.dedup();

        let mut assignment_offsets = Vec::with_capacity(assignments_by_formation.len() + 1);
        let mut assignment_indices = Vec::new();
        assignment_offsets.push(0);
        for indices in assignments_by_formation {
            assignment_indices.extend(indices);
            assignment_offsets.push(assignment_indices.len());
        }

        let mut child_offsets = Vec::with_capacity(children.len() + 1);
        let mut child_indices = Vec::new();
        child_offsets.push(0);
        for child_list in children {
            child_indices.extend(child_list);
            child_offsets.push(child_indices.len());
        }

        let mut hq_supported_formation_indices = BTreeMap::<UnitId, Vec<usize>>::new();
        for (index, record) in definition.formations.iter().enumerate() {
            let hq = record.hq_unit.or_else(|| {
                record
                    .command_host
                    .and_then(|host| id_to_index.get(&host))
                    .and_then(|host| definition.formations.get(*host))
                    .and_then(|host| host.hq_unit)
            });
            if let Some(hq) = hq {
                hq_supported_formation_indices
                    .entry(hq)
                    .or_default()
                    .push(index);
            }
        }

        Ok(Self {
            definition,
            id_to_index,
            parent_indices,
            child_offsets,
            child_indices,
            root_indices: roots,
            unit_to_formation_index,
            hq_unit_to_formation_index,
            hq_supported_formation_indices,
            assignment_offsets,
            assignment_indices,
            attached_children,
            independence: independence.clone(),
            operational_boundary_ticks,
        })
    }

    #[must_use]
    pub const fn definition(&self) -> &OrderOfBattleDefinition {
        &self.definition
    }
    pub fn formations(&self) -> impl ExactSizeIterator<Item = &FormationRecord> {
        self.definition.formations.iter()
    }
    #[must_use]
    pub fn formation(&self, id: FormationId) -> Option<&FormationRecord> {
        self.id_to_index
            .get(&id)
            .map(|&index| &self.definition.formations[index])
    }
    pub fn roots(&self) -> impl Iterator<Item = &FormationRecord> {
        self.root_indices
            .iter()
            .map(|&index| &self.definition.formations[index])
    }
    pub fn children(&self, id: FormationId) -> impl Iterator<Item = &FormationRecord> {
        let range = self
            .id_to_index
            .get(&id)
            .map(|&index| self.child_offsets[index]..self.child_offsets[index + 1])
            .unwrap_or(0..0);
        self.child_indices[range]
            .iter()
            .map(|&index| &self.definition.formations[index])
    }
    #[must_use]
    pub fn administrative_parent(&self, id: FormationId) -> Option<&FormationRecord> {
        let index = *self.id_to_index.get(&id)?;
        self.parent_indices[index].map(|parent| &self.definition.formations[parent])
    }
    #[must_use]
    pub fn battalion_formation_for_unit(&self, unit: UnitId) -> Option<&FormationRecord> {
        self.unit_to_formation_index
            .get(&unit)
            .map(|&index| &self.definition.formations[index])
    }
    /// Resolves the formation commanded by an authoritative HQ unit.
    #[must_use]
    pub fn hq_formation_for_unit(&self, unit: UnitId) -> Option<&FormationRecord> {
        self.hq_unit_to_formation_index
            .get(&unit)
            .map(|&index| &self.definition.formations[index])
    }
    /// Physical HQ owner and formations explicitly sharing that command host.
    /// The index rebuilds with the OOB, never during ordinary statistic reads.
    pub fn headquarters_supported_formations(
        &self,
        unit: UnitId,
    ) -> impl Iterator<Item = &FormationRecord> {
        self.hq_supported_formation_indices
            .get(&unit)
            .into_iter()
            .flatten()
            .filter_map(|index| self.definition.formations.get(*index))
    }
    /// Resolves the formation that supplies an independently commandable
    /// formation's physical command node.
    ///
    /// An owned HQ takes precedence. Otherwise the validated same-faction
    /// command host is returned. No physical HQ unit is duplicated.
    #[must_use]
    pub fn command_node_formation(&self, id: FormationId) -> Option<&FormationRecord> {
        let record = self.formation(id)?;
        if record.hq_unit.is_some() {
            return Some(record);
        }
        let host = self.formation(record.command_host?)?;
        host.hq_unit.is_some().then_some(host)
    }
    /// Returns descendant battalion unit IDs in stable ID order. HQs are selected separately.
    #[must_use]
    pub fn descendant_unit_ids(&self, id: FormationId) -> Vec<UnitId> {
        let Some(&root) = self.id_to_index.get(&id) else {
            return Vec::new();
        };
        let mut result = Vec::new();
        let mut stack = vec![root];
        while let Some(index) = stack.pop() {
            let record = &self.definition.formations[index];
            if let Some(unit) = record.unit {
                result.push(unit);
            }
            let range = self.child_offsets[index]..self.child_offsets[index + 1];
            stack.extend(self.child_indices[range].iter().rev().copied());
        }
        result.sort_unstable();
        result
    }

    /// Returns active battalion-unit descendants through the effective
    /// operational hierarchy at `tick`, in stable [`UnitId`] order.
    ///
    /// Traverse only the selected branch. The reverse index is a superset
    /// across time, so each edge still checks the authoritative interval.
    #[must_use]
    pub fn effective_descendant_unit_ids(&self, id: FormationId, tick: SimTick) -> Vec<UnitId> {
        let Some(root) = self.formation(id) else {
            return Vec::new();
        };
        let mut result = Vec::new();
        let mut stack = vec![root];
        while let Some(record) = stack.pop() {
            if !record.active {
                continue;
            }
            if let Some(unit) = record.unit {
                result.push(unit);
            }
            stack.extend(self.current_children(record.id, tick));
        }
        result.sort_unstable();
        result.dedup();
        result
    }

    /// Returns the active operational override for `id` at `tick`.
    #[must_use]
    pub fn active_operational_assignment(
        &self,
        id: FormationId,
        tick: SimTick,
    ) -> Option<&OperationalAssignment> {
        let index = *self.id_to_index.get(&id)?;
        if !self.definition.formations.get(index)?.is_active() {
            return None;
        }
        let range = self.assignment_offsets[index]..self.assignment_offsets[index + 1];
        self.assignment_indices[range]
            .iter()
            .map(|&assignment| &self.definition.operational_assignments[assignment])
            .find(|assignment| assignment_is_active(assignment, tick))
    }

    /// Keep administrative provenance, IDs and completed transfer history.
    pub(crate) fn retire_command(&mut self, id: FormationId) {
        if let Some(record) = self
            .id_to_index
            .get(&id)
            .and_then(|&i| self.definition.formations.get_mut(i))
        {
            record.active = false;
        }
    }

    /// Returns the effective parent without replacing administrative parentage.
    #[must_use]
    pub fn effective_parent(&self, id: FormationId, tick: SimTick) -> Option<&FormationRecord> {
        if let Some(assignment) = self.active_operational_assignment(id, tick) {
            return self.formation(assignment.operational_parent);
        }
        if self.independence.at(id, tick) || !self.formation(id)?.is_active() {
            return None;
        }
        self.administrative_parent(id)
    }

    /// True only when an explicit independence decision suppresses inheritance.
    pub fn operationally_independent(&self, id: FormationId, tick: SimTick) -> bool {
        self.independence.at(id, tick) && self.active_operational_assignment(id, tick).is_none()
    }

    pub(crate) fn current_children(
        &self,
        id: FormationId,
        tick: SimTick,
    ) -> impl Iterator<Item = &FormationRecord> {
        let attached = self
            .attached_children
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|&index| self.definition.formations.get(index));
        self.children(id).chain(attached).filter(move |record| {
            self.effective_parent(record.id, tick)
                .is_some_and(|parent| parent.id == id)
        })
    }

    /// Returns effective children in deterministic display order.
    #[must_use]
    pub fn effective_children(&self, id: FormationId, tick: SimTick) -> Vec<&FormationRecord> {
        let mut children = self.current_children(id, tick).collect::<Vec<_>>();
        children.sort_by_key(|record| (record.display_slot, record.id));
        children
    }

    /// Returns whether `ancestor` strictly contains `descendant` in the
    /// permanent administrative hierarchy.
    #[must_use]
    pub fn is_administrative_ancestor_of(
        &self,
        ancestor: FormationId,
        descendant: FormationId,
    ) -> bool {
        if ancestor == descendant || self.formation(ancestor).is_none() {
            return false;
        }
        let mut cursor = descendant;
        for _ in 0..self.definition.formations.len() {
            let Some(parent) = self.administrative_parent(cursor) else {
                return false;
            };
            if parent.id == ancestor {
                return true;
            }
            cursor = parent.id;
        }
        false
    }

    /// Returns the nearest strict administrative ancestor of `id` with `kind`.
    #[must_use]
    pub fn nearest_administrative_ancestor_of_kind(
        &self,
        id: FormationId,
        kind: FormationKind,
    ) -> Option<&FormationRecord> {
        let mut cursor = id;
        for _ in 0..self.definition.formations.len() {
            let parent = self.administrative_parent(cursor)?;
            if parent.kind == kind {
                return Some(parent);
            }
            cursor = parent.id;
        }
        None
    }

    /// Returns whether `ancestor` strictly contains `descendant` in the
    /// effective operational hierarchy at `tick`.
    #[must_use]
    pub fn is_effective_ancestor_of(
        &self,
        ancestor: FormationId,
        descendant: FormationId,
        tick: SimTick,
    ) -> bool {
        if ancestor == descendant || self.formation(ancestor).is_none() {
            return false;
        }
        let mut cursor = descendant;
        for _ in 0..self.definition.formations.len() {
            let Some(parent) = self.effective_parent(cursor, tick) else {
                return false;
            };
            if parent.id == ancestor {
                return true;
            }
            cursor = parent.id;
        }
        false
    }

    /// Tests a permanent attachment against the same current and scheduled
    /// ancestry as OOB installation. Only changes on the proposed parent's
    /// chain can alter the answer, so unrelated assignment dates are skipped.
    pub(crate) fn permanent_attachment_creates_cycle(
        &self,
        child: FormationId,
        parent: FormationId,
        mut tick: SimTick,
    ) -> bool {
        if self
            .operational_boundary_ticks
            .last()
            .is_none_or(|last| *last <= tick)
        {
            return self.is_effective_ancestor_of(child, parent, tick);
        }
        loop {
            let mut next_change = None;
            let mut cursor = self.formation(parent);
            while let Some(record) = cursor {
                if record.id == child {
                    return true;
                }
                next_change = next_change
                    .into_iter()
                    .chain(self.next_parent_change(record.id, tick))
                    .min();
                cursor = self.effective_parent(record.id, tick);
            }
            let Some(change) = next_change else {
                return false;
            };
            tick = change;
        }
    }

    fn next_parent_change(&self, id: FormationId, tick: SimTick) -> Option<SimTick> {
        let index = *self.id_to_index.get(&id)?;
        let range = self.assignment_offsets[index]..self.assignment_offsets[index + 1];
        let intervals = &self.assignment_indices[range];
        // Intervals for one assignee are ordered and never overlap.
        let expired = intervals.partition_point(|i| {
            self.definition.operational_assignments[*i]
                .expiry_tick
                .is_some_and(|end| end < tick)
        });
        let current_or_next = &self.definition.operational_assignments[*intervals.get(expired)?];
        if current_or_next.effective_tick > tick {
            Some(current_or_next.effective_tick)
        } else {
            current_or_next
                .expiry_tick?
                .value()
                .checked_add(1)
                .map(SimTick::new)
        }
    }

    /// Canonicalises a formation selection in stable ID order.
    ///
    /// Duplicate IDs are removed. When a selected formation is an
    /// administrative or current operational ancestor of another selected
    /// formation, the ancestor is retained and the redundant descendant is
    /// removed. This prevents the same manoeuvre roster from being represented
    /// twice in a command regardless of click or command-vector ordering.
    #[must_use]
    pub fn canonicalise_formation_selection(
        &self,
        selected: &[FormationId],
        tick: SimTick,
    ) -> Vec<FormationId> {
        let mut selected = selected.to_vec();
        selected.sort_unstable();
        selected.dedup();
        selected
            .iter()
            .copied()
            .filter(|candidate| {
                !selected.iter().copied().any(|other| {
                    other != *candidate
                        && (self.is_administrative_ancestor_of(other, *candidate)
                            || self.is_effective_ancestor_of(other, *candidate, tick))
                })
            })
            .collect()
    }

    /// Stable, distinct roots of the current operational command forest.
    /// A detached organic descendant represents its own current manoeuvre
    /// roster, so administrative ancestry alone never removes it here.
    #[must_use]
    pub fn canonicalise_operational_selection(
        &self,
        selected: &[FormationId],
        tick: SimTick,
    ) -> Vec<FormationId> {
        let mut selected = selected.to_vec();
        selected.sort_unstable();
        selected.dedup();
        selected
            .iter()
            .copied()
            .filter(|candidate| {
                !selected.iter().copied().any(|other| {
                    other != *candidate && self.is_effective_ancestor_of(other, *candidate, tick)
                })
            })
            .collect()
    }

    /// Monotonic authoritative membership-boundary key.
    ///
    /// Deployment and presentation caches may both use this value; it changes
    /// only when the active operational-assignment set can change at `tick`.
    #[must_use]
    pub fn operational_revision_at(&self, tick: SimTick) -> u64 {
        self.operational_boundary_ticks
            .partition_point(|boundary| *boundary <= tick) as u64
    }
}

fn assignment_is_active(assignment: &OperationalAssignment, tick: SimTick) -> bool {
    assignment.effective_tick <= tick && assignment.expiry_tick.is_none_or(|expiry| tick <= expiry)
}

fn validate_cycles(
    records: &[FormationRecord],
    parents: &[Option<usize>],
) -> Result<(), OobValidationError> {
    let mut states = vec![0u8; records.len()];
    let mut path = Vec::new();
    for start in 0..records.len() {
        if states[start] == 2 {
            continue;
        }
        path.clear();
        let mut cursor = Some(start);
        while let Some(index) = cursor {
            match states[index] {
                0 => {
                    states[index] = 1;
                    path.push(index);
                    cursor = parents[index];
                }
                1 => {
                    return Err(OobValidationError::AdministrativeCycle(records[index].id));
                }
                _ => break,
            }
        }
        for &index in &path {
            states[index] = 2;
        }
    }
    Ok(())
}

fn validate_display_slots(
    records: &[FormationRecord],
    children: &[Vec<usize>],
    roots: &[usize],
) -> Result<(), OobValidationError> {
    let check = |indices: &[usize], parent: Option<FormationId>| {
        let mut slots = BTreeSet::new();
        for &index in indices {
            let slot = records[index].display_slot;
            if !slots.insert(slot) {
                return Err(OobValidationError::DuplicateSiblingDisplaySlot { parent, slot });
            }
        }
        Ok(())
    };
    for faction in [FactionId::SideA, FactionId::SideB] {
        let faction_roots = roots
            .iter()
            .copied()
            .filter(|&index| records[index].faction == faction)
            .collect::<Vec<_>>();
        check(&faction_roots, None)?;
    }
    for (index, child_list) in children.iter().enumerate() {
        check(child_list, Some(records[index].id))?;
    }
    Ok(())
}

fn validate_structure(
    records: &[FormationRecord],
    children: &[Vec<usize>],
    policy: OobStructuralPolicy,
) -> Result<(), OobValidationError> {
    for (index, record) in records.iter().enumerate() {
        let direct = &children[index];
        match record.kind {
            FormationKind::Regiment => {
                for &child in direct {
                    if records[child].kind != FormationKind::BattalionFormation {
                        return Err(OobValidationError::RegimentChildKind {
                            formation: record.id,
                            child: records[child].id,
                            kind: records[child].kind,
                        });
                    }
                }
                if direct.len() < usize::from(policy.regiment_min_battalions)
                    || direct.len() > usize::from(policy.regiment_max_battalions)
                {
                    return Err(OobValidationError::RegimentBattalionCount {
                        formation: record.id,
                        count: direct.len(),
                        minimum: policy.regiment_min_battalions,
                        maximum: policy.regiment_max_battalions,
                    });
                }
            }
            FormationKind::Brigade => {
                for &child in direct {
                    if records[child].kind != FormationKind::Regiment {
                        return Err(OobValidationError::BrigadeChildKind {
                            formation: record.id,
                            child: records[child].id,
                            kind: records[child].kind,
                        });
                    }
                }
                if direct.len() < usize::from(policy.brigade_min_regiments)
                    || direct.len() > usize::from(policy.brigade_max_regiments)
                {
                    return Err(OobValidationError::BrigadeRegimentCount {
                        formation: record.id,
                        count: direct.len(),
                        minimum: policy.brigade_min_regiments,
                        maximum: policy.brigade_max_regiments,
                    });
                }
            }
            FormationKind::Division => {
                let mut has_regiment = false;
                let mut has_brigade = false;
                for &child in direct {
                    match records[child].kind {
                        FormationKind::Regiment => has_regiment = true,
                        FormationKind::Brigade => has_brigade = true,
                        kind => {
                            return Err(OobValidationError::DivisionChildKind {
                                formation: record.id,
                                child: records[child].id,
                                kind,
                            });
                        }
                    }
                }
                if direct.len() > usize::from(policy.division_max_manoeuvre_formations) {
                    return Err(OobValidationError::DivisionManoeuvreCount {
                        formation: record.id,
                        count: direct.len(),
                        maximum: policy.division_max_manoeuvre_formations,
                    });
                }
                if !policy.division_allows_mixed_regiments_and_brigades
                    && has_regiment
                    && has_brigade
                {
                    return Err(OobValidationError::DivisionMixedStructure(record.id));
                }
            }
            FormationKind::Force => {
                for &child in direct {
                    if !matches!(
                        records[child].kind,
                        FormationKind::ArmyGroup
                            | FormationKind::Army
                            | FormationKind::ArmyCorps
                            | FormationKind::Division
                    ) && !(matches!(
                        records[child].kind,
                        FormationKind::Brigade
                            | FormationKind::Regiment
                            | FormationKind::AdHocGroup
                    ) && records[child].capabilities.is_independently_commandable())
                    {
                        return Err(OobValidationError::InvalidAdministrativeChildKind {
                            formation: record.id,
                            child: records[child].id,
                            kind: records[child].kind,
                        });
                    }
                }
            }
            FormationKind::ArmyGroup => {
                for &child in direct {
                    if records[child].kind != FormationKind::Army {
                        return Err(OobValidationError::InvalidAdministrativeChildKind {
                            formation: record.id,
                            child: records[child].id,
                            kind: records[child].kind,
                        });
                    }
                }
            }
            FormationKind::Army | FormationKind::ArmyCorps => {
                for &child in direct {
                    let child_record = &records[child];
                    let normal_child = match record.kind {
                        FormationKind::Army => child_record.kind == FormationKind::ArmyCorps,
                        FormationKind::ArmyCorps => child_record.kind == FormationKind::Division,
                        _ => false,
                    };
                    let independent_subordinate = record.kind == FormationKind::ArmyCorps
                        && matches!(
                            child_record.kind,
                            FormationKind::Division
                                | FormationKind::Brigade
                                | FormationKind::Regiment
                                | FormationKind::BattalionFormation
                                | FormationKind::AdHocGroup
                        )
                        && child_record.capabilities.is_independently_commandable();
                    if !normal_child && !independent_subordinate {
                        return Err(OobValidationError::InvalidAdministrativeChildKind {
                            formation: record.id,
                            child: child_record.id,
                            kind: child_record.kind,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_assignments(
    definition: &OrderOfBattleDefinition,
    ids: &BTreeMap<FormationId, usize>,
    administrative_parents: &[Option<usize>],
    independence: &crate::handoff::Independence,
) -> Result<(), OobValidationError> {
    for (&id, periods) in &independence.0 {
        if !ids.contains_key(&id)
            || periods.is_empty()
            || periods
                .iter()
                .any(|(start, end)| end.is_some_and(|stop| stop <= *start))
            || periods
                .windows(2)
                .any(|w| w[0].1.is_none_or(|end| end > w[1].0))
        {
            return Err(OobValidationError::InvalidOperationalAssignment(
                0,
                "invalid independence history",
            ));
        }
    }
    let mut assignment_ids = BTreeSet::new();
    for assignment in &definition.operational_assignments {
        if !assignment_ids.insert(assignment.assignment_id) {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "duplicate assignment ID",
            ));
        }
        let Some(&assignee) = ids.get(&assignment.assignee) else {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "unknown assignee",
            ));
        };
        let Some(&parent) = ids.get(&assignment.operational_parent) else {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "unknown operational parent",
            ));
        };
        if definition.formations[parent].kind == FormationKind::Army
            && definition.formations[assignee].kind != FormationKind::ArmyCorps
        {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "Army operational children must be Corps",
            ));
        }
        if assignee == parent {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "self assignment",
            ));
        }
        if definition.formations[assignee].faction != definition.formations[parent].faction {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "cross-faction assignment",
            ));
        }
        if definition.formations[parent].kind == FormationKind::BattalionFormation {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "operational parent cannot command subordinates",
            ));
        }
        if assignment
            .expiry_tick
            .is_some_and(|expiry| expiry < assignment.effective_tick)
        {
            return Err(OobValidationError::InvalidOperationalAssignment(
                assignment.assignment_id,
                "expiry precedes effective tick",
            ));
        }
    }

    let mut by_assignee = BTreeMap::<FormationId, Vec<&OperationalAssignment>>::new();
    for assignment in &definition.operational_assignments {
        by_assignee
            .entry(assignment.assignee)
            .or_default()
            .push(assignment);
    }
    for assignments in by_assignee.values_mut() {
        assignments.sort_by_key(|assignment| {
            (
                assignment.effective_tick,
                assignment.sequence,
                assignment.assignment_id,
            )
        });
        for pair in assignments.windows(2) {
            if pair[0]
                .expiry_tick
                .is_none_or(|expiry| pair[1].effective_tick <= expiry)
            {
                return Err(OobValidationError::InvalidOperationalAssignment(
                    pair[1].assignment_id,
                    "overlapping assignment interval",
                ));
            }
        }
    }

    let mut boundaries = definition
        .operational_assignments
        .iter()
        .flat_map(|assignment| {
            [
                Some(assignment.effective_tick),
                assignment
                    .expiry_tick
                    .filter(|expiry| expiry.value() < u64::MAX)
                    .map(|expiry| SimTick::new(expiry.value() + 1)),
            ]
        })
        .flatten()
        .collect::<Vec<_>>();
    boundaries.extend(
        independence
            .0
            .values()
            .flatten()
            .flat_map(|(start, end)| std::iter::once(*start).chain(*end)),
    );
    boundaries.sort_unstable();
    boundaries.dedup();
    for tick in boundaries {
        let mut parents = administrative_parents.to_vec();
        for id in independence.0.keys() {
            if independence.at(*id, tick) {
                parents[ids[id]] = None;
            }
        }
        for assignment in &definition.operational_assignments {
            if assignment_is_active(assignment, tick) {
                parents[ids[&assignment.assignee]] = Some(ids[&assignment.operational_parent]);
            }
        }
        if validate_cycles(&definition.formations, &parents).is_err() {
            return Err(OobValidationError::InvalidOperationalAssignment(
                0,
                "operational assignment cycle",
            ));
        }
    }
    Ok(())
}

fn validate_command_nodes(
    definition: &OrderOfBattleDefinition,
    ids: &BTreeMap<FormationId, usize>,
    administrative_parents: &[Option<usize>],
) -> Result<(), OobValidationError> {
    for record in &definition.formations {
        if let Some(host_id) = record.command_host {
            if host_id == record.id {
                return Err(OobValidationError::SelfCommandHost(record.id));
            }
            let Some(&host_index) = ids.get(&host_id) else {
                return Err(OobValidationError::UnknownCommandHost {
                    formation: record.id,
                    host: host_id,
                });
            };
            let host = &definition.formations[host_index];
            if host.faction != record.faction {
                return Err(OobValidationError::CrossFactionCommandHost {
                    formation: record.id,
                    host: host_id,
                });
            }
            if host.hq_unit.is_none() {
                return Err(OobValidationError::CommandHostWithoutHq {
                    formation: record.id,
                    host: host_id,
                });
            }
        }
    }

    for (index, record) in definition.formations.iter().enumerate() {
        let administrative_parent_kind =
            administrative_parents[index].map(|parent| definition.formations[parent].kind);
        let requirement = definition
            .operational_assignments
            .iter()
            .filter(|assignment| assignment.assignee == record.id)
            .fold(
                headquarters_requirement(record, administrative_parent_kind),
                |current, assignment| {
                    let parent_kind = ids
                        .get(&assignment.operational_parent)
                        .map(|&parent| definition.formations[parent].kind);
                    current.max(headquarters_requirement(record, parent_kind))
                },
            );
        let satisfied = match requirement {
            HeadquartersRequirement::None => true,
            HeadquartersRequirement::OwnHeadquarters => record.hq_unit.is_some(),
            HeadquartersRequirement::OwnOrCommandHost => {
                record.hq_unit.is_some() || record.command_host.is_some()
            }
        };
        if !satisfied {
            return Err(OobValidationError::MissingRequiredCommandNode(record.id));
        }
    }
    Ok(())
}

/// Returns the command-node requirement for one reporting relationship.
#[must_use]
pub fn headquarters_requirement(
    record: &FormationRecord,
    reporting_parent: Option<FormationKind>,
) -> HeadquartersRequirement {
    if record.kind == FormationKind::Division {
        return HeadquartersRequirement::OwnHeadquarters;
    }
    if record.kind == FormationKind::AdHocGroup {
        return HeadquartersRequirement::OwnOrCommandHost;
    }
    if !record.capabilities.is_independently_commandable() {
        return HeadquartersRequirement::None;
    }
    match record.kind {
        FormationKind::Brigade => HeadquartersRequirement::OwnHeadquarters,
        FormationKind::Regiment => {
            if reports_to_high_command(reporting_parent) {
                HeadquartersRequirement::OwnHeadquarters
            } else {
                HeadquartersRequirement::None
            }
        }
        FormationKind::BattalionFormation => {
            if reports_to_high_command(reporting_parent) {
                HeadquartersRequirement::OwnOrCommandHost
            } else {
                HeadquartersRequirement::None
            }
        }
        _ => HeadquartersRequirement::None,
    }
}

fn reports_to_high_command(reporting_parent: Option<FormationKind>) -> bool {
    reporting_parent.is_some_and(|kind| {
        matches!(
            kind,
            FormationKind::Force
                | FormationKind::ArmyGroup
                | FormationKind::Army
                | FormationKind::ArmyCorps
        )
    })
}

#[cfg(test)]
mod tests {
    use ech_core::MicroHexCoord;

    use super::*;
    use crate::{MovementProfile, UnitRole};

    fn unit(id: u32, faction: FactionId) -> Unit {
        Unit::new_with_role(
            UnitId::new(id),
            faction,
            format!("U-{id}"),
            MicroHexCoord::new(id as i32, 0),
            MovementProfile::ProvisionalGround,
            UnitRole::Battalion,
        )
    }

    fn headquarters(id: u32, faction: FactionId) -> Unit {
        Unit::new_with_role(
            UnitId::new(id),
            faction,
            format!("HQ-{id}"),
            MicroHexCoord::new(id as i32, 0),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        )
    }

    fn record(
        id: u32,
        kind: FormationKind,
        faction: FactionId,
        parent: Option<u32>,
        slot: u16,
        unit: Option<u32>,
        hq: Option<u32>,
    ) -> FormationRecord {
        FormationRecord::new(
            FormationId::new(id),
            kind,
            faction,
            format!("F-{id}"),
            parent.map(FormationId::new),
            slot,
            unit.map(UnitId::new),
            hq.map(UnitId::new),
            true,
        )
    }

    fn definition(formations: Vec<FormationRecord>) -> OrderOfBattleDefinition {
        OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        }
    }

    fn valid_records() -> Vec<FormationRecord> {
        vec![
            record(
                1,
                FormationKind::Force,
                FactionId::SideA,
                None,
                0,
                None,
                None,
            ),
            record(
                2,
                FormationKind::Division,
                FactionId::SideA,
                Some(1),
                0,
                None,
                Some(9),
            ),
            record(
                3,
                FormationKind::Regiment,
                FactionId::SideA,
                Some(2),
                0,
                None,
                None,
            ),
            record(
                4,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(3),
                1,
                Some(1),
                None,
            ),
            record(
                5,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(3),
                0,
                Some(2),
                None,
            ),
        ]
    }

    fn valid_units() -> Vec<Unit> {
        vec![
            unit(1, FactionId::SideA),
            unit(2, FactionId::SideA),
            headquarters(9, FactionId::SideA),
        ]
    }

    fn build(
        records: Vec<FormationRecord>,
        units: &[Unit],
    ) -> Result<OrderOfBattle, OobValidationError> {
        OrderOfBattle::new(definition(records), units)
    }

    #[test]
    fn formation_id_ordering_is_stable() {
        assert!(FormationId::new(7) < FormationId::new(12));
        assert_eq!(FormationId::new(7), FormationId::new(7));
    }

    #[test]
    fn independent_command_capability_is_separate_from_formation_kind() {
        for kind in [
            FormationKind::Division,
            FormationKind::Brigade,
            FormationKind::Regiment,
            FormationKind::BattalionFormation,
        ] {
            let organic = record(20, kind, FactionId::SideA, None, 0, None, None);
            let independent = organic
                .clone()
                .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
            assert_eq!(organic.kind(), independent.kind());
            assert!(!organic.capabilities().is_independently_commandable());
            assert!(independent.capabilities().is_independently_commandable());
        }
    }

    #[test]
    fn headquarters_policy_follows_command_responsibility() {
        let organic_regiment = record(
            20,
            FormationKind::Regiment,
            FactionId::SideA,
            None,
            0,
            None,
            None,
        );
        let independent_regiment = organic_regiment
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let attached_battalion = record(
            21,
            FormationKind::BattalionFormation,
            FactionId::SideA,
            None,
            0,
            Some(1),
            None,
        );
        let independent_battalion = attached_battalion
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let division = record(
            22,
            FormationKind::Division,
            FactionId::SideA,
            None,
            0,
            None,
            None,
        );
        let ad_hoc = record(
            23,
            FormationKind::AdHocGroup,
            FactionId::SideA,
            None,
            0,
            None,
            None,
        );
        assert_eq!(
            headquarters_requirement(&organic_regiment, Some(FormationKind::Division)),
            HeadquartersRequirement::None
        );
        assert_eq!(
            headquarters_requirement(&independent_regiment, Some(FormationKind::ArmyCorps)),
            HeadquartersRequirement::OwnHeadquarters
        );
        assert_eq!(
            headquarters_requirement(&attached_battalion, Some(FormationKind::ArmyCorps)),
            HeadquartersRequirement::None
        );
        assert_eq!(
            headquarters_requirement(&independent_battalion, Some(FormationKind::ArmyCorps)),
            HeadquartersRequirement::OwnOrCommandHost
        );
        assert_eq!(
            headquarters_requirement(&division, Some(FormationKind::ArmyCorps)),
            HeadquartersRequirement::OwnHeadquarters
        );
        assert_eq!(
            headquarters_requirement(&ad_hoc, Some(FormationKind::Army)),
            HeadquartersRequirement::OwnOrCommandHost
        );
    }

    #[test]
    fn stable_ids_resolve_to_the_same_dense_layout_from_any_input_order() {
        let units = valid_units();
        let first = build(valid_records(), &units).unwrap();
        let mut reversed = valid_records();
        reversed.reverse();
        let second = build(reversed, &units).unwrap();
        assert_eq!(first, second);
        assert_eq!(
            first.formation(FormationId::new(4)).unwrap().unit(),
            Some(UnitId::new(1))
        );
    }

    #[test]
    fn roots_children_and_descendants_are_deterministic() {
        let oob = build(valid_records(), &valid_units()).unwrap();
        assert_eq!(
            oob.roots().map(FormationRecord::id).collect::<Vec<_>>(),
            vec![FormationId::new(1)]
        );
        assert_eq!(
            oob.children(FormationId::new(3))
                .map(FormationRecord::id)
                .collect::<Vec<_>>(),
            vec![FormationId::new(5), FormationId::new(4)]
        );
        assert_eq!(
            oob.descendant_unit_ids(FormationId::new(1)),
            vec![UnitId::new(1), UnitId::new(2)]
        );
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let mut records = valid_records();
        records.push(record(
            1,
            FormationKind::Force,
            FactionId::SideA,
            None,
            1,
            None,
            None,
        ));
        assert_eq!(
            build(records, &valid_units()),
            Err(OobValidationError::DuplicateFormationId(FormationId::new(
                1
            )))
        );
    }

    #[test]
    fn unknown_and_self_parents_are_rejected() {
        assert_eq!(
            build(
                vec![record(
                    1,
                    FormationKind::Force,
                    FactionId::SideA,
                    Some(99),
                    0,
                    None,
                    None
                )],
                &[]
            ),
            Err(OobValidationError::UnknownParent {
                formation: FormationId::new(1),
                parent: FormationId::new(99)
            })
        );
        assert_eq!(
            build(
                vec![record(
                    1,
                    FormationKind::Force,
                    FactionId::SideA,
                    Some(1),
                    0,
                    None,
                    None
                )],
                &[]
            ),
            Err(OobValidationError::SelfParent(FormationId::new(1)))
        );
    }

    #[test]
    fn direct_and_indirect_cycles_are_rejected() {
        let direct = vec![
            record(
                1,
                FormationKind::Army,
                FactionId::SideA,
                Some(2),
                0,
                None,
                None,
            ),
            record(
                2,
                FormationKind::Army,
                FactionId::SideA,
                Some(1),
                0,
                None,
                None,
            ),
        ];
        assert!(matches!(
            build(direct, &[]),
            Err(OobValidationError::AdministrativeCycle(_))
        ));
        let indirect = vec![
            record(
                1,
                FormationKind::Army,
                FactionId::SideA,
                Some(2),
                0,
                None,
                None,
            ),
            record(
                2,
                FormationKind::ArmyCorps,
                FactionId::SideA,
                Some(3),
                0,
                None,
                None,
            ),
            record(
                3,
                FormationKind::ArmyGroup,
                FactionId::SideA,
                Some(1),
                0,
                None,
                None,
            ),
        ];
        assert!(matches!(
            build(indirect, &[]),
            Err(OobValidationError::AdministrativeCycle(_))
        ));
    }

    #[test]
    fn cross_faction_parent_is_rejected() {
        let records = vec![
            record(
                1,
                FormationKind::Force,
                FactionId::SideA,
                None,
                0,
                None,
                None,
            ),
            record(
                2,
                FormationKind::Army,
                FactionId::SideB,
                Some(1),
                0,
                None,
                None,
            ),
        ];
        assert_eq!(
            build(records, &[]),
            Err(OobValidationError::CrossFactionParent {
                formation: FormationId::new(2),
                parent: FormationId::new(1)
            })
        );
    }

    #[test]
    fn duplicate_battalion_leaf_unit_is_rejected() {
        let mut records = valid_records();
        records[4] = record(
            5,
            FormationKind::BattalionFormation,
            FactionId::SideA,
            Some(3),
            0,
            Some(1),
            None,
        );
        assert_eq!(
            build(records, &valid_units()),
            Err(OobValidationError::DuplicateBattalionUnit(UnitId::new(1)))
        );
    }

    #[test]
    fn unknown_unit_and_invalid_hq_are_rejected() {
        let mut records = valid_records();
        records[3] = record(
            4,
            FormationKind::BattalionFormation,
            FactionId::SideA,
            Some(3),
            1,
            Some(404),
            None,
        );
        assert_eq!(
            build(records, &valid_units()),
            Err(OobValidationError::UnknownUnit {
                formation: FormationId::new(4),
                unit: UnitId::new(404)
            })
        );

        let mut records = valid_records();
        records[1] = record(
            2,
            FormationKind::Division,
            FactionId::SideA,
            Some(1),
            0,
            None,
            Some(404),
        );
        assert_eq!(
            build(records, &valid_units()),
            Err(OobValidationError::InvalidHqUnit {
                formation: FormationId::new(2),
                unit: UnitId::new(404)
            })
        );
    }

    #[test]
    fn cross_faction_hq_is_rejected() {
        let mut records = valid_records();
        records[1] = record(
            2,
            FormationKind::Division,
            FactionId::SideA,
            Some(1),
            0,
            None,
            Some(10),
        );
        let mut units = valid_units();
        units.push(unit(10, FactionId::SideB));
        assert_eq!(
            build(records, &units),
            Err(OobValidationError::CrossFactionHq {
                formation: FormationId::new(2),
                unit: UnitId::new(10)
            })
        );
    }

    #[test]
    fn regiment_policy_enforces_minimum_and_maximum() {
        let too_few = vec![
            record(
                1,
                FormationKind::Regiment,
                FactionId::SideA,
                None,
                0,
                None,
                None,
            ),
            record(
                2,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(1),
                0,
                Some(1),
                None,
            ),
        ];
        assert!(matches!(
            build(too_few, &[unit(1, FactionId::SideA)]),
            Err(OobValidationError::RegimentBattalionCount { count: 1, .. })
        ));

        let mut too_many = vec![record(
            1,
            FormationKind::Regiment,
            FactionId::SideA,
            None,
            0,
            None,
            None,
        )];
        let units = (1..=7)
            .map(|id| unit(id, FactionId::SideA))
            .collect::<Vec<_>>();
        for id in 1..=7 {
            too_many.push(record(
                id + 1,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(1),
                id as u16,
                Some(id),
                None,
            ));
        }
        assert!(matches!(
            build(too_many, &units),
            Err(OobValidationError::RegimentBattalionCount { count: 7, .. })
        ));
    }

    #[test]
    fn brigade_policy_enforces_minimum_and_maximum() {
        let records = vec![
            record(
                1,
                FormationKind::Brigade,
                FactionId::SideA,
                None,
                0,
                None,
                None,
            ),
            record(
                2,
                FormationKind::Regiment,
                FactionId::SideA,
                Some(1),
                0,
                None,
                None,
            ),
            record(
                3,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(2),
                0,
                Some(1),
                None,
            ),
            record(
                4,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(2),
                1,
                Some(2),
                None,
            ),
        ];
        assert!(matches!(
            build(records, &valid_units()),
            Err(OobValidationError::BrigadeRegimentCount { count: 1, .. })
        ));
    }

    #[test]
    fn division_policy_enforces_direct_manoeuvre_maximum() {
        let mut records = valid_records();
        records.extend([
            record(
                6,
                FormationKind::Regiment,
                FactionId::SideA,
                Some(2),
                1,
                None,
                None,
            ),
            record(
                7,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(6),
                0,
                Some(10),
                None,
            ),
            record(
                8,
                FormationKind::BattalionFormation,
                FactionId::SideA,
                Some(6),
                1,
                Some(11),
                None,
            ),
        ]);
        let mut units = valid_units();
        units.extend([unit(10, FactionId::SideA), unit(11, FactionId::SideA)]);
        let mut definition = definition(records);
        definition.policy.division_max_manoeuvre_formations = 1;
        assert!(matches!(
            OrderOfBattle::new(definition, &units),
            Err(OobValidationError::DivisionManoeuvreCount {
                count: 2,
                maximum: 1,
                ..
            })
        ));
    }

    #[test]
    fn duplicate_sibling_slots_are_rejected_and_valid_slots_sort_children() {
        let mut duplicate = valid_records();
        duplicate[3] = record(
            4,
            FormationKind::BattalionFormation,
            FactionId::SideA,
            Some(3),
            0,
            Some(1),
            None,
        );
        assert_eq!(
            build(duplicate, &valid_units()),
            Err(OobValidationError::DuplicateSiblingDisplaySlot {
                parent: Some(FormationId::new(3)),
                slot: 0
            })
        );
        let valid = build(valid_records(), &valid_units()).unwrap();
        assert_eq!(
            valid
                .children(FormationId::new(3))
                .map(FormationRecord::display_slot)
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
    }

    #[test]
    fn operational_assignments_do_not_change_administrative_parentage() {
        let units = valid_units();
        let mut records = valid_records();
        records[3] = records[3]
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let mut definition = definition(records);
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 1,
                assignee: FormationId::new(4),
                operational_parent: FormationId::new(2),
                effective_tick: SimTick::new(10),
                expiry_tick: Some(SimTick::new(20)),
                sequence: 7,
            });
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 2,
                assignee: FormationId::new(4),
                operational_parent: FormationId::new(2),
                effective_tick: SimTick::new(30),
                expiry_tick: None,
                sequence: 8,
            });
        let oob = OrderOfBattle::new(definition, &units).unwrap();
        // Compare indexed reads to the full parent scan on both sides of
        // each boundary, including a second stint with the same superior.
        for tick in [0, 9, 10, 20, 21, 29, 30, u64::MAX].map(SimTick::new) {
            for parent in oob.formations() {
                let mut expected = oob
                    .formations()
                    .filter(|f| oob.effective_parent(f.id(), tick) == Some(parent))
                    .collect::<Vec<_>>();
                expected.sort_by_key(|f| (f.display_slot(), f.id()));
                assert_eq!(oob.effective_children(parent.id(), tick), expected);
                let mut leaves = oob
                    .formations()
                    .filter(|f| {
                        f.id() == parent.id()
                            || oob.is_effective_ancestor_of(parent.id(), f.id(), tick)
                    })
                    .filter_map(FormationRecord::unit)
                    .collect::<Vec<_>>();
                leaves.sort_unstable();
                assert_eq!(oob.effective_descendant_unit_ids(parent.id(), tick), leaves);
            }
        }
        assert_eq!(
            oob.administrative_parent(FormationId::new(4))
                .map(FormationRecord::id),
            Some(FormationId::new(3))
        );
        assert_eq!(
            oob.definition().operational_assignments[0].operational_parent,
            FormationId::new(2)
        );
        assert_eq!(
            oob.effective_parent(FormationId::new(4), SimTick::new(9))
                .map(FormationRecord::id),
            Some(FormationId::new(3))
        );
        assert_eq!(
            oob.effective_parent(FormationId::new(4), SimTick::new(10))
                .map(FormationRecord::id),
            Some(FormationId::new(2))
        );
        assert_eq!(
            oob.effective_parent(FormationId::new(4), SimTick::new(20))
                .map(FormationRecord::id),
            Some(FormationId::new(2))
        );
        assert_eq!(
            oob.effective_parent(FormationId::new(4), SimTick::new(21))
                .map(FormationRecord::id),
            Some(FormationId::new(3))
        );
        assert_ne!(
            oob.operational_revision_at(SimTick::new(9)),
            oob.operational_revision_at(SimTick::new(10))
        );
    }

    #[test]
    fn independently_commanded_regiment_requires_its_own_hq() {
        let mut units = valid_units();
        units.push(headquarters(10, FactionId::SideA));
        let mut records = valid_records();
        records[2] = records[2]
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let mut direct = definition(records.clone());
        direct.operational_assignments.push(OperationalAssignment {
            assignment_id: 41,
            assignee: FormationId::new(3),
            operational_parent: FormationId::new(1),
            effective_tick: SimTick::ZERO,
            expiry_tick: None,
            sequence: 41,
        });
        assert_eq!(
            OrderOfBattle::new(direct, &units),
            Err(OobValidationError::MissingRequiredCommandNode(
                FormationId::new(3)
            ))
        );

        records[2] = records[2].clone().with_command_host(FormationId::new(2));
        let mut hosted_only = definition(records.clone());
        hosted_only
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 41,
                assignee: FormationId::new(3),
                operational_parent: FormationId::new(1),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 41,
            });
        assert_eq!(
            OrderOfBattle::new(hosted_only, &units),
            Err(OobValidationError::MissingRequiredCommandNode(
                FormationId::new(3)
            ))
        );

        records[2] = record(
            3,
            FormationKind::Regiment,
            FactionId::SideA,
            Some(2),
            0,
            None,
            Some(10),
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let mut with_own_hq = definition(records);
        with_own_hq
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 41,
                assignee: FormationId::new(3),
                operational_parent: FormationId::new(1),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 41,
            });
        let oob = OrderOfBattle::new(with_own_hq, &units).unwrap();
        assert_eq!(
            oob.formation(FormationId::new(3)).unwrap().hq_unit(),
            Some(UnitId::new(10))
        );
        assert_eq!(
            oob.administrative_parent(FormationId::new(3))
                .map(FormationRecord::id),
            Some(FormationId::new(2))
        );
    }

    #[test]
    fn division_requires_an_authoritative_command_node() {
        let mut records = valid_records();
        records[1] = record(
            2,
            FormationKind::Division,
            FactionId::SideA,
            Some(1),
            0,
            None,
            None,
        );
        assert_eq!(
            build(records, &valid_units()),
            Err(OobValidationError::MissingRequiredCommandNode(
                FormationId::new(2)
            ))
        );
    }

    #[test]
    fn organic_and_attached_non_independent_formations_need_no_hq() {
        let records = valid_records();
        let mut attached = definition(records);
        attached
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 42,
                assignee: FormationId::new(4),
                operational_parent: FormationId::new(1),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 42,
            });
        let oob = OrderOfBattle::new(attached, &valid_units()).unwrap();
        assert_eq!(oob.formation(FormationId::new(3)).unwrap().hq_unit(), None);
        assert_eq!(oob.formation(FormationId::new(4)).unwrap().hq_unit(), None);
    }

    #[test]
    fn independently_tasked_battalion_uses_the_same_command_node_rule() {
        let mut records = valid_records();
        records[3] = records[3]
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let mut direct = definition(records.clone());
        direct.operational_assignments.push(OperationalAssignment {
            assignment_id: 43,
            assignee: FormationId::new(4),
            operational_parent: FormationId::new(1),
            effective_tick: SimTick::ZERO,
            expiry_tick: None,
            sequence: 43,
        });
        assert_eq!(
            OrderOfBattle::new(direct, &valid_units()),
            Err(OobValidationError::MissingRequiredCommandNode(
                FormationId::new(4)
            ))
        );

        records[3] = records[3].clone().with_command_host(FormationId::new(2));
        let mut hosted = definition(records);
        hosted.operational_assignments.push(OperationalAssignment {
            assignment_id: 43,
            assignee: FormationId::new(4),
            operational_parent: FormationId::new(1),
            effective_tick: SimTick::ZERO,
            expiry_tick: None,
            sequence: 43,
        });
        assert!(OrderOfBattle::new(hosted, &valid_units()).is_ok());
    }

    #[test]
    fn overlapping_operational_assignments_are_rejected() {
        let mut records = valid_records();
        records[3] = records[3]
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let mut definition = definition(records);
        definition.operational_assignments = vec![
            OperationalAssignment {
                assignment_id: 1,
                assignee: FormationId::new(4),
                operational_parent: FormationId::new(2),
                effective_tick: SimTick::new(10),
                expiry_tick: Some(SimTick::new(20)),
                sequence: 1,
            },
            OperationalAssignment {
                assignment_id: 2,
                assignee: FormationId::new(4),
                operational_parent: FormationId::new(3),
                effective_tick: SimTick::new(20),
                expiry_tick: Some(SimTick::new(30)),
                sequence: 2,
            },
        ];
        assert!(matches!(
            OrderOfBattle::new(definition, &valid_units()),
            Err(OobValidationError::InvalidOperationalAssignment(
                2,
                "overlapping assignment interval"
            ))
        ));
    }

    #[test]
    fn operational_assignment_cycles_are_rejected() {
        let mut records = valid_records();
        records[1] = records[1]
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        records[2] = records[2]
            .clone()
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let mut definition = definition(records);
        definition.operational_assignments = vec![
            OperationalAssignment {
                assignment_id: 1,
                assignee: FormationId::new(2),
                operational_parent: FormationId::new(3),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 1,
            },
            OperationalAssignment {
                assignment_id: 2,
                assignee: FormationId::new(3),
                operational_parent: FormationId::new(2),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 2,
            },
        ];
        assert!(matches!(
            OrderOfBattle::new(definition, &valid_units()),
            Err(OobValidationError::InvalidOperationalAssignment(
                0,
                "operational assignment cycle"
            ))
        ));
    }

    #[test]
    fn formation_provenance_defaults_to_scenario_and_marks_runtime_records() {
        let scenario = valid_records().remove(0);
        assert_eq!(scenario.provenance(), FormationProvenance::Scenario);
        assert!(!scenario.is_runtime_created());
        let runtime = scenario.with_provenance(FormationProvenance::RuntimeCreated);
        assert_eq!(runtime.provenance(), FormationProvenance::RuntimeCreated);
        assert!(runtime.is_runtime_created());
    }

    #[test]
    fn canonical_selection_removes_administrative_and_operational_descendants() {
        let mut records = valid_records();
        records.push(record(
            6,
            FormationKind::Division,
            FactionId::SideA,
            Some(1),
            1,
            None,
            Some(10),
        ));
        let mut definition = definition(records);
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 1,
                assignee: FormationId::new(3),
                operational_parent: FormationId::new(6),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: 1,
            });
        let mut units = valid_units();
        units.push(headquarters(10, FactionId::SideA));
        let oob = OrderOfBattle::new(definition, &units).unwrap();

        assert!(oob.is_administrative_ancestor_of(FormationId::new(2), FormationId::new(3)));
        assert!(!oob.is_effective_ancestor_of(
            FormationId::new(2),
            FormationId::new(3),
            SimTick::ZERO
        ));
        assert!(oob.is_effective_ancestor_of(
            FormationId::new(6),
            FormationId::new(3),
            SimTick::ZERO
        ));
        assert_eq!(
            oob.canonicalise_formation_selection(
                &[
                    FormationId::new(3),
                    FormationId::new(6),
                    FormationId::new(3),
                ],
                SimTick::ZERO,
            ),
            vec![FormationId::new(6)]
        );
        let former_parent = FormationId::new(2);
        let detached = FormationId::new(3);
        let assigned_parent = FormationId::new(6);
        assert_eq!(
            oob.canonicalise_operational_selection(&[former_parent, detached], SimTick::ZERO),
            vec![former_parent, detached]
        );
        assert_eq!(
            oob.canonicalise_operational_selection(
                &[detached, assigned_parent, former_parent, detached],
                SimTick::ZERO
            ),
            vec![former_parent, assigned_parent]
        );
        assert_eq!(
            oob.canonicalise_formation_selection(&[former_parent, detached], SimTick::ZERO),
            vec![former_parent]
        );
    }

    #[test]
    fn authoritative_oob_is_send_and_sync_without_unsafe_code() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<OrderOfBattle>();
    }
}
