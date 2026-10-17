//! Temporary named command rosters hosted by existing physical headquarters.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{FactionId, FormationId, FrontLineOrderId, RelocationPlanId, SimTick, UnitId};

pub const MAX_BATTLE_GROUPS: usize = 32;
pub const MAX_BATTLE_GROUP_LOANS: usize = 32;
pub const MAX_BATTLE_GROUP_ROSTER: usize = 64;
pub const MAX_BATTLE_GROUP_NAME_BYTES: usize = 64;

/// Disposable counts for explicit preview, changed-member and due-event work.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct BattleGroupWorkDiagnostics {
    pub preview_members: u64,
    pub changed_members: u64,
    pub expiry_visits: u64,
    pub loss_visits: u64,
}

/// Stable identity of a temporary group; its executor remains its existing host.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct BattleGroupId(u64);
impl BattleGroupId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// Exact assignment identity owned by one group; stock and physical state remain on UnitId.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BattleGroupLoan {
    pub unit_id: UnitId,
    pub formation: FormationId,
    /// Provenance only. Return always resolves the current effective graph.
    pub source_parent: FormationId,
    pub assignment_id: u32,
    pub assignment_sequence: u64,
}

/// Name and temporary-loan ownership attached to an existing command-capable host.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BattleGroup {
    pub id: BattleGroupId,
    pub host: FormationId,
    pub faction: FactionId,
    pub name: String,
    pub revision: u64,
    pub created_at: SimTick,
    /// Exclusive simulation-tick deadline, independent of wall time.
    pub expires_at: Option<SimTick>,
    pub loans: Vec<BattleGroupLoan>,
    /// A failed return retains its ownership and retry notification without granting execution.
    pub return_unresolved: bool,
}

/// Explicit individual-Battalion edits. Duration is a positive count of simulation ticks.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum BattleGroupAction {
    Create {
        host: FormationId,
        name: String,
        loan_units: Vec<UnitId>,
        duration_ticks: Option<u64>,
    },
    Update {
        group_id: BattleGroupId,
        name: Option<String>,
        add_units: Vec<UnitId>,
        remove_units: Vec<UnitId>,
    },
    Dissolve {
        group_id: BattleGroupId,
    },
}

/// Faction-scoped intent, prepared as a revision-checked preview before submission.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BattleGroupRequest {
    pub issuing_faction: FactionId,
    pub action: BattleGroupAction,
}

/// Explicit whole-source handoff for create/add only; return never deletes a source.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum BattleGroupHandoff {
    FrontLine(FrontLineOrderId),
    Relocation(RelocationPlanId),
    ReserveFormation {
        owner: FormationId,
        formation: FormationId,
    },
}

/// One physical Battalion counted once, with its organic or loan source identity.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BattleGroupRosterMember {
    pub unit_id: UnitId,
    pub source: FormationId,
    pub loan: bool,
}

/// Read-only, bounded command proposal. Admission re-derives every observation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BattleGroupPreview {
    pub request: BattleGroupRequest,
    pub expected_membership_revision: u64,
    pub expected_group_revision: u64,
    pub host: FormationId,
    pub roster: Vec<BattleGroupRosterMember>,
    /// Exact physical units whose work can change through this preview's handoffs or return.
    pub affected_units: Vec<UnitId>,
    pub required_handoffs: Vec<BattleGroupHandoff>,
    pub order_revisions: Vec<(UnitId, Option<u64>)>,
    pub observed_tick: SimTick,
    pub(crate) operation_stamp: Vec<u64>,
}

/// Typed admission failures leave all authoritative state unchanged.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum BattleGroupRejection {
    UnknownGroup,
    WrongFaction,
    InvalidHost(FormationId),
    HostAlreadyGrouped(FormationId),
    NestedGroup(FormationId),
    InvalidName,
    InvalidDuration,
    LimitExceeded,
    DuplicateUnit(UnitId),
    UnavailableBattalion(UnitId),
    AlreadyHostMember(UnitId),
    NotOwnedLoan(UnitId),
    ActiveAssignmentConflict(UnitId),
    FutureAssignmentConflict(UnitId),
    StalePreview,
    UnapprovedHandoffs,
    IdentityExhausted,
    InvalidHierarchy,
    /// Army-owned delegation must be cleared through its existing command lifecycle first.
    ArmyDelegationConflict(FrontLineOrderId),
}
impl fmt::Display for BattleGroupRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ActiveAssignmentConflict(id) => write!(
                f,
                "Unit {id} has an active attachment or loan; return it explicitly first"
            ),
            Self::UnapprovedHandoffs => {
                f.write_str("Approve the exact listed plan handoffs before confirming")
            }
            Self::StalePreview => {
                f.write_str("Membership, plans or orders changed; refresh the preview")
            }
            Self::ArmyDelegationConflict(source) => write!(
                f,
                "Army frontline {source} delegates to Corps; clear that Army frontline through its existing controls before creating or adding loans"
            ),
            other => write!(f, "Battle group rejected: {other:?}"),
        }
    }
}

