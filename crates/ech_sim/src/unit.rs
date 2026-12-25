use std::fmt;

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{
    BattalionDefinition, BattalionType, CombatProfile, CombatProfileId, MovementProfile,
    Organisation, Strength, UnitDisposition,
};

/// Number of stack points a unit occupies. This is deliberately distinct from
/// a unit count so later unit classes need not consume one point.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[repr(transparent)]
pub struct StackCost(u16);

impl StackCost {
    pub const ONE: Self = Self(1);
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

/// Total stack-point capacity of one micro hex.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[repr(transparent)]
pub struct StackCapacity(u16);

impl StackCapacity {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

/// Current consumed stack points of one micro hex.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[repr(transparent)]
pub struct StackLoad(u16);

impl StackLoad {
    pub const ZERO: Self = Self(0);
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
    pub(crate) const fn saturating_add(self, cost: StackCost) -> Self {
        Self(self.0.saturating_add(cost.0))
    }
}

/// Stable authoritative identity for a unit.
///
/// This value is independent of Bevy entities and collection positions, so it
/// can be used by future commands, logs, replays, and save data.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct UnitId(u32);

impl UnitId {
    /// Creates a unit identifier from its stable numeric value.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the stable numeric value.
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for UnitId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Minimal provisional scenario-side identity.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(u8)]
pub enum FactionId {
    SideA = 0,
    SideB = 1,
}

/// Minimal authoritative role needed to distinguish spatial HQ units.
///
/// This does not imply combat strength, command effects, or presentation style.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum UnitRole {
    Battalion,
    Headquarters,
}

impl FactionId {
    /// Returns a short technical identifier suitable for development UI.
    #[must_use]
    pub const fn technical_label(self) -> &'static str {
        match self {
            Self::SideA => "A",
            Self::SideB => "B",
        }
    }

    /// Returns the opposing provisional faction.
    ///
    /// This is the single source of truth for "the other side" used by
    /// faction-relative rules such as hostile-adjacency indexing.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::SideA => Self::SideB,
            Self::SideB => Self::SideA,
        }
    }
}

impl fmt::Display for FactionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.technical_label())
    }
}

/// Minimal authoritative runtime unit state.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    id: UnitId,
    faction: FactionId,
    technical_label: String,
    position: MicroHexCoord,
    movement_profile: MovementProfile,
    role: UnitRole,
    combat_profile: CombatProfileId,
    strength: Strength,
    maximum_strength: Strength,
    organisation: Organisation,
    maximum_organisation: Organisation,
    disposition: UnitDisposition,
    // Derived from the opt-in personnel binding; legacy Unit bytes stay exact.
    #[serde(skip)]
    staffing_combat_basis_points: Option<u16>,
    #[serde(skip)]
    staffing_recovery_basis_points: Option<u16>,
    // Reconstructed from the physical inventory at the save boundary.
    #[serde(skip)]
    equipment_ceiling: Option<u16>,
    #[serde(skip)]
    reduced_mobility: bool,
}

impl Unit {
    /// Creates a non-combatant regimental HQ including its artillery support staff.
    #[must_use]
    pub fn new_artillery_headquarters(
        id: UnitId,
        faction: FactionId,
        technical_label: impl Into<String>,
        position: MicroHexCoord,
    ) -> Self {
        let mut headquarters = Self::new_with_role(
            id,
            faction,
            technical_label,
            position,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        );
        headquarters.combat_profile = CombatProfileId::ArtilleryRegimentHeadquarters;
        headquarters
    }

    /// Creates a full-strength Battalion for scenario placement.
    #[must_use]
    pub fn new_battalion(
        id: UnitId,
        faction: FactionId,
        technical_label: impl Into<String>,
        position: MicroHexCoord,
        kind: BattalionType,
    ) -> Self {
        Self::new(
            id,
            faction,
            technical_label,
            position,
            MovementProfile::Specialised(kind),
        )
    }

    #[must_use]
    pub const fn battalion_type(&self) -> Option<BattalionType> {
        self.combat_profile.battalion_type()
    }

