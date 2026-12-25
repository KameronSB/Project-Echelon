//! Persistent named identities occupying already-counted officer personnel slots.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use serde::{Deserialize, Serialize};

use crate::{CalendarMoment, CountryId, FactionId, FormationId, FormationKind, SimEpoch, UnitId};

pub const OFFICER_PORTRAIT_PLACEHOLDER: &str = "portraits/officer-placeholder.png";
pub const MAX_NAMED_OFFICER_RECORDS: usize = 524_288;

/// Stable identity, independent of map units and presentation entities.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct OfficerId(u64);
impl OfficerId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}
impl fmt::Display for OfficerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Rank is identity metadata, never a combat bonus or an appointment prerequisite.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum OfficerRank {
    Captain,
    Major,
    LieutenantColonel,
    Colonel,
    Brigadier,
    BrigadierGeneral,
    MajorGeneral,
    LieutenantGeneral,
    General,
    FieldMarshal,
}
impl OfficerRank {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Captain => "Captain",
            Self::Major => "Major",
            Self::LieutenantColonel => "Lieutenant Colonel",
            Self::Colonel => "Colonel",
            Self::Brigadier => "Brigadier",
            Self::BrigadierGeneral => "Brigadier General",
            Self::MajorGeneral => "Major General",
            Self::LieutenantGeneral => "Lieutenant General",
            Self::General => "General",
            Self::FieldMarshal => "Field Marshal",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum OfficerBillet {
    Commander,
    Deputy,
    ChiefOfStaff,
}
impl OfficerBillet {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Commander => "Commander",
            Self::Deputy => "Deputy / second-in-command",
            Self::ChiefOfStaff => "Chief of staff",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OfficerStatus {
    Active,
    Lost,
    /// Released to the owning country's existing personnel pool.
    Reserve,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OfficerBirthDate {
    pub year: i64,
    pub month: u8,
    pub day: u8,
}
impl OfficerBirthDate {
    pub fn new(year: i64, month: u8, day: u8) -> Result<Self, String> {
        SimEpoch::new(year, month, day, 0, 0).map_err(|e| e.to_string())?;
        Ok(Self { year, month, day })
    }
    #[must_use]
    pub fn age(self, date: CalendarMoment) -> u16 {
        let birthday_pending = (date.month(), date.day()) < (self.month, self.day);
        date.year()
            .saturating_sub(self.year)
            .saturating_sub(i64::from(birthday_pending))
            .clamp(0, i64::from(u16::MAX)) as u16
    }
}

/// A name binds one numbered slot in a real UnitId's actual officer staffing.
/// Lost records retain identity/history but have no current formation assignment.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OfficerRecord {
    pub id: OfficerId,
    pub faction: FactionId,
    pub name: String,
    pub rank: OfficerRank,
    pub birth_date: OfficerBirthDate,
    pub status: OfficerStatus,
    pub formation: Option<FormationId>,
    pub last_formation: FormationId,
    pub container: UnitId,
    pub billet: OfficerBillet,
    pub(crate) personnel_slot: u32,
}
impl OfficerRecord {
    #[must_use]
    pub fn age(&self, date: CalendarMoment) -> u16 {
        self.birth_date.age(date)
    }
    #[must_use]
    pub const fn portrait_asset(&self) -> &'static str {
        OFFICER_PORTRAIT_PLACEHOLDER
    }
}

/// Scenario/faction overrides change appointment defaults, never existing ranks.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct AppointmentRankPolicy {
    pub overrides: BTreeMap<(FactionId, FormationKind, OfficerBillet), OfficerRank>,
}
impl AppointmentRankPolicy {
    #[must_use]
    pub fn rank(
        &self,
        faction: FactionId,
        kind: FormationKind,
        billet: OfficerBillet,
    ) -> OfficerRank {
        if let Some(rank) = self.overrides.get(&(faction, kind, billet)) {
            return *rank;
        }
        use FormationKind as F;
        use OfficerRank as R;
        match (kind, billet) {
            (F::BattalionFormation, OfficerBillet::Commander) => R::LieutenantColonel,
            (F::BattalionFormation, _) => R::Major,
            (F::Regiment, OfficerBillet::Commander) => R::Colonel,
            (F::Regiment, _) => R::LieutenantColonel,
            (F::Brigade, OfficerBillet::Commander) => {
                if faction == FactionId::SideA {
                    R::Brigadier
                } else {
                    R::BrigadierGeneral
                }
            }
            (F::Brigade, _) => R::Colonel,
            (F::Division, OfficerBillet::Commander) => R::MajorGeneral,
            (F::Division, _) => R::BrigadierGeneral,
            (F::ArmyCorps, OfficerBillet::Commander) => R::LieutenantGeneral,
            (F::ArmyCorps, _) => R::MajorGeneral,
            (F::Army, OfficerBillet::Commander) => R::General,
            (F::Army, _) => R::LieutenantGeneral,
            (F::Force | F::ArmyGroup, OfficerBillet::Commander) => R::FieldMarshal,
            (F::Force | F::ArmyGroup, _) => R::General,
            (F::AdHocGroup, OfficerBillet::Commander) => R::Colonel,
            (F::AdHocGroup, _) => R::Major,
        }
    }
    #[must_use]
    pub const fn billets(kind: FormationKind) -> [OfficerBillet; 2] {
        [
            OfficerBillet::Commander,
            if matches!(
                kind,
                FormationKind::BattalionFormation | FormationKind::Regiment
            ) {
                OfficerBillet::Deputy
            } else {
                OfficerBillet::ChiefOfStaff
            },
        ]
    }
}