/// Result of one atomic group edit through the ordinary faction command boundary.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum BattleGroupCommandResult {
    Created { group_id: BattleGroupId },
    Updated { group_id: BattleGroupId },
    Dissolved { group_id: BattleGroupId },
    Rejected(BattleGroupRejection),
}

/// Serializable ownership only. Lookup indexes never participate in equality.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct BattleGroups {
    pub records: BTreeMap<BattleGroupId, BattleGroup>,
    pub next_id: Option<u64>,
    pub revision: u64,
    #[serde(skip)]
    pub due: BTreeSet<(SimTick, BattleGroupId)>,
    #[serde(skip)]
    pub host_index: BTreeMap<FormationId, BattleGroupId>,
    #[serde(skip)]
    pub unit_index: BTreeMap<UnitId, BattleGroupId>,
    /// Focused authority-loss notifications, retained across saves.
    pub pending: BTreeSet<BattleGroupId>,
    #[serde(skip)]
    pub diagnostics: BattleGroupWorkDiagnostics,
}
impl Default for BattleGroups {
    fn default() -> Self {
        Self {
            records: BTreeMap::new(),
            next_id: Some(1),
            revision: 0,
            due: BTreeSet::new(),
            host_index: BTreeMap::new(),
            unit_index: BTreeMap::new(),
            pending: BTreeSet::new(),
            diagnostics: BattleGroupWorkDiagnostics::default(),
        }
    }
}
impl PartialEq for BattleGroups {
    fn eq(&self, other: &Self) -> bool {
        self.records == other.records
            && self.next_id == other.next_id
            && self.revision == other.revision
            && self.pending == other.pending
    }
}
impl Eq for BattleGroups {}
impl BattleGroups {
    pub fn is_pristine(&self) -> bool {
        self == &Self::default()
    }
    pub fn rebuild_indexes(&mut self) {
        self.due.clear();
        self.host_index.clear();
        self.unit_index.clear();
        for group in self.records.values() {
            self.host_index.insert(group.host, group.id);
            if let Some(deadline) = group.expires_at.filter(|_| !group.return_unresolved) {
                self.due.insert((deadline, group.id));
            }
            for loan in &group.loans {
                self.unit_index.insert(loan.unit_id, group.id);
            }
        }
    }
    pub fn validate_bounds(&self, saved_tick: SimTick) -> Result<(), String> {
        if self.next_id == Some(0)
            || (self.revision == 0 && (!self.records.is_empty() || self.next_id != Some(1)))
            || self.records.len() > MAX_BATTLE_GROUPS
            || self.pending.iter().any(|id| !self.records.contains_key(id))
        {
            return Err("battle group record limit or pending identity".into());
        }
        let mut hosts = BTreeSet::new();
        let mut units = BTreeSet::new();
        let mut assignments = BTreeSet::new();
        for (&id, group) in &self.records {
            if id != group.id
                || id.value() == 0
                || !hosts.insert(group.host)
                || group.revision == 0
                || group.revision > self.revision
                || !valid_battle_group_name(&group.name)
                || group.created_at > saved_tick
                || group
                    .expires_at
                    .is_some_and(|deadline| deadline <= group.created_at)
                || group
                    .expires_at
                    .is_some_and(|deadline| deadline <= saved_tick)
                    && !(group.return_unresolved && self.pending.contains(&id))
                || group.return_unresolved && !self.pending.contains(&id)
                || group.loans.len() > MAX_BATTLE_GROUP_LOANS
                || group
                    .loans
                    .windows(2)
                    .any(|pair| pair[0].unit_id >= pair[1].unit_id)
                || self.next_id.is_some_and(|next| next <= id.value())
            {
                return Err("invalid battle group identity, name, revision or deadline".into());
            }
            for loan in &group.loans {
                if !units.insert(loan.unit_id) || !assignments.insert(loan.assignment_id) {
                    return Err("duplicate battle group loan ownership".into());
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn valid_battle_group_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_BATTLE_GROUP_NAME_BYTES
        && name.trim() == name
        && !name.chars().any(char::is_control)
}