    #[must_use]
    pub const fn battalion_definition(&self) -> Option<&'static BattalionDefinition> {
        match self.battalion_type() {
            Some(kind) => Some(kind.definition()),
            None => None,
        }
    }

    /// Creates a unit with the supplied authoritative movement profile.
    #[must_use]
    pub fn new(
        id: UnitId,
        faction: FactionId,
        technical_label: impl Into<String>,
        position: MicroHexCoord,
        movement_profile: MovementProfile,
    ) -> Self {
        Self::new_with_role(
            id,
            faction,
            technical_label,
            position,
            movement_profile,
            UnitRole::Battalion,
        )
    }

    /// Creates a unit with an explicit authoritative role.
    #[must_use]
    pub fn new_with_role(
        id: UnitId,
        faction: FactionId,
        technical_label: impl Into<String>,
        position: MicroHexCoord,
        movement_profile: MovementProfile,
        role: UnitRole,
    ) -> Self {
        let (movement_profile, combat_profile) = Self::canonical_profiles(role, movement_profile);
        let profile = CombatProfile::for_id(combat_profile);
        Self {
            id,
            faction,
            technical_label: technical_label.into(),
            position,
            movement_profile,
            role,
            combat_profile,
            strength: profile.maximum_strength(),
            maximum_strength: profile.maximum_strength(),
            organisation: profile.maximum_organisation(),
            maximum_organisation: profile.maximum_organisation(),
            disposition: UnitDisposition::Active,
            staffing_combat_basis_points: None,
            staffing_recovery_basis_points: None,
            equipment_ceiling: None,
            reduced_mobility: false,
        }
    }

    fn canonical_profiles(
        role: UnitRole,
        movement: MovementProfile,
    ) -> (MovementProfile, CombatProfileId) {
        match (role, movement) {
            (UnitRole::Headquarters, _) => (
                MovementProfile::ProvisionalGround,
                CombatProfileId::Headquarters,
            ),
            (
                _,
                MovementProfile::ProvisionalGround
                | MovementProfile::Specialised(BattalionType::Infantry),
            ) => (
                MovementProfile::ProvisionalGround,
                CombatProfileId::InfantryBattalion,
            ),
            (_, MovementProfile::Specialised(kind)) => {
                (movement, CombatProfileId::for_battalion(kind))
            }
        }
    }

    /// Reject mismatched or noncanonical IDs before exposing restored authority.
    pub(crate) fn valid_profiles(&self) -> bool {
        let profile = self.combat_profile();
        let canonical = match self.combat_profile {
            CombatProfileId::ArtilleryRegimentHeadquarters => {
                self.role == UnitRole::Headquarters
                    && self.movement_profile == MovementProfile::ProvisionalGround
            }
            _ => {
                (self.movement_profile, self.combat_profile)
                    == Self::canonical_profiles(self.role, self.movement_profile)
            }
        };
        canonical
            && self.maximum_strength == profile.maximum_strength()
            && self.maximum_organisation == profile.maximum_organisation()
    }

    #[must_use]
    pub const fn id(&self) -> UnitId {
        self.id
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
    pub const fn position(&self) -> MicroHexCoord {
        self.position
    }

    #[must_use]
    pub const fn movement_profile(&self) -> MovementProfile {
        self.movement_profile
    }

    #[must_use]
    pub const fn role(&self) -> UnitRole {
        self.role
    }

    #[must_use]
    pub const fn combat_profile_id(&self) -> CombatProfileId {
        self.combat_profile
    }
    #[must_use]
    pub const fn strength(&self) -> Strength {
        self.strength
    }
    #[must_use]
    pub const fn maximum_strength(&self) -> Strength {
        self.maximum_strength
    }
    #[must_use]
    pub const fn organisation(&self) -> Organisation {
        self.organisation
    }
    #[must_use]
    pub const fn maximum_organisation(&self) -> Organisation {
        self.maximum_organisation
    }
    #[must_use]
    pub const fn disposition(&self) -> UnitDisposition {
        self.disposition
    }
    #[must_use]
    pub const fn is_on_map(&self) -> bool {
        !matches!(
            self.disposition,
            UnitDisposition::Defeated | UnitDisposition::Disbanded
        )
    }
    /// Whether this unit may receive an ordinary manoeuvre order.
    ///
    /// This is deliberately separate from combat initiation: Headquarters are
    /// movable map units, while defeated units of every role remain off-map.
    #[must_use]
    pub const fn may_manoeuvre(&self) -> bool {
        self.is_on_map()
    }
    #[must_use]
    pub fn combat_profile(&self) -> CombatProfile {
        CombatProfile::for_id(self.combat_profile)
    }
    /// Intrinsic capability to initiate ordinary combat.
    ///
    /// Readiness, adjacency, target, and engagement validation remain the
    /// responsibility of [`crate::GameState::attack_eligibility`].
    #[must_use]
    pub fn may_initiate_combat(&self) -> bool {
        self.combat_profile().may_initiate()
    }
    #[must_use]
    pub fn is_organised_combat_unit(&self) -> bool {
        self.disposition == UnitDisposition::Active
            && self.combat_profile().may_initiate()
            && self.organisation.value() > 0
            && self.strength.value() > 0
            && self.has_fighting_personnel()
    }

    /// Whether this unit has the provisional intrinsic capability to claim
    /// territory when an entry cause permits capture.
    ///
    /// Headquarters, Routed units, and Defeated units never capture. The entry
    /// policy separately decides which movement causes may exercise this
    /// capability.
    #[must_use]
    pub fn can_capture_territory(&self) -> bool {
        self.role == UnitRole::Battalion
            && self.is_organised_combat_unit()
            && self.equipment_combat_basis_points() > 0
    }

    /// Provisional stack footprint. Both current roles use one point, while
    /// the API keeps future variable-footprint units possible.
    #[must_use]
    pub const fn stack_cost(&self) -> StackCost {
        StackCost::ONE
    }

    /// Sets the unit's authoritative position.
    ///
    /// This is crate-private: only [`crate::GameState`] movement execution calls
    /// it, and only when a route edge completes atomically. The application
    /// must never directly mutate a unit coordinate.
    pub(crate) fn set_position(&mut self, position: MicroHexCoord) {
        self.position = position;
    }

    pub(crate) fn set_equipment_capability(&mut self, ceiling: u16, reduced_mobility: bool) {
        self.equipment_ceiling = (ceiling < 10_000).then_some(ceiling);
        self.reduced_mobility = reduced_mobility;
    }

    /// Direct-fire ceiling from operational weapons, before terrain and supply.
    pub fn equipment_combat_basis_points(&self) -> u16 {
        self.equipment_ceiling.unwrap_or(10_000)
    }

    /// A short motor pool incurs a slow column pace on newly priced edges.
    /// The immutable profile still identifies the original unit class.
    pub fn march_profile(&self) -> MovementProfile {
        if self.reduced_mobility {
            MovementProfile::Specialised(crate::BattalionType::HeavyArtillery)
        } else {
            self.movement_profile()
        }
    }

    /// Staffing is the sole manpower power factor in personnel-enabled sessions.
    /// Legacy sessions continue to scale the original Strength proxy.
    #[must_use]
    pub fn combat_staffing_basis_points(&self) -> Option<u16> {
        self.staffing_combat_basis_points
    }

    #[must_use]
    pub fn has_fighting_personnel(&self) -> bool {
        self.staffing_combat_basis_points != Some(0)
    }

    pub(crate) fn staffing_recovery_basis_points(&self) -> u16 {
        self.staffing_recovery_basis_points.unwrap_or(10_000)
    }

    pub(crate) fn set_personnel_derived_state(
        &mut self,
        actual_total: u64,
        authorised_total: u64,
        combat_basis_points: u16,
        recovery_basis_points: u16,
    ) {
        self.strength = Strength::new(
            (actual_total.saturating_mul(u64::from(self.maximum_strength.value()))
                / authorised_total.max(1))
            .min(u64::from(self.maximum_strength.value())) as u16,
        );
        self.staffing_combat_basis_points = Some(combat_basis_points);
        self.staffing_recovery_basis_points = Some(recovery_basis_points);
    }

    pub(crate) fn apply_combat_losses(&mut self, organisation: u16, strength: u16) {
        self.organisation.saturating_loss(organisation);
        self.strength.saturating_loss(strength);
        if (self.organisation.value() == 0 || self.strength.value() == 0)
            && self.disposition == UnitDisposition::Active
        {
            self.disposition = UnitDisposition::Routed;
        }
    }

    pub(crate) fn recover_organisation(&mut self, amount: u16, threshold: u16) -> bool {
        let before = (self.organisation, self.disposition);
        self.organisation
            .saturating_recovery(amount, self.maximum_organisation);
        if self.disposition == UnitDisposition::Routed
            && self.organisation.value() >= threshold
            && self.strength.value() > 0
        {
            self.disposition = UnitDisposition::Active;
        }
        before != (self.organisation, self.disposition)
    }

    pub(crate) fn mark_disbanded(&mut self) {
        self.disposition = UnitDisposition::Disbanded;
    }

    pub(crate) fn mark_defeated(&mut self) {
        self.disposition = UnitDisposition::Defeated;
    }

    #[cfg(test)]
    pub(crate) fn set_combat_state_for_test(
        &mut self,
        organisation: Organisation,
        strength: Strength,
        disposition: UnitDisposition,
    ) {
        self.organisation = organisation;
        self.strength = strength;
        self.disposition = disposition;
    }
}