/// Cached alert separates a useful assignment action from absent legal parents.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct IndependentHqAlert {
    pub ready: Vec<FormationId>,
    pub no_legal_parent: Vec<FormationId>,
}

/// One effective command root requiring the country's attention. Physical
/// Battalions count once under their current commander, including a root leaf.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndependentCommandRow {
    pub formation: FormationId,
    pub battalions: usize,
    pub blocked: Option<CommandAssignmentRejection>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct IndependentCommandRoster {
    pub rows: Vec<IndependentCommandRow>,
    pub ready: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CommandAssignmentRejection {
    FeatureDisabled,
    UnknownFormation(FormationId),
    WrongFaction,
    StaleMembership,
    NotIndependentHeadquarters,
    UnavailableHeadquarters(FormationId),
    SelfParent,
    Cycle,
    AlreadyAssigned,
    InvalidEchelon,
    CapacityReached,
    FutureAssignment,
    BattleGroupConflict,
    InvalidHierarchy,
    IdentityExhausted,
    NoLegalSuperior,
    CountryAuthorityRequired,
    InvalidTransferSelection,
    SameSuperior,
    OrganicSuperior(FormationId),
    TimedAssignment(FormationId),
    OperationalConflict(FormationId),
    FrontLineConflict(FormationId),
    RelocationConflict(FormationId),
    BattleGroupLoan(FormationId),
}
impl fmt::Display for CommandAssignmentRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FeatureDisabled => {
                f.write_str("Personnel command management is unavailable in this scenario")
            }
            Self::UnknownFormation(id) => write!(f, "Formation {id} no longer exists"),
            Self::WrongFaction => {
                f.write_str("Both formations must belong to the controlled faction")
            }
            Self::StaleMembership => {
                f.write_str("Command membership changed; refresh the assignment list")
            }
            Self::NotIndependentHeadquarters => {
                f.write_str("Assignment requires an independently commandable formation with its own live HQ")
            }
            Self::UnavailableHeadquarters(id) => {
                write!(f, "Formation {id} has no live physical HQ")
            }
            Self::SelfParent => f.write_str("A formation cannot command itself"),
            Self::Cycle => f.write_str("This assignment would create a command cycle"),
            Self::AlreadyAssigned => {
                f.write_str("This formation already has a higher operational commander")
            }
            Self::InvalidEchelon => f.write_str("The selected parent cannot command this echelon"),
            Self::CapacityReached => {
                f.write_str("The selected parent's direct-subordinate capacity is full")
            }
            Self::FutureAssignment => {
                f.write_str("A future assignment already reserves this formation")
            }
            Self::BattleGroupConflict => {
                f.write_str("This assignment would nest temporary battle groups or exceed a group's roster capacity")
            }
            Self::InvalidHierarchy => f.write_str("The resulting command hierarchy is invalid"),
            Self::IdentityExhausted => {
                f.write_str("No further stable assignment identities are available")
            }
            Self::NoLegalSuperior => f.write_str("No live national HQ can command this echelon"),
            Self::CountryAuthorityRequired => f.write_str("The owning country must issue this command"),
            Self::InvalidTransferSelection => f.write_str("Select separate commands without their subordinates"),
            Self::SameSuperior => f.write_str("A selected formation already reports here"),
            Self::OrganicSuperior(id) => write!(f, "Organic parent {id} remains in place. Choose another operational superior"),
            Self::TimedAssignment(id) => write!(f, "Wait for the temporary assignment of formation {id} to end"),
            Self::OperationalConflict(id) => write!(f, "Release the operation or reserve involving formation {id} first"),
            Self::FrontLineConflict(id) => write!(f, "Remove the affected frontline for formation {id} first"),
            Self::RelocationConflict(id) => write!(f, "Cancel the relocation of formation {id} first"),
            Self::BattleGroupLoan(id) => write!(f, "Return formation {id} through its battle group first"),
        }
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CommandAssignmentResult {
    Assigned {
        formation: FormationId,
        parent: FormationId,
    },
    IndependenceRetained {
        formation: FormationId,
        keep: bool,
    },
    Rejected(CommandAssignmentRejection),
    Transferred {
        formations: Vec<FormationId>,
        parent: Option<FormationId>,
    },
}

