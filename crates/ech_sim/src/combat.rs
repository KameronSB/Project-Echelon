use std::fmt;

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{FactionId, SimTick, UnitId};

/// Stable authoritative identity for one combat.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct CombatId(u64);

impl CombatId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for CombatId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct Strength(u16);

impl Strength {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
    pub(crate) fn saturating_loss(&mut self, loss: u16) {
        self.0 = self.0.saturating_sub(loss);
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct Organisation(u16);

impl Organisation {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
    pub(crate) fn saturating_loss(&mut self, loss: u16) {
        self.0 = self.0.saturating_sub(loss);
    }
    pub(crate) fn saturating_recovery(&mut self, amount: u16, maximum: Self) {
        self.0 = self.0.saturating_add(amount).min(maximum.0);
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum CombatProfileId {
    InfantryBattalion,
    Headquarters,
    /// V1 speciality. Standard infantry keeps its original wire identity.
    Specialised(crate::BattalionType),
    /// Includes the artillery Regiment's support staff in one physical HQ.
    ArtilleryRegimentHeadquarters,
}

impl CombatProfileId {
    #[must_use]
    pub const fn battalion_type(self) -> Option<crate::BattalionType> {
        match self {
            Self::InfantryBattalion => Some(crate::BattalionType::Infantry),
            Self::Specialised(kind) => Some(kind),
            Self::Headquarters | Self::ArtilleryRegimentHeadquarters => None,
        }
    }

    #[must_use]
    pub const fn for_battalion(kind: crate::BattalionType) -> Self {
        match kind {
            crate::BattalionType::Infantry => Self::InfantryBattalion,
            _ => Self::Specialised(kind),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CombatProfile {
    attack: u16,
    defence: u16,
    maximum_strength: Strength,
    maximum_organisation: Organisation,
    may_initiate: bool,
}

impl CombatProfile {
    #[must_use]
    pub const fn for_id(id: CombatProfileId) -> Self {
        match id {
            CombatProfileId::InfantryBattalion => Self::battalion(crate::BattalionType::Infantry),
            CombatProfileId::Specialised(kind) => Self::battalion(kind),
            CombatProfileId::Headquarters | CombatProfileId::ArtilleryRegimentHeadquarters => {
                Self {
                    attack: 0,
                    defence: 0,
                    maximum_strength: Strength::new(100),
                    maximum_organisation: Organisation::new(0),
                    may_initiate: false,
                }
            }
        }
    }
    const fn battalion(kind: crate::BattalionType) -> Self {
        let definition = kind.definition();
        Self {
            attack: definition.attack,
            defence: definition.protected_defence(),
            maximum_strength: Strength::new(100),
            maximum_organisation: Organisation::new(definition.max_organisation),
            may_initiate: true,
        }
    }
    #[must_use]
    pub const fn attack(self) -> u16 {
        self.attack
    }
    #[must_use]
    pub const fn defence(self) -> u16 {
        self.defence
    }
    #[must_use]
    pub const fn maximum_strength(self) -> Strength {
        self.maximum_strength
    }
    #[must_use]
    pub const fn maximum_organisation(self) -> Organisation {
        self.maximum_organisation
    }
    #[must_use]
    pub const fn may_initiate(self) -> bool {
        self.may_initiate
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum UnitDisposition {
    Active,
    Routed,
    Defeated,
    /// Retired command HQ. Kept only for history, never a combat loss.
    Disbanded,
}

/// One of the six target-relative origin directions, in stable neighbour order.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(u8)]
pub enum HexDirection {
    East = 0,
    SouthEast = 1,
    SouthWest = 2,
    West = 3,
    NorthWest = 4,
    NorthEast = 5,
}

impl HexDirection {
    pub const ALL: [Self; 6] = [
        Self::East,
        Self::SouthEast,
        Self::SouthWest,
        Self::West,
        Self::NorthWest,
        Self::NorthEast,
    ];

    #[must_use]
    pub fn from_origin(target: MicroHexCoord, origin: MicroHexCoord) -> Option<Self> {
        target
            .checked_neighbours()?
            .into_iter()
            .position(|candidate| candidate == origin)
            .and_then(|index| Self::ALL.get(index).copied())
    }

    #[must_use]
    pub const fn bit(self) -> u8 {
        1 << self as u8
    }

    #[must_use]
    pub const fn technical_label(self) -> &'static str {
        match self {
            Self::East => "E",
            Self::SouthEast => "SE",
            Self::SouthWest => "SW",
            Self::West => "W",
            Self::NorthWest => "NW",
            Self::NorthEast => "NE",
        }
    }
}

/// Compact six-bit set of active attack directions.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[repr(transparent)]
pub struct AttackAxisMask(u8);

impl AttackAxisMask {
    const VALID_BITS: u8 = 0b00_111111;

    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
    #[must_use]
    pub const fn contains(self, direction: HexDirection) -> bool {
        self.0 & direction.bit() != 0
    }
    #[must_use]
    pub const fn count(self) -> u32 {
        (self.0 & Self::VALID_BITS).count_ones()
    }
    pub(crate) fn insert(&mut self, direction: HexDirection) {
        self.0 |= direction.bit();
    }
    pub fn iter(self) -> impl Iterator<Item = HexDirection> {
        HexDirection::ALL
            .into_iter()
            .filter(move |direction| self.contains(*direction))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(transparent)]
pub struct ParticipationCapacity(u16);

impl ParticipationCapacity {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(transparent)]
pub struct BasisPoints(u16);

impl BasisPoints {
    pub const ZERO: Self = Self(0);
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AutomaticAdvancePolicy {
    EligibleAttackers,
    Disabled,
}

/// Central provisional combat constants. One pulse is four 15-minute ticks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CombatRules {
    pub pulse_interval_ticks: u64,
    pub reserve_entry_interval_ticks: u64,
    pub maximum_attackers: ParticipationCapacity,
    pub maximum_defenders: ParticipationCapacity,
    pub maximum_active_attackers: ParticipationCapacity,
    pub maximum_active_defenders: ParticipationCapacity,
    pub maximum_active_attackers_per_axis: ParticipationCapacity,
    pub multi_axis_bonus_basis_points: [BasisPoints; 4],
    pub maximum_multi_axis_bonus: BasisPoints,
    pub automatic_advance: AutomaticAdvancePolicy,
    pub organisation_scale: u16,
    pub defence_floor: u16,
    pub strength_loss_divisor: u16,
}

impl Default for CombatRules {
    fn default() -> Self {
        Self {
            pulse_interval_ticks: 4,
            reserve_entry_interval_ticks: 4,
            maximum_attackers: ParticipationCapacity::new(24),
            maximum_defenders: ParticipationCapacity::new(16),
            maximum_active_attackers: ParticipationCapacity::new(6),
            maximum_active_defenders: ParticipationCapacity::new(4),
            maximum_active_attackers_per_axis: ParticipationCapacity::new(4),
            multi_axis_bonus_basis_points: [
                BasisPoints::ZERO,
                BasisPoints::new(1_000),
                BasisPoints::new(2_000),
                BasisPoints::new(3_000),
            ],
            maximum_multi_axis_bonus: BasisPoints::new(3_000),
            automatic_advance: AutomaticAdvancePolicy::EligibleAttackers,
            organisation_scale: 4,
            defence_floor: 4,
            strength_loss_divisor: 4,
        }
    }
}

impl CombatRules {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.pulse_interval_ticks > 0
            && self.reserve_entry_interval_ticks > 0
            && self.maximum_active_attackers.value() > 0
            && self.maximum_active_defenders.value() > 0
            && self.maximum_active_attackers.value() <= self.maximum_attackers.value()
            && self.maximum_active_defenders.value() <= self.maximum_defenders.value()
            && self.maximum_active_attackers_per_axis.value() > 0
            && self.strength_loss_divisor > 0
    }

    #[must_use]
    pub fn multi_axis_bonus(self, active_axis_count: u32) -> BasisPoints {
        if active_axis_count == 0 {
            return BasisPoints::ZERO;
        }
        let index = usize::try_from(active_axis_count.saturating_sub(1))
            .unwrap_or(usize::MAX)
            .min(self.multi_axis_bonus_basis_points.len() - 1);
        BasisPoints::new(
            self.multi_axis_bonus_basis_points[index]
                .value()
                .min(self.maximum_multi_axis_bonus.value()),
        )
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CombatStatus {
    Active,
    Completed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CombatCompletionReason {
    DefendersRetreated,
    DefendersDefeated,
    AttackersLostCombatCapability,
    AttackersCancelled,
    NoValidParticipants,
    CombatBecameInvalid,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ParticipantState {
    Active,
    Reserve,
    Routed,
    Defeated,
    Withdrawn,
    Invalid,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AdvanceIntent {
    AdvanceOnVictory,
    SupportOnly,
    HoldPosition,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CombatParticipant {
    unit_id: UnitId,
    origin: MicroHexCoord,
    axis: Option<HexDirection>,
    state: ParticipantState,
    joined_at: SimTick,
    command_sequence: u64,
    advance_intent: AdvanceIntent,
}

impl CombatParticipant {
    pub(crate) fn set_advance_intent(&mut self, intent: AdvanceIntent) {
        self.advance_intent = intent;
    }
    #[must_use]
    pub(crate) const fn attacker(
        unit_id: UnitId,
        origin: MicroHexCoord,
        axis: HexDirection,
        state: ParticipantState,
        joined_at: SimTick,
        command_sequence: u64,
    ) -> Self {
        Self {
            unit_id,
            origin,
            axis: Some(axis),
            state,
            joined_at,
            command_sequence,
            advance_intent: AdvanceIntent::AdvanceOnVictory,
        }
    }
    #[must_use]
    pub(crate) const fn defender(
        unit_id: UnitId,
        origin: MicroHexCoord,
        state: ParticipantState,
        joined_at: SimTick,
        command_sequence: u64,
    ) -> Self {
        Self {
            unit_id,
            origin,
            axis: None,
            state,
            joined_at,
            command_sequence,
            advance_intent: AdvanceIntent::HoldPosition,
        }
    }
    #[must_use]
    pub const fn unit_id(&self) -> UnitId {
        self.unit_id
    }
    #[must_use]
    pub const fn origin(&self) -> MicroHexCoord {
        self.origin
    }
    #[must_use]
    pub const fn axis(&self) -> Option<HexDirection> {
        self.axis
    }
    #[must_use]
    pub const fn state(&self) -> ParticipantState {
        self.state
    }
    #[must_use]
    pub const fn joined_at(&self) -> SimTick {
        self.joined_at
    }
    #[must_use]
    pub const fn command_sequence(&self) -> u64 {
        self.command_sequence
    }
    #[must_use]
    pub const fn advance_intent(&self) -> AdvanceIntent {
        self.advance_intent
    }
    pub(crate) fn set_state(&mut self, state: ParticipantState) {
        self.state = state;
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AttackUnitFailureReason {
    UnknownUnit,
    WrongFaction,
    AuthorityRejected,
    NonCombatUnit,
    Defeated,
    Routed {
        disposition: UnitDisposition,
    },
    InsufficientOrganisation {
        current: Organisation,
        required: Organisation,
    },
    NotAdjacent,
    InvalidOrigin,
    AlreadyEngaged {
        combat_id: CombatId,
    },
    InvalidTarget,
    EmptyTarget,
    FriendlyTarget,
    NoHostileCombatParticipant,
    IncompatibleTargetCombat {
        combat_id: CombatId,
    },
    ParticipationCapacityUnavailable,
    NoOperationalWeapons,
}

pub type AttackRejection = AttackUnitFailureReason;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AttackParticipation {
    Active,
    Reserve,
}

/// Successful result of the shared read-only attack eligibility query.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AttackEligibility {
    pub combat_id: Option<CombatId>,
    pub axis: HexDirection,
    pub participation: AttackParticipation,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AttackUnitFailure {
    pub unit_id: UnitId,
    pub reason: AttackUnitFailureReason,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AttackOrderStatus {
    Created,
    Joined,
    PartiallyCreated,
    PartiallyJoined,
    Rejected,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AttackOrderResult {
    pub combat_id: Option<CombatId>,
    pub accepted_active: Vec<UnitId>,
    pub accepted_reserve: Vec<UnitId>,
    pub rejected_attackers: Vec<AttackUnitFailure>,
    pub defenders: Vec<UnitId>,
    pub status: AttackOrderStatus,
}

impl AttackOrderResult {
    pub fn accepted_attackers(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.accepted_active
            .iter()
            .chain(&self.accepted_reserve)
            .copied()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ActiveCombat {
    id: CombatId,
    target: MicroHexCoord,
    attacking_faction: FactionId,
    defending_faction: FactionId,
    attackers: Vec<CombatParticipant>,
    defenders: Vec<CombatParticipant>,
    started_at: SimTick,
    next_resolution_tick: SimTick,
    next_reserve_evaluation_tick: SimTick,
    status: CombatStatus,
    completion_reason: Option<CombatCompletionReason>,
    advanced_attackers: Vec<UnitId>,
    remaining_attackers: Vec<UnitId>,
    revision: u64,
}

impl ActiveCombat {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        id: CombatId,
        target: MicroHexCoord,
        attacking_faction: FactionId,
        defending_faction: FactionId,
        attackers: Vec<CombatParticipant>,
        defenders: Vec<CombatParticipant>,
        started_at: SimTick,
        next_resolution_tick: SimTick,
        next_reserve_evaluation_tick: SimTick,
    ) -> Self {
        Self {
            id,
            target,
            attacking_faction,
            defending_faction,
            attackers,
            defenders,
            started_at,
            next_resolution_tick,
            next_reserve_evaluation_tick,
            status: CombatStatus::Active,
            completion_reason: None,
            advanced_attackers: Vec::new(),
            remaining_attackers: Vec::new(),
            revision: 1,
        }
    }
    #[must_use]
    pub const fn id(&self) -> CombatId {
        self.id
    }
    #[must_use]
    pub const fn target(&self) -> MicroHexCoord {
        self.target
    }
    #[must_use]
    pub const fn attacking_faction(&self) -> FactionId {
        self.attacking_faction
    }
    #[must_use]
    pub const fn defending_faction(&self) -> FactionId {
        self.defending_faction
    }
    pub fn attackers(&self) -> impl ExactSizeIterator<Item = &CombatParticipant> {
        self.attackers.iter()
    }
    pub fn defenders(&self) -> impl ExactSizeIterator<Item = &CombatParticipant> {
        self.defenders.iter()
    }
    pub fn participants(&self) -> impl Iterator<Item = &CombatParticipant> {
        self.attackers.iter().chain(&self.defenders)
    }
    pub fn active_attackers(&self) -> impl Iterator<Item = &CombatParticipant> {
        self.attackers
            .iter()
            .filter(|participant| participant.state == ParticipantState::Active)
    }
    pub fn active_defenders(&self) -> impl Iterator<Item = &CombatParticipant> {
        self.defenders
            .iter()
            .filter(|participant| participant.state == ParticipantState::Active)
    }
    pub fn reserve_attackers(&self) -> impl Iterator<Item = &CombatParticipant> {
        self.attackers
            .iter()
            .filter(|participant| participant.state == ParticipantState::Reserve)
    }
    pub fn reserve_defenders(&self) -> impl Iterator<Item = &CombatParticipant> {
        self.defenders
            .iter()
            .filter(|participant| participant.state == ParticipantState::Reserve)
    }
    pub fn active_attackers_on_axis(
        &self,
        axis: HexDirection,
    ) -> impl Iterator<Item = &CombatParticipant> {
        self.active_attackers()
            .filter(move |participant| participant.axis == Some(axis))
    }
    #[must_use]
    pub fn active_attack_axis_mask(&self) -> AttackAxisMask {
        let mut mask = AttackAxisMask::empty();
        for axis in self.active_attackers().filter_map(CombatParticipant::axis) {
            mask.insert(axis);
        }
        mask
    }
    #[must_use]
    pub fn active_attack_axis_count(&self) -> u32 {
        self.active_attack_axis_mask().count()
    }
    #[must_use]
    pub fn primary_attack_axis(&self) -> Option<HexDirection> {
        let mask = self.active_attack_axis_mask();
        HexDirection::ALL
            .into_iter()
            .filter(|axis| mask.contains(*axis))
            .max_by_key(|axis| {
                (
                    self.active_attackers_on_axis(*axis).count(),
                    std::cmp::Reverse(*axis),
                )
            })
    }
    #[must_use]
    pub const fn started_at(&self) -> SimTick {
        self.started_at
    }
    #[must_use]
    pub const fn next_resolution_tick(&self) -> SimTick {
        self.next_resolution_tick
    }
    #[must_use]
    pub const fn next_reserve_evaluation_tick(&self) -> SimTick {
        self.next_reserve_evaluation_tick
    }
    #[must_use]
    pub const fn status(&self) -> CombatStatus {
        self.status
    }
    #[must_use]
    pub const fn completion_reason(&self) -> Option<CombatCompletionReason> {
        self.completion_reason
    }
    #[must_use]
    pub fn advanced_attackers(&self) -> &[UnitId] {
        &self.advanced_attackers
    }
    #[must_use]
    pub fn remaining_attackers(&self) -> &[UnitId] {
        &self.remaining_attackers
    }
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn attackers_mut(&mut self) -> &mut [CombatParticipant] {
        &mut self.attackers
    }
    pub(crate) fn defenders_mut(&mut self) -> &mut [CombatParticipant] {
        &mut self.defenders
    }
    pub(crate) fn add_attackers(&mut self, participants: Vec<CombatParticipant>) {
        for participant in participants {
            // An explicitly resumed offensive may rejoin a shared combat
            // after withdrawing. Keep one current admission per stable unit;
            // duplicate historical slots break post-combat intent eligibility.
            if let Some(previous) = self
                .attackers
                .iter_mut()
                .find(|p| p.unit_id == participant.unit_id)
            {
                *previous = participant;
            } else {
                self.attackers.push(participant);
            }
        }
        self.attackers
            .sort_unstable_by_key(CombatParticipant::unit_id);
        self.revision = self.revision.saturating_add(1);
    }
    pub(crate) fn mark_changed(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
    pub(crate) fn schedule_next(&mut self, tick: SimTick) {
        self.next_resolution_tick = tick;
        self.revision = self.revision.saturating_add(1);
    }
    pub(crate) fn schedule_reserve_evaluation(&mut self, tick: SimTick) {
        self.next_reserve_evaluation_tick = tick;
    }
    pub(crate) fn record_advance(&mut self, advanced: Vec<UnitId>, remaining: Vec<UnitId>) {
        self.advanced_attackers = advanced;
        self.remaining_attackers = remaining;
        self.revision = self.revision.saturating_add(1);
    }
    pub(crate) fn complete(&mut self, reason: CombatCompletionReason) {
        self.status = CombatStatus::Completed;
        self.completion_reason = Some(reason);
        self.revision = self.revision.saturating_add(1);
    }
}

/// Applies the provisional multi-axis pressure modifier with integer arithmetic.
#[must_use]
pub(crate) fn apply_basis_points(value: u32, bonus: BasisPoints) -> u32 {
    value.saturating_mul(10_000_u32.saturating_add(u32::from(bonus.value()))) / 10_000
}

/// Remaining attack fraction is applied once to each Strength-scaled attacker;
/// upward rounding preserves the existing minimum positive combat contribution.
pub(crate) fn scale_attack_remaining(value: u32, remaining_basis_points: u16) -> u32 {
    (u64::from(value) * u64::from(remaining_basis_points))
        .div_ceil(10_000)
        .min(u64::from(u32::MAX)) as u32
}

/// Simultaneous aggregate loss budget for one side of one pulse.
#[must_use]
pub(crate) fn loss_budget(attack: u32, defence: u32, rules: CombatRules) -> (u32, u32) {
    if attack == 0 {
        return (0, 0);
    }
    let denominator = defence
        .saturating_add(u32::from(rules.defence_floor))
        .max(1);
    let organisation = attack
        .saturating_mul(u32::from(rules.organisation_scale))
        .div_ceil(denominator)
        .max(1);
    let strength = organisation
        .div_ceil(u32::from(rules.strength_loss_divisor).max(1))
        .max(1);
    (organisation, strength)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_and_six_bit_mask_follow_stable_neighbour_order() {
        let target = MicroHexCoord::new(0, 0);
        for (direction, origin) in HexDirection::ALL
            .into_iter()
            .zip(target.checked_neighbours().unwrap())
        {
            assert_eq!(HexDirection::from_origin(target, origin), Some(direction));
        }
        let mut mask = AttackAxisMask::empty();
        mask.insert(HexDirection::East);
        mask.insert(HexDirection::NorthEast);
        assert_eq!(mask.bits(), 0b10_0001);
        assert_eq!(mask.count(), 2);
    }

    #[test]
    fn multi_axis_table_and_integer_modifier_are_capped() {
        let rules = CombatRules::default();
        assert!(rules.is_valid());
        assert_eq!(rules.multi_axis_bonus(1).value(), 0);
        assert_eq!(rules.multi_axis_bonus(2).value(), 1_000);
        assert_eq!(rules.multi_axis_bonus(3).value(), 2_000);
        assert_eq!(rules.multi_axis_bonus(4).value(), 3_000);
        assert_eq!(rules.multi_axis_bonus(6).value(), 3_000);
        assert_eq!(apply_basis_points(101, BasisPoints::new(1_000)), 111);
        assert_eq!(apply_basis_points(100, rules.multi_axis_bonus(2)), 110);
        assert_eq!(apply_basis_points(100, rules.multi_axis_bonus(3)), 120);
    }
}