#[cfg(test)]
mod tests {
    use super::{FactionId, Unit, UnitId};
    use crate::{MovementProfile, Organisation, Strength, UnitDisposition, UnitRole};
    use ech_core::MicroHexCoord;

    #[test]
    fn battalion_profiles_reject_cross_role_and_noncanonical_save_data() {
        let mut unit = Unit::new_battalion(
            UnitId::new(42),
            FactionId::SideB,
            "AC",
            MicroHexCoord::new(-2, 0),
            crate::BattalionType::ArmouredCarRecon,
        );
        assert!(unit.valid_profiles());
        unit.role = UnitRole::Headquarters;
        assert!(!unit.valid_profiles());
        unit.role = UnitRole::Battalion;
        unit.movement_profile = MovementProfile::Specialised(crate::BattalionType::LightArmour);
        assert!(!unit.valid_profiles());
        unit.movement_profile =
            MovementProfile::Specialised(crate::BattalionType::ArmouredCarRecon);
        unit.maximum_organisation = Organisation::new(100);
        assert!(!unit.valid_profiles());
        unit.combat_profile = crate::CombatProfileId::Specialised(crate::BattalionType::Infantry);
        unit.movement_profile = MovementProfile::Specialised(crate::BattalionType::Infantry);
        assert!(!unit.valid_profiles());
    }