/// Authority lives in this sidecar; indexes are disposable and rebuilt on load.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CommandPersonnelState {
    pub(crate) enabled: bool,
    pub(crate) seed: u64,
    pub(crate) next_id: Option<u64>,
    pub(crate) revision: u64,
    pub(crate) ranks: AppointmentRankPolicy,
    pub(crate) records: BTreeMap<OfficerId, OfficerRecord>,
    pub(crate) casualty_cursors: BTreeMap<UnitId, u64>,
    pub(crate) retained_independent: BTreeSet<FormationId>,
    #[serde(skip)]
    pub(crate) indexes: CommandPersonnelIndexes,
}
impl PartialEq for CommandPersonnelState {
    fn eq(&self, other: &Self) -> bool {
        self.enabled == other.enabled
            && self.seed == other.seed
            && self.next_id == other.next_id
            && self.revision == other.revision
            && self.ranks == other.ranks
            && self.records == other.records
            && self.casualty_cursors == other.casualty_cursors
            && self.retained_independent == other.retained_independent
    }
}
impl Eq for CommandPersonnelState {}
impl CommandPersonnelState {
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn officers(&self) -> impl Iterator<Item = &OfficerRecord> {
        self.records.values()
    }
    #[must_use]
    pub fn officer(&self, id: OfficerId) -> Option<&OfficerRecord> {
        self.records.get(&id)
    }
    #[must_use]
    pub fn is_pristine(&self) -> bool {
        self == &Self::default()
    }

    /// Map-independent limits are checked before restoring any authority.
    pub(crate) fn validate_bounds(&self) -> Result<(), String> {
        if !self.enabled {
            return if self.is_pristine() {
                Ok(())
            } else {
                Err("disabled named commander state is not pristine".into())
            };
        }
        if self.records.len() > MAX_NAMED_OFFICER_RECORDS
            || self.ranks.overrides.len() > 128
            || self.casualty_cursors.len() > 65_536
            || self.retained_independent.len() > 65_536
            || self.revision == 0
            || self.next_id == Some(0)
        {
            return Err("named officer record budget or allocator is invalid".into());
        }
        for (&id, officer) in &self.records {
            if id != officer.id
                || id.value() == 0
                || officer.name.is_empty()
                || officer.name.len() > 96
                || officer.name.chars().any(char::is_control)
                || self.next_id.is_some_and(|next| next <= id.value())
                || (officer.status == OfficerStatus::Active) != officer.formation.is_some()
                || officer
                    .formation
                    .is_some_and(|formation| formation != officer.last_formation)
                || OfficerBirthDate::new(
                    officer.birth_date.year,
                    officer.birth_date.month,
                    officer.birth_date.day,
                )
                .is_err()
            {
                return Err("invalid named officer identity, appointment or birth date".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CommandPersonnelIndexes {
    pub by_formation: BTreeMap<FormationId, Vec<OfficerId>>,
    pub by_container: BTreeMap<UnitId, Vec<OfficerId>>,
    pub reserve: BTreeMap<(CountryId, FormationKind, OfficerBillet), BTreeSet<OfficerId>>,
    pub containers: BTreeMap<FormationId, UnitId>,
    pub container_formations: BTreeMap<UnitId, Vec<FormationId>>,
    pub parent_candidates: BTreeMap<CountryId, BTreeMap<FormationKind, Vec<FormationId>>>,
    pub full_parent_kinds: BTreeSet<(CountryId, FormationKind)>,
    pub parents: BTreeMap<FormationId, FormationId>,
    pub child_counts: BTreeMap<FormationId, usize>,
    pub future_assignments: BTreeSet<FormationId>,
    pub independent: BTreeMap<CountryId, IndependentCommandRoster>,
    pub independent_revision: u64,
    pub destinations_dirty: bool,
}