    #[test]
    fn unit_id_ordering_and_equality_are_deterministic() {
        let first = UnitId::new(7);
        let same = UnitId::new(7);
        let later = UnitId::new(12);

        assert_eq!(first, same);
        assert_ne!(first, later);
        assert!(first < later);
        assert_eq!([later, first, same].into_iter().min(), Some(first));
    }

    #[test]
    fn opposite_faction_is_a_perfect_involution() {
        assert_eq!(FactionId::SideA.opposite(), FactionId::SideB);
        assert_eq!(FactionId::SideB.opposite(), FactionId::SideA);
        assert_eq!(FactionId::SideA.opposite().opposite(), FactionId::SideA);
    }

    #[test]
    fn combat_losses_saturate_without_underflow() {
        let mut unit = Unit::new(
            UnitId::new(1),
            FactionId::SideA,
            "U1",
            MicroHexCoord::new(0, 0),
            MovementProfile::ProvisionalGround,
        );
        unit.apply_combat_losses(u16::MAX, u16::MAX);
        assert_eq!(unit.organisation().value(), 0);
        assert_eq!(unit.strength().value(), 0);
        assert_eq!(unit.disposition(), UnitDisposition::Routed);
    }

    #[test]
    fn organised_combat_predicate_requires_active_positive_combat_state() {
        let mut unit = Unit::new(
            UnitId::new(1),
            FactionId::SideA,
            "Infantry",
            MicroHexCoord::new(0, 0),
            MovementProfile::ProvisionalGround,
        );
        assert!(unit.is_organised_combat_unit());
        assert!(unit.can_capture_territory());

        unit.set_combat_state_for_test(
            Organisation::new(30),
            Strength::new(80),
            UnitDisposition::Routed,
        );
        assert!(!unit.is_organised_combat_unit());
        assert!(!unit.can_capture_territory());

        unit.set_combat_state_for_test(
            Organisation::new(30),
            Strength::new(80),
            UnitDisposition::Defeated,
        );
        assert!(!unit.is_organised_combat_unit());

        unit.set_combat_state_for_test(
            Organisation::new(0),
            Strength::new(80),
            UnitDisposition::Active,
        );
        assert!(!unit.is_organised_combat_unit());

        unit.set_combat_state_for_test(
            Organisation::new(30),
            Strength::new(0),
            UnitDisposition::Active,
        );
        assert!(!unit.is_organised_combat_unit());
    }

    #[test]
    fn headquarters_never_has_capture_capability() {
        let headquarters = Unit::new_with_role(
            UnitId::new(2),
            FactionId::SideA,
            "HQ",
            MicroHexCoord::new(0, 0),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        );
        assert!(headquarters.may_manoeuvre());
        assert!(!headquarters.may_initiate_combat());
        assert!(!headquarters.is_organised_combat_unit());
        assert!(!headquarters.can_capture_territory());
    }

    #[test]
    fn routed_unit_qualifies_only_after_reactivation_changes_disposition() {
        let mut unit = Unit::new(
            UnitId::new(3),
            FactionId::SideA,
            "Recovering infantry",
            MicroHexCoord::new(0, 0),
            MovementProfile::ProvisionalGround,
        );
        unit.set_combat_state_for_test(
            Organisation::new(20),
            Strength::new(70),
            UnitDisposition::Routed,
        );

        assert!(!unit.is_organised_combat_unit());
        assert!(unit.recover_organisation(4, 25));
        assert_eq!(unit.disposition(), UnitDisposition::Routed);
        assert!(!unit.is_organised_combat_unit());

        assert!(unit.recover_organisation(1, 25));
        assert_eq!(unit.disposition(), UnitDisposition::Active);
        assert!(unit.is_organised_combat_unit());
        assert!(unit.can_capture_territory());
    }
}
