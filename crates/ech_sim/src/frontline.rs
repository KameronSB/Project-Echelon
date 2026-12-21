use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{
    FactionId, FormationId, GameState, HexDirection, MovementPlanSource, OrderStatus, SimTick,
    TerritorialControl, UnitDisposition, UnitId,
};

pub mod boundary_anchor;
pub(crate) mod component_validation;
pub mod contact_audit;
pub(crate) mod continuation;
pub mod topology;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct FrontLineOrderId(u64);

impl FrontLineOrderId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for FrontLineOrderId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct FrontLineEdge {
    friendly: MicroHexCoord,
    opposing: MicroHexCoord,
    direction: HexDirection,
}

impl FrontLineEdge {
    #[must_use]
    pub const fn new(
        friendly: MicroHexCoord,
        opposing: MicroHexCoord,
        direction: HexDirection,
    ) -> Self {
        Self {
            friendly,
            opposing,
            direction,
        }
    }
    #[must_use]
    pub const fn friendly(self) -> MicroHexCoord {
        self.friendly
    }
    #[must_use]
    pub const fn opposing(self) -> MicroHexCoord {
        self.opposing
    }
    #[must_use]
    pub const fn direction(self) -> HexDirection {
        self.direction
    }

    /// Returns the canonical physical identity of this directed boundary edge.
    ///
    /// The identity is independent of the owning side. `None` means the stored
    /// coordinates and direction do not describe one adjacent physical edge.
    #[must_use]
    pub fn physical_edge(self) -> Option<PhysicalBoundaryEdge> {
        (direction_between(self.friendly, self.opposing) == Some(self.direction))
            .then(|| physical_edge_for(self.friendly, self.direction))
    }
}

/// One exact vertex on the integer hex-corner lattice.
///
/// For an axial micro-hex centre `(q, r)`, the centre is `(u, v) =
/// (3q, q + 2r)`. Hex corners are integer offsets from that centre. These are
/// authoritative map-space values, not rendered positions.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct BoundaryEndpoint {
    u: i64,
    v: i64,
}

impl BoundaryEndpoint {
    const ORIGIN: Self = Self { u: 0, v: 0 };

    #[must_use]
    pub const fn new(u: i64, v: i64) -> Self {
        Self { u, v }
    }

    #[must_use]
    pub const fn u(self) -> i64 {
        self.u
    }

    #[must_use]
    pub const fn v(self) -> i64 {
        self.v
    }

    fn distance_squared(self, other: Self) -> BoundaryDisplacement {
        let du = (i128::from(self.u) - i128::from(other.u)).unsigned_abs();
        let dv = (i128::from(self.v) - i128::from(other.v)).unsigned_abs();
        BoundaryDisplacement::new(
            du.saturating_mul(du)
                .saturating_add(3_u128.saturating_mul(dv.saturating_mul(dv))),
        )
    }
}

/// Canonical identity for one physical shared edge on the micro-hex lattice.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct PhysicalBoundaryEdge {
    endpoints: [BoundaryEndpoint; 2],
}

impl PhysicalBoundaryEdge {
    fn new(first: BoundaryEndpoint, second: BoundaryEndpoint) -> Self {
        let mut endpoints = [first, second];
        endpoints.sort_unstable();
        Self { endpoints }
    }

    #[must_use]
    pub const fn endpoints(self) -> [BoundaryEndpoint; 2] {
        self.endpoints
    }

    fn other_endpoint(self, endpoint: BoundaryEndpoint) -> Option<BoundaryEndpoint> {
        if self.endpoints[0] == endpoint {
            Some(self.endpoints[1])
        } else if self.endpoints[1] == endpoint {
            Some(self.endpoints[0])
        } else {
            None
        }
    }

    fn shared_endpoint(self, other: Self) -> Option<BoundaryEndpoint> {
        self.endpoints
            .into_iter()
            .find(|endpoint| other.endpoints.contains(endpoint))
    }

    fn midpoint_distance_squared(self, other: Self) -> BoundaryDeviation {
        // Endpoint sums are doubled midpoint coordinates, retaining half-corner
        // values without floating point. The weighted lattice metric therefore
        // has four times the endpoint-distance scale.
        let self_u = i128::from(self.endpoints[0].u) + i128::from(self.endpoints[1].u);
        let self_v = i128::from(self.endpoints[0].v) + i128::from(self.endpoints[1].v);
        let other_u = i128::from(other.endpoints[0].u) + i128::from(other.endpoints[1].u);
        let other_v = i128::from(other.endpoints[0].v) + i128::from(other.endpoints[1].v);
        let du = (self_u - other_u).unsigned_abs();
        let dv = (self_v - other_v).unsigned_abs();
        BoundaryDeviation::new(
            du.saturating_mul(du)
                .saturating_add(3_u128.saturating_mul(dv.saturating_mul(dv))),
        )
    }
}

/// Squared integer displacement between two canonical boundary endpoints.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct BoundaryDisplacement(u128);

impl BoundaryDisplacement {
    #[must_use]
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u128 {
        self.0
    }

    fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

/// Integer deviation between doubled physical-edge midpoints.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct BoundaryDeviation(u128);

impl BoundaryDeviation {
    #[must_use]
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u128 {
        self.0
    }

    fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

/// Stable selector for the code-owned frontline projection policy.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct FrontLineProjectionPolicyVersion(u16);

impl FrontLineProjectionPolicyVersion {
    pub const CURRENT: Self = Self(2);

    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

/// Maximum local displacement, in micro hexes, that the prototype elastic
/// projection may follow from its last resolved geometry in one update.
pub const PROTOTYPE_FRONT_LINE_LOCAL_DISPLACEMENT_MICRO_HEXES: u16 = 4;

/// Maximum along-front displacement, in micro hexes, of either effective
/// endpoint from its corresponding authored endpoint. Perpendicular advance
/// and retreat remain unconstrained by this sector-association leash.
pub const PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT_MICRO_HEXES: u16 = 8;

const PROTOTYPE_FRONT_LINE_LOCAL_ENDPOINT_DISPLACEMENT: BoundaryDisplacement =
    BoundaryDisplacement::new(
        12 * (PROTOTYPE_FRONT_LINE_LOCAL_DISPLACEMENT_MICRO_HEXES as u128)
            * (PROTOTYPE_FRONT_LINE_LOCAL_DISPLACEMENT_MICRO_HEXES as u128),
    );
const PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT: BoundaryDisplacement =
    BoundaryDisplacement::new(
        12 * (PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT_MICRO_HEXES as u128)
            * (PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT_MICRO_HEXES as u128),
    );
const PROTOTYPE_FRONT_LINE_LOCAL_DEVIATION: BoundaryDeviation = BoundaryDeviation::new(
    48 * (PROTOTYPE_FRONT_LINE_LOCAL_DISPLACEMENT_MICRO_HEXES as u128)
        * (PROTOTYPE_FRONT_LINE_LOCAL_DISPLACEMENT_MICRO_HEXES as u128),
);

/// Stable final tie breaker after all integer projection costs compare equal.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineProjectionTieBreak {
    LexicographicEdgeSequence,
}

/// Code-owned safety limits for deterministic frontline reprojection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontLineProjectionPolicy {
    version: FrontLineProjectionPolicyVersion,
    maximum_start_anchor_displacement: BoundaryDisplacement,
    maximum_end_anchor_displacement: BoundaryDisplacement,
    maximum_reference_deviation: BoundaryDeviation,
    maximum_local_endpoint_displacement: BoundaryDisplacement,
    maximum_local_deviation: BoundaryDeviation,
    maximum_authored_tangential_displacement: BoundaryDisplacement,
    maximum_effective_length_multiplier: u16,
    tie_break: FrontLineProjectionTieBreak,
}

impl FrontLineProjectionPolicy {
    /// Provisional local-reprojection limits. Endpoint displacement is measured
    /// on the exact corner lattice; deviation uses doubled edge midpoints.
    pub const PROVISIONAL: Self = Self {
        version: FrontLineProjectionPolicyVersion::CURRENT,
        maximum_start_anchor_displacement: BoundaryDisplacement::new(64),
        maximum_end_anchor_displacement: BoundaryDisplacement::new(64),
        maximum_reference_deviation: BoundaryDeviation::new(256),
        maximum_local_endpoint_displacement: PROTOTYPE_FRONT_LINE_LOCAL_ENDPOINT_DISPLACEMENT,
        maximum_local_deviation: PROTOTYPE_FRONT_LINE_LOCAL_DEVIATION,
        maximum_authored_tangential_displacement:
            PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT,
        maximum_effective_length_multiplier: 6,
        tie_break: FrontLineProjectionTieBreak::LexicographicEdgeSequence,
    };

    #[must_use]
    pub const fn new(
        version: FrontLineProjectionPolicyVersion,
        maximum_start_anchor_displacement: BoundaryDisplacement,
        maximum_end_anchor_displacement: BoundaryDisplacement,
        maximum_reference_deviation: BoundaryDeviation,
        maximum_effective_length_multiplier: u16,
        tie_break: FrontLineProjectionTieBreak,
    ) -> Self {
        Self {
            version,
            maximum_start_anchor_displacement,
            maximum_end_anchor_displacement,
            maximum_reference_deviation,
            maximum_local_endpoint_displacement: PROTOTYPE_FRONT_LINE_LOCAL_ENDPOINT_DISPLACEMENT,
            maximum_local_deviation: PROTOTYPE_FRONT_LINE_LOCAL_DEVIATION,
            maximum_authored_tangential_displacement:
                PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT,
            maximum_effective_length_multiplier,
            tie_break,
        }
    }

    #[must_use]
    pub const fn version(self) -> FrontLineProjectionPolicyVersion {
        self.version
    }

    #[must_use]
    pub const fn maximum_start_anchor_displacement(self) -> BoundaryDisplacement {
        self.maximum_start_anchor_displacement
    }

    #[must_use]
    pub const fn maximum_end_anchor_displacement(self) -> BoundaryDisplacement {
        self.maximum_end_anchor_displacement
    }

    #[must_use]
    pub const fn maximum_reference_deviation(self) -> BoundaryDeviation {
        self.maximum_reference_deviation
    }

    /// Maximum exact-lattice displacement of either effective endpoint from
    /// the corresponding endpoint of the last resolved chain.
    #[must_use]
    pub const fn maximum_local_endpoint_displacement(self) -> BoundaryDisplacement {
        self.maximum_local_endpoint_displacement
    }

    /// Maximum symmetric doubled-midpoint deviation from the last resolved
    /// chain during one elastic projection update.
    #[must_use]
    pub const fn maximum_local_deviation(self) -> BoundaryDeviation {
        self.maximum_local_deviation
    }

    /// Maximum weighted along-front endpoint displacement from the authored
    /// sector. This does not limit movement perpendicular to the authored
    /// frontage, so coherent advances and retreats may accumulate.
    #[must_use]
    pub const fn maximum_authored_tangential_displacement(self) -> BoundaryDisplacement {
        self.maximum_authored_tangential_displacement
    }

    #[must_use]
    pub const fn maximum_effective_length_multiplier(self) -> u16 {
        self.maximum_effective_length_multiplier
    }

    #[must_use]
    pub const fn tie_break(self) -> FrontLineProjectionTieBreak {
        self.tie_break
    }

    pub const fn validate(self) -> Result<(), FrontLineProjectionPolicyError> {
        if self.maximum_effective_length_multiplier == 0 {
            return Err(FrontLineProjectionPolicyError::ZeroEffectiveLengthMultiplier);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineProjectionPolicyError {
    ZeroEffectiveLengthMultiplier,
}

/// Stable reference intent recorded when a player creates or explicitly edits
/// a frontline. Territorial changes never rewrite this value.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontLineSectorIntent {
    reference_edges: Vec<FrontLineEdge>,
    start_anchor: BoundaryEndpoint,
    end_anchor: BoundaryEndpoint,
    projection_policy_version: FrontLineProjectionPolicyVersion,
}

impl FrontLineSectorIntent {
    fn from_validated_reference_edges(reference_edges: Vec<FrontLineEdge>) -> Self {
        let (start_anchor, end_anchor) =
            exact_chain_anchors(&reference_edges).unwrap_or_else(|_| {
                reference_edges
                    .first()
                    .and_then(|edge| edge.physical_edge())
                    .map(|physical| {
                        let endpoints = physical.endpoints();
                        (endpoints[0], endpoints[1])
                    })
                    .unwrap_or((BoundaryEndpoint::ORIGIN, BoundaryEndpoint::ORIGIN))
            });
        Self {
            reference_edges,
            start_anchor,
            end_anchor,
            projection_policy_version: FrontLineProjectionPolicyVersion::CURRENT,
        }
    }

    #[must_use]
    pub fn reference_edges(&self) -> &[FrontLineEdge] {
        &self.reference_edges
    }

    #[must_use]
    pub const fn start_anchor(&self) -> BoundaryEndpoint {
        self.start_anchor
    }

    #[must_use]
    pub const fn end_anchor(&self) -> BoundaryEndpoint {
        self.end_anchor
    }

    #[must_use]
    pub const fn projection_policy_version(&self) -> FrontLineProjectionPolicyVersion {
        self.projection_policy_version
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontLineOrder {
    id: FrontLineOrderId,
    owning_faction: FactionId,
    commanding_formation: FormationId,
    sector_intent: FrontLineSectorIntent,
    created_at: SimTick,
    active: bool,
    revision: u64,
    /// Stable, explicit Corps-child membership. Geometry edits never mutate
    /// this list or its independent revision.
    #[serde(default)]
    participating_formations: Vec<FormationId>,
    #[serde(default)]
    participation_revision: u64,
    technical_label: Option<String>,
    #[serde(default)]
    deployment: FrontLineDeployment,
}

impl FrontLineOrder {
    pub(crate) fn new(
        id: FrontLineOrderId,
        owning_faction: FactionId,
        commanding_formation: FormationId,
        edges: Vec<FrontLineEdge>,
        created_at: SimTick,
    ) -> Self {
        Self {
            id,
            owning_faction,
            commanding_formation,
            sector_intent: FrontLineSectorIntent::from_validated_reference_edges(edges),
            created_at,
            active: true,
            revision: 1,
            participating_formations: Vec::new(),
            participation_revision: 1,
            technical_label: None,
            deployment: FrontLineDeployment::default(),
        }
    }
    #[must_use]
    pub const fn id(&self) -> FrontLineOrderId {
        self.id
    }
    #[must_use]
    pub const fn owning_faction(&self) -> FactionId {
        self.owning_faction
    }
    #[must_use]
    pub const fn commanding_formation(&self) -> FormationId {
        self.commanding_formation
    }
    #[must_use]
    pub fn edges(&self) -> &[FrontLineEdge] {
        self.reference_edges()
    }
    /// Returns the immutable reference geometry last supplied by an explicit
    /// create or edit command.
    #[must_use]
    pub fn reference_edges(&self) -> &[FrontLineEdge] {
        self.sector_intent.reference_edges()
    }
    /// Returns the stable player-authored sector intent. `edges()` remains a
    /// compatibility alias for its reference edge chain.
    #[must_use]
    pub const fn sector_intent(&self) -> &FrontLineSectorIntent {
        &self.sector_intent
    }
    #[must_use]
    pub const fn created_at(&self) -> SimTick {
        self.created_at
    }
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
    /// Direct operational subordinates explicitly assigned to this Corps line.
    #[must_use]
    pub fn participating_formations(&self) -> &[FormationId] {
        &self.participating_formations
    }
    /// Revision of participation only; independent from reference geometry.
    #[must_use]
    pub const fn participation_revision(&self) -> u64 {
        self.participation_revision
    }
    #[must_use]
    pub fn technical_label(&self) -> Option<&str> {
        self.technical_label.as_deref()
    }
    #[must_use]
    pub const fn deployment(&self) -> &FrontLineDeployment {
        &self.deployment
    }
    /// Select the deployment rules before publishing a newly authored order.
    /// Existing lines retain their persisted version through reconciliation.
    pub(crate) fn set_deployment_policy_version(
        &mut self,
        policy: FrontLineDeploymentPolicyVersion,
    ) {
        self.deployment.policy_version = policy;
    }
    pub(crate) fn replace_edges(&mut self, edges: Vec<FrontLineEdge>) -> bool {
        let sector_intent = FrontLineSectorIntent::from_validated_reference_edges(edges);
        if self.sector_intent == sector_intent {
            return false;
        }
        self.sector_intent = sector_intent;
        self.revision = self.revision.saturating_add(1);
        true
    }

    pub(crate) fn replace_participation(
        &mut self,
        mut participating_formations: Vec<FormationId>,
    ) -> bool {
        participating_formations.sort_unstable();
        participating_formations.dedup();
        if self.participating_formations == participating_formations {
            return false;
        }
        self.participating_formations = participating_formations;
        self.participation_revision = self.participation_revision.saturating_add(1);
        true
    }

    pub(crate) fn set_initial_participation(
        &mut self,
        mut participating_formations: Vec<FormationId>,
    ) {
        participating_formations.sort_unstable();
        participating_formations.dedup();
        self.participating_formations = participating_formations;
    }

    pub(crate) fn replace_deployment(
        &mut self,
        unit_ids: Vec<UnitId>,
        assignments: Vec<FrontLineUnitAssignment>,
        route_waiting_unit_ids: Vec<UnitId>,
        stamps: FrontLineDeploymentStamps,
        unresolved_reason: Option<EffectiveFrontLineUnresolvedReason>,
    ) -> bool {
        self.deployment.replace(
            unit_ids,
            assignments,
            route_waiting_unit_ids,
            stamps,
            unresolved_reason,
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FrontLineDeploymentStamps {
    pub(crate) order: u64,
    pub(crate) control: u64,
    pub(crate) operational: u64,
}

/// One stable unit-to-front-position assignment owned by a frontline order.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct FrontLineUnitAssignment {
    unit_id: UnitId,
    target: MicroHexCoord,
    stack_slot: u16,
}

impl FrontLineUnitAssignment {
    #[must_use]
    pub const fn new(unit_id: UnitId, target: MicroHexCoord, stack_slot: u16) -> Self {
        Self {
            unit_id,
            target,
            stack_slot,
        }
    }
    #[must_use]
    pub const fn unit_id(self) -> UnitId {
        self.unit_id
    }
    #[must_use]
    pub const fn target(self) -> MicroHexCoord {
        self.target
    }
    #[must_use]
    pub const fn stack_slot(self) -> u16 {
        self.stack_slot
    }
}

/// Stable selector for the code-owned frontline deployment policy.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(transparent)]
pub struct FrontLineDeploymentPolicyVersion(u16);

impl FrontLineDeploymentPolicyVersion {
    pub const CURRENT: Self = Self(2);
    /// Ordinary Free Play sources explicitly admitted with sector-aware rear staging.
    pub const SECTOR_REAR_STAGING: Self = Self(3);
    #[must_use]
    pub const fn is_supported(self) -> bool {
        self.0 == Self::CURRENT.0 || self.0 == Self::SECTOR_REAR_STAGING.0
    }

    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

impl Default for FrontLineDeploymentPolicyVersion {
    fn default() -> Self {
        Self::CURRENT
    }
}

/// Authoritative deployment truth derived for one stored frontline sector.
///
/// Assignment targets are friendly-side micro-hex coordinates. Rendered
/// vertices and effective edge meshes never enter this state.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct FrontLineDeployment {
    #[serde(default)]
    policy_version: FrontLineDeploymentPolicyVersion,
    /// Every eligible unit owned by this order, including units for which no
    /// capacity-safe destination slot currently exists.
    #[serde(default)]
    unit_ids: Vec<UnitId>,
    assignments: Vec<FrontLineUnitAssignment>,
    /// Associated units with capacity-safe candidates but no currently
    /// traversable friendly route.
    #[serde(default)]
    route_waiting_unit_ids: Vec<UnitId>,
    order_revision: u64,
    control_revision: u64,
    operational_revision: u64,
    revision: u64,
    unresolved_reason: Option<EffectiveFrontLineUnresolvedReason>,
}

impl FrontLineDeployment {
    #[must_use]
    pub const fn policy_version(&self) -> FrontLineDeploymentPolicyVersion {
        self.policy_version
    }
    #[must_use]
    pub fn assignments(&self) -> &[FrontLineUnitAssignment] {
        &self.assignments
    }
    /// Returns all stable unit IDs associated with this order. This is the
    /// authoritative conflict-ownership set; `assignments` is its targeted
    /// subset and may be smaller when the front is over capacity.
    #[must_use]
    pub fn unit_ids(&self) -> &[UnitId] {
        &self.unit_ids
    }
    #[must_use]
    pub fn route_waiting_unit_ids(&self) -> &[UnitId] {
        &self.route_waiting_unit_ids
    }
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
    #[must_use]
    pub const fn order_revision(&self) -> u64 {
        self.order_revision
    }
    #[must_use]
    pub const fn control_revision(&self) -> u64 {
        self.control_revision
    }
    #[must_use]
    pub const fn operational_revision(&self) -> u64 {
        self.operational_revision
    }
    #[must_use]
    pub const fn unresolved_reason(&self) -> Option<EffectiveFrontLineUnresolvedReason> {
        self.unresolved_reason
    }
    #[must_use]
    pub const fn is_unresolved(&self) -> bool {
        self.unresolved_reason.is_some()
    }

    fn replace(
        &mut self,
        mut unit_ids: Vec<UnitId>,
        mut assignments: Vec<FrontLineUnitAssignment>,
        mut route_waiting_unit_ids: Vec<UnitId>,
        stamps: FrontLineDeploymentStamps,
        unresolved_reason: Option<EffectiveFrontLineUnresolvedReason>,
    ) -> bool {
        unit_ids.sort_unstable();
        unit_ids.dedup();
        assignments.sort_unstable_by_key(|assignment| assignment.unit_id);
        assignments.dedup_by_key(|assignment| assignment.unit_id);
        assignments.retain(|assignment| unit_ids.binary_search(&assignment.unit_id).is_ok());
        route_waiting_unit_ids.sort_unstable();
        route_waiting_unit_ids.dedup();
        route_waiting_unit_ids.retain(|unit_id| {
            unit_ids.binary_search(unit_id).is_ok()
                && assignments
                    .binary_search_by_key(unit_id, |assignment| assignment.unit_id)
                    .is_err()
        });
        let material_changed = self.unit_ids != unit_ids
            || self.assignments != assignments
            || self.route_waiting_unit_ids != route_waiting_unit_ids
            || self.unresolved_reason != unresolved_reason;
        let stamps_changed = self.order_revision != stamps.order
            || self.control_revision != stamps.control
            || self.operational_revision != stamps.operational;
        if material_changed || stamps_changed {
            self.unit_ids = unit_ids;
            self.assignments = assignments;
            self.route_waiting_unit_ids = route_waiting_unit_ids;
            self.order_revision = stamps.order;
            self.control_revision = stamps.control;
            self.operational_revision = stamps.operational;
            self.unresolved_reason = unresolved_reason;
        }
        if material_changed {
            self.revision = self.revision.saturating_add(1);
        }
        material_changed
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineRejection {
    UnknownFormation,
    WrongFaction,
    InactiveFormation,
    FormationNotIndependentlyCommandable,
    MissingCommandNode,
    FormationAlreadyHasOrder,
    ParticipationRequiresCorps,
    FormationNotDirectOperationalSubordinate,
    UnsupportedParticipantKind,
    ParticipantHasNoManoeuvreUnits,
    UnknownOrder,
    EmptyGeometry,
    AbsentCoordinate,
    NonAdjacentCoordinates,
    DirectionMismatch,
    FriendlySideNotControlled,
    OpposingSideControlledByOwner,
    DuplicateEdge,
    DisconnectedChain,
    ClosedLoop,
    ConflictingResponsibility,
    /// A delegated Corps receives its exact scope from the Army master.
    EditArmyMaster,
    /// At least one distinct, indivisible contact group is needed per Corps.
    InsufficientDelegatedScope,
    /// The change would lose component authority or worsen a critical gap.
    UnsafeFrontageChange,
    /// A fallback or independent objective owns an affected sector.
    ActiveFrontlineDuty,
    /// Resolve the higher or protected march before giving this frontage.
    ConflictingRelocation,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineCommandResult {
    Created {
        order_id: FrontLineOrderId,
        revision: u64,
    },
    Replaced {
        order_id: FrontLineOrderId,
        revision: u64,
    },
    Deleted {
        order_id: FrontLineOrderId,
    },
    ParticipationSet {
        order_id: FrontLineOrderId,
        formation: FormationId,
        participating: bool,
        participation_revision: u64,
    },
    Rejected(FrontLineRejection),
}

/// Exact current boundary for one owning faction, in canonical edge order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerritorialBoundary {
    owning_faction: FactionId,
    edges: Vec<FrontLineEdge>,
}

impl TerritorialBoundary {
    #[must_use]
    pub const fn owning_faction(&self) -> FactionId {
        self.owning_faction
    }

    #[must_use]
    pub fn edges(&self) -> &[FrontLineEdge] {
        &self.edges
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }
}

/// Typed reason why a stored sector cannot safely resolve onto current control.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum EffectiveFrontLineUnresolvedReason {
    InvalidPrimaryComponent(component_validation::FrontComponentFailureReason),
    ComponentIdentityExhausted,
    UnsupportedTopologyPolicy(u16),
    OrderNotFound,
    OwningFormationInvalid(FrontLineRejection),
    UnsupportedProjectionPolicy(FrontLineProjectionPolicyVersion),
    UnsupportedDeploymentPolicy(FrontLineDeploymentPolicyVersion),
    InvalidProjectionPolicy(FrontLineProjectionPolicyError),
    InvalidReferenceTopology,
    InvalidEffectiveSeedTopology,
    NonManifoldCurrentBoundary,
    NoCurrentBoundaryNearStartAnchor,
    NoCurrentBoundaryNearEndAnchor,
    StartAnchorDisplacementExceeded {
        nearest: BoundaryDisplacement,
        maximum: BoundaryDisplacement,
    },
    EndAnchorDisplacementExceeded {
        nearest: BoundaryDisplacement,
        maximum: BoundaryDisplacement,
    },
    NoCurrentBoundaryNearSeedStart,
    NoCurrentBoundaryNearSeedEnd,
    SeedStartDisplacementExceeded {
        nearest: BoundaryDisplacement,
        maximum: BoundaryDisplacement,
    },
    SeedEndDisplacementExceeded {
        nearest: BoundaryDisplacement,
        maximum: BoundaryDisplacement,
    },
    NoConnectedBoundaryPath,
    DeviationExceeded {
        minimum: BoundaryDeviation,
        maximum: BoundaryDeviation,
    },
    SeedContinuityExceeded {
        minimum: BoundaryDeviation,
        maximum: BoundaryDeviation,
    },
    AuthoredSectorDriftExceeded,
    ImplausibleEffectiveLength {
        shortest: usize,
        maximum: usize,
    },
}

/// Pure deterministic result derived from one order and current control.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum EffectiveFrontLineResult {
    Resolved {
        order_id: FrontLineOrderId,
        edges: Vec<FrontLineEdge>,
    },
    Unresolved {
        order_id: FrontLineOrderId,
        reason: EffectiveFrontLineUnresolvedReason,
    },
}

impl EffectiveFrontLineResult {
    #[must_use]
    pub const fn order_id(&self) -> FrontLineOrderId {
        match self {
            Self::Resolved { order_id, .. } | Self::Unresolved { order_id, .. } => *order_id,
        }
    }

    #[must_use]
    pub fn edges(&self) -> Option<&[FrontLineEdge]> {
        match self {
            Self::Resolved { edges, .. } => Some(edges),
            Self::Unresolved { .. } => None,
        }
    }

    #[must_use]
    pub const fn unresolved_reason(&self) -> Option<EffectiveFrontLineUnresolvedReason> {
        match self {
            Self::Resolved { .. } => None,
            Self::Unresolved { reason, .. } => Some(*reason),
        }
    }
}

/// Stable selector for the code-owned direct-subordinate frontage-partition
/// policy.
///
/// Sector partitions are rebuildable derived data. The version is retained in
/// their cache key rather than serialized into [`FrontLineOrder`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct FrontLineSectorPartitionPolicyVersion(u16);

impl FrontLineSectorPartitionPolicyVersion {
    /// Current code-owned partition semantics.
    pub const CURRENT: Self = Self(1);

    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

impl Default for FrontLineSectorPartitionPolicyVersion {
    fn default() -> Self {
        Self::CURRENT
    }
}

/// Stable final tie breaker for equal proportional-allocation remainders.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontLineSectorPartitionTieBreak {
    OperationalOrderThenFormationId,
}

/// Code-owned policy for deterministic direct-subordinate frontage sectors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontLineSectorPartitionPolicy {
    version: FrontLineSectorPartitionPolicyVersion,
    tie_break: FrontLineSectorPartitionTieBreak,
}

impl FrontLineSectorPartitionPolicy {
    pub const PROVISIONAL: Self = Self {
        version: FrontLineSectorPartitionPolicyVersion::CURRENT,
        tie_break: FrontLineSectorPartitionTieBreak::OperationalOrderThenFormationId,
    };

    #[must_use]
    pub const fn new(
        version: FrontLineSectorPartitionPolicyVersion,
        tie_break: FrontLineSectorPartitionTieBreak,
    ) -> Self {
        Self { version, tie_break }
    }

    #[must_use]
    pub const fn version(self) -> FrontLineSectorPartitionPolicyVersion {
        self.version
    }

    #[must_use]
    pub const fn tie_break(self) -> FrontLineSectorPartitionTieBreak {
        self.tie_break
    }
}

/// One direct operational subordinate's represented manoeuvre strength.
///
/// `operational_order` is supplied by the effective operational-child query.
/// Equal order values are permitted and resolve through stable [`FormationId`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontLineSubordinateStrength {
    direct_subordinate: FormationId,
    operational_order: usize,
    manoeuvre_battalion_count: usize,
}

impl FrontLineSubordinateStrength {
    #[must_use]
    pub const fn new(
        direct_subordinate: FormationId,
        operational_order: usize,
        manoeuvre_battalion_count: usize,
    ) -> Self {
        Self {
            direct_subordinate,
            operational_order,
            manoeuvre_battalion_count,
        }
    }

    #[must_use]
    pub const fn direct_subordinate(self) -> FormationId {
        self.direct_subordinate
    }

    #[must_use]
    pub const fn operational_order(self) -> usize {
        self.operational_order
    }

    #[must_use]
    pub const fn manoeuvre_battalion_count(self) -> usize {
        self.manoeuvre_battalion_count
    }
}

/// One contiguous derived slice of a parent frontline's canonical frontage.
///
/// A zero-length slice is retained explicitly: that subordinate is reserve for
/// the current partition and owns no frontage position.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontLineSubordinateSector {
    direct_subordinate: FormationId,
    operational_order: usize,
    manoeuvre_battalion_count: usize,
    frontage_start: usize,
    frontage_len: usize,
}

impl FrontLineSubordinateSector {
    #[must_use]
    pub const fn direct_subordinate(self) -> FormationId {
        self.direct_subordinate
    }

    #[must_use]
    pub const fn operational_order(self) -> usize {
        self.operational_order
    }

    #[must_use]
    pub const fn manoeuvre_battalion_count(self) -> usize {
        self.manoeuvre_battalion_count
    }

    #[must_use]
    pub const fn frontage_start(self) -> usize {
        self.frontage_start
    }

    #[must_use]
    pub const fn frontage_len(self) -> usize {
        self.frontage_len
    }

    #[must_use]
    pub const fn frontage_end(self) -> usize {
        self.frontage_start.saturating_add(self.frontage_len)
    }

    #[must_use]
    pub const fn is_reserve(self) -> bool {
        self.frontage_len == 0
    }
}

/// Rebuildable direct-subordinate partition of an ordered parent frontage.
///
/// The stored positions retain their supplied authoritative map-space order.
/// Sector ranges are adjacent, non-overlapping slices of this vector.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrontLineSectorPartition {
    policy_version: FrontLineSectorPartitionPolicyVersion,
    frontage_positions: Vec<MicroHexCoord>,
    sectors: Vec<FrontLineSubordinateSector>,
}

impl FrontLineSectorPartition {
    #[must_use]
    pub const fn policy_version(&self) -> FrontLineSectorPartitionPolicyVersion {
        self.policy_version
    }

    #[must_use]
    pub fn frontage_positions(&self) -> &[MicroHexCoord] {
        &self.frontage_positions
    }

    #[must_use]
    pub fn sectors(&self) -> &[FrontLineSubordinateSector] {
        &self.sectors
    }

    /// Resolves one sector's range against this partition without panicking.
    #[must_use]
    pub fn positions_for_sector(
        &self,
        sector: FrontLineSubordinateSector,
    ) -> Option<&[MicroHexCoord]> {
        self.frontage_positions
            .get(sector.frontage_start()..sector.frontage_end())
    }
}

/// Deterministic failure to derive a direct-subordinate frontage partition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontLineSectorPartitionError {
    UnsupportedPolicyVersion(FrontLineSectorPartitionPolicyVersion),
    DuplicateFrontagePosition(MicroHexCoord),
    DuplicateSubordinateFormation(FormationId),
    ZeroTotalManoeuvreStrength,
    WeightTotalOverflow,
    WeightedFrontageOverflow(FormationId),
    AllocationOverflow,
    CoverageInvariant,
}

#[derive(Clone, Copy, Debug)]
struct FrontLineSectorAllocation {
    strength: FrontLineSubordinateStrength,
    frontage_len: usize,
    remainder: u128,
}

/// Partitions an ordered, distinct frontage among ordered direct operational
/// subordinates using integer largest remainder.
///
/// Successful non-empty partitions cover the supplied frontage exactly. Base
/// shares use `frontage * weight / total_weight`; remaining positions go to the
/// greatest remainders, then lower supplied operational order, then lower
/// stable [`FormationId`]. Sector output itself is ordered by that same
/// operational-order/ID tuple, making every sector a contiguous range.
///
/// A non-empty frontage with zero total represented manoeuvre strength is
/// rejected. An empty frontage succeeds and retains every subordinate as an
/// explicit zero-length reserve sector.
pub fn partition_front_line_frontage(
    frontage_positions: &[MicroHexCoord],
    subordinate_strengths: &[FrontLineSubordinateStrength],
    policy: FrontLineSectorPartitionPolicy,
) -> Result<FrontLineSectorPartition, FrontLineSectorPartitionError> {
    if policy.version() != FrontLineSectorPartitionPolicyVersion::CURRENT {
        return Err(FrontLineSectorPartitionError::UnsupportedPolicyVersion(
            policy.version(),
        ));
    }

    let mut seen_positions = BTreeSet::new();
    for position in frontage_positions {
        if !seen_positions.insert(*position) {
            return Err(FrontLineSectorPartitionError::DuplicateFrontagePosition(
                *position,
            ));
        }
    }

    let mut ordered = subordinate_strengths.to_vec();
    let mut seen_formations = BTreeSet::new();
    for strength in &ordered {
        if !seen_formations.insert(strength.direct_subordinate()) {
            return Err(
                FrontLineSectorPartitionError::DuplicateSubordinateFormation(
                    strength.direct_subordinate(),
                ),
            );
        }
    }
    ordered.sort_unstable_by_key(|strength| {
        (strength.operational_order(), strength.direct_subordinate())
    });

    let total_weight = ordered.iter().try_fold(0_u128, |total, strength| {
        total
            .checked_add(strength.manoeuvre_battalion_count() as u128)
            .ok_or(FrontLineSectorPartitionError::WeightTotalOverflow)
    })?;
    if frontage_positions.is_empty() {
        let sectors = ordered
            .into_iter()
            .map(|strength| FrontLineSubordinateSector {
                direct_subordinate: strength.direct_subordinate(),
                operational_order: strength.operational_order(),
                manoeuvre_battalion_count: strength.manoeuvre_battalion_count(),
                frontage_start: 0,
                frontage_len: 0,
            })
            .collect();
        return Ok(FrontLineSectorPartition {
            policy_version: policy.version(),
            frontage_positions: Vec::new(),
            sectors,
        });
    }
    if total_weight == 0 {
        return Err(FrontLineSectorPartitionError::ZeroTotalManoeuvreStrength);
    }

    let frontage_count = frontage_positions.len() as u128;
    let mut allocated = 0usize;
    let mut allocations = ordered
        .into_iter()
        .map(|strength| {
            let weighted_frontage = frontage_count
                .checked_mul(strength.manoeuvre_battalion_count() as u128)
                .ok_or(FrontLineSectorPartitionError::WeightedFrontageOverflow(
                    strength.direct_subordinate(),
                ))?;
            let quotient = weighted_frontage
                .checked_div(total_weight)
                .ok_or(FrontLineSectorPartitionError::ZeroTotalManoeuvreStrength)?;
            let remainder = weighted_frontage
                .checked_rem(total_weight)
                .ok_or(FrontLineSectorPartitionError::ZeroTotalManoeuvreStrength)?;
            let frontage_len = usize::try_from(quotient)
                .map_err(|_| FrontLineSectorPartitionError::AllocationOverflow)?;
            allocated = allocated
                .checked_add(frontage_len)
                .ok_or(FrontLineSectorPartitionError::AllocationOverflow)?;
            Ok(FrontLineSectorAllocation {
                strength,
                frontage_len,
                remainder,
            })
        })
        .collect::<Result<Vec<_>, FrontLineSectorPartitionError>>()?;

    let remaining = frontage_positions
        .len()
        .checked_sub(allocated)
        .ok_or(FrontLineSectorPartitionError::CoverageInvariant)?;
    let mut remainder_order = (0..allocations.len())
        .filter(|index| allocations[*index].strength.manoeuvre_battalion_count() > 0)
        .collect::<Vec<_>>();
    remainder_order.sort_unstable_by(|first, second| {
        let first = &allocations[*first];
        let second = &allocations[*second];
        second
            .remainder
            .cmp(&first.remainder)
            .then_with(|| match policy.tie_break() {
                FrontLineSectorPartitionTieBreak::OperationalOrderThenFormationId => first
                    .strength
                    .operational_order()
                    .cmp(&second.strength.operational_order())
                    .then_with(|| {
                        first
                            .strength
                            .direct_subordinate()
                            .cmp(&second.strength.direct_subordinate())
                    }),
            })
    });
    if remaining > remainder_order.len() {
        return Err(FrontLineSectorPartitionError::CoverageInvariant);
    }
    for index in remainder_order.into_iter().take(remaining) {
        allocations[index].frontage_len = allocations[index]
            .frontage_len
            .checked_add(1)
            .ok_or(FrontLineSectorPartitionError::AllocationOverflow)?;
    }

    let mut cursor = 0usize;
    let sectors = allocations
        .into_iter()
        .map(|allocation| {
            let sector = FrontLineSubordinateSector {
                direct_subordinate: allocation.strength.direct_subordinate(),
                operational_order: allocation.strength.operational_order(),
                manoeuvre_battalion_count: allocation.strength.manoeuvre_battalion_count(),
                frontage_start: cursor,
                frontage_len: allocation.frontage_len,
            };
            cursor = cursor
                .checked_add(allocation.frontage_len)
                .ok_or(FrontLineSectorPartitionError::AllocationOverflow)?;
            Ok(sector)
        })
        .collect::<Result<Vec<_>, FrontLineSectorPartitionError>>()?;
    if cursor != frontage_positions.len() {
        return Err(FrontLineSectorPartitionError::CoverageInvariant);
    }

    Ok(FrontLineSectorPartition {
        policy_version: policy.version(),
        frontage_positions: frontage_positions.to_vec(),
        sectors,
    })
}

/// Semantic coverage warning mapped to colour only by presentation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrontLineCoverageLevel {
    Blue,
    Green,
    Yellow,
    Orange,
    Red,
}

/// Pure authoritative coverage summary for one effective frontline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontLineCoverage {
    frontage_hex_count: usize,
    assigned_unit_count: usize,
    usable_unit_count: usize,
    aligned_unit_count: usize,
    level: Option<FrontLineCoverageLevel>,
}

impl FrontLineCoverage {
    #[must_use]
    pub const fn frontage_hex_count(self) -> usize {
        self.frontage_hex_count
    }
    #[must_use]
    pub const fn assigned_unit_count(self) -> usize {
        self.assigned_unit_count
    }
    #[must_use]
    pub const fn usable_unit_count(self) -> usize {
        self.usable_unit_count
    }
    #[must_use]
    pub const fn aligned_unit_count(self) -> usize {
        self.aligned_unit_count
    }
    #[must_use]
    pub const fn level(self) -> Option<FrontLineCoverageLevel> {
        self.level
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontLineUnitDeploymentStatus {
    Aligned,
    Moving,
    Engaged,
    Routed,
    NoCapacity,
    NoRoute,
    Waiting,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontLineUnitDeployment {
    unit_id: UnitId,
    target: MicroHexCoord,
    has_assigned_target: bool,
    status: FrontLineUnitDeploymentStatus,
}

impl FrontLineUnitDeployment {
    #[must_use]
    pub const fn unit_id(self) -> UnitId {
        self.unit_id
    }
    #[must_use]
    pub const fn target(self) -> MicroHexCoord {
        self.target
    }
    /// Returns the capacity-safe deployment target, or `None` when the unit is
    /// associated with the order but the current front has no free slot.
    #[must_use]
    pub const fn assigned_target(self) -> Option<MicroHexCoord> {
        if self.has_assigned_target {
            Some(self.target)
        } else {
            None
        }
    }
    #[must_use]
    pub const fn status(self) -> FrontLineUnitDeploymentStatus {
        self.status
    }
}

pub(crate) fn validate_owner(
    state: &GameState,
    formation: FormationId,
    faction: FactionId,
) -> Result<(), FrontLineRejection> {
    let record = state
        .oob()
        .formation(formation)
        .ok_or(FrontLineRejection::UnknownFormation)?;
    if record.faction() != faction {
        return Err(FrontLineRejection::WrongFaction);
    }
    if !record.is_active() {
        return Err(FrontLineRejection::InactiveFormation);
    }
    if !record.capabilities().can_execute_operations() {
        return Err(FrontLineRejection::FormationNotIndependentlyCommandable);
    }
    if record.hq_unit().is_none() && record.command_host().is_none() {
        return Err(FrontLineRejection::MissingCommandNode);
    }
    Ok(())
}

pub fn validate_front_line_edges(
    state: &GameState,
    faction: FactionId,
    submitted: &[FrontLineEdge],
) -> Result<Vec<FrontLineEdge>, FrontLineRejection> {
    if submitted.is_empty() {
        return Err(FrontLineRejection::EmptyGeometry);
    }
    let mut edges = submitted.to_vec();
    for edge in &edges {
        if state.map().get(edge.friendly).is_none() || state.map().get(edge.opposing).is_none() {
            return Err(FrontLineRejection::AbsentCoordinate);
        }
        let Some(direction) = direction_between(edge.friendly, edge.opposing) else {
            return Err(FrontLineRejection::NonAdjacentCoordinates);
        };
        if direction != edge.direction {
            return Err(FrontLineRejection::DirectionMismatch);
        }
        if state.control_at(edge.friendly) != Some(TerritorialControl::Controlled(faction)) {
            return Err(FrontLineRejection::FriendlySideNotControlled);
        }
        if state.control_at(edge.opposing) == Some(TerritorialControl::Controlled(faction)) {
            return Err(FrontLineRejection::OpposingSideControlledByOwner);
        }
    }
    exact_chain_anchors(&edges)?;
    if let (Some(first), Some(last)) = (edges.first(), edges.last())
        && last < first
    {
        edges.reverse();
    }
    Ok(edges)
}

#[cfg(test)]
fn edges_continue(first: FrontLineEdge, second: FrontLineEdge) -> bool {
    first
        .physical_edge()
        .zip(second.physical_edge())
        .is_some_and(|(first, second)| first.shared_endpoint(second).is_some())
}

fn direction_between(first: MicroHexCoord, second: MicroHexCoord) -> Option<HexDirection> {
    let delta = (
        i64::from(second.q()) - i64::from(first.q()),
        i64::from(second.r()) - i64::from(first.r()),
    );
    match delta {
        (1, 0) => Some(HexDirection::East),
        (0, 1) => Some(HexDirection::SouthEast),
        (-1, 1) => Some(HexDirection::SouthWest),
        (-1, 0) => Some(HexDirection::West),
        (0, -1) => Some(HexDirection::NorthWest),
        (1, -1) => Some(HexDirection::NorthEast),
        _ => None,
    }
}

pub(crate) fn offset_coordinate(
    coordinate: MicroHexCoord,
    direction: HexDirection,
) -> Option<MicroHexCoord> {
    let (delta_q, delta_r) = match direction {
        HexDirection::East => (1_i64, 0_i64),
        HexDirection::SouthEast => (0, 1),
        HexDirection::SouthWest => (-1, 1),
        HexDirection::West => (-1, 0),
        HexDirection::NorthWest => (0, -1),
        HexDirection::NorthEast => (1, -1),
    };
    Some(MicroHexCoord::new(
        i32::try_from(i64::from(coordinate.q()) + delta_q).ok()?,
        i32::try_from(i64::from(coordinate.r()) + delta_r).ok()?,
    ))
}

fn physical_edge_for(coordinate: MicroHexCoord, direction: HexDirection) -> PhysicalBoundaryEdge {
    let centre_u = 3_i64 * i64::from(coordinate.q());
    let centre_v = i64::from(coordinate.q()) + 2_i64 * i64::from(coordinate.r());
    let (first, second) = match direction {
        HexDirection::East => ((2, 0), (1, 1)),
        HexDirection::SouthEast => ((1, 1), (-1, 1)),
        HexDirection::SouthWest => ((-1, 1), (-2, 0)),
        HexDirection::West => ((-2, 0), (-1, -1)),
        HexDirection::NorthWest => ((-1, -1), (1, -1)),
        HexDirection::NorthEast => ((1, -1), (2, 0)),
    };
    PhysicalBoundaryEdge::new(
        BoundaryEndpoint::new(centre_u + first.0, centre_v + first.1),
        BoundaryEndpoint::new(centre_u + second.0, centre_v + second.1),
    )
}

fn exact_chain_anchors(
    edges: &[FrontLineEdge],
) -> Result<(BoundaryEndpoint, BoundaryEndpoint), FrontLineRejection> {
    if edges.is_empty() {
        return Err(FrontLineRejection::EmptyGeometry);
    }
    let mut physical_edges = Vec::with_capacity(edges.len());
    let mut identities = BTreeSet::new();
    let mut degrees = BTreeMap::<BoundaryEndpoint, usize>::new();
    for edge in edges {
        let Some(physical) = edge.physical_edge() else {
            return Err(FrontLineRejection::DirectionMismatch);
        };
        if !identities.insert(physical) {
            return Err(FrontLineRejection::DuplicateEdge);
        }
        for endpoint in physical.endpoints() {
            let degree = degrees.entry(endpoint).or_default();
            *degree = degree.saturating_add(1);
        }
        physical_edges.push(physical);
    }
    for pair in physical_edges.windows(2) {
        if pair[0].shared_endpoint(pair[1]).is_none() {
            return Err(FrontLineRejection::DisconnectedChain);
        }
    }
    if physical_edges.len() > 2
        && physical_edges
            .first()
            .zip(physical_edges.last())
            .is_some_and(|(first, last)| first.shared_endpoint(*last).is_some())
    {
        return Err(FrontLineRejection::ClosedLoop);
    }
    if degrees.values().any(|degree| *degree > 2)
        || degrees.values().filter(|degree| **degree == 1).count() != 2
    {
        return Err(FrontLineRejection::DisconnectedChain);
    }

    let first = physical_edges
        .first()
        .copied()
        .ok_or(FrontLineRejection::EmptyGeometry)?;
    if physical_edges.len() == 1 {
        let endpoints = first.endpoints();
        return Ok((endpoints[0], endpoints[1]));
    }
    let second = physical_edges
        .get(1)
        .copied()
        .ok_or(FrontLineRejection::DisconnectedChain)?;
    let shared_start = first
        .shared_endpoint(second)
        .ok_or(FrontLineRejection::DisconnectedChain)?;
    let start = first
        .other_endpoint(shared_start)
        .ok_or(FrontLineRejection::DisconnectedChain)?;

    let last = physical_edges
        .last()
        .copied()
        .ok_or(FrontLineRejection::EmptyGeometry)?;
    let previous = physical_edges
        .get(physical_edges.len().saturating_sub(2))
        .copied()
        .ok_or(FrontLineRejection::DisconnectedChain)?;
    let shared_end = last
        .shared_endpoint(previous)
        .ok_or(FrontLineRejection::DisconnectedChain)?;
    let end = last
        .other_endpoint(shared_end)
        .ok_or(FrontLineRejection::DisconnectedChain)?;
    Ok((start, end))
}

fn validated_effective_seed(
    reference: &[FrontLineEdge],
    seed: &[FrontLineEdge],
) -> Result<
    (
        BoundaryEndpoint,
        BoundaryEndpoint,
        Vec<PhysicalBoundaryEdge>,
    ),
    (),
> {
    let (reference_start, reference_end) = exact_chain_anchors(reference).map_err(|_| ())?;
    let (seed_start, seed_end) = exact_chain_anchors(seed).map_err(|_| ())?;
    let direct = reference_start
        .distance_squared(seed_start)
        .saturating_add(reference_end.distance_squared(seed_end));
    let reversed = reference_start
        .distance_squared(seed_end)
        .saturating_add(reference_end.distance_squared(seed_start));
    if direct > reversed {
        return Err(());
    }
    let physical = seed
        .iter()
        .map(|edge| edge.physical_edge())
        .collect::<Option<Vec<_>>>()
        .ok_or(())?;
    Ok((seed_start, seed_end, physical))
}

fn weighted_lattice_dot(first_u: i128, first_v: i128, second_u: i128, second_v: i128) -> i128 {
    first_u
        .saturating_mul(second_u)
        .saturating_add(3_i128.saturating_mul(first_v.saturating_mul(second_v)))
}

/// Keeps effective endpoints associated with the authored along-front sector
/// while leaving perpendicular advance and retreat free to accumulate.
fn remains_in_authored_sector(
    authored_start: BoundaryEndpoint,
    authored_end: BoundaryEndpoint,
    effective_start: BoundaryEndpoint,
    effective_end: BoundaryEndpoint,
    maximum_tangential_displacement: BoundaryDisplacement,
) -> bool {
    let tangent_u = i128::from(authored_end.u) - i128::from(authored_start.u);
    let tangent_v = i128::from(authored_end.v) - i128::from(authored_start.v);
    let tangent_norm = weighted_lattice_dot(tangent_u, tangent_v, tangent_u, tangent_v);
    let Ok(tangent_norm) = u128::try_from(tangent_norm) else {
        return false;
    };
    if tangent_norm == 0 {
        return false;
    }

    let effective_u = i128::from(effective_end.u) - i128::from(effective_start.u);
    let effective_v = i128::from(effective_end.v) - i128::from(effective_start.v);
    if weighted_lattice_dot(effective_u, effective_v, tangent_u, tangent_v) <= 0 {
        return false;
    }

    [
        (authored_start, effective_start),
        (authored_end, effective_end),
    ]
    .into_iter()
    .all(|(authored, effective)| {
        let displacement_u = i128::from(effective.u) - i128::from(authored.u);
        let displacement_v = i128::from(effective.v) - i128::from(authored.v);
        let tangential = weighted_lattice_dot(displacement_u, displacement_v, tangent_u, tangent_v)
            .unsigned_abs();
        tangential.saturating_mul(tangential)
            <= maximum_tangential_displacement
                .value()
                .saturating_mul(tangent_norm)
    })
}

impl GameState {
    /// Derives one faction's exact current present-map boundary.
    ///
    /// Every edge is oriented with the faction-controlled coordinate on its
    /// friendly side. Neutral coordinates are present opposing territory;
    /// absent coordinates are skipped rather than treated as neutral.
    #[must_use]
    pub fn territorial_boundary(&self, faction: FactionId) -> TerritorialBoundary {
        let mut canonical = BTreeMap::<PhysicalBoundaryEdge, FrontLineEdge>::new();
        for (friendly, control) in self.control() {
            if control != TerritorialControl::Controlled(faction) {
                continue;
            }
            for direction in HexDirection::ALL {
                let Some(opposing) = offset_coordinate(friendly, direction) else {
                    continue;
                };
                let Some(opposing_control) = self.control_at(opposing) else {
                    continue;
                };
                if opposing_control == TerritorialControl::Controlled(faction) {
                    continue;
                }
                let edge = FrontLineEdge::new(friendly, opposing, direction);
                if let Some(identity) = edge.physical_edge() {
                    canonical.entry(identity).or_insert(edge);
                }
            }
        }
        TerritorialBoundary {
            owning_faction: faction,
            edges: canonical.into_values().collect(),
        }
    }

    /// Whether changing one control coordinate can affect the policy-bounded
    /// projection corridor of a frontline.
    ///
    /// Every boundary edge added or removed by a control flip is incident to
    /// that coordinate. The current projection rejects any effective edge
    /// whose doubled midpoint lies beyond both its authored cold-start and
    /// last-resolved local corridors, so an incident edge outside their union
    /// cannot participate in a valid result. Unsupported/invalid intent or
    /// seed geometry is conservatively treated as affected.
    pub(crate) fn front_line_projection_affected_by_control_coordinate(
        &self,
        order_id: FrontLineOrderId,
        coordinate: MicroHexCoord,
    ) -> bool {
        if self.topology_control_dependency(order_id, coordinate) {
            return true;
        }
        let Some(order) = self.front_line_order(order_id) else {
            return false;
        };
        if order.sector_intent().projection_policy_version()
            != FrontLineProjectionPolicyVersion::CURRENT
        {
            return true;
        }
        let policy = FrontLineProjectionPolicy::PROVISIONAL;
        if policy.validate().is_err() {
            return true;
        }
        let references = order
            .reference_edges()
            .iter()
            .map(|edge| edge.physical_edge())
            .collect::<Option<Vec<_>>>();
        let Some(references) = references else {
            return true;
        };
        let mut corridors = vec![(references, policy.maximum_reference_deviation())];
        if let Some(seed) = self.effective_front_line_seed_edges(order_id) {
            let Ok((_, _, physical)) = validated_effective_seed(order.reference_edges(), seed)
            else {
                return true;
            };
            corridors.push((physical, policy.maximum_local_deviation()));
        }
        HexDirection::ALL.into_iter().any(|direction| {
            let incident = physical_edge_for(coordinate, direction);
            corridors.iter().any(|(corridor, maximum)| {
                corridor
                    .iter()
                    .copied()
                    .any(|reference| incident.midpoint_distance_squared(reference) <= *maximum)
            })
        })
    }

    /// Reprojects a stored frontline through its recorded code-owned policy.
    #[must_use]
    pub fn effective_front_line(&self, order_id: FrontLineOrderId) -> EffectiveFrontLineResult {
        if let Some(result) = self.committed_effective_front_line_result(order_id) {
            return result.clone();
        }
        let Some(order) = self.front_line_order(order_id) else {
            return unresolved(order_id, EffectiveFrontLineUnresolvedReason::OrderNotFound);
        };
        let version = order.sector_intent().projection_policy_version();
        if version != FrontLineProjectionPolicyVersion::CURRENT {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::UnsupportedProjectionPolicy(version),
            );
        }
        self.effective_front_line_with_seed(
            order_id,
            FrontLineProjectionPolicy::PROVISIONAL,
            self.effective_front_line_seed_edges(order_id),
        )
    }

    /// Reprojects using explicit code-owned limits. This is useful for scenario
    /// policy selection and deterministic boundary-condition tests.
    #[must_use]
    pub fn effective_front_line_with_policy(
        &self,
        order_id: FrontLineOrderId,
        policy: FrontLineProjectionPolicy,
    ) -> EffectiveFrontLineResult {
        self.effective_front_line_with_seed(order_id, policy, None)
    }

    /// Reprojects from a valid last-resolved chain when one is available.
    /// The authored reference remains the immutable identity and length leash.
    pub(crate) fn effective_front_line_with_seed(
        &self,
        order_id: FrontLineOrderId,
        policy: FrontLineProjectionPolicy,
        seed: Option<&[FrontLineEdge]>,
    ) -> EffectiveFrontLineResult {
        self.record_work(crate::WorkMetric::FrontLineProjectionQueries, 1);
        let Some(order) = self.front_line_order(order_id) else {
            return unresolved(order_id, EffectiveFrontLineUnresolvedReason::OrderNotFound);
        };
        if let Err(reason) =
            validate_owner(self, order.commanding_formation(), order.owning_faction())
        {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::OwningFormationInvalid(reason),
            );
        }
        if order.sector_intent().projection_policy_version() != policy.version() {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::UnsupportedProjectionPolicy(
                    order.sector_intent().projection_policy_version(),
                ),
            );
        }
        if let Err(reason) = policy.validate() {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::InvalidProjectionPolicy(reason),
            );
        }
        let reference_edges = order.sector_intent().reference_edges();
        let Ok((start_anchor, end_anchor)) = exact_chain_anchors(reference_edges) else {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::InvalidReferenceTopology,
            );
        };
        if start_anchor != order.sector_intent().start_anchor()
            || end_anchor != order.sector_intent().end_anchor()
        {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::InvalidReferenceTopology,
            );
        }

        let Some(reference_physical) = reference_edges
            .iter()
            .map(|edge| edge.physical_edge())
            .collect::<Option<Vec<_>>>()
        else {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::InvalidReferenceTopology,
            );
        };

        let seeded = seed.is_some();
        let (projection_start, projection_end, projection_physical) = match seed {
            Some(seed) => match validated_effective_seed(reference_edges, seed) {
                Ok(seed) => seed,
                Err(()) => {
                    return unresolved(
                        order_id,
                        EffectiveFrontLineUnresolvedReason::InvalidEffectiveSeedTopology,
                    );
                }
            },
            None => (start_anchor, end_anchor, reference_physical.clone()),
        };
        let start_limit = if seeded {
            policy.maximum_local_endpoint_displacement()
        } else {
            policy.maximum_start_anchor_displacement()
        };
        let end_limit = if seeded {
            policy.maximum_local_endpoint_displacement()
        } else {
            policy.maximum_end_anchor_displacement()
        };
        let corridor_limit = if seeded {
            policy.maximum_local_deviation()
        } else {
            policy.maximum_reference_deviation()
        };

        // Runtime policies fit inside this conservative axial neighbourhood:
        // doubled midpoint distance <= sqrt(768), plus both edge-centre offsets,
        // bounds friendly-centre hex distance below eight. Keep the exact metric
        // filter below; the neighbourhood changes enumeration, never scoring.
        let mut boundary = if corridor_limit <= PROTOTYPE_FRONT_LINE_LOCAL_DEVIATION {
            self.local_contact_boundary(
                order.owning_faction(),
                &topology::local_coordinates(seed.unwrap_or(reference_edges), 8),
            )
        } else {
            // Explicit non-runtime diagnostic policies may request a larger domain.
            self.territorial_boundary(order.owning_faction())
        };
        boundary.edges.retain(|edge| {
            edge.physical_edge().is_some_and(|candidate| {
                projection_physical.iter().copied().any(|reference| {
                    candidate.midpoint_distance_squared(reference) <= corridor_limit
                })
            })
        });
        let Ok(graph) = BoundaryGraph::new(boundary) else {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::NonManifoldCurrentBoundary,
            );
        };
        let start_candidates = match graph.anchor_candidates(projection_start, start_limit) {
            AnchorCandidates::Absent => {
                return unresolved(
                    order_id,
                    if seeded {
                        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedStart
                    } else {
                        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearStartAnchor
                    },
                );
            }
            AnchorCandidates::BeyondLimit(nearest) => {
                return unresolved(
                    order_id,
                    if seeded {
                        EffectiveFrontLineUnresolvedReason::SeedStartDisplacementExceeded {
                            nearest,
                            maximum: start_limit,
                        }
                    } else {
                        EffectiveFrontLineUnresolvedReason::StartAnchorDisplacementExceeded {
                            nearest,
                            maximum: start_limit,
                        }
                    },
                );
            }
            AnchorCandidates::Within(candidates) => candidates,
        };
        let end_candidates = match graph.anchor_candidates(projection_end, end_limit) {
            AnchorCandidates::Absent => {
                return unresolved(
                    order_id,
                    if seeded {
                        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedEnd
                    } else {
                        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearEndAnchor
                    },
                );
            }
            AnchorCandidates::BeyondLimit(nearest) => {
                return unresolved(
                    order_id,
                    if seeded {
                        EffectiveFrontLineUnresolvedReason::SeedEndDisplacementExceeded {
                            nearest,
                            maximum: end_limit,
                        }
                    } else {
                        EffectiveFrontLineUnresolvedReason::EndAnchorDisplacementExceeded {
                            nearest,
                            maximum: end_limit,
                        }
                    },
                );
            }
            AnchorCandidates::Within(candidates) => candidates,
        };

        let mut paths = graph.candidate_paths(&start_candidates, &end_candidates);
        self.record_work(
            crate::WorkMetric::FrontLineCandidatePaths,
            paths.len() as u64,
        );
        if paths.is_empty() {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath,
            );
        }
        // Candidate paths reuse the same local boundary edges. Compute their
        // exact integer distances once per projection, without retaining history
        // or changing symmetric deviation, policy gates, or candidate ordering.
        let candidate_edges = paths
            .iter()
            .flat_map(|p| p.identities.iter().copied())
            .collect::<BTreeSet<_>>();
        let authored_distances =
            ProjectionDeviationTable::new(&candidate_edges, &reference_physical);
        let seed_distances = (reference_physical != projection_physical)
            .then(|| ProjectionDeviationTable::new(&candidate_edges, &projection_physical));
        self.record_work(
            crate::WorkMetric::FrontLineDeviationComparisons,
            candidate_edges.len() as u64
                * (reference_physical.len()
                    + seed_distances
                        .as_ref()
                        .map_or(0, |_| projection_physical.len())) as u64,
        );
        let mut reverse_distances = Vec::new();
        for path in &mut paths {
            let Some((reference_total, reference_maximum)) =
                authored_distances.evaluate(&path.identities, &mut reverse_distances)
            else {
                return unresolved(
                    order_id,
                    EffectiveFrontLineUnresolvedReason::InvalidReferenceTopology,
                );
            };
            let seed_deviation = match &seed_distances {
                Some(distances) => distances.evaluate(&path.identities, &mut reverse_distances),
                None => Some((reference_total, reference_maximum)),
            };
            let Some((seed_total, seed_maximum)) = seed_deviation else {
                return unresolved(
                    order_id,
                    EffectiveFrontLineUnresolvedReason::InvalidEffectiveSeedTopology,
                );
            };
            path.reference_endpoint_displacement = start_anchor
                .distance_squared(path.start_endpoint)
                .saturating_add(end_anchor.distance_squared(path.end_endpoint));
            path.reference_deviation = reference_total;
            path.maximum_reference_deviation = reference_maximum;
            path.seed_deviation = seed_total;
            path.maximum_seed_deviation = seed_maximum;
        }
        let minimum_deviation = paths
            .iter()
            .map(|path| {
                if seeded {
                    path.maximum_seed_deviation
                } else {
                    path.maximum_reference_deviation
                }
            })
            .min()
            .unwrap_or(BoundaryDeviation::new(u128::MAX));
        paths.retain(|path| {
            if seeded {
                path.maximum_seed_deviation <= policy.maximum_local_deviation()
            } else {
                path.maximum_reference_deviation <= policy.maximum_reference_deviation()
            }
        });
        if paths.is_empty() {
            return unresolved(
                order_id,
                if seeded {
                    EffectiveFrontLineUnresolvedReason::SeedContinuityExceeded {
                        minimum: minimum_deviation,
                        maximum: policy.maximum_local_deviation(),
                    }
                } else {
                    EffectiveFrontLineUnresolvedReason::DeviationExceeded {
                        minimum: minimum_deviation,
                        maximum: policy.maximum_reference_deviation(),
                    }
                },
            );
        }
        paths.retain(|path| {
            remains_in_authored_sector(
                start_anchor,
                end_anchor,
                path.start_endpoint,
                path.end_endpoint,
                policy.maximum_authored_tangential_displacement(),
            )
        });
        if paths.is_empty() {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::AuthoredSectorDriftExceeded,
            );
        }
        let maximum_length = reference_edges
            .len()
            .saturating_mul(usize::from(policy.maximum_effective_length_multiplier()));
        let shortest = paths
            .iter()
            .map(|path| path.edges.len())
            .min()
            .unwrap_or(usize::MAX);
        paths.retain(|path| path.edges.len() <= maximum_length);
        if paths.is_empty() {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::ImplausibleEffectiveLength {
                    shortest,
                    maximum: maximum_length,
                },
            );
        }
        paths.sort_by(|first, second| {
            compare_paths(first, second, reference_edges.len(), policy, seeded)
        });
        let Some(best) = paths.into_iter().next() else {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath,
            );
        };
        EffectiveFrontLineResult::Resolved {
            order_id,
            edges: best.edges,
        }
    }

    /// Returns ordered distinct friendly-side micro hexes for one effective
    /// frontline, or its typed unresolved reason.
    pub fn effective_front_line_positions(
        &self,
        order_id: FrontLineOrderId,
    ) -> Result<Vec<MicroHexCoord>, EffectiveFrontLineUnresolvedReason> {
        match self.effective_front_line(order_id) {
            EffectiveFrontLineResult::Resolved { edges, .. } => {
                let mut seen = BTreeSet::new();
                Ok(edges
                    .into_iter()
                    .filter_map(|edge| seen.insert(edge.friendly()).then_some(edge.friendly()))
                    .collect())
            }
            EffectiveFrontLineResult::Unresolved { reason, .. } => Err(reason),
        }
    }

    /// Derives density and physical alignment from authoritative assignment
    /// state. Line length is never constrained by this result.
    #[must_use]
    pub fn front_line_coverage(&self, order_id: FrontLineOrderId) -> Option<FrontLineCoverage> {
        let effective = self
            .committed_effective_front_line_result(order_id)
            .cloned()
            .unwrap_or_else(|| self.effective_front_line(order_id));
        self.front_line_coverage_for_effective(order_id, &effective)
    }

    /// Derives coverage from an effective result already resolved by a caller.
    ///
    /// Presentation uses this boundary to share one revision-keyed projection
    /// between geometry and colour without making its rebuildable cache
    /// authoritative. A result for another order is rejected deterministically.
    #[must_use]
    pub fn front_line_coverage_for_effective(
        &self,
        order_id: FrontLineOrderId,
        effective: &EffectiveFrontLineResult,
    ) -> Option<FrontLineCoverage> {
        if effective.order_id() != order_id {
            return None;
        }
        let order = self.front_line_order(order_id)?;
        let deployment = order.deployment();
        let assignments = deployment.assignments();
        let usable_unit_count = deployment
            .unit_ids()
            .iter()
            .filter(|unit_id| {
                self.unit(**unit_id)
                    .is_some_and(|unit| unit.is_organised_combat_unit())
            })
            .count();
        let aligned_unit_count = assignments
            .iter()
            .filter(|assignment| {
                self.unit(assignment.unit_id())
                    .is_some_and(|unit| unit.is_on_map() && unit.position() == assignment.target())
            })
            .count();
        let frontage_hex_count = effective.edges().map_or(0, |edges| {
            if let Some(topology) = self.committed_frontage_topology(order_id)
                && self.committed_effective_front_line_result(order_id) == Some(effective)
            {
                return topology
                    .components
                    .iter()
                    .flat_map(|c| c.edges.iter().map(|e| e.friendly()))
                    .collect::<BTreeSet<_>>()
                    .len();
            }
            edges
                .iter()
                .map(|edge| edge.friendly())
                .collect::<BTreeSet<_>>()
                .len()
        });
        let level = coverage_level(usable_unit_count, frontage_hex_count);
        Some(FrontLineCoverage {
            frontage_hex_count,
            assigned_unit_count: deployment.unit_ids().len(),
            usable_unit_count,
            aligned_unit_count,
            level,
        })
    }

    /// Returns stable per-unit deployment presentation derived from
    /// authoritative units, engagements, and movement provenance.
    #[must_use]
    pub fn front_line_deployment_units(
        &self,
        order_id: FrontLineOrderId,
    ) -> Vec<FrontLineUnitDeployment> {
        let Some(order) = self.front_line_order(order_id) else {
            return Vec::new();
        };
        let assignments = order
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| (assignment.unit_id(), *assignment))
            .collect::<BTreeMap<_, _>>();
        let route_waiting_unit_ids = order.deployment().route_waiting_unit_ids();
        order
            .deployment()
            .unit_ids()
            .iter()
            .map(|unit_id| {
                let unit_id = *unit_id;
                let assignment = assignments.get(&unit_id).copied();
                let status = match self.unit(unit_id) {
                    None => FrontLineUnitDeploymentStatus::Unavailable,
                    Some(unit) if !unit.is_on_map() => FrontLineUnitDeploymentStatus::Unavailable,
                    Some(unit) if unit.disposition() == UnitDisposition::Routed => {
                        FrontLineUnitDeploymentStatus::Routed
                    }
                    Some(_) if self.engagement_for_unit(unit_id).is_some() => {
                        FrontLineUnitDeploymentStatus::Engaged
                    }
                    Some(_) if route_waiting_unit_ids.binary_search(&unit_id).is_ok() => {
                        FrontLineUnitDeploymentStatus::NoRoute
                    }
                    Some(_)
                        if assignment.is_none()
                            && (self
                                .destination_intent(unit_id)
                                .is_some_and(|intent| intent.status().is_active())
                                || self.order(unit_id).is_some_and(|plan| {
                                    plan.status().is_active()
                                        && matches!(
                                            plan.source(),
                                            MovementPlanSource::Direct
                                                | MovementPlanSource::GroupArea
                                        )
                                })) =>
                    {
                        FrontLineUnitDeploymentStatus::Waiting
                    }
                    Some(_) if assignment.is_none() => FrontLineUnitDeploymentStatus::NoCapacity,
                    Some(unit)
                        if assignment
                            .is_some_and(|assignment| unit.position() == assignment.target()) =>
                    {
                        FrontLineUnitDeploymentStatus::Aligned
                    }
                    Some(_) => match self.order(unit_id) {
                        Some(plan)
                            if matches!(
                                plan.status(),
                                OrderStatus::Waiting | OrderStatus::Moving
                            ) && matches!(
                                plan.source(),
                                MovementPlanSource::FrontLine {
                                    order_id: source,
                                    ..
                                } if source == order_id
                            ) =>
                        {
                            FrontLineUnitDeploymentStatus::Moving
                        }
                        Some(plan) if plan.status() == OrderStatus::Cancelled => {
                            FrontLineUnitDeploymentStatus::Waiting
                        }
                        _ => FrontLineUnitDeploymentStatus::Waiting,
                    },
                };
                let target = assignment
                    .map(FrontLineUnitAssignment::target)
                    .or_else(|| self.unit(unit_id).map(|unit| unit.position()))
                    .unwrap_or(MicroHexCoord::new(0, 0));
                FrontLineUnitDeployment {
                    unit_id,
                    target,
                    has_assigned_target: assignment.is_some(),
                    status,
                }
            })
            .collect()
    }
}

fn coverage_level(usable: usize, frontage: usize) -> Option<FrontLineCoverageLevel> {
    if frontage == 0 {
        return None;
    }
    Some(if usable >= frontage.saturating_mul(2) {
        FrontLineCoverageLevel::Blue
    } else if usable >= frontage {
        FrontLineCoverageLevel::Green
    } else if usable.saturating_mul(4) >= frontage.saturating_mul(3) {
        FrontLineCoverageLevel::Yellow
    } else if usable.saturating_mul(2) >= frontage {
        FrontLineCoverageLevel::Orange
    } else {
        FrontLineCoverageLevel::Red
    })
}

fn unresolved(
    order_id: FrontLineOrderId,
    reason: EffectiveFrontLineUnresolvedReason,
) -> EffectiveFrontLineResult {
    EffectiveFrontLineResult::Unresolved { order_id, reason }
}

#[derive(Clone, Copy, Debug)]
struct AnchorCandidate {
    endpoint: BoundaryEndpoint,
    displacement: BoundaryDisplacement,
}

enum AnchorCandidates {
    Absent,
    BeyondLimit(BoundaryDisplacement),
    Within(Vec<AnchorCandidate>),
}

struct BoundaryGraph {
    edges: BTreeMap<PhysicalBoundaryEdge, FrontLineEdge>,
    adjacency: BTreeMap<BoundaryEndpoint, Vec<PhysicalBoundaryEdge>>,
}

impl BoundaryGraph {
    fn new(boundary: TerritorialBoundary) -> Result<Self, ()> {
        let mut edges = BTreeMap::new();
        let mut adjacency = BTreeMap::<BoundaryEndpoint, Vec<PhysicalBoundaryEdge>>::new();
        for edge in boundary.edges {
            let Some(identity) = edge.physical_edge() else {
                return Err(());
            };
            if edges.insert(identity, edge).is_some() {
                return Err(());
            }
            for endpoint in identity.endpoints() {
                adjacency.entry(endpoint).or_default().push(identity);
            }
        }
        for incident in adjacency.values_mut() {
            incident.sort_unstable();
            incident.dedup();
            if incident.len() > 2 {
                return Err(());
            }
        }
        Ok(Self { edges, adjacency })
    }

    fn anchor_candidates(
        &self,
        anchor: BoundaryEndpoint,
        maximum: BoundaryDisplacement,
    ) -> AnchorCandidates {
        let mut candidates = self
            .adjacency
            .keys()
            .copied()
            .map(|endpoint| AnchorCandidate {
                endpoint,
                displacement: anchor.distance_squared(endpoint),
            })
            .collect::<Vec<_>>();
        let Some(nearest) = candidates
            .iter()
            .map(|candidate| candidate.displacement)
            .min()
        else {
            return AnchorCandidates::Absent;
        };
        if nearest > maximum {
            return AnchorCandidates::BeyondLimit(nearest);
        }
        candidates.retain(|candidate| candidate.displacement <= maximum);
        candidates.sort_by_key(|candidate| (candidate.displacement, candidate.endpoint));
        AnchorCandidates::Within(candidates)
    }

    fn candidate_paths(
        &self,
        starts: &[AnchorCandidate],
        ends: &[AnchorCandidate],
    ) -> Vec<CandidatePath> {
        let mut paths = Vec::new();
        let end_displacements = ends
            .iter()
            .map(|candidate| (candidate.endpoint, candidate.displacement))
            .collect::<BTreeMap<_, _>>();
        for start in starts {
            let Some(first_edges) = self.adjacency.get(&start.endpoint) else {
                continue;
            };
            for first_edge in first_edges {
                // A validated boundary has degree at most two. After choosing
                // its first edge, a directed walk has a unique continuation.
                // Every reachable candidate end is a prefix of this walk.
                let mut identities = Vec::new();
                let mut edges = Vec::new();
                let mut endpoint = start.endpoint;
                let mut edge = *first_edge;
                while let Some(next_endpoint) = edge.other_endpoint(endpoint) {
                    // A closed component may return to the start. Paths to
                    // the start itself are never candidates, including cycles.
                    if next_endpoint == start.endpoint {
                        break;
                    }
                    let Some(directed) = self.edges.get(&edge) else {
                        break;
                    };
                    identities.push(edge);
                    edges.push(*directed);
                    if let Some(displacement) = end_displacements.get(&next_endpoint) {
                        paths.push(CandidatePath {
                            start_endpoint: start.endpoint,
                            end_endpoint: next_endpoint,
                            identities: identities.clone(),
                            edges: edges.clone(),
                            endpoint_displacement: start.displacement.saturating_add(*displacement),
                            reference_deviation: BoundaryDeviation::new(0),
                            maximum_reference_deviation: BoundaryDeviation::new(0),
                            reference_endpoint_displacement: BoundaryDisplacement::new(0),
                            seed_deviation: BoundaryDeviation::new(0),
                            maximum_seed_deviation: BoundaryDeviation::new(0),
                        });
                    }
                    let Some(next_edge) = self.adjacency.get(&next_endpoint).and_then(|incident| {
                        incident
                            .iter()
                            .copied()
                            .find(|candidate| *candidate != edge)
                    }) else {
                        break;
                    };
                    endpoint = next_endpoint;
                    edge = next_edge;
                }
            }
        }
        paths
    }
}

struct CandidatePath {
    start_endpoint: BoundaryEndpoint,
    end_endpoint: BoundaryEndpoint,
    identities: Vec<PhysicalBoundaryEdge>,
    edges: Vec<FrontLineEdge>,
    endpoint_displacement: BoundaryDisplacement,
    reference_endpoint_displacement: BoundaryDisplacement,
    reference_deviation: BoundaryDeviation,
    maximum_reference_deviation: BoundaryDeviation,
    seed_deviation: BoundaryDeviation,
    maximum_seed_deviation: BoundaryDeviation,
}

/// Temporary exact distance table shared by the candidate paths in one solve.
struct ProjectionDeviationTable {
    reference_length: usize,
    rows: BTreeMap<PhysicalBoundaryEdge, (BoundaryDeviation, Vec<BoundaryDeviation>)>,
}

impl ProjectionDeviationTable {
    fn new(edges: &BTreeSet<PhysicalBoundaryEdge>, reference: &[PhysicalBoundaryEdge]) -> Self {
        let rows = edges
            .iter()
            .copied()
            .filter_map(|edge| {
                let distances = reference
                    .iter()
                    .map(|other| edge.midpoint_distance_squared(*other))
                    .collect::<Vec<_>>();
                let nearest = distances.iter().copied().min()?;
                Some((edge, (nearest, distances)))
            })
            .collect();
        Self {
            reference_length: reference.len(),
            rows,
        }
    }

    fn evaluate(
        &self,
        path: &[PhysicalBoundaryEdge],
        reverse: &mut Vec<BoundaryDeviation>,
    ) -> Option<(BoundaryDeviation, BoundaryDeviation)> {
        if path.is_empty() || self.reference_length == 0 {
            return None;
        }
        reverse.resize(self.reference_length, BoundaryDeviation::new(u128::MAX));
        reverse.fill(BoundaryDeviation::new(u128::MAX));
        let mut total = BoundaryDeviation::new(0);
        let mut maximum = BoundaryDeviation::new(0);
        for edge in path {
            let (nearest, distances) = self.rows.get(edge)?;
            total = total.saturating_add(*nearest);
            maximum = maximum.max(*nearest);
            for (nearest, distance) in reverse.iter_mut().zip(distances) {
                *nearest = (*nearest).min(*distance);
            }
        }
        for &nearest in reverse.iter() {
            total = total.saturating_add(nearest);
            maximum = maximum.max(nearest);
        }
        Some((total, maximum))
    }
}

#[cfg(test)]
fn projection_deviation(
    effective: &[PhysicalBoundaryEdge],
    reference: &[PhysicalBoundaryEdge],
) -> Option<(BoundaryDeviation, BoundaryDeviation)> {
    if effective.is_empty() || reference.is_empty() {
        return None;
    }
    let mut total = BoundaryDeviation::new(0);
    let mut maximum = BoundaryDeviation::new(0);
    for (from, to) in [(effective, reference), (reference, effective)] {
        for edge in from {
            let nearest = to
                .iter()
                .map(|candidate| edge.midpoint_distance_squared(*candidate))
                .min()?;
            total = total.saturating_add(nearest);
            maximum = maximum.max(nearest);
        }
    }
    Some((total, maximum))
}

/// Stable integer projection cost, in priority order: summed squared endpoint
/// displacement, symmetric summed reference deviation, absolute reference
/// length difference, effective length, then lexicographic directed edges.
/// Policy limits are applied before this ordering, so a cheaper but unsafe path
/// can never displace a locally plausible sector.
fn compare_paths(
    first: &CandidatePath,
    second: &CandidatePath,
    reference_length: usize,
    policy: FrontLineProjectionPolicy,
    seeded: bool,
) -> Ordering {
    let continuity = first
        .endpoint_displacement
        .cmp(&second.endpoint_displacement)
        .then_with(|| first.seed_deviation.cmp(&second.seed_deviation));
    let authored = first
        .reference_endpoint_displacement
        .cmp(&second.reference_endpoint_displacement)
        .then_with(|| first.reference_deviation.cmp(&second.reference_deviation));
    (if seeded {
        continuity.then(authored)
    } else {
        authored
    })
    .then_with(|| {
        first
            .edges
            .len()
            .abs_diff(reference_length)
            .cmp(&second.edges.len().abs_diff(reference_length))
    })
    .then_with(|| first.edges.len().cmp(&second.edges.len()))
    .then_with(|| match policy.tie_break() {
        FrontLineProjectionTieBreak::LexicographicEdgeSequence => first.edges.cmp(&second.edges),
    })
}

#[cfg(test)]
mod tests {
    use ech_core::{
        Elevation, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
        generate_synthetic_map,
    };

    use super::*;
    use crate::{
        CombatStatus, CommandResult, CorpsCreationResult, FormationCapabilities, FormationKind,
        FormationRecord, FrontLineCommandResult, GameCommand, MovementProfile, OobStructuralPolicy,
        OrderOfBattleDefinition, Organisation, OrganisationRecoveryRules, RoutePlan, Strength,
        Unit, UnitDisposition, UnitEntryCause, UnitId, UnitRole,
    };

    #[test]
    fn candidate_prefix_walks_match_independent_paths_across_open_and_closed_components() {
        let mut map = MicroHexMap::new();
        for q in -5..=5 {
            for r in -5..=5 {
                map.insert(MicroHexTile::new(
                    MicroHexCoord::new(q, r),
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        let mut state = GameState::new(map);
        let cells = state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>();
        for cell in cells {
            let faction = if cell.q() < 0 && cell != MicroHexCoord::new(-3, 0) {
                FactionId::SideA
            } else {
                FactionId::SideB
            };
            state
                .set_control(cell, TerritorialControl::Controlled(faction))
                .unwrap();
        }
        let graph = BoundaryGraph::new(state.territorial_boundary(FactionId::SideA)).unwrap();
        let anchors = graph
            .adjacency
            .keys()
            .copied()
            .map(|endpoint| AnchorCandidate {
                endpoint,
                displacement: BoundaryEndpoint::ORIGIN.distance_squared(endpoint),
            })
            .collect::<Vec<_>>();
        // Independent pair-by-pair traversal checks every direction and the
        // two alternate paths around a pocket, plus disconnected endpoints.
        let mut expected = BTreeSet::new();
        for start in &anchors {
            for end in &anchors {
                if start.endpoint == end.endpoint {
                    continue;
                }
                for &first in &graph.adjacency[&start.endpoint] {
                    let mut endpoint = start.endpoint;
                    let mut edge = first;
                    let mut visited = BTreeSet::new();
                    let mut path = Vec::new();
                    while visited.insert(edge) {
                        path.push(edge);
                        let next = edge.other_endpoint(endpoint).unwrap();
                        if next == end.endpoint {
                            let directed =
                                path.iter().map(|id| graph.edges[id]).collect::<Vec<_>>();
                            expected.insert((
                                start.endpoint,
                                end.endpoint,
                                path,
                                directed,
                                start.displacement.saturating_add(end.displacement),
                            ));
                            break;
                        }
                        let Some(next_edge) = graph.adjacency[&next]
                            .iter()
                            .copied()
                            .find(|candidate| *candidate != edge)
                        else {
                            break;
                        };
                        endpoint = next;
                        edge = next_edge;
                    }
                }
            }
        }
        assert!(expected.len() > anchors.len());
        let actual = graph.candidate_paths(&anchors, &anchors);
        assert_eq!(actual.len(), expected.len());
        let actual_set = actual
            .into_iter()
            .map(|path| {
                (
                    path.start_endpoint,
                    path.end_endpoint,
                    path.identities,
                    path.edges,
                    path.endpoint_displacement,
                )
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(actual_set, expected);
    }

    #[test]
    fn projection_distance_table_matches_direct_scoring_for_all_local_subpaths() {
        let state = state();
        let edges = state
            .territorial_boundary(FactionId::SideA)
            .edges()
            .iter()
            .filter_map(|edge| edge.physical_edge())
            .collect::<Vec<_>>();
        assert!(edges.len() >= 12);
        let candidates = edges.iter().copied().collect::<BTreeSet<_>>();
        for reference in [&edges[..6], &edges[3..12], &edges[..]] {
            let table = ProjectionDeviationTable::new(&candidates, reference);
            for start in 0..edges.len() {
                for end in start + 1..=edges.len() {
                    let path = &edges[start..end];
                    assert_eq!(
                        table.evaluate(path, &mut Vec::new()),
                        projection_deviation(path, reference)
                    );
                    let reversed = path.iter().rev().copied().collect::<Vec<_>>();
                    assert_eq!(
                        table.evaluate(&reversed, &mut Vec::new()),
                        projection_deviation(&reversed, reference)
                    );
                }
            }
            assert_eq!(table.evaluate(&[], &mut Vec::new()), None);
        }
        assert_eq!(
            ProjectionDeviationTable::new(&candidates, &[]).evaluate(&edges, &mut Vec::new()),
            None
        );
    }

    fn state() -> GameState {
        // Retain this established two-Division geometry fixture; V1.3 tests cover the larger prototype.
        crate::scenario::build_two_division_fixture(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap()
    }

    fn partition_frontage(length: usize) -> Vec<MicroHexCoord> {
        (0..length)
            .map(|index| MicroHexCoord::new(i32::try_from(index).unwrap(), 0))
            .collect()
    }

    fn subordinate(
        formation: u32,
        operational_order: usize,
        manoeuvre_battalion_count: usize,
    ) -> FrontLineSubordinateStrength {
        FrontLineSubordinateStrength::new(
            FormationId::new(formation),
            operational_order,
            manoeuvre_battalion_count,
        )
    }

    fn sector_lengths(partition: &FrontLineSectorPartition) -> Vec<usize> {
        partition
            .sectors()
            .iter()
            .map(|sector| sector.frontage_len())
            .collect()
    }

    #[test]
    fn sector_partition_allocates_9_9_3_manoeuvre_strength_proportionally() {
        let frontage = partition_frontage(21);
        let partition = partition_front_line_frontage(
            &frontage,
            &[
                subordinate(30, 2, 3),
                subordinate(10, 0, 9),
                subordinate(20, 1, 9),
            ],
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();

        assert_eq!(sector_lengths(&partition), [9, 9, 3]);
        assert_eq!(
            partition
                .sectors()
                .iter()
                .map(|sector| sector.direct_subordinate())
                .collect::<Vec<_>>(),
            [
                FormationId::new(10),
                FormationId::new(20),
                FormationId::new(30),
            ]
        );
    }

    #[test]
    fn sector_partition_integrates_9_9_4_3_and_recalculates_after_division_removal() {
        let frontage = partition_frontage(25);
        let strengths = [
            subordinate(40, 3, 3),
            subordinate(30, 2, 4),
            subordinate(20, 1, 9),
            subordinate(10, 0, 9),
        ];
        let partition = partition_front_line_frontage(
            &frontage,
            &strengths,
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();

        assert_eq!(sector_lengths(&partition), [9, 9, 4, 3]);
        assert_eq!(partition.sectors().first().unwrap().frontage_start(), 0);
        assert_eq!(partition.sectors().last().unwrap().frontage_end(), 25);
        assert!(
            partition
                .sectors()
                .windows(2)
                .all(|sectors| sectors[0].frontage_end() == sectors[1].frontage_start())
        );

        let remaining_strengths = strengths
            .into_iter()
            .filter(|strength| strength.direct_subordinate() != FormationId::new(10))
            .collect::<Vec<_>>();
        let remaining = partition_front_line_frontage(
            &frontage,
            &remaining_strengths,
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();
        assert_eq!(sector_lengths(&remaining), [14, 6, 5]);
        assert_eq!(
            remaining
                .sectors()
                .iter()
                .map(|sector| (
                    sector.direct_subordinate(),
                    sector.manoeuvre_battalion_count()
                ))
                .collect::<Vec<_>>(),
            [
                (FormationId::new(20), 9),
                (FormationId::new(30), 4),
                (FormationId::new(40), 3),
            ]
        );
        assert!(
            remaining
                .sectors()
                .iter()
                .all(|sector| sector.direct_subordinate() != FormationId::new(10))
        );
    }

    #[test]
    fn equal_strength_sector_partition_allocates_equal_frontage() {
        let partition = partition_front_line_frontage(
            &partition_frontage(12),
            &[
                subordinate(10, 0, 9),
                subordinate(20, 1, 9),
                subordinate(30, 2, 9),
            ],
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();

        assert_eq!(sector_lengths(&partition), [4, 4, 4]);
    }

    #[test]
    fn short_sector_partition_keeps_zero_length_subordinate_as_reserve() {
        let partition = partition_front_line_frontage(
            &partition_frontage(2),
            &[
                subordinate(10, 0, 9),
                subordinate(20, 1, 9),
                subordinate(30, 2, 3),
            ],
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();

        assert_eq!(sector_lengths(&partition), [1, 1, 0]);
        assert!(partition.sectors()[2].is_reserve());
        assert_eq!(partition.sectors()[2].frontage_start(), 2);
    }

    #[test]
    fn zero_weight_subordinate_is_retained_and_zero_total_is_explicit() {
        let partition = partition_front_line_frontage(
            &partition_frontage(4),
            &[
                subordinate(10, 0, 3),
                subordinate(20, 1, 0),
                subordinate(30, 2, 1),
            ],
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();
        assert_eq!(sector_lengths(&partition), [3, 0, 1]);
        assert!(partition.sectors()[1].is_reserve());

        assert_eq!(
            partition_front_line_frontage(
                &partition_frontage(1),
                &[subordinate(10, 0, 0), subordinate(20, 1, 0)],
                FrontLineSectorPartitionPolicy::PROVISIONAL,
            ),
            Err(FrontLineSectorPartitionError::ZeroTotalManoeuvreStrength)
        );

        let empty = partition_front_line_frontage(
            &[],
            &[subordinate(10, 0, 0), subordinate(20, 1, 0)],
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();
        assert_eq!(sector_lengths(&empty), [0, 0]);
        assert!(empty.sectors().iter().all(|sector| sector.is_reserve()));
    }

    #[test]
    fn equal_remainders_use_operational_order_then_formation_id() {
        let partition = partition_front_line_frontage(
            &partition_frontage(1),
            &[
                subordinate(30, 2, 1),
                subordinate(20, 1, 1),
                subordinate(10, 1, 1),
            ],
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();

        assert_eq!(
            partition
                .sectors()
                .iter()
                .map(|sector| (sector.direct_subordinate(), sector.frontage_len()))
                .collect::<Vec<_>>(),
            [
                (FormationId::new(10), 1),
                (FormationId::new(20), 0),
                (FormationId::new(30), 0),
            ]
        );
    }

    #[test]
    fn sector_ranges_preserve_frontage_order_cover_exactly_and_do_not_overlap() {
        let frontage = partition_frontage(17);
        let partition = partition_front_line_frontage(
            &frontage,
            &[
                subordinate(30, 30, 2),
                subordinate(10, 10, 5),
                subordinate(20, 20, 3),
            ],
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();

        assert_eq!(sector_lengths(&partition), [9, 5, 3]);
        assert_eq!(partition.frontage_positions(), frontage);
        let mut cursor = 0;
        for sector in partition.sectors() {
            assert_eq!(sector.frontage_start(), cursor);
            assert_eq!(
                partition.positions_for_sector(*sector).unwrap(),
                &frontage[sector.frontage_start()..sector.frontage_end()]
            );
            cursor = sector.frontage_end();
        }
        assert_eq!(cursor, frontage.len());
        assert!(
            partition
                .sectors()
                .windows(2)
                .all(|pair| { pair[0].frontage_end() == pair[1].frontage_start() })
        );
    }

    fn boundary_edges(state: &GameState, faction: FactionId) -> Vec<FrontLineEdge> {
        state.territorial_boundary(faction).edges().to_vec()
    }

    fn connected_boundary_chain(
        state: &GameState,
        faction: FactionId,
        length: usize,
    ) -> Vec<FrontLineEdge> {
        connected_boundary_chain_matching(state, faction, length, &|_| true)
    }

    fn connected_boundary_chain_matching(
        state: &GameState,
        faction: FactionId,
        length: usize,
        accept: &dyn Fn(&[FrontLineEdge]) -> bool,
    ) -> Vec<FrontLineEdge> {
        fn extend(
            state: &GameState,
            faction: FactionId,
            candidates: &[FrontLineEdge],
            expected: usize,
            current: &mut Vec<FrontLineEdge>,
            accept: &dyn Fn(&[FrontLineEdge]) -> bool,
        ) -> Option<Vec<FrontLineEdge>> {
            if current.len() == expected {
                return validate_front_line_edges(state, faction, current)
                    .ok()
                    .filter(|chain| accept(chain));
            }
            for candidate in candidates {
                current.push(*candidate);
                if validate_front_line_edges(state, faction, current).is_ok()
                    && let Some(result) =
                        extend(state, faction, candidates, expected, current, accept)
                {
                    return Some(result);
                }
                current.pop();
            }
            None
        }

        extend(
            state,
            faction,
            &boundary_edges(state, faction),
            length,
            &mut Vec::new(),
            accept,
        )
        .unwrap()
    }

    fn create_front_line(
        state: &mut GameState,
        faction: FactionId,
        formation: FormationId,
        edges: Vec<FrontLineEdge>,
    ) -> FrontLineOrderId {
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: faction,
            commanding_formation: formation,
            edges,
        });
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("valid frontline should be created");
        };
        order_id
    }

    fn create_runtime_corps(state: &mut GameState) -> FormationId {
        match state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
        }) {
            CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => corps_id,
            result => panic!("valid runtime Corps expected, got {result:?}"),
        }
    }

    fn add_second_side_a_division(state: &mut GameState) -> FormationId {
        let division = FormationId::new(120);
        let boundary_positions = state
            .territorial_boundary(FactionId::SideA)
            .edges()
            .iter()
            .map(|edge| edge.friendly())
            .collect::<BTreeSet<_>>();
        let positions = state
            .control()
            .filter(|(coordinate, control)| {
                *control == TerritorialControl::Controlled(FactionId::SideA)
                    && !boundary_positions.contains(coordinate)
                    && state.occupants_at(*coordinate).is_empty()
                    && state
                        .map()
                        .get(*coordinate)
                        .is_some_and(|tile| tile.is_traversable())
            })
            .map(|(coordinate, _)| coordinate)
            .take(10)
            .collect::<Vec<_>>();
        assert_eq!(positions.len(), 10);
        for (offset, position) in positions.iter().copied().take(9).enumerate() {
            let id = UnitId::new(1201 + u32::try_from(offset).unwrap());
            state
                .insert_unit(Unit::new(
                    id,
                    FactionId::SideA,
                    format!("A-2D-{:02}", offset + 1),
                    position,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(1390),
                FactionId::SideA,
                "A-2D-HQ",
                positions[9],
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();

        let mut definition = state.oob().definition().clone();
        definition.formations.push(
            FormationRecord::new(
                division,
                FormationKind::Division,
                FactionId::SideA,
                "A Second Infantry Division",
                Some(FormationId::new(102)),
                4,
                None,
                Some(UnitId::new(1390)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for regiment_offset in 0..3_u32 {
            let regiment = FormationId::new(121 + regiment_offset);
            definition.formations.push(FormationRecord::new(
                regiment,
                FormationKind::Regiment,
                FactionId::SideA,
                format!("A Second Division Regiment {}", regiment_offset + 1),
                Some(division),
                u16::try_from(regiment_offset).unwrap(),
                None,
                None,
                true,
            ));
            for battalion_offset in 0..3_u32 {
                let index = regiment_offset * 3 + battalion_offset;
                definition.formations.push(FormationRecord::new(
                    FormationId::new(12_001 + index),
                    FormationKind::BattalionFormation,
                    FactionId::SideA,
                    format!("A Second Division Battalion {}", index + 1),
                    Some(regiment),
                    u16::try_from(battalion_offset).unwrap(),
                    Some(UnitId::new(1201 + index)),
                    None,
                    true,
                ));
            }
        }
        state.install_order_of_battle(definition).unwrap();
        division
    }

    fn fill_friendly_coordinate_with_headquarters(
        state: &mut GameState,
        coordinate: MicroHexCoord,
        mut next_id: u32,
    ) {
        while state
            .remaining_capacity(coordinate, FactionId::SideA)
            .is_some_and(|capacity| capacity.value() > 0)
        {
            state
                .insert_unit(Unit::new_with_role(
                    UnitId::new(next_id),
                    FactionId::SideA,
                    format!("Occupancy blocker {next_id}"),
                    coordinate,
                    MovementProfile::ProvisionalGround,
                    UnitRole::Headquarters,
                ))
                .unwrap();
            next_id = next_id.saturating_add(1);
        }
    }

    fn settle_front_line_deployment(state: &mut GameState, order_id: FrontLineOrderId) {
        let mut stable_ticks = 0_u8;
        for _ in 0..512 {
            let work_before = state.front_line_reconciliation_work_count();
            state.advance_one_tick();
            let has_active_deployment = state.orders().any(|plan| {
                plan.status().is_active()
                    && matches!(
                        plan.source(),
                        MovementPlanSource::FrontLine { order_id: source, .. }
                            if source == order_id
                    )
            });
            if !has_active_deployment && state.front_line_reconciliation_work_count() == work_before
            {
                stable_ticks = stable_ticks.saturating_add(1);
                if stable_ticks == 3 {
                    return;
                }
            } else {
                stable_ticks = 0;
            }
        }
        panic!("frontline deployment did not reach a stable idle state");
    }

    fn assert_partition_integrity(
        partition: &FrontLineSectorPartition,
        expected_subordinates: &[FormationId],
    ) {
        assert_eq!(
            partition
                .sectors()
                .iter()
                .map(|sector| sector.direct_subordinate())
                .collect::<Vec<_>>(),
            expected_subordinates
        );
        let mut cursor = 0;
        let mut covered = Vec::new();
        for sector in partition.sectors().iter().copied() {
            assert_eq!(sector.frontage_start(), cursor);
            let positions = partition
                .positions_for_sector(sector)
                .expect("every sector range belongs to its partition");
            assert_eq!(positions.len(), sector.frontage_len());
            covered.extend_from_slice(positions);
            cursor = sector.frontage_end();
        }
        assert_eq!(cursor, partition.frontage_positions().len());
        assert_eq!(covered, partition.frontage_positions());
        assert_eq!(
            covered.iter().copied().collect::<BTreeSet<_>>().len(),
            covered.len(),
            "the contiguous sector ranges must cover each frontage position once"
        );
    }

    #[test]
    fn runtime_corps_frontage_scopes_each_subordinates_deployment() {
        let mut state = state();
        let corps = create_runtime_corps(&mut state);
        let edges = connected_boundary_chain_matching(&state, FactionId::SideA, 4, &|edges| {
            edges
                .iter()
                .map(|edge| edge.friendly())
                .collect::<BTreeSet<_>>()
                .len()
                >= 3
        });
        let order_id = create_front_line(&mut state, FactionId::SideA, corps, edges);
        let effective = state.effective_front_line(order_id);
        let partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &effective)
            .expect("a Corps frontline has a subordinate partition")
            .expect("the represented manoeuvre strength is valid");

        assert!(partition.frontage_positions().len() >= 3);
        assert_eq!(partition.sectors().len(), 2);
        assert_eq!(
            partition.sectors()[0].direct_subordinate(),
            FormationId::new(110)
        );
        assert_eq!(partition.sectors()[0].manoeuvre_battalion_count(), 9);
        assert_eq!(
            partition.sectors()[1].direct_subordinate(),
            FormationId::new(112)
        );
        assert_eq!(partition.sectors()[1].manoeuvre_battalion_count(), 3);
        assert!(partition.sectors()[0].frontage_len() > partition.sectors()[1].frontage_len());
        assert!(partition.sectors()[1].frontage_len() > 0);

        let subordinate_units = partition
            .sectors()
            .iter()
            .map(|sector| {
                (
                    sector.direct_subordinate(),
                    state
                        .effective_operational_manoeuvre_battalion_ids(sector.direct_subordinate())
                        .into_iter()
                        .collect::<BTreeSet<_>>(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let frontage_indices = partition
            .frontage_positions()
            .iter()
            .enumerate()
            .map(|(index, position)| (*position, index))
            .collect::<BTreeMap<_, _>>();
        let deployment = state.front_line_order(order_id).unwrap().deployment();
        assert_eq!(deployment.unit_ids().len(), 12);
        for assignment in deployment.assignments() {
            let sector = partition
                .sectors()
                .iter()
                .copied()
                .find(|sector| {
                    subordinate_units[&sector.direct_subordinate()].contains(&assignment.unit_id())
                })
                .expect("every assigned unit belongs to one direct subordinate");
            let position_index = frontage_indices[&assignment.target()];
            assert!(
                position_index >= sector.frontage_start() && position_index < sector.frontage_end(),
                "unit {} crossed from formation {} into another subordinate sector",
                assignment.unit_id(),
                sector.direct_subordinate()
            );
        }
    }

    #[test]
    fn two_divisions_and_independent_regiment_deploy_only_inside_weighted_sectors() {
        let mut state = state();
        let second_division = add_second_side_a_division(&mut state);
        let corps = match state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![
                FormationId::new(112),
                second_division,
                FormationId::new(110),
            ],
        }) {
            CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => corps_id,
            result => panic!("valid three-subordinate Corps expected, got {result:?}"),
        };
        let edges = connected_boundary_chain_matching(&state, FactionId::SideA, 3, &|edges| {
            let positions = edges
                .iter()
                .map(|edge| edge.friendly())
                .collect::<BTreeSet<_>>();
            positions.len() == 3
                && positions.iter().all(|position| {
                    state
                        .remaining_capacity(*position, FactionId::SideA)
                        .is_some_and(|capacity| capacity.value() == 4)
                })
        });
        let order_id = create_front_line(&mut state, FactionId::SideA, corps, edges);
        let effective = state.effective_front_line(order_id);
        let partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &effective)
            .unwrap()
            .unwrap();

        assert_eq!(sector_lengths(&partition), [1, 1, 1]);
        assert_eq!(
            partition
                .sectors()
                .iter()
                .map(|sector| (
                    sector.direct_subordinate(),
                    sector.manoeuvre_battalion_count()
                ))
                .collect::<Vec<_>>(),
            [
                (FormationId::new(110), 9),
                (FormationId::new(112), 3),
                (second_division, 9),
            ]
        );

        let deployment = state.front_line_order(order_id).unwrap().deployment();
        let frontage_indices = partition
            .frontage_positions()
            .iter()
            .enumerate()
            .map(|(index, position)| (*position, index))
            .collect::<BTreeMap<_, _>>();
        for sector in partition.sectors().iter().copied() {
            let child_units = state
                .effective_operational_manoeuvre_battalion_ids(sector.direct_subordinate())
                .into_iter()
                .collect::<BTreeSet<_>>();
            let assignments = deployment
                .assignments()
                .iter()
                .filter(|assignment| child_units.contains(&assignment.unit_id()))
                .collect::<Vec<_>>();
            assert!(
                !assignments.is_empty(),
                "each represented direct subordinate receives deployment responsibility"
            );
            assert!(assignments.iter().all(|assignment| {
                frontage_indices
                    .get(&assignment.target())
                    .is_some_and(|index| {
                        *index >= sector.frontage_start() && *index < sector.frontage_end()
                    })
            }));
        }
    }

    #[test]
    fn runtime_corps_short_front_keeps_zero_sector_subordinate_in_reserve() {
        let mut state = state();
        let corps = create_runtime_corps(&mut state);
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| {
                state
                    .map()
                    .get(edge.friendly())
                    .is_some_and(|tile| tile.is_traversable())
                    && state
                        .remaining_capacity(edge.friendly(), FactionId::SideA)
                        .is_some_and(|capacity| capacity.value() > 0)
            })
            .expect("the demonstration boundary has a usable short-front slot");
        let order_id = create_front_line(&mut state, FactionId::SideA, corps, vec![edge]);
        let effective = state.effective_front_line(order_id);
        let partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &effective)
            .expect("a Corps frontline has a subordinate partition")
            .expect("the represented manoeuvre strength is valid");

        assert_eq!(partition.frontage_positions(), [edge.friendly()]);
        assert_eq!(sector_lengths(&partition), [1, 0]);
        assert!(partition.sectors()[1].is_reserve());

        let division_units = state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(110))
            .into_iter()
            .collect::<BTreeSet<_>>();
        let reserve_units = state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(112))
            .into_iter()
            .collect::<BTreeSet<_>>();
        let deployment = state.front_line_order(order_id).unwrap().deployment();
        assert_eq!(deployment.unit_ids().len(), 12);
        assert!(!deployment.assignments().is_empty());
        assert!(deployment.assignments().iter().all(|assignment| {
            division_units.contains(&assignment.unit_id()) && assignment.target() == edge.friendly()
        }));
        assert!(
            deployment
                .assignments()
                .iter()
                .all(|assignment| !reserve_units.contains(&assignment.unit_id()))
        );
        assert!(reserve_units.iter().all(|unit_id| {
            !state.order(*unit_id).is_some_and(|plan| {
                plan.status().is_active()
                    && matches!(
                        plan.source(),
                        MovementPlanSource::FrontLine { order_id: source, .. }
                            if source == order_id
                    )
            })
        }));
    }

    #[test]
    fn runtime_corps_sector_cache_uses_only_focused_partition_inputs() {
        let mut state = state();
        let corps = create_runtime_corps(&mut state);
        let edges = connected_boundary_chain_matching(&state, FactionId::SideA, 4, &|edges| {
            edges
                .iter()
                .map(|edge| edge.friendly())
                .collect::<BTreeSet<_>>()
                .len()
                >= 3
        });
        let order_id = create_front_line(&mut state, FactionId::SideA, corps, edges.clone());
        settle_front_line_deployment(&mut state, order_id);
        let effective = state.effective_front_line(order_id);
        let expected_partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &effective)
            .unwrap()
            .unwrap();
        let expected_signature = state
            .front_line_subordinate_roster_signature(order_id)
            .unwrap();
        let recomputations = state.front_line_sector_partition_recomputation_count();
        let assignments = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .to_vec();
        let searches = state.front_line_route_search_count();

        let recovering = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .unit_ids()[0];
        let recovering_strength = state.unit(recovering).unwrap().strength();
        state
            .unit_mut_for_test(recovering)
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(80),
                recovering_strength,
                UnitDisposition::Active,
            );
        state
            .set_organisation_recovery_rules(OrganisationRecoveryRules {
                pulse_interval_ticks: 1,
                active_stationary_per_pulse: 4,
                moving_units_recover: true,
                ..OrganisationRecoveryRules::default()
            })
            .unwrap();
        let projection_recomputations = state.effective_front_line_recomputation_count();
        state.advance_one_tick();
        assert!(state.unit(recovering).unwrap().organisation() > Organisation::new(80));
        assert_eq!(
            state.front_line_sector_partition_recomputation_count(),
            recomputations,
            "Organisation-only recovery must not repartition structural Corps strength"
        );
        assert_eq!(
            state.effective_front_line_recomputation_count(),
            projection_recomputations,
            "a settled resolved line must retain its focused projection cache"
        );

        let mover = UnitId::new(2090);
        let destination = state
            .unit(mover)
            .unwrap()
            .position()
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|coordinate| {
                state.control_at(*coordinate)
                    == Some(TerritorialControl::Controlled(FactionId::SideB))
                    && state.occupants_at(*coordinate).is_empty()
                    && matches!(
                        crate::plan_route(
                            &state,
                            mover,
                            *coordinate,
                            crate::UNBOUNDED_ROUTE_HORIZON
                        ),
                        Ok(RoutePlan::Found(_))
                    )
            })
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: mover,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        for _ in 0..64 {
            state.advance_one_tick();
            if state.unit(mover).unwrap().position() == destination {
                break;
            }
        }
        assert_eq!(state.unit(mover).unwrap().position(), destination);
        assert_eq!(
            state.front_line_sector_partition_recomputation_count(),
            recomputations
        );
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments(),
            assignments
        );
        assert_eq!(state.front_line_route_search_count(), searches);
        assert_eq!(
            state
                .front_line_subordinate_sector_partition_for_effective(order_id, &effective)
                .unwrap()
                .unwrap(),
            expected_partition
        );

        let unrelated_position = state
            .control()
            .filter(|(coordinate, control)| {
                *control == TerritorialControl::Controlled(FactionId::SideB)
                    && state
                        .map()
                        .get(*coordinate)
                        .is_some_and(|tile| tile.is_traversable())
                    && state
                        .remaining_capacity(*coordinate, FactionId::SideB)
                        .is_some_and(|capacity| capacity.value() > 0)
            })
            .map(|(coordinate, _)| coordinate)
            .next()
            .unwrap();
        let manoeuvre_revision = state.manoeuvre_roster_revision();
        state
            .insert_unit(Unit::new(
                UnitId::new(99_003),
                FactionId::SideB,
                "Unrelated reserve battalion",
                unrelated_position,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        assert_eq!(state.manoeuvre_roster_revision(), manoeuvre_revision + 1);
        assert!(matches!(
            state.apply_command(&GameCommand::CreateCorps {
                issuing_faction: FactionId::SideB,
                subordinate_formations: vec![FormationId::new(210), FormationId::new(212)],
            }),
            CommandResult::CorpsCreation(CorpsCreationResult::Created { .. })
        ));
        state.advance_one_tick();
        assert_eq!(
            state.front_line_subordinate_roster_signature(order_id),
            Some(expected_signature)
        );
        assert_eq!(
            state.front_line_sector_partition_recomputation_count(),
            recomputations
        );

        let reference_coordinates = edges
            .iter()
            .flat_map(|edge| [edge.friendly(), edge.opposing()])
            .collect::<BTreeSet<_>>();
        let changed_control = state
            .control()
            .filter(|(coordinate, control)| {
                *control == TerritorialControl::Controlled(FactionId::SideB)
                    && !reference_coordinates.contains(coordinate)
                    && state.occupants_at(*coordinate).is_empty()
            })
            .map(|(coordinate, _)| coordinate)
            .next()
            .unwrap();
        state
            .set_control(changed_control, TerritorialControl::Neutral)
            .unwrap();
        state.advance_one_tick();
        assert_eq!(
            state.front_line_sector_partition_recomputation_count(),
            recomputations,
            "a projection generation with unchanged effective geometry reuses the partition"
        );

        let mut definition = state.oob().definition().clone();
        definition.operational_assignments.retain(|assignment| {
            assignment.assignee != FormationId::new(112) || assignment.operational_parent != corps
        });
        state.install_order_of_battle(definition).unwrap();
        assert_eq!(
            state.front_line_sector_partition_recomputation_count(),
            recomputations + 1
        );
        let effective = state.effective_front_line(order_id);
        let repartitioned = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &effective)
            .unwrap()
            .unwrap();
        assert_eq!(repartitioned.sectors().len(), 1);
        assert_eq!(
            repartitioned.sectors()[0].direct_subordinate(),
            FormationId::new(110)
        );
        assert_eq!(
            repartitioned.sectors()[0].frontage_len(),
            repartitioned.frontage_positions().len()
        );
    }

    #[test]
    fn runtime_corps_control_reprojection_repartitions_changed_effective_frontage() {
        let mut initial = state();
        let corps = create_runtime_corps(&mut initial);
        let mut observed = None;

        for edge in boundary_edges(&initial, FactionId::SideA) {
            let mut candidate = initial.clone();
            let order_id = create_front_line(&mut candidate, FactionId::SideA, corps, vec![edge]);
            let reference = candidate
                .front_line_order(order_id)
                .unwrap()
                .reference_edges()
                .to_vec();
            let before_effective = candidate.effective_front_line(order_id);
            let Some(Ok(before_partition)) = candidate
                .front_line_subordinate_sector_partition_for_effective(order_id, &before_effective)
            else {
                continue;
            };
            let recomputations = candidate.front_line_sector_partition_recomputation_count();
            candidate
                .set_control(
                    edge.opposing(),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
            assert_eq!(
                candidate.front_line_sector_partition_recomputation_count(),
                recomputations
            );
            candidate.advance_one_tick();
            let after_effective = candidate.effective_front_line(order_id);
            let Some(Ok(after_partition)) = candidate
                .front_line_subordinate_sector_partition_for_effective(order_id, &after_effective)
            else {
                continue;
            };
            if before_partition.frontage_positions() != after_partition.frontage_positions() {
                observed = Some((
                    candidate,
                    order_id,
                    reference,
                    before_partition,
                    after_partition,
                    recomputations,
                ));
                break;
            }
        }

        let Some((candidate, order_id, reference, before, after, recomputations)) = observed else {
            panic!("the demonstration boundary should provide a local Corps reprojection");
        };
        assert_ne!(before, after);
        assert_eq!(
            before
                .sectors()
                .iter()
                .map(|sector| sector.direct_subordinate())
                .collect::<Vec<_>>(),
            after
                .sectors()
                .iter()
                .map(|sector| sector.direct_subordinate())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            candidate.front_line_sector_partition_recomputation_count(),
            recomputations + 1
        );
        assert_eq!(
            candidate
                .front_line_order(order_id)
                .unwrap()
                .reference_edges(),
            reference
        );
    }

    #[test]
    fn runtime_corps_migration_preserves_weighted_sector_order_and_participation() {
        let mut state = state();
        let corps = match state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![
                FormationId::new(115),
                FormationId::new(112),
                FormationId::new(130),
                FormationId::new(110),
            ],
        }) {
            CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => corps_id,
            result => panic!("valid four-subordinate runtime Corps expected, got {result:?}"),
        };
        let reference = connected_boundary_chain_matching(&state, FactionId::SideA, 8, &|edges| {
            edges
                .iter()
                .map(|edge| edge.friendly())
                .collect::<BTreeSet<_>>()
                .len()
                >= 4
        });
        let order_id = create_front_line(&mut state, FactionId::SideA, corps, reference.clone());
        let before_effective = state.effective_front_line(order_id);
        let before_partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &before_effective)
            .expect("a runtime Corps exposes a sector partition")
            .expect("9+9+4+3 is a valid positive manoeuvre roster");
        let sector_order = before_partition
            .sectors()
            .iter()
            .map(|sector| sector.direct_subordinate())
            .collect::<Vec<_>>();
        let expected_strengths = BTreeMap::from([
            (FormationId::new(110), 9),
            (FormationId::new(130), 9),
            (FormationId::new(115), 4),
            (FormationId::new(112), 3),
        ]);
        assert_eq!(
            before_partition
                .sectors()
                .iter()
                .map(|sector| (
                    sector.direct_subordinate(),
                    sector.manoeuvre_battalion_count()
                ))
                .collect::<BTreeMap<_, _>>(),
            expected_strengths
        );
        assert_partition_integrity(&before_partition, &sector_order);
        let participants = state
            .front_line_order(order_id)
            .unwrap()
            .participating_formations()
            .to_vec();
        let generation = state.front_line_effective_generation(order_id).unwrap();

        let mut migrated = None;
        for coordinate in before_effective
            .edges()
            .into_iter()
            .flatten()
            .map(|edge| edge.opposing())
            .collect::<BTreeSet<_>>()
        {
            let mut candidate = state.clone();
            candidate
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
            candidate.advance_one_tick();
            let after_effective = candidate.effective_front_line(order_id);
            if after_effective.edges().is_some()
                && after_effective.edges() != before_effective.edges()
            {
                migrated = Some((candidate, after_effective));
                break;
            }
        }
        let Some((mut state, after_effective)) = migrated else {
            panic!("the demonstration boundary should provide a local runtime-Corps migration");
        };
        let after_partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &after_effective)
            .unwrap()
            .unwrap();
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .participating_formations(),
            participants
        );
        assert_eq!(
            after_partition
                .sectors()
                .iter()
                .map(|sector| (
                    sector.direct_subordinate(),
                    sector.manoeuvre_battalion_count()
                ))
                .collect::<BTreeMap<_, _>>(),
            expected_strengths
        );
        assert_partition_integrity(&after_partition, &sector_order);
        assert!(state.front_line_effective_generation(order_id).unwrap() > generation);
        assert_eq!(
            state.front_line_order(order_id).unwrap().reference_edges(),
            reference
        );

        let removed = FormationId::new(115);
        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: removed,
                participating: false,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet {
                participating: false,
                ..
            })
        ));
        let without_removed = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &after_effective)
            .unwrap()
            .unwrap();
        let remaining_sector_order = sector_order
            .iter()
            .copied()
            .filter(|formation| *formation != removed)
            .collect::<Vec<_>>();
        assert_partition_integrity(&without_removed, &remaining_sector_order);
        assert!(
            without_removed
                .sectors()
                .iter()
                .all(|sector| sector.direct_subordinate() != removed)
        );
        let removed_units = state
            .effective_operational_manoeuvre_battalion_ids(removed)
            .into_iter()
            .collect::<BTreeSet<_>>();
        assert!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .iter()
                .all(|unit_id| !removed_units.contains(unit_id))
        );

        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: removed,
                participating: true,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet {
                participating: true,
                ..
            })
        ));
        let restored = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &after_effective)
            .unwrap()
            .unwrap();
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .participating_formations(),
            participants
        );
        assert_partition_integrity(&restored, &sector_order);
        assert_eq!(
            restored
                .sectors()
                .iter()
                .map(|sector| (
                    sector.direct_subordinate(),
                    sector.manoeuvre_battalion_count()
                ))
                .collect::<BTreeMap<_, _>>(),
            expected_strengths
        );
        let deployment = state.front_line_order(order_id).unwrap().deployment();
        assert_eq!(
            deployment
                .unit_ids()
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len(),
            deployment.unit_ids().len(),
            "participation re-addition must not duplicate any claimed Battalion"
        );
    }

    fn captured_single_edge_fixture() -> (GameState, FrontLineOrderId, FrontLineEdge) {
        let initial = state();
        for edge in boundary_edges(&initial, FactionId::SideA) {
            let mut candidate = initial.clone();
            let order_id = create_front_line(
                &mut candidate,
                FactionId::SideA,
                FormationId::new(110),
                vec![edge],
            );
            candidate
                .set_control(
                    edge.opposing(),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
            let endpoints = edge.physical_edge().unwrap().endpoints();
            let current_endpoints = candidate
                .territorial_boundary(FactionId::SideA)
                .edges()
                .iter()
                .filter_map(|current| current.physical_edge())
                .flat_map(PhysicalBoundaryEdge::endpoints)
                .collect::<BTreeSet<_>>();
            if endpoints
                .iter()
                .all(|endpoint| current_endpoints.contains(endpoint))
                && candidate
                    .effective_front_line(order_id)
                    .edges()
                    .is_some_and(|effective| effective.len() > 1)
            {
                return (candidate, order_id, edge);
            }
        }
        panic!("the provisional boundary should contain a local one-hex wrap fixture");
    }

    #[test]
    fn ids_and_valid_boundaries_are_deterministic() {
        assert!(FrontLineOrderId::new(2) < FrontLineOrderId::new(10));
        let state = state();
        let edge = boundary_edges(&state, FactionId::SideA)[0];
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[edge]),
            Ok(vec![edge])
        );
        let connected = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|candidate| *candidate != edge && edges_continue(edge, *candidate))
            .unwrap();
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[edge, connected]),
            validate_front_line_edges(&state, FactionId::SideA, &[connected, edge])
        );
    }

    #[test]
    fn invalid_edges_and_disconnected_chains_are_rejected() {
        let state = state();
        let valid = boundary_edges(&state, FactionId::SideA);
        let non_adjacent = FrontLineEdge::new(
            MicroHexCoord::new(-2, 0),
            MicroHexCoord::new(2, 0),
            HexDirection::East,
        );
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[non_adjacent]),
            Err(FrontLineRejection::NonAdjacentCoordinates)
        );
        let same_owner = FrontLineEdge::new(
            MicroHexCoord::new(-2, 0),
            MicroHexCoord::new(-1, 0),
            HexDirection::East,
        );
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[same_owner]),
            Err(FrontLineRejection::OpposingSideControlledByOwner)
        );
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[valid[0], valid[0]]),
            Err(FrontLineRejection::DuplicateEdge)
        );
        let reversed = FrontLineEdge::new(
            valid[0].opposing(),
            valid[0].friendly(),
            HexDirection::ALL[(valid[0].direction() as usize + 3) % 6],
        );
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[valid[0], reversed]),
            Err(FrontLineRejection::FriendlySideNotControlled)
        );
        let disconnected = valid
            .iter()
            .copied()
            .find(|edge| {
                edge.friendly().distance_to(valid[0].friendly()) > 1
                    || edge.opposing().distance_to(valid[0].opposing()) > 1
            })
            .unwrap();
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[valid[0], disconnected]),
            Err(FrontLineRejection::DisconnectedChain)
        );
    }

    #[test]
    fn physical_edges_have_canonical_exact_endpoints_for_negative_coordinates() {
        let friendly = MicroHexCoord::new(-3, 2);
        let opposing = MicroHexCoord::new(-2, 2);
        let directed = FrontLineEdge::new(friendly, opposing, HexDirection::East);
        let reverse = FrontLineEdge::new(opposing, friendly, HexDirection::West);
        let physical = directed.physical_edge().unwrap();

        assert_eq!(physical, reverse.physical_edge().unwrap());
        assert_eq!(
            physical.endpoints(),
            [BoundaryEndpoint::new(-8, 2), BoundaryEndpoint::new(-7, 1)]
        );
        assert!(
            FrontLineEdge::new(friendly, opposing, HexDirection::NorthEast)
                .physical_edge()
                .is_none()
        );
    }

    #[test]
    fn exact_validation_rejects_parallel_edges_that_do_not_share_an_endpoint() {
        let mut state = state();
        state
            .set_control(
                MicroHexCoord::new(0, 1),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        let first = FrontLineEdge::new(
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            HexDirection::East,
        );
        let second = FrontLineEdge::new(
            MicroHexCoord::new(0, 1),
            MicroHexCoord::new(1, 1),
            HexDirection::East,
        );

        assert!(!edges_continue(first, second));
        assert_eq!(
            validate_front_line_edges(&state, FactionId::SideA, &[first, second]),
            Err(FrontLineRejection::DisconnectedChain)
        );
    }

    #[test]
    fn territorial_boundary_is_unique_oriented_and_distinguishes_absence_from_neutral() {
        let mut state = state();
        let neutral = MicroHexCoord::new(1, 0);
        state
            .set_control(neutral, TerritorialControl::Neutral)
            .unwrap();
        let boundary = state.territorial_boundary(FactionId::SideA);
        let mut identities = BTreeSet::new();

        assert!(!boundary.is_empty());
        assert_eq!(boundary.owning_faction(), FactionId::SideA);
        for edge in boundary.edges() {
            assert_eq!(
                state.control_at(edge.friendly()),
                Some(TerritorialControl::Controlled(FactionId::SideA))
            );
            assert!(state.control_at(edge.opposing()).is_some());
            assert_ne!(
                state.control_at(edge.opposing()),
                Some(TerritorialControl::Controlled(FactionId::SideA))
            );
            assert!(identities.insert(edge.physical_edge().unwrap()));
        }
        assert!(
            boundary
                .edges()
                .iter()
                .any(|edge| edge.opposing() == neutral)
        );
    }

    #[test]
    fn sector_anchors_and_initial_effective_geometry_are_deterministic() {
        let mut first = state();
        let mut second = first.clone();
        let reference = connected_boundary_chain(&first, FactionId::SideA, 3);
        let reverse = reference.iter().rev().copied().collect::<Vec<_>>();
        let first_id = create_front_line(
            &mut first,
            FactionId::SideA,
            FormationId::new(110),
            reference.clone(),
        );
        let second_id = create_front_line(
            &mut second,
            FactionId::SideA,
            FormationId::new(110),
            reverse,
        );
        let first_order = first.front_line_order(first_id).unwrap();
        let second_order = second.front_line_order(second_id).unwrap();

        assert_eq!(first_order.edges(), reference);
        assert_eq!(first_order.sector_intent(), second_order.sector_intent());
        assert_ne!(
            first_order.sector_intent().start_anchor(),
            first_order.sector_intent().end_anchor()
        );
        assert_eq!(
            first.effective_front_line(first_id),
            second.effective_front_line(second_id)
        );
        assert_eq!(
            first.effective_front_line(first_id).edges(),
            Some(reference.as_slice())
        );
        assert!(
            second
                .effective_front_line(second_id)
                .edges()
                .unwrap()
                .iter()
                .all(|edge| {
                    second.control_at(edge.friendly())
                        == Some(TerritorialControl::Controlled(FactionId::SideA))
                })
        );
    }

    #[test]
    fn local_capture_reprojects_without_rewriting_reference_intent() {
        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(112),
            reference.clone(),
        );
        let order_revision = state.front_line_order(order_id).unwrap().revision();
        let captured = reference[reference.len() / 2].opposing();

        state
            .set_control(captured, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        let result = state.effective_front_line(order_id);
        let effective = result.edges().expect("local advance should reproject");

        assert_ne!(effective, reference);
        assert!(
            effective
                .windows(2)
                .all(|pair| edges_continue(pair[0], pair[1]))
        );
        assert!(effective.iter().all(|edge| {
            state.control_at(edge.friendly())
                == Some(TerritorialControl::Controlled(FactionId::SideA))
                && state.control_at(edge.opposing())
                    != Some(TerritorialControl::Controlled(FactionId::SideA))
        }));
        assert_eq!(state.front_line_order(order_id).unwrap().edges(), reference);
        assert_eq!(
            state.front_line_order(order_id).unwrap().revision(),
            order_revision
        );
    }

    #[test]
    fn local_retreat_follows_the_retained_seed_without_rewriting_authored_intent() {
        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            reference.clone(),
        );
        let authored_revision = state.front_line_order(order_id).unwrap().revision();
        let captured = reference[reference.len() / 2].opposing();
        let prior_control = state.control_at(captured).unwrap();

        state
            .set_control(captured, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        state.advance_one_tick();
        let advanced = state
            .committed_effective_front_line_result(order_id)
            .and_then(EffectiveFrontLineResult::edges)
            .expect("the local advance should commit a last-valid effective seed")
            .to_vec();
        assert_ne!(advanced, reference);

        state.set_control(captured, prior_control).unwrap();
        state.advance_one_tick();
        let retreated = state
            .committed_effective_front_line_result(order_id)
            .and_then(EffectiveFrontLineResult::edges)
            .expect("restoring the coherent local boundary should remain resolved");
        assert_ne!(retreated, advanced);
        assert!(
            retreated
                .windows(2)
                .all(|pair| edges_continue(pair[0], pair[1]))
        );
        assert!(retreated.iter().all(|edge| {
            state.control_at(edge.friendly())
                == Some(TerritorialControl::Controlled(FactionId::SideA))
                && state.control_at(edge.opposing())
                    != Some(TerritorialControl::Controlled(FactionId::SideA))
        }));
        let order = state.front_line_order(order_id).unwrap();
        assert_eq!(order.reference_edges(), reference);
        assert_eq!(order.revision(), authored_revision);
        assert!(!order.deployment().is_unresolved());
        assert!(order.deployment().assignments().iter().all(|assignment| {
            state.control_at(assignment.target())
                == Some(TerritorialControl::Controlled(FactionId::SideA))
        }));
        assert!(
            state
                .orders()
                .filter(|plan| {
                    matches!(
                        plan.source(),
                        MovementPlanSource::FrontLine { order_id: source, .. } if source == order_id
                    )
                })
                .all(|plan| {
                    plan.remaining_path().iter().all(|coordinate| {
                        state.control_at(*coordinate)
                            == Some(TerritorialControl::Controlled(FactionId::SideA))
                    })
                })
        );
        assert!(state.destination_intents().count() == 0);
        assert!(
            state
                .combats()
                .all(|combat| combat.status() != CombatStatus::Active)
        );
    }

    #[test]
    fn a_local_control_change_can_move_only_one_endpoint_without_a_distant_jump() {
        let initial = state();
        let reference = connected_boundary_chain(&initial, FactionId::SideA, 4);
        let reference_anchors = exact_chain_anchors(&reference).unwrap();
        let mut authored = initial.clone();
        let order_id = create_front_line(
            &mut authored,
            FactionId::SideA,
            FormationId::new(110),
            reference.clone(),
        );
        let authored_revision = authored.front_line_order(order_id).unwrap().revision();
        let nearby_coordinates = authored
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .filter(|coordinate| {
                reference.iter().any(|edge| {
                    coordinate.distance_to(edge.friendly()) <= 2
                        || coordinate.distance_to(edge.opposing()) <= 2
                })
            })
            .collect::<Vec<_>>();
        let mut observed = None;

        for coordinate in nearby_coordinates {
            let Some(prior_control) = authored.control_at(coordinate) else {
                continue;
            };
            let changed_control =
                if prior_control == TerritorialControl::Controlled(FactionId::SideA) {
                    TerritorialControl::Controlled(FactionId::SideB)
                } else {
                    TerritorialControl::Controlled(FactionId::SideA)
                };
            let mut candidate = authored.clone();
            candidate.set_control(coordinate, changed_control).unwrap();
            let result = candidate.effective_front_line(order_id);
            let Some(effective) = result.edges() else {
                continue;
            };
            let Ok(effective_anchors) = exact_chain_anchors(effective) else {
                continue;
            };
            let start_changed = effective_anchors.0 != reference_anchors.0;
            let end_changed = effective_anchors.1 != reference_anchors.1;
            if start_changed ^ end_changed {
                observed = Some((candidate, effective.to_vec(), effective_anchors));
                break;
            }
        }

        let Some((candidate, effective, effective_anchors)) = observed else {
            panic!("the demonstration boundary should expose a one-endpoint local reprojection");
        };
        assert_ne!(effective, reference);
        let changed_displacement = if effective_anchors.0 != reference_anchors.0 {
            reference_anchors.0.distance_squared(effective_anchors.0)
        } else {
            reference_anchors.1.distance_squared(effective_anchors.1)
        };
        assert!(
            changed_displacement
                <= FrontLineProjectionPolicy::PROVISIONAL.maximum_local_endpoint_displacement()
        );
        let reference_physical = reference
            .iter()
            .map(|edge| edge.physical_edge().unwrap())
            .collect::<Vec<_>>();
        assert!(effective.iter().all(|edge| {
            let physical = edge.physical_edge().unwrap();
            reference_physical.iter().any(|reference| {
                physical.midpoint_distance_squared(*reference)
                    <= FrontLineProjectionPolicy::PROVISIONAL.maximum_local_deviation()
            })
        }));
        assert!(
            effective
                .windows(2)
                .all(|pair| edges_continue(pair[0], pair[1]))
        );
        assert_eq!(
            candidate
                .front_line_order(order_id)
                .unwrap()
                .reference_edges(),
            reference
        );
        assert_eq!(
            candidate.front_line_order(order_id).unwrap().revision(),
            authored_revision
        );
    }

    #[test]
    fn seeded_projection_follows_an_accumulated_salient_without_rewriting_authored_intent() {
        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 5);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            reference.clone(),
        );
        let reference_physical = reference
            .iter()
            .map(|edge| edge.physical_edge().unwrap())
            .collect::<Vec<_>>();
        let mut seed = reference.clone();

        for _ in 0..6 {
            let captured = seed
                .iter()
                .copied()
                .filter(|edge| {
                    state.control_at(edge.opposing())
                        != Some(TerritorialControl::Controlled(FactionId::SideA))
                })
                .max_by_key(|edge| {
                    let physical = edge.physical_edge().unwrap();
                    reference_physical
                        .iter()
                        .map(|reference| physical.midpoint_distance_squared(*reference))
                        .min()
                        .unwrap()
                })
                .expect("the advancing salient retains an opposing boundary cell")
                .opposing();
            state
                .set_control(captured, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
            seed = state
                .effective_front_line_with_seed(
                    order_id,
                    FrontLineProjectionPolicy::PROVISIONAL,
                    Some(&seed),
                )
                .edges()
                .expect("each one-cell advance remains inside the local elastic bound")
                .to_vec();
        }

        let seed_physical = seed
            .iter()
            .map(|edge| edge.physical_edge().unwrap())
            .collect::<Vec<_>>();
        let (_, maximum_authored_deviation) =
            projection_deviation(&seed_physical, &reference_physical).unwrap();
        assert!(
            maximum_authored_deviation > BoundaryDeviation::new(256),
            "the accumulated salient remained at authored deviation {}",
            maximum_authored_deviation.value()
        );
        assert_eq!(
            state.front_line_order(order_id).unwrap().reference_edges(),
            reference
        );
    }

    #[test]
    fn seeded_projection_rejects_a_reversed_seed_orientation() {
        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            reference.clone(),
        );
        let reversed = reference.iter().rev().copied().collect::<Vec<_>>();

        assert_eq!(
            state
                .effective_front_line_with_seed(
                    order_id,
                    FrontLineProjectionPolicy::PROVISIONAL,
                    Some(&reversed),
                )
                .unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::InvalidEffectiveSeedTopology)
        );
    }

    #[test]
    fn focused_control_invalidation_reprojects_both_opposing_lines_only() {
        let mut state = state();
        let side_a_edges =
            connected_boundary_chain_matching(&state, FactionId::SideA, 3, &|edges| {
                edges.iter().all(|edge| {
                    state.control_at(edge.opposing())
                        == Some(TerritorialControl::Controlled(FactionId::SideB))
                })
            });
        let changed_coordinate = side_a_edges[side_a_edges.len() / 2].opposing();
        let side_b_edges = side_a_edges
            .iter()
            .rev()
            .map(|edge| {
                FrontLineEdge::new(
                    edge.opposing(),
                    edge.friendly(),
                    HexDirection::ALL[(edge.direction() as usize + 3) % 6],
                )
            })
            .collect::<Vec<_>>();
        assert!(
            validate_front_line_edges(&state, FactionId::SideB, &side_b_edges).is_ok(),
            "the opposing order uses the same physical frontier with reverse orientation"
        );
        let distant_edges =
            connected_boundary_chain_matching(&state, FactionId::SideA, 3, &|edges| {
                edges.iter().all(|edge| {
                    edge.friendly().distance_to(changed_coordinate) >= 8
                        && edge.opposing().distance_to(changed_coordinate) >= 8
                })
            });

        let side_a_order = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            side_a_edges.clone(),
        );
        let side_b_order = create_front_line(
            &mut state,
            FactionId::SideB,
            FormationId::new(202),
            side_b_edges,
        );
        let distant_order = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(112),
            distant_edges,
        );
        assert!(state.front_line_projection_affected_by_control_coordinate(
            side_a_order,
            changed_coordinate
        ));
        assert!(state.front_line_projection_affected_by_control_coordinate(
            side_b_order,
            changed_coordinate
        ));
        assert!(!state.front_line_projection_affected_by_control_coordinate(
            distant_order,
            changed_coordinate
        ));

        let side_a_revision = state.front_line_projection_revision(side_a_order).unwrap();
        let side_b_revision = state.front_line_projection_revision(side_b_order).unwrap();
        let distant_revision = state.front_line_projection_revision(distant_order).unwrap();
        let distant_effective = state.effective_front_line(distant_order);
        let distant_deployment_revision = state
            .front_line_order(distant_order)
            .unwrap()
            .deployment()
            .revision();
        let recomputations = state.effective_front_line_recomputation_count();

        state
            .set_control(
                changed_coordinate,
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        assert_eq!(
            state.front_line_projection_revision(side_a_order),
            Some(side_a_revision + 1)
        );
        assert_eq!(
            state.front_line_projection_revision(side_b_order),
            Some(side_b_revision + 1)
        );
        assert_eq!(
            state.front_line_projection_revision(distant_order),
            Some(distant_revision)
        );

        state.advance_one_tick();

        assert_eq!(
            state.effective_front_line_recomputation_count(),
            recomputations + 2,
            "only the two opposing orders in the changed corridor reproject"
        );
        assert_eq!(state.effective_front_line(distant_order), distant_effective);
        assert_eq!(
            state
                .front_line_order(distant_order)
                .unwrap()
                .deployment()
                .revision(),
            distant_deployment_revision
        );

        let authored_physical = side_a_edges
            .iter()
            .map(|edge| edge.physical_edge().unwrap())
            .collect::<Vec<_>>();
        let mut prior_a = state.effective_front_line(side_a_order);
        let mut prior_b = state.effective_front_line(side_b_order);
        let mut prior_a_generation = state.front_line_effective_generation(side_a_order).unwrap();
        let mut prior_b_generation = state.front_line_effective_generation(side_b_order).unwrap();
        let mut prior_recomputations = state.effective_front_line_recomputation_count();
        for _ in 0..2 {
            let captured = prior_a
                .edges()
                .into_iter()
                .flatten()
                .copied()
                .filter(|edge| {
                    state.control_at(edge.opposing())
                        != Some(TerritorialControl::Controlled(FactionId::SideA))
                })
                .max_by_key(|edge| {
                    let physical = edge.physical_edge().unwrap();
                    authored_physical
                        .iter()
                        .map(|reference| physical.midpoint_distance_squared(*reference))
                        .min()
                        .unwrap()
                })
                .expect("the local several-cell advance retains an opposing boundary")
                .opposing();
            let a_revision = state.front_line_projection_revision(side_a_order).unwrap();
            let b_revision = state.front_line_projection_revision(side_b_order).unwrap();
            let distant_revision = state.front_line_projection_revision(distant_order).unwrap();
            state
                .set_control(captured, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
            assert_eq!(
                state.front_line_projection_revision(side_a_order),
                Some(a_revision + 1)
            );
            assert_eq!(
                state.front_line_projection_revision(side_b_order),
                Some(b_revision + 1)
            );
            assert_eq!(
                state.front_line_projection_revision(distant_order),
                Some(distant_revision)
            );
            state.advance_one_tick();

            let next_a = state.effective_front_line(side_a_order);
            let next_b = state.effective_front_line(side_b_order);
            assert_ne!(next_a, prior_a);
            assert_ne!(next_b, prior_b);
            assert!(next_a.edges().is_some_and(|edges| edges.iter().all(|edge| {
                state.control_at(edge.friendly())
                    == Some(TerritorialControl::Controlled(FactionId::SideA))
            })));
            assert!(next_b.edges().is_some_and(|edges| edges.iter().all(|edge| {
                state.control_at(edge.friendly())
                    == Some(TerritorialControl::Controlled(FactionId::SideB))
            })));
            let next_a_generation = state.front_line_effective_generation(side_a_order).unwrap();
            let next_b_generation = state.front_line_effective_generation(side_b_order).unwrap();
            assert!(next_a_generation > prior_a_generation);
            assert!(next_b_generation > prior_b_generation);
            assert_eq!(
                state.effective_front_line_recomputation_count(),
                prior_recomputations + 2,
                "each local step rebuilds only the two opposing focused projections"
            );
            assert_eq!(state.effective_front_line(distant_order), distant_effective);
            assert_eq!(
                state
                    .front_line_order(distant_order)
                    .unwrap()
                    .deployment()
                    .revision(),
                distant_deployment_revision
            );
            prior_a = next_a;
            prior_b = next_b;
            prior_a_generation = next_a_generation;
            prior_b_generation = next_b_generation;
            prior_recomputations += 2;
        }
    }

    #[test]
    fn one_factions_unresolved_line_does_not_force_the_other_faction_unresolved() {
        let mut state = state();
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Neutral)
                .unwrap();
        }
        let side_a_friendly = MicroHexCoord::new(0, 0);
        let side_a_opposing = MicroHexCoord::new(1, 0);
        let side_b_friendly = MicroHexCoord::new(0, 6);
        let side_b_opposing = MicroHexCoord::new(1, 6);
        state
            .set_control(
                side_a_friendly,
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        state
            .set_control(
                side_b_friendly,
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        state.advance_one_tick();

        let side_a_edge = FrontLineEdge::new(side_a_friendly, side_a_opposing, HexDirection::East);
        let side_b_edge = FrontLineEdge::new(side_b_friendly, side_b_opposing, HexDirection::East);
        let side_a_order = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(112),
            vec![side_a_edge],
        );
        let side_b_order = create_front_line(
            &mut state,
            FactionId::SideB,
            FormationId::new(212),
            vec![side_b_edge],
        );
        let side_b_before = state.effective_front_line(side_b_order);
        assert_eq!(side_b_before.edges(), Some(&[side_b_edge][..]));
        let side_b_projection_revision =
            state.front_line_projection_revision(side_b_order).unwrap();
        let side_b_deployment_revision = state
            .front_line_order(side_b_order)
            .unwrap()
            .deployment()
            .revision();
        assert!(
            !state.front_line_projection_affected_by_control_coordinate(
                side_b_order,
                side_a_friendly,
            )
        );

        state
            .set_control(
                side_a_friendly,
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        assert!(state.effective_front_line(side_a_order).edges().is_none());
        assert_eq!(state.effective_front_line(side_b_order), side_b_before);
        assert_eq!(
            state.front_line_projection_revision(side_b_order),
            Some(side_b_projection_revision),
            "the distinct Side B responsibility must not be invalidated"
        );

        state.advance_one_tick();
        assert!(matches!(
            state.committed_effective_front_line_result(side_a_order),
            Some(EffectiveFrontLineResult::Unresolved { .. })
        ));
        assert!(
            state
                .front_line_order(side_a_order)
                .unwrap()
                .deployment()
                .is_unresolved()
        );
        assert!(matches!(
            state.committed_effective_front_line_result(side_b_order),
            Some(EffectiveFrontLineResult::Resolved { .. })
        ));
        assert!(
            !state
                .front_line_order(side_b_order)
                .unwrap()
                .deployment()
                .is_unresolved()
        );
        assert_eq!(
            state
                .front_line_order(side_b_order)
                .unwrap()
                .deployment()
                .revision(),
            side_b_deployment_revision
        );
        let recomputations = state.effective_front_line_recomputation_count();
        assert_eq!(state.effective_front_line(side_b_order), side_b_before);
        assert_eq!(
            state.effective_front_line_recomputation_count(),
            recomputations,
            "reading the unaffected opposing line must retain its focused cache"
        );
    }

    #[test]
    fn adjacent_captures_reproject_coherently_and_reproduce_exactly() {
        let mut first = state();
        let reference = connected_boundary_chain(&first, FactionId::SideA, 3);
        let order_id = create_front_line(
            &mut first,
            FactionId::SideA,
            FormationId::new(110),
            reference.clone(),
        );
        for coordinate in reference.iter().map(|edge| edge.opposing()) {
            first
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        let second = first.clone();
        let first_result = first.effective_front_line(order_id);
        let second_result = second.effective_front_line(order_id);

        assert_eq!(first_result, second_result);
        let effective = first_result
            .edges()
            .expect("adjacent captures should retain a local boundary sector");
        assert!(!effective.is_empty());
        assert!(
            effective
                .windows(2)
                .all(|pair| edges_continue(pair[0], pair[1]))
        );
        assert_eq!(first.front_line_order(order_id).unwrap().edges(), reference);
    }

    #[test]
    fn projection_policy_is_validated_and_strict_limits_fail_closed() {
        assert_eq!(FrontLineProjectionPolicy::PROVISIONAL.validate(), Ok(()));
        assert_eq!(PROTOTYPE_FRONT_LINE_LOCAL_DISPLACEMENT_MICRO_HEXES, 4);
        assert_eq!(
            PROTOTYPE_FRONT_LINE_AUTHORED_TANGENTIAL_DISPLACEMENT_MICRO_HEXES,
            8
        );
        assert_eq!(
            FrontLineProjectionPolicy::PROVISIONAL.maximum_local_endpoint_displacement(),
            BoundaryDisplacement::new(192)
        );
        assert_eq!(
            FrontLineProjectionPolicy::PROVISIONAL.maximum_local_deviation(),
            BoundaryDeviation::new(768)
        );
        assert_eq!(
            FrontLineProjectionPolicy::PROVISIONAL.maximum_authored_tangential_displacement(),
            BoundaryDisplacement::new(768)
        );
        let invalid = FrontLineProjectionPolicy::new(
            FrontLineProjectionPolicyVersion::CURRENT,
            BoundaryDisplacement::new(0),
            BoundaryDisplacement::new(0),
            BoundaryDeviation::new(0),
            0,
            FrontLineProjectionTieBreak::LexicographicEdgeSequence,
        );
        assert_eq!(
            invalid.validate(),
            Err(FrontLineProjectionPolicyError::ZeroEffectiveLengthMultiplier)
        );

        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 1);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            reference,
        );
        let invalid_result = state.effective_front_line_with_policy(order_id, invalid);
        assert_eq!(
            invalid_result.unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::InvalidProjectionPolicy(
                FrontLineProjectionPolicyError::ZeroEffectiveLengthMultiplier
            ))
        );
    }

    #[test]
    fn authored_sector_leash_allows_forward_migration_but_blocks_tangential_drift() {
        let authored_start = BoundaryEndpoint::new(0, 0);
        let authored_end = BoundaryEndpoint::new(30, 10);
        let maximum =
            FrontLineProjectionPolicy::PROVISIONAL.maximum_authored_tangential_displacement();

        assert!(remains_in_authored_sector(
            authored_start,
            authored_end,
            BoundaryEndpoint::new(10, -10),
            BoundaryEndpoint::new(40, 0),
            maximum,
        ));
        assert!(remains_in_authored_sector(
            authored_start,
            authored_end,
            BoundaryEndpoint::new(24, 8),
            BoundaryEndpoint::new(54, 18),
            maximum,
        ));
        assert!(!remains_in_authored_sector(
            authored_start,
            authored_end,
            BoundaryEndpoint::new(27, 9),
            BoundaryEndpoint::new(57, 19),
            maximum,
        ));
        assert!(!remains_in_authored_sector(
            authored_start,
            authored_end,
            authored_end,
            authored_start,
            maximum,
        ));
    }

    #[test]
    fn strict_projection_corridor_and_implausible_length_have_typed_failures() {
        let (state, order_id, _) = captured_single_edge_fixture();
        let deviation_policy = FrontLineProjectionPolicy::new(
            FrontLineProjectionPolicyVersion::CURRENT,
            BoundaryDisplacement::new(0),
            BoundaryDisplacement::new(0),
            BoundaryDeviation::new(0),
            6,
            FrontLineProjectionTieBreak::LexicographicEdgeSequence,
        );
        assert_eq!(
            state
                .effective_front_line_with_policy(order_id, deviation_policy)
                .unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearStartAnchor)
        );

        let length_policy = FrontLineProjectionPolicy::new(
            FrontLineProjectionPolicyVersion::CURRENT,
            BoundaryDisplacement::new(0),
            BoundaryDisplacement::new(0),
            BoundaryDeviation::new(u128::MAX),
            1,
            FrontLineProjectionTieBreak::LexicographicEdgeSequence,
        );
        assert!(matches!(
            state
                .effective_front_line_with_policy(order_id, length_policy)
                .unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::ImplausibleEffectiveLength {
                shortest,
                maximum: 1,
            }) if shortest > 1
        ));
    }

    #[test]
    fn disconnected_current_boundaries_are_unresolved() {
        let mut state = state();
        let reference = connected_boundary_chain_matching(&state, FactionId::SideA, 5, &|chain| {
            chain
                .first()
                .zip(chain.last())
                .is_some_and(|(first, last)| first.friendly().distance_to(last.friendly()) > 1)
        });
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            reference.clone(),
        );
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideB))
                .unwrap();
        }
        for coordinate in [
            reference.first().unwrap().friendly(),
            reference.last().unwrap().friendly(),
        ] {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        let strict_anchors = FrontLineProjectionPolicy::new(
            FrontLineProjectionPolicyVersion::CURRENT,
            BoundaryDisplacement::new(0),
            BoundaryDisplacement::new(0),
            BoundaryDeviation::new(u128::MAX),
            u16::MAX,
            FrontLineProjectionTieBreak::LexicographicEdgeSequence,
        );

        assert_eq!(
            state
                .effective_front_line_with_policy(order_id, strict_anchors)
                .unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath)
        );
    }

    #[test]
    fn vanished_local_boundary_never_jumps_to_a_distant_sector() {
        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 1);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            reference,
        );
        let far = MicroHexCoord::new(10, 0);
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .set_control(far, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        let result = state.effective_front_line(order_id);

        assert_eq!(
            result.unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedStart)
        );
    }

    #[test]
    fn missing_boundary_and_unknown_order_have_typed_unresolved_results() {
        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 1);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            reference,
        );
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }

        assert_eq!(
            state.effective_front_line(order_id).unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedStart)
        );
        assert_eq!(
            state
                .effective_front_line(FrontLineOrderId::new(u64::MAX))
                .unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::OrderNotFound)
        );
    }

    #[test]
    fn effective_front_line_uses_lexicographic_tie_break_for_equal_real_boundary_paths() {
        let mut state = state();
        let friendly = MicroHexCoord::new(0, 0);
        let opposing = MicroHexCoord::new(1, 0);
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideB))
                .unwrap();
        }
        state
            .set_control(friendly, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        let reference = FrontLineEdge::new(friendly, opposing, HexDirection::East);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            vec![reference],
        );

        // Capturing the opposing cell removes the reference edge and leaves a
        // symmetric two-cell island. Its current boundary has two five-edge
        // paths between the unchanged reference endpoints.
        state
            .set_control(opposing, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        let order = state.front_line_order(order_id).unwrap();
        let policy = FrontLineProjectionPolicy::new(
            FrontLineProjectionPolicyVersion::CURRENT,
            BoundaryDisplacement::new(0),
            BoundaryDisplacement::new(0),
            BoundaryDeviation::new(u128::MAX),
            6,
            FrontLineProjectionTieBreak::LexicographicEdgeSequence,
        );
        let graph = BoundaryGraph::new(state.territorial_boundary(FactionId::SideA)).unwrap();
        let AnchorCandidates::Within(start_candidates) = graph.anchor_candidates(
            order.sector_intent().start_anchor(),
            policy.maximum_start_anchor_displacement(),
        ) else {
            panic!("the current boundary should retain the exact start anchor");
        };
        let AnchorCandidates::Within(end_candidates) = graph.anchor_candidates(
            order.sector_intent().end_anchor(),
            policy.maximum_end_anchor_displacement(),
        ) else {
            panic!("the current boundary should retain the exact end anchor");
        };
        let mut alternatives = graph.candidate_paths(&start_candidates, &end_candidates);
        let reference_physical = [reference.physical_edge().unwrap()];
        for alternative in &mut alternatives {
            let (total, maximum) =
                projection_deviation(&alternative.identities, &reference_physical).unwrap();
            alternative.reference_deviation = total;
            alternative.maximum_reference_deviation = maximum;
        }
        alternatives.sort_by(|first, second| first.edges.cmp(&second.edges));

        assert_eq!(alternatives.len(), 2);
        assert_eq!(alternatives[0].edges.len(), 5);
        assert_eq!(
            alternatives[0].endpoint_displacement,
            alternatives[1].endpoint_displacement
        );
        assert_eq!(
            alternatives[0].reference_deviation,
            alternatives[1].reference_deviation
        );
        assert_eq!(
            alternatives[0].edges.len().abs_diff(1),
            alternatives[1].edges.len().abs_diff(1)
        );
        assert_eq!(alternatives[0].edges.len(), alternatives[1].edges.len());
        assert!(alternatives[0].edges < alternatives[1].edges);

        assert_eq!(
            state.effective_front_line_with_policy(order_id, policy),
            EffectiveFrontLineResult::Resolved {
                order_id,
                edges: alternatives[0].edges.clone(),
            }
        );
    }

    #[test]
    fn create_replace_delete_and_formation_authority_are_explicit() {
        let mut state = state();
        let edges = boundary_edges(&state, FactionId::SideA);
        let edge = edges[0];
        for formation in [
            FormationId::new(100),
            FormationId::new(102),
            FormationId::new(110),
        ] {
            let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: formation,
                edges: vec![edge],
            });
            assert!(matches!(
                result,
                CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
            ));
        }
        let wrong_faction = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideB,
            commanding_formation: FormationId::new(112),
            edges: vec![edge],
        });
        assert_eq!(
            wrong_faction,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
                FrontLineRejection::WrongFaction
            ))
        );
        let ineligible = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(111),
            edges: vec![edge],
        });
        assert_eq!(
            ineligible,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
                FrontLineRejection::FormationNotIndependentlyCommandable
            ))
        );
        let order_id = state
            .front_line_orders()
            .find(|order| order.commanding_formation() == FormationId::new(110))
            .unwrap()
            .id();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: FactionId::SideA,
                order_id,
                edges: vec![edge],
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
        ));
        assert_eq!(
            state.apply_command(&GameCommand::DeleteFrontLineOrder {
                issuing_faction: FactionId::SideA,
                order_id,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::Deleted { order_id })
        );
        assert!(state.front_line_order(order_id).is_none());
        assert_eq!(
            state.oob().formation(FormationId::new(110)).unwrap().kind(),
            FormationKind::Division
        );
    }

    #[test]
    fn identical_reference_replacement_does_not_change_order_revision() {
        let mut state = state();
        let edge = boundary_edges(&state, FactionId::SideA)[0];
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            vec![edge],
        );
        let revision = state.front_line_order(order_id).unwrap().revision();
        let global_revision = state.front_line_revision();

        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: FactionId::SideA,
                order_id,
                edges: vec![edge],
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
        ));
        assert_eq!(
            state.front_line_order(order_id).unwrap().revision(),
            revision
        );
        assert_eq!(state.front_line_revision(), global_revision);
    }

    #[test]
    fn future_ad_hoc_kind_uses_the_same_capability_and_command_node_rule() {
        let coordinate = MicroHexCoord::new(-1, 0);
        let mut state =
            GameState::new(generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap());
        let hq = Unit::new_with_role(
            UnitId::new(9000),
            FactionId::SideA,
            "Test command host",
            coordinate,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        );
        state.insert_unit(hq).unwrap();
        state
            .insert_unit(Unit::new(
                UnitId::new(9001),
                FactionId::SideA,
                "Ad hoc battalion",
                coordinate,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let formation = FormationRecord::new(
            FormationId::new(900),
            FormationKind::AdHocGroup,
            FactionId::SideA,
            "Future ad hoc command",
            None,
            0,
            None,
            Some(UnitId::new(9000)),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        let leaf = FormationRecord::new(
            FormationId::new(901),
            FormationKind::BattalionFormation,
            FactionId::SideA,
            "Ad hoc battalion leaf",
            Some(FormationId::new(900)),
            0,
            Some(UnitId::new(9001)),
            None,
            true,
        );
        state
            .install_order_of_battle(OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations: vec![formation, leaf],
                operational_assignments: Vec::new(),
            })
            .unwrap();
        assert_eq!(
            validate_owner(&state, FormationId::new(900), FactionId::SideA),
            Ok(())
        );
        let opposing = MicroHexCoord::new(0, 0);
        state
            .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(900),
            vec![FrontLineEdge::new(coordinate, opposing, HexDirection::East)],
        );
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .map(|assignment| assignment.unit_id())
                .collect::<Vec<_>>(),
            vec![UnitId::new(9001)]
        );
    }

    #[test]
    fn identical_command_stream_reproduces_control_and_front_lines() {
        let mut first = state();
        let mut second = first.clone();
        let edge = boundary_edges(&first, FactionId::SideA)[0];
        let command = GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        };
        assert_eq!(
            first.apply_command(&command),
            second.apply_command(&command)
        );
        assert_eq!(first, second);
    }

    #[test]
    fn creation_assigns_effective_subordinates_without_limiting_line_length() {
        let mut state = state();
        let reference = connected_boundary_chain(&state, FactionId::SideA, 6);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(112),
            reference.clone(),
        );
        let order = state.front_line_order(order_id).unwrap();
        let assigned = order
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| assignment.unit_id())
            .collect::<Vec<_>>();
        let targets = order
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| assignment.target())
            .collect::<BTreeSet<_>>();

        assert_eq!(order.reference_edges(), reference);
        assert_eq!(
            order.deployment().policy_version(),
            FrontLineDeploymentPolicyVersion::CURRENT
        );
        assert_eq!(
            assigned,
            state
                .oob()
                .effective_descendant_unit_ids(FormationId::new(112), state.clock().elapsed())
        );
        assert_eq!(
            assigned,
            vec![UnitId::new(1010), UnitId::new(1011), UnitId::new(1012)]
        );
        assert!(order.reference_edges().len() > assigned.len());
        assert_eq!(targets.len(), assigned.len());
        assert!(
            state
                .front_line_deployment_units(order_id)
                .iter()
                .all(|deployment| matches!(
                    deployment.status(),
                    FrontLineUnitDeploymentStatus::Aligned
                        | FrontLineUnitDeploymentStatus::Moving
                        | FrontLineUnitDeploymentStatus::Waiting
                ))
        );
        assert!(
            state
                .orders()
                .filter(|plan| matches!(
                    plan.source(),
                    MovementPlanSource::FrontLine { order_id: source, .. } if source == order_id
                ))
                .count()
                > 0
        );
    }

    #[test]
    fn coverage_thresholds_are_exact_integer_boundaries() {
        assert_eq!(coverage_level(2, 1), Some(FrontLineCoverageLevel::Blue));
        assert_eq!(coverage_level(1, 1), Some(FrontLineCoverageLevel::Green));
        assert_eq!(coverage_level(3, 4), Some(FrontLineCoverageLevel::Yellow));
        assert_eq!(coverage_level(2, 4), Some(FrontLineCoverageLevel::Orange));
        assert_eq!(coverage_level(1, 4), Some(FrontLineCoverageLevel::Red));
        assert_eq!(coverage_level(8, 0), None);
    }

    #[test]
    fn one_hex_front_uses_unique_capacity_safe_stack_slots() {
        let mut state = state();
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| state.occupants_at(edge.friendly()).is_empty())
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(102),
            vec![edge],
        );
        let assignments = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments();

        assert_eq!(assignments.len(), 1);
        assert!(
            assignments
                .iter()
                .all(|assignment| assignment.target() == edge.friendly())
        );
        assert_eq!(
            assignments
                .iter()
                .map(|assignment| assignment.stack_slot())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([0])
        );
        assert_eq!(
            state.front_line_coverage(order_id).unwrap().level(),
            Some(FrontLineCoverageLevel::Blue)
        );
        let effective = state.effective_front_line(order_id);
        assert_eq!(
            state.front_line_coverage_for_effective(order_id, &effective),
            state.front_line_coverage(order_id)
        );
        assert_eq!(
            state.front_line_coverage_for_effective(
                FrontLineOrderId::new(order_id.value().saturating_add(1)),
                &effective,
            ),
            None
        );
    }

    #[test]
    fn untraversable_boundary_positions_are_excluded_before_slot_generation() {
        let start = MicroHexCoord::new(-1, 0);
        let frontage = MicroHexCoord::new(0, 0);
        let opposing = MicroHexCoord::new(1, 0);
        let mut map = MicroHexMap::new();
        for tile in [
            MicroHexTile::new(start, TerrainClass::Plains, Elevation::new(0), true),
            MicroHexTile::new(frontage, TerrainClass::Plains, Elevation::new(0), false),
            MicroHexTile::new(opposing, TerrainClass::Plains, Elevation::new(0), true),
        ] {
            map.insert(tile).unwrap();
        }
        let mut state = GameState::new(map);
        let hq = UnitId::new(91_000);
        let battalion = UnitId::new(91_001);
        state
            .insert_unit(Unit::new_with_role(
                hq,
                FactionId::SideA,
                "Test HQ",
                start,
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        state
            .insert_unit(Unit::new(
                battalion,
                FactionId::SideA,
                "Test battalion",
                start,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let command = FormationId::new(91_000);
        state
            .install_order_of_battle(OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations: vec![
                    FormationRecord::new(
                        command,
                        FormationKind::AdHocGroup,
                        FactionId::SideA,
                        "Test command",
                        None,
                        0,
                        None,
                        Some(hq),
                        true,
                    )
                    .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
                    FormationRecord::new(
                        FormationId::new(91_001),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Test battalion leaf",
                        Some(command),
                        0,
                        Some(battalion),
                        None,
                        true,
                    ),
                ],
                operational_assignments: Vec::new(),
            })
            .unwrap();
        state
            .set_control(start, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        state
            .set_control(frontage, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            command,
            vec![FrontLineEdge::new(frontage, opposing, HexDirection::East)],
        );

        let deployment = state.front_line_order(order_id).unwrap().deployment();
        assert_eq!(deployment.unit_ids(), [battalion]);
        assert!(deployment.assignments().is_empty());
        assert!(!state.order(battalion).is_some_and(|plan| matches!(
            plan.source(),
            MovementPlanSource::FrontLine { order_id: source, .. } if source == order_id
        )));
    }

    #[test]
    fn frontage_overflow_remains_owned_without_overbooking_capacity() {
        let mut state = state();
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| state.occupants_at(edge.friendly()).is_empty())
            .unwrap();
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(9_999),
                FactionId::SideA,
                "External HQ",
                edge.friendly(),
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(102),
            vec![edge],
        );
        let deployment = state.front_line_order(order_id).unwrap().deployment();

        assert_eq!(deployment.unit_ids().len(), 25);
        assert_eq!(deployment.assignments().len(), 1);
        assert_eq!(
            deployment
                .assignments()
                .iter()
                .map(|assignment| assignment.stack_slot())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([1])
        );
        let no_capacity = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .filter(|deployment| deployment.status() == FrontLineUnitDeploymentStatus::NoCapacity)
            .collect::<Vec<_>>();
        assert_eq!(no_capacity.len(), 24);
        assert!(
            no_capacity
                .iter()
                .all(|deployment| deployment.assigned_target().is_none())
        );
        assert_eq!(
            state
                .front_line_coverage(order_id)
                .unwrap()
                .assigned_unit_count(),
            25
        );
    }

    #[test]
    fn capacity_retry_wakes_only_after_a_watched_frontage_coordinate_changes() {
        let mut state = state();
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| state.occupants_at(edge.friendly()).is_empty())
            .unwrap();
        let blocker = UnitId::new(9_999);
        let origin = edge.friendly();
        state
            .insert_unit(Unit::new_with_role(
                blocker,
                FactionId::SideA,
                "External HQ",
                origin,
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(102),
            vec![edge],
        );
        assert_eq!(
            state
                .front_line_deployment_units(order_id)
                .into_iter()
                .filter(|deployment| {
                    deployment.status() == FrontLineUnitDeploymentStatus::NoCapacity
                })
                .count(),
            24
        );

        let destination = origin
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|destination| {
                state.control_at(*destination)
                    == Some(TerritorialControl::Controlled(FactionId::SideA))
                    && matches!(
                        crate::plan_route(
                            &state,
                            blocker,
                            *destination,
                            crate::UNBOUNDED_ROUTE_HORIZON
                        ),
                        Ok(RoutePlan::Found(_))
                    )
            })
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: blocker,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        for _ in 0..64 {
            state.advance_one_tick();
            if state.unit(blocker).unwrap().position() != origin {
                break;
            }
        }
        assert_ne!(state.unit(blocker).unwrap().position(), origin);

        let searches_before_retry = state.front_line_route_search_count();
        state.advance_one_tick();
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .len(),
            1
        );
        assert_eq!(state.front_line_route_search_count(), searches_before_retry);
    }

    #[test]
    fn occupied_valid_inbound_target_reconciles_before_the_deployer_blocks() {
        let mut state = state();
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| state.occupants_at(edge.friendly()).is_empty())
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            vec![edge],
        );
        let inbound = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()[0]
            .unit_id();
        let origin = state.unit(inbound).unwrap().position();
        assert_ne!(origin, edge.friendly());
        assert!(
            state
                .order(inbound)
                .is_some_and(|plan| plan.status().is_active())
        );

        fill_friendly_coordinate_with_headquarters(&mut state, edge.friendly(), 91_000);
        assert!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .any(|assignment| assignment.unit_id() == inbound)
        );

        state.advance_one_tick();

        assert_eq!(state.unit(inbound).unwrap().position(), origin);
        assert!(
            !state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .any(|assignment| assignment.unit_id() == inbound)
        );
        assert_eq!(
            state.order(inbound).unwrap().status(),
            OrderStatus::Cancelled
        );
    }

    #[test]
    fn released_inbound_reservation_wakes_a_lower_priority_overlapping_order() {
        let mut state = state();
        let edges = connected_boundary_chain_matching(&state, FactionId::SideA, 3, &|edges| {
            let positions = edges
                .iter()
                .map(|edge| edge.friendly())
                .collect::<BTreeSet<_>>();
            positions.len() == 3
                && positions
                    .iter()
                    .all(|position| state.occupants_at(*position).is_empty())
        });
        let frontage_positions = edges
            .iter()
            .map(|edge| edge.friendly())
            .collect::<BTreeSet<_>>();
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(90_002),
                FactionId::SideA,
                "Frontage blocker",
                edges[0].friendly(),
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let parent_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(100),
            edges.clone(),
        );
        let division_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        state.advance_one_tick();

        let parent_assignments_before = state
            .front_line_order(parent_id)
            .unwrap()
            .deployment()
            .assignments()
            .len();
        assert_eq!(parent_assignments_before, 3);
        assert_eq!(
            state
                .front_line_order(division_id)
                .unwrap()
                .deployment()
                .assignments()
                .len(),
            3
        );
        let manual_unit = state
            .front_line_order(division_id)
            .unwrap()
            .deployment()
            .assignments()[0]
            .unit_id();
        let origin = state.unit(manual_unit).unwrap().position();
        let destination = state
            .control()
            .filter(|(coordinate, control)| {
                *coordinate != origin
                    && !frontage_positions.contains(coordinate)
                    && *control == TerritorialControl::Controlled(FactionId::SideA)
            })
            .map(|(coordinate, _)| coordinate)
            .find(|coordinate| {
                matches!(
                    crate::plan_route(
                        &state,
                        manual_unit,
                        *coordinate,
                        crate::UNBOUNDED_ROUTE_HORIZON
                    ),
                    Ok(RoutePlan::Found(_))
                )
            })
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: manual_unit,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));

        state.advance_one_tick();
        assert_eq!(
            state
                .front_line_order(division_id)
                .unwrap()
                .deployment()
                .assignments()
                .len(),
            3
        );
        state.advance_one_tick();

        assert_eq!(
            state
                .front_line_order(parent_id)
                .unwrap()
                .deployment()
                .assignments()
                .len(),
            parent_assignments_before
        );
    }

    #[test]
    fn focused_reconciliation_reuses_projection_assignments_and_matching_routes() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        let unit_id = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| assignment.unit_id())
            .find(|unit_id| {
                state.order(*unit_id).is_some_and(|plan| {
                    plan.status().is_active()
                        && matches!(
                            plan.source(),
                            MovementPlanSource::FrontLine { order_id: source, .. }
                                if source == order_id
                        )
                })
            })
            .unwrap();
        let projection_count = state.effective_front_line_recomputation_count();
        let route_count = state.front_line_route_search_count();
        let deployment_revision = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .revision();
        let _ = state.front_line_coverage(order_id).unwrap();
        assert_eq!(
            state.effective_front_line_recomputation_count(),
            projection_count
        );

        assert!(matches!(
            state.apply_command(&GameCommand::ClearMovementPlan { unit_id }),
            CommandResult::MovementPlanCleared { .. }
        ));
        state.advance_one_tick();

        assert_eq!(
            state.effective_front_line_recomputation_count(),
            projection_count
        );
        assert_eq!(state.front_line_route_search_count(), route_count + 1);
        assert_eq!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .revision(),
            deployment_revision
        );
    }

    #[test]
    fn newly_ready_lower_id_cannot_steal_a_later_valid_assignment_slot() {
        let mut state = state();
        let newly_ready = UnitId::new(1010);
        let already_assigned = UnitId::new(1011);
        state
            .unit_mut_for_test(newly_ready)
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(10),
                Strength::new(100),
                UnitDisposition::Routed,
            );
        state
            .set_organisation_recovery_rules(OrganisationRecoveryRules {
                pulse_interval_ticks: 1,
                routed_stationary_per_pulse: 100,
                ..OrganisationRecoveryRules::default()
            })
            .unwrap();
        let occupied_positions = [newly_ready, already_assigned]
            .into_iter()
            .map(|unit_id| state.unit(unit_id).unwrap().position())
            .collect::<BTreeSet<_>>();
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| {
                !occupied_positions.contains(&edge.friendly())
                    && state.occupants_at(edge.friendly()).is_empty()
            })
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(112),
            vec![edge],
        );
        let assignment_before = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .copied()
            .find(|assignment| assignment.unit_id() == already_assigned)
            .unwrap();
        assert_eq!(assignment_before.stack_slot(), 0);
        assert!(state.order(already_assigned).is_some_and(|plan| {
            plan.status().is_active()
                && matches!(
                    plan.source(),
                    MovementPlanSource::FrontLine { order_id: source, .. }
                        if source == order_id
                )
        }));
        let searches_before = state.front_line_route_search_count();

        state.advance_one_tick();
        assert_eq!(
            state.unit(newly_ready).unwrap().disposition(),
            UnitDisposition::Active
        );
        state.advance_one_tick();

        let assignments = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments();
        assert_eq!(
            assignments
                .iter()
                .copied()
                .find(|assignment| assignment.unit_id() == already_assigned),
            Some(assignment_before)
        );
        assert!(
            !assignments
                .iter()
                .any(|assignment| assignment.unit_id() == newly_ready),
            "recovered surplus must not displace a valid primary"
        );
        assert_eq!(state.front_line_route_search_count(), searches_before);
    }

    #[test]
    fn settled_ticks_perform_no_repeated_frontline_reconciliation_work() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        settle_front_line_deployment(&mut state, order_id);
        let work_before = state.front_line_reconciliation_work_count();
        let headquarters_work_before = state.headquarters_positioning_work_count();
        let headquarters_routes_before = state.headquarters_positioning_route_search_count();

        state.advance_ticks(12);

        assert_eq!(state.front_line_reconciliation_work_count(), work_before);
        assert_eq!(
            state.headquarters_positioning_work_count(),
            headquarters_work_before
        );
        assert_eq!(
            state.headquarters_positioning_route_search_count(),
            headquarters_routes_before
        );
    }

    #[test]
    fn unrelated_distant_movement_performs_no_frontline_reconciliation_work() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        settle_front_line_deployment(&mut state, order_id);

        let mover = UnitId::new(2001);
        let origin = state.unit(mover).unwrap().position();
        let destination = origin
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|coordinate| {
                state.control_at(*coordinate)
                    == Some(TerritorialControl::Controlled(FactionId::SideB))
                    && state.occupants_at(*coordinate).is_empty()
                    && matches!(
                        crate::plan_route(
                            &state,
                            mover,
                            *coordinate,
                            crate::UNBOUNDED_ROUTE_HORIZON
                        ),
                        Ok(RoutePlan::Found(_))
                    )
            })
            .unwrap();
        let work_before = state.front_line_reconciliation_work_count();
        let headquarters_work_before = state.headquarters_positioning_work_count();
        let headquarters_routes_before = state.headquarters_positioning_route_search_count();
        let control_before = state.control_revision();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: mover,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));

        for _ in 0..64 {
            state.advance_one_tick();
            if state.unit(mover).unwrap().position() == destination {
                break;
            }
        }

        assert_eq!(state.unit(mover).unwrap().position(), destination);
        assert_eq!(state.control_revision(), control_before);
        assert_eq!(state.front_line_reconciliation_work_count(), work_before);
        assert_eq!(
            state.headquarters_positioning_work_count(),
            headquarters_work_before
        );
        assert_eq!(
            state.headquarters_positioning_route_search_count(),
            headquarters_routes_before
        );
    }

    #[test]
    fn occupied_local_route_coordinate_replans_before_the_deployer_blocks() {
        let mut state = state();
        let unit_positions = state
            .oob()
            .effective_descendant_unit_ids(FormationId::new(110), state.clock().elapsed())
            .into_iter()
            .filter_map(|unit_id| state.unit(unit_id).map(Unit::position))
            .collect::<Vec<_>>();
        let edges = connected_boundary_chain_matching(&state, FactionId::SideA, 3, &|edges| {
            edges.iter().all(|edge| {
                unit_positions
                    .iter()
                    .all(|position| position.distance_to(edge.friendly()) >= 3)
            })
        });
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        let targets = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| assignment.target())
            .collect::<BTreeSet<_>>();
        let (unit_id, blocked_coordinate) = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .filter_map(|assignment| {
                let plan = state.order(assignment.unit_id())?;
                let blocked = plan
                    .remaining_path()
                    .iter()
                    .copied()
                    .skip(1)
                    .find(|coordinate| {
                        *coordinate != assignment.target()
                            && !targets.contains(coordinate)
                            && state.occupants_at(*coordinate).is_empty()
                    })?;
                Some((assignment.unit_id(), blocked))
            })
            .next()
            .unwrap();
        let origin = state.unit(unit_id).unwrap().position();
        let searches_before = state.front_line_route_search_count();

        fill_friendly_coordinate_with_headquarters(&mut state, blocked_coordinate, 92_000);
        state.advance_one_tick();

        assert_eq!(state.unit(unit_id).unwrap().position(), origin);
        assert_eq!(state.front_line_route_search_count(), searches_before + 1);
        assert!(state.order(unit_id).is_none_or(|plan| {
            !plan.status().is_active() || !plan.remaining_path().contains(&blocked_coordinate)
        }));
    }

    #[test]
    fn occupied_route_frontier_reports_no_route_and_retries_when_the_blocker_moves() {
        let mut state = state();
        let isolated = UnitId::new(1010);
        let isolated_position = state.unit(isolated).unwrap().position();
        let edges = connected_boundary_chain_matching(&state, FactionId::SideA, 3, &|edges| {
            edges
                .iter()
                .all(|edge| edge.friendly() != isolated_position)
        });
        let mut next_id = 90_000_u32;
        let mut movable_blocker = None;
        for neighbour in isolated_position.checked_neighbours().unwrap() {
            if state.control_at(neighbour) != Some(TerritorialControl::Controlled(FactionId::SideA))
            {
                continue;
            }
            while state
                .remaining_capacity(neighbour, FactionId::SideA)
                .is_some_and(|capacity| capacity.value() > 0)
            {
                let unit_id = UnitId::new(next_id);
                next_id += 1;
                state
                    .insert_unit(Unit::new_with_role(
                        unit_id,
                        FactionId::SideA,
                        "Route blocker",
                        neighbour,
                        MovementProfile::ProvisionalGround,
                        UnitRole::Headquarters,
                    ))
                    .unwrap();
                movable_blocker.get_or_insert((unit_id, neighbour));
            }
        }
        let (blocker, blocker_origin) = movable_blocker.unwrap();
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(112), edges);
        let deployment = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == isolated)
            .unwrap();
        assert_eq!(deployment.status(), FrontLineUnitDeploymentStatus::NoRoute);
        assert_eq!(deployment.assigned_target(), None);

        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: blocker,
                destination: isolated_position,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        for _ in 0..64 {
            state.advance_one_tick();
            if state.unit(blocker).unwrap().position() != blocker_origin {
                break;
            }
        }
        assert_ne!(state.unit(blocker).unwrap().position(), blocker_origin);
        state.advance_one_tick();

        let deployment = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == isolated)
            .unwrap();
        assert_ne!(deployment.status(), FrontLineUnitDeploymentStatus::NoRoute);
        assert!(
            deployment.assigned_target().is_none(),
            "other primaries already cover the short line"
        );
    }

    #[test]
    fn no_route_retry_ignores_distant_and_non_friendly_occupancy() {
        let start = MicroHexCoord::new(0, 0);
        let hostile_gate = MicroHexCoord::new(1, 0);
        let frontage = MicroHexCoord::new(10, 0);
        let opposing = MicroHexCoord::new(11, 0);
        let distant_blocker = MicroHexCoord::new(0, 20);
        let blocker_destination = MicroHexCoord::new(1, 19);
        let coordinates = (0..=20)
            .map(|r| MicroHexCoord::new(0, r))
            .chain([hostile_gate, frontage, opposing, blocker_destination])
            .collect::<BTreeSet<_>>();
        let mut map = MicroHexMap::new();
        for coordinate in &coordinates {
            map.insert(MicroHexTile::new(
                *coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for coordinate in &coordinates {
            let faction = if [hostile_gate, opposing].contains(coordinate) {
                FactionId::SideB
            } else {
                FactionId::SideA
            };
            state
                .set_control(*coordinate, TerritorialControl::Controlled(faction))
                .unwrap();
        }

        let command_hq = UnitId::new(93_000);
        let battalion = UnitId::new(93_001);
        state
            .insert_unit(Unit::new_with_role(
                command_hq,
                FactionId::SideA,
                "Locality test HQ",
                start,
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        state
            .insert_unit(Unit::new(
                battalion,
                FactionId::SideA,
                "Locality test battalion",
                start,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
            .insert_unit(Unit::new(
                UnitId::new(93_002),
                FactionId::SideB,
                "Hostile route occupant",
                hostile_gate,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let movable_blocker = UnitId::new(93_010);
        let mut next_blocker_id = movable_blocker.value();
        while state
            .remaining_capacity(distant_blocker, FactionId::SideA)
            .is_some_and(|capacity| capacity.value() > 0)
        {
            let unit_id = UnitId::new(next_blocker_id);
            next_blocker_id = next_blocker_id.saturating_add(1);
            state
                .insert_unit(Unit::new_with_role(
                    unit_id,
                    FactionId::SideA,
                    format!("Distant blocker {next_blocker_id}"),
                    distant_blocker,
                    MovementProfile::ProvisionalGround,
                    UnitRole::Headquarters,
                ))
                .unwrap();
        }

        let command = FormationId::new(93_000);
        state
            .install_order_of_battle(OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations: vec![
                    FormationRecord::new(
                        command,
                        FormationKind::AdHocGroup,
                        FactionId::SideA,
                        "Locality test command",
                        None,
                        0,
                        None,
                        Some(command_hq),
                        true,
                    )
                    .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
                    FormationRecord::new(
                        FormationId::new(93_001),
                        FormationKind::BattalionFormation,
                        FactionId::SideA,
                        "Locality test battalion leaf",
                        Some(command),
                        0,
                        Some(battalion),
                        None,
                        true,
                    ),
                ],
                operational_assignments: Vec::new(),
            })
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            command,
            vec![FrontLineEdge::new(frontage, opposing, HexDirection::East)],
        );
        let deployment = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == battalion)
            .unwrap();
        assert_eq!(deployment.status(), FrontLineUnitDeploymentStatus::NoRoute);
        assert_eq!(deployment.assigned_target(), None);
        assert!(!state.front_line_waits_on_occupancy_at(order_id, hostile_gate));
        assert!(!state.front_line_waits_on_occupancy_at(order_id, distant_blocker));
        assert!(state.destination_intent(battalion).is_none());
        assert!(
            state
                .combats()
                .all(|combat| combat.status() != CombatStatus::Active)
        );

        settle_front_line_deployment(&mut state, order_id);
        let work_before = state.front_line_reconciliation_work_count();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: movable_blocker,
                destination: blocker_destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        for _ in 0..64 {
            state.advance_one_tick();
            if state.unit(movable_blocker).unwrap().position() == blocker_destination {
                break;
            }
        }
        assert_eq!(
            state.unit(movable_blocker).unwrap().position(),
            blocker_destination
        );
        state.advance_one_tick();

        assert_eq!(state.front_line_reconciliation_work_count(), work_before);
        assert_eq!(
            state
                .front_line_deployment_units(order_id)
                .into_iter()
                .find(|deployment| deployment.unit_id() == battalion)
                .unwrap()
                .status(),
            FrontLineUnitDeploymentStatus::NoRoute
        );
        assert!(state.destination_intent(battalion).is_none());
        assert!(
            state
                .combats()
                .all(|combat| combat.status() != CombatStatus::Active)
        );
    }

    #[test]
    fn reconciliation_stamps_do_not_increment_material_deployment_revision() {
        let mut deployment = FrontLineDeployment::default();
        let unit_id = UnitId::new(7);
        let assignment = FrontLineUnitAssignment::new(unit_id, MicroHexCoord::new(1, -1), 0);
        assert!(deployment.replace(
            vec![unit_id],
            vec![assignment],
            Vec::new(),
            FrontLineDeploymentStamps {
                order: 1,
                control: 1,
                operational: 1,
            },
            None
        ));
        let revision = deployment.revision();

        assert!(!deployment.replace(
            vec![unit_id],
            vec![assignment],
            Vec::new(),
            FrontLineDeploymentStamps {
                order: 2,
                control: 2,
                operational: 2,
            },
            None,
        ));
        assert_eq!(deployment.revision(), revision);
        assert_eq!(deployment.order_revision(), 2);
        assert_eq!(deployment.control_revision(), 2);
        assert_eq!(deployment.operational_revision(), 2);
    }

    #[test]
    fn more_specific_order_keeps_overlapping_membership_deterministically() {
        let mut state = state();
        let corps_edges = connected_boundary_chain(&state, FactionId::SideA, 4);
        let corps_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(102),
            corps_edges,
        );
        assert_eq!(
            state
                .front_line_order(corps_id)
                .unwrap()
                .deployment()
                .unit_ids(),
            state.effective_operational_manoeuvre_battalion_ids(FormationId::new(102))
        );
        let division_edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let division_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            division_edges,
        );
        let division_roster = state
            .front_line_order(division_id)
            .unwrap()
            .deployment()
            .unit_ids()
            .to_vec();
        let corps_roster = state
            .front_line_order(corps_id)
            .unwrap()
            .deployment()
            .unit_ids()
            .to_vec();

        assert_eq!(
            division_roster,
            (1001..=1009).map(UnitId::new).collect::<Vec<_>>()
        );
        assert_eq!(
            corps_roster,
            (1010..=1016)
                .chain(1020..=1028)
                .map(UnitId::new)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn control_change_reconciles_only_at_the_next_tick_and_preserves_reference() {
        let (mut state, order_id, reference_edge) = captured_single_edge_fixture();
        let reference = state
            .front_line_order(order_id)
            .unwrap()
            .reference_edges()
            .to_vec();
        let before = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .revision();
        assert_ne!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .control_revision(),
            state.control_revision()
        );

        state.advance_one_tick();

        let order = state.front_line_order(order_id).unwrap();
        assert_eq!(order.reference_edges(), reference);
        assert_eq!(order.reference_edges(), &[reference_edge]);
        assert!(order.deployment().revision() > before);
        assert_eq!(
            order.deployment().control_revision(),
            state.control_revision()
        );
    }

    #[test]
    fn direct_movement_schedules_frontline_reconciliation_without_a_control_change() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        let unit_id = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .find(|assignment| {
                state.unit(assignment.unit_id()).unwrap().position() != assignment.target()
            })
            .unwrap()
            .unit_id();
        let origin = state.unit(unit_id).unwrap().position();
        let destination = state
            .control()
            .filter(|(coordinate, control)| {
                *coordinate != origin
                    && *control == TerritorialControl::Controlled(FactionId::SideA)
            })
            .map(|(coordinate, _)| coordinate)
            .find(|coordinate| {
                matches!(
                    crate::plan_route(&state, unit_id, *coordinate, crate::UNBOUNDED_ROUTE_HORIZON),
                    Ok(RoutePlan::Found(_))
                )
            })
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        state.advance_one_tick();

        assert_eq!(
            state.order(unit_id).unwrap().source(),
            MovementPlanSource::Direct
        );
        assert!(
            !state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .any(|assignment| assignment.unit_id() == unit_id)
        );
    }

    #[test]
    fn aligned_unit_leaving_on_a_multi_edge_direct_route_releases_its_frontage_slot() {
        let mut state = state();
        let unit_id = UnitId::new(1001);
        let origin = state.unit(unit_id).unwrap().position();
        let opposing = origin
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|coordinate| {
                state
                    .map()
                    .get(*coordinate)
                    .is_some_and(|tile| tile.is_traversable())
                    && state.control_at(*coordinate)
                        == Some(TerritorialControl::Controlled(FactionId::SideA))
                    && state.occupants_at(*coordinate).is_empty()
            })
            .unwrap();
        state
            .set_control(opposing, TerritorialControl::Neutral)
            .unwrap();
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| edge.friendly() == origin && edge.opposing() == opposing)
            .unwrap();
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            vec![edge],
        );
        assert!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .any(|assignment| {
                    assignment.unit_id() == unit_id && assignment.target() == origin
                })
        );
        let destination = state
            .control()
            .filter(|(coordinate, control)| {
                *control == TerritorialControl::Controlled(FactionId::SideA)
                    && origin.distance_to(*coordinate) >= 3
            })
            .map(|(coordinate, _)| coordinate)
            .find(|coordinate| {
                matches!(
                    crate::plan_route(
                        &state,
                        unit_id,
                        *coordinate,
                        crate::UNBOUNDED_ROUTE_HORIZON
                    ),
                    Ok(RoutePlan::Found(route)) if route.path().len() >= 4
                )
            })
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));

        state.advance_one_tick();
        assert!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .any(|assignment| assignment.unit_id() == unit_id)
        );
        for _ in 0..64 {
            state.advance_one_tick();
            if state.unit(unit_id).unwrap().position() != origin {
                break;
            }
        }
        assert_ne!(state.unit(unit_id).unwrap().position(), origin);
        assert_ne!(state.unit(unit_id).unwrap().position(), destination);

        state.advance_one_tick();

        assert_eq!(
            state.order(unit_id).unwrap().source(),
            MovementPlanSource::Direct
        );
        assert!(
            !state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .any(|assignment| assignment.unit_id() == unit_id)
        );
    }

    #[test]
    fn group_movement_schedules_frontline_reconciliation_without_a_control_change() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        let unit_id = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .find(|assignment| {
                state.unit(assignment.unit_id()).unwrap().position() != assignment.target()
            })
            .unwrap()
            .unit_id();
        let origin = state.unit(unit_id).unwrap().position();
        let target = state
            .control()
            .filter(|(coordinate, control)| {
                *coordinate != origin
                    && *control == TerritorialControl::Controlled(FactionId::SideA)
            })
            .map(|(coordinate, _)| coordinate)
            .find(|coordinate| {
                matches!(
                    crate::plan_route(&state, unit_id, *coordinate, crate::UNBOUNDED_ROUTE_HORIZON),
                    Ok(RoutePlan::Found(_))
                )
            })
            .unwrap();
        let CommandResult::GroupAreaMove(result) =
            state.apply_command(&GameCommand::IssueGroupAreaMove {
                unit_ids: vec![unit_id],
                target,
                append: false,
            })
        else {
            panic!("group movement result expected");
        };
        assert!(
            result
                .assigned
                .iter()
                .any(|assignment| assignment.unit_id == unit_id)
        );

        state.advance_one_tick();

        assert_eq!(
            state.order(unit_id).unwrap().source(),
            MovementPlanSource::GroupArea
        );
        assert!(
            !state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .any(|assignment| assignment.unit_id() == unit_id)
        );
    }

    #[test]
    fn combat_engagement_schedules_frontline_reconciliation_without_waiting_for_completion() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(112), edges);
        let unit_id = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .find(|assignment| {
                state.unit(assignment.unit_id()).unwrap().position() != assignment.target()
            })
            .unwrap()
            .unit_id();
        let origin = state.unit(unit_id).unwrap().position();
        let target = origin
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|coordinate| {
                state
                    .map()
                    .get(*coordinate)
                    .is_some_and(|tile| tile.is_traversable())
                    && state.occupants_at(*coordinate).is_empty()
            })
            .unwrap();
        state
            .insert_unit(Unit::new(
                UnitId::new(90_001),
                FactionId::SideB,
                "Engagement target",
                target,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let CommandResult::AttackOrder(result) =
            state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: vec![unit_id],
                target,
            })
        else {
            panic!("attack result expected");
        };
        assert_eq!(result.accepted_active, [unit_id]);
        let combat_id = result.combat_id.unwrap();

        state.advance_one_tick();

        assert!(state.engagement_for_unit(unit_id).is_some());
        let deployment = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == unit_id)
            .unwrap();
        assert_eq!(deployment.status(), FrontLineUnitDeploymentStatus::Engaged);
        assert_eq!(deployment.assigned_target(), None);

        assert!(matches!(
            state.apply_command(&GameCommand::CancelCombat { combat_id }),
            CommandResult::CombatCancelled { combat_id: cancelled } if cancelled == combat_id
        ));
        state.advance_one_tick();

        assert!(state.engagement_for_unit(unit_id).is_none());
        let deployment = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == unit_id)
            .unwrap();
        assert!(deployment.assigned_target().is_none());
        assert!(matches!(
            deployment.status(),
            FrontLineUnitDeploymentStatus::NoCapacity
        ));
    }

    #[test]
    fn clearing_a_manual_override_resumes_deployment_on_the_next_tick() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        let unit_id =
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .assignments()
                .iter()
                .map(|assignment| assignment.unit_id())
                .find(|unit_id| {
                    state.order(*unit_id).is_some_and(|plan| matches!(
                    plan.source(),
                    MovementPlanSource::FrontLine { order_id: source, .. } if source == order_id
                ))
                })
                .unwrap();
        let origin = state.unit(unit_id).unwrap().position();
        let manual_destination = state
            .control()
            .filter(|(coordinate, control)| {
                *coordinate != origin
                    && *control == TerritorialControl::Controlled(FactionId::SideA)
            })
            .map(|(coordinate, _)| coordinate)
            .find(|coordinate| {
                matches!(
                    crate::plan_route(&state, unit_id, *coordinate, crate::UNBOUNDED_ROUTE_HORIZON),
                    Ok(RoutePlan::Found(_))
                )
            })
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination: manual_destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::ClearMovementPlan { unit_id }),
            CommandResult::MovementPlanCleared { .. }
        ));
        assert_eq!(
            state.order(unit_id).unwrap().status(),
            OrderStatus::Cancelled
        );

        state.advance_one_tick();

        assert!(state.order(unit_id).is_some_and(|plan| {
            plan.status().is_active()
                && matches!(
                    plan.source(),
                    MovementPlanSource::FrontLine { order_id: source, .. } if source == order_id
                )
        }));
    }

    #[test]
    fn routed_battalion_retains_assignment_without_receiving_deployment_movement() {
        let mut state = state();
        let routed = UnitId::new(1010);
        state
            .unit_mut_for_test(routed)
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(10),
                Strength::new(100),
                UnitDisposition::Routed,
            );
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(112), edges);

        assert!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .contains(&routed)
        );
        let routed_deployment = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == routed)
            .unwrap();
        assert_eq!(
            routed_deployment.status(),
            FrontLineUnitDeploymentStatus::Routed
        );
        assert_eq!(routed_deployment.assigned_target(), None);
        assert!(!state.order(routed).is_some_and(|plan| matches!(
            plan.source(),
            MovementPlanSource::FrontLine { order_id: source, .. } if source == order_id
        )));
        assert_eq!(
            state
                .front_line_coverage(order_id)
                .unwrap()
                .usable_unit_count(),
            2
        );
    }

    #[test]
    fn routed_battalion_retries_deployment_after_recovery_reactivates_it() {
        let mut state = state();
        let routed = UnitId::new(1010);
        state
            .unit_mut_for_test(routed)
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(10),
                Strength::new(100),
                UnitDisposition::Routed,
            );
        state
            .set_organisation_recovery_rules(OrganisationRecoveryRules {
                pulse_interval_ticks: 1,
                routed_stationary_per_pulse: 100,
                ..OrganisationRecoveryRules::default()
            })
            .unwrap();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(112), edges);

        let before = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == routed)
            .unwrap();
        assert_eq!(before.status(), FrontLineUnitDeploymentStatus::Routed);
        assert_eq!(before.assigned_target(), None);

        state.advance_one_tick();
        assert_eq!(
            state.unit(routed).unwrap().disposition(),
            UnitDisposition::Active
        );
        state.advance_one_tick();

        let after = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .find(|deployment| deployment.unit_id() == routed)
            .unwrap();
        assert!(after.assigned_target().is_none());
        assert!(matches!(
            after.status(),
            FrontLineUnitDeploymentStatus::NoCapacity
        ));
    }

    #[test]
    fn territorial_capture_to_unresolved_releases_claims_routes_and_settles() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            edges.clone(),
        );
        assert!(state.effective_front_line(order_id).edges().is_some());
        let projection_revision = state.front_line_projection_revision(order_id).unwrap();
        let assignments = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .to_vec();
        let moving =
            assignments
                .iter()
                .map(|assignment| assignment.unit_id())
                .find(|unit_id| {
                    state.order(*unit_id).is_some_and(|plan| matches!(
                plan.source(),
                MovementPlanSource::FrontLine { order_id: source, .. } if source == order_id
            ))
                })
                .unwrap();
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        assert!(matches!(
            state.effective_front_line(order_id),
            EffectiveFrontLineResult::Unresolved { .. }
        ));
        assert!(state.front_line_projection_revision(order_id).unwrap() > projection_revision);

        state.advance_one_tick();

        let order = state.front_line_order(order_id).unwrap();
        assert_eq!(order.reference_edges(), edges);
        let deployment = order.deployment();
        assert!(deployment.unit_ids().is_empty());
        assert!(deployment.assignments().is_empty());
        assert!(deployment.route_waiting_unit_ids().is_empty());
        assert!(deployment.is_unresolved());
        assert_eq!(
            state.order(moving).unwrap().status(),
            OrderStatus::Cancelled
        );
        assert!(!state.orders().any(|plan| {
            plan.status().is_active()
                && matches!(
                    plan.source(),
                    MovementPlanSource::FrontLine { order_id: source, .. }
                        if source == order_id
                )
        }));
        assert_eq!(state.front_line_coverage(order_id).unwrap().level(), None);

        let work = state.front_line_reconciliation_work_count();
        let recomputations = state.effective_front_line_recomputation_count();
        let projection_revision = state.front_line_projection_revision(order_id);
        state.advance_ticks(12);
        assert_eq!(
            state.front_line_reconciliation_work_count(),
            work,
            "a settled unresolved order performs no repeated reconciliation"
        );
        assert_eq!(
            state.effective_front_line_recomputation_count(),
            recomputations,
            "a settled unresolved order reuses its unresolved projection cache"
        );
        assert_eq!(
            state.front_line_projection_revision(order_id),
            projection_revision
        );
        assert!(state.front_line_order(order_id).is_some());
    }

    #[test]
    fn unresolved_order_releases_claims_to_a_valid_overlapping_order_after_oob_install() {
        let mut state = state();
        let shared_edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let corps_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(102),
            shared_edges.clone(),
        );
        let division_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            shared_edges,
        );
        assert_eq!(
            state
                .front_line_order(division_id)
                .unwrap()
                .deployment()
                .unit_ids(),
            (1001..=1009).map(UnitId::new).collect::<Vec<_>>()
        );

        let mut definition = state.oob().definition().clone();
        let division_index = definition
            .formations
            .iter()
            .position(|record| record.id() == FormationId::new(110))
            .unwrap();
        let division = definition.formations[division_index].clone();
        let mut replacement = FormationRecord::new(
            division.id(),
            division.kind(),
            division.faction(),
            division.technical_label(),
            division.administrative_parent(),
            division.display_slot(),
            division.unit(),
            division.hq_unit(),
            division.is_active(),
        )
        .with_capabilities(FormationCapabilities::ORGANIC);
        if let Some(command_host) = division.command_host() {
            replacement = replacement.with_command_host(command_host);
        }
        definition.formations[division_index] = replacement;
        state.install_order_of_battle(definition).unwrap();

        let division = state.front_line_order(division_id).unwrap().deployment();
        let corps = state.front_line_order(corps_id).unwrap().deployment();
        assert!(division.is_unresolved());
        assert!(division.unit_ids().is_empty());
        assert!(!corps.is_unresolved());
        assert!(
            !state
                .front_line_order(corps_id)
                .unwrap()
                .participating_formations()
                .contains(&FormationId::new(110))
        );
        assert_eq!(
            corps.unit_ids(),
            (1010..=1016)
                .chain(1020..=1028)
                .map(UnitId::new)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn deleting_an_order_releases_assignments_and_cancels_only_its_plans() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        let moving = state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| assignment.unit_id())
            .find(|unit_id| {
                state.order(*unit_id).is_some_and(|plan| {
                    matches!(
                        plan.source(),
                        MovementPlanSource::FrontLine { order_id: source, .. }
                            if source == order_id
                    )
                })
            })
            .unwrap();

        assert!(matches!(
            state.apply_command(&GameCommand::DeleteFrontLineOrder {
                issuing_faction: FactionId::SideA,
                order_id,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::Deleted { .. })
        ));
        assert_eq!(
            state.order(moving).unwrap().status(),
            OrderStatus::Cancelled
        );

        let corps_edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let corps_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(102),
            corps_edges,
        );
        let corps = state.front_line_order(corps_id).unwrap().deployment();
        assert_eq!(
            corps.unit_ids(),
            state.effective_operational_manoeuvre_battalion_ids(FormationId::new(102))
        );
        assert!(!corps.assignments().is_empty());
    }

    #[test]
    fn corps_front_line_participation_is_explicit_and_geometry_independent() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 4);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(102), edges);
        let order = state.front_line_order(order_id).unwrap();
        assert_eq!(
            order.participating_formations(),
            [
                FormationId::new(110),
                FormationId::new(112),
                FormationId::new(115),
                FormationId::new(130),
            ]
        );
        assert_eq!(
            state.front_line_eligible_subordinates(order_id),
            [
                FormationId::new(110),
                FormationId::new(130),
                FormationId::new(112),
                FormationId::new(115),
            ]
        );
        let geometry_revision = order.revision();
        let participation_revision = order.participation_revision();

        assert_eq!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: FormationId::new(115),
                participating: false,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet {
                order_id,
                formation: FormationId::new(115),
                participating: false,
                participation_revision: participation_revision + 1,
            })
        );
        let order = state.front_line_order(order_id).unwrap();
        assert_eq!(order.revision(), geometry_revision);
        assert_eq!(
            order.participating_formations(),
            [
                FormationId::new(110),
                FormationId::new(112),
                FormationId::new(130),
            ]
        );
        assert_eq!(order.deployment().unit_ids().len(), 21);
        assert!(
            order
                .deployment()
                .unit_ids()
                .iter()
                .all(|unit_id| !(1013..=1016).contains(&unit_id.value()))
        );
    }

    #[test]
    fn later_corps_attachments_are_eligible_but_remain_unassigned() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 4);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(102), edges);
        let initial = state
            .front_line_order(order_id)
            .unwrap()
            .participating_formations()
            .to_vec();
        let attached = add_second_side_a_division(&mut state);

        assert!(
            state
                .front_line_eligible_subordinates(order_id)
                .contains(&attached)
        );
        let order = state.front_line_order(order_id).unwrap();
        assert_eq!(order.participating_formations(), initial);
        assert!(
            order
                .deployment()
                .unit_ids()
                .iter()
                .all(|unit_id| !(1201..=1209).contains(&unit_id.value()))
        );
    }

    #[test]
    fn headquarters_positioning_is_event_driven_friendly_and_line_scoped() {
        let mut state = state();
        let a_edges = connected_boundary_chain(&state, FactionId::SideA, 4);
        let a_order =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(102), a_edges);
        let b_edges = connected_boundary_chain(&state, FactionId::SideB, 4);
        let b_order =
            create_front_line(&mut state, FactionId::SideB, FormationId::new(202), b_edges);

        state.advance_one_tick();
        let automatic = state
            .orders()
            .filter(|order| {
                matches!(
                    order.source(),
                    MovementPlanSource::HeadquartersPositioning { .. }
                ) && order.status().is_active()
            })
            .collect::<Vec<_>>();
        assert!(!automatic.is_empty());
        let mut automatic_factions = BTreeSet::new();
        for order in automatic {
            assert!(order.waypoints().all(|waypoint| {
                waypoint.entry_cause() == UnitEntryCause::HeadquartersPositioning
            }));
            let faction = state.unit(order.unit_id()).unwrap().faction();
            automatic_factions.insert(faction);
            assert!(order.remaining_path().iter().all(|coordinate| {
                state.control_at(*coordinate) == Some(TerritorialControl::Controlled(faction))
            }));
            let MovementPlanSource::HeadquartersPositioning { formation_id, .. } = order.source()
            else {
                unreachable!("automatic filter admits only HQ positioning plans");
            };
            assert!(
                state.headquarters_position_is_acceptable_for_test(
                    formation_id,
                    order.destination().unwrap(),
                ),
                "every chosen automatic HQ destination satisfies its echelon policy"
            );
        }
        assert_eq!(
            automatic_factions,
            BTreeSet::from([FactionId::SideA, FactionId::SideB]),
            "automatic positioning is valid for both opposing line orientations"
        );

        let work_before = state.headquarters_positioning_work_count();
        let routes_before = state.headquarters_positioning_route_search_count();
        state.advance_ticks(3);
        assert_eq!(state.headquarters_positioning_work_count(), work_before);
        assert_eq!(
            state.headquarters_positioning_route_search_count(),
            routes_before
        );

        let a_effective = state.effective_front_line(a_order);
        let b_effective = state.effective_front_line(b_order);
        let line_coordinates = a_effective
            .edges()
            .into_iter()
            .flatten()
            .chain(b_effective.edges().into_iter().flatten())
            .flat_map(|edge| [edge.friendly(), edge.opposing()])
            .collect::<BTreeSet<_>>();
        let mut headquarters_dependencies = BTreeSet::new();
        for formation in state.oob().formations() {
            let Some(unit_id) = formation.hq_unit() else {
                continue;
            };
            if let Some(unit) = state.unit(unit_id) {
                headquarters_dependencies.insert(unit.position());
            }
            if let Some(destination) = state.headquarters_manual_preference(formation.id()) {
                headquarters_dependencies.insert(destination);
            }
            if let Some(order) = state
                .order(unit_id)
                .filter(|order| order.status().is_active())
            {
                headquarters_dependencies.extend(order.remaining_path().iter().copied());
            }
        }
        let (distant_coordinate, changed_control) = state
            .control()
            .filter(|(coordinate, _)| !headquarters_dependencies.contains(coordinate))
            .filter(|(coordinate, _)| {
                line_coordinates
                    .iter()
                    .all(|line_coordinate| coordinate.distance_to(*line_coordinate) >= 4)
            })
            .find_map(|(coordinate, current)| {
                let changed = match current {
                    TerritorialControl::Neutral => TerritorialControl::Controlled(FactionId::SideA),
                    TerritorialControl::Controlled(_) => TerritorialControl::Neutral,
                };
                let mut probe = state.clone();
                probe.set_control(coordinate, changed).unwrap();
                (probe.effective_front_line(a_order) == a_effective
                    && probe.effective_front_line(b_order) == b_effective)
                    .then_some((coordinate, changed))
            })
            .expect("the demonstration map has distant control irrelevant to both lines");
        let settled_work = state.headquarters_positioning_work_count();
        let settled_routes = state.headquarters_positioning_route_search_count();
        let projection_work = state.front_line_reconciliation_work_count();
        let projection_recomputations = state.effective_front_line_recomputation_count();
        let a_projection_revision = state.front_line_projection_revision(a_order);
        let b_projection_revision = state.front_line_projection_revision(b_order);
        state
            .set_control(distant_coordinate, changed_control)
            .unwrap();
        assert_eq!(
            state.front_line_projection_revision(a_order),
            a_projection_revision
        );
        assert_eq!(
            state.front_line_projection_revision(b_order),
            b_projection_revision
        );
        state.advance_one_tick();
        assert_eq!(state.effective_front_line(a_order), a_effective);
        assert_eq!(state.effective_front_line(b_order), b_effective);
        assert_eq!(
            state.front_line_reconciliation_work_count(),
            projection_work,
            "distant control must not schedule either frontline"
        );
        assert_eq!(
            state.effective_front_line_recomputation_count(),
            projection_recomputations,
            "distant control must retain both focused projection caches"
        );
        assert_eq!(state.headquarters_positioning_work_count(), settled_work);
        assert_eq!(
            state.headquarters_positioning_route_search_count(),
            settled_routes,
            "an unchanged distant projection must not rescore or pathfind any HQ"
        );

        let reconciliation_before = state.front_line_reconciliation_work_count();
        let b_deployment_revision = state
            .front_line_order(b_order)
            .unwrap()
            .deployment()
            .revision();
        let b_participation_revision = state
            .front_line_order(b_order)
            .unwrap()
            .participation_revision();
        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id: a_order,
                formation: FormationId::new(115),
                participating: false,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet { .. })
        ));
        assert_eq!(
            state.front_line_reconciliation_work_count(),
            reconciliation_before + 1
        );
        let before_affected_tick = state.headquarters_positioning_work_count();
        state.advance_one_tick();
        assert_eq!(
            state.headquarters_positioning_work_count() - before_affected_tick,
            5,
            "only the changed Corps, its retained children, and the released Brigade are rescored"
        );
        let b_order = state.front_line_order(b_order).unwrap();
        assert_eq!(b_order.deployment().revision(), b_deployment_revision);
        assert_eq!(b_order.participation_revision(), b_participation_revision);
    }

    #[test]
    fn acceptable_manual_headquarters_destination_survives_rescoring() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 4);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(102), edges);
        state.advance_one_tick();
        let (unit_id, formation, destination) = state
            .orders()
            .find_map(|order| match order.source() {
                MovementPlanSource::HeadquartersPositioning { formation_id, .. }
                    if state.unit(order.unit_id()).is_some_and(|unit| {
                        unit.faction() == FactionId::SideA && order.status().is_active()
                    }) =>
                {
                    Some((order.unit_id(), formation_id, order.destination().unwrap()))
                }
                _ => None,
            })
            .expect("at least one Side A HQ begins outside its acceptable band");
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));

        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation,
                participating: false,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet { .. })
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation,
                participating: true,
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet { .. })
        ));
        state.advance_one_tick();
        let plan = state.order(unit_id).unwrap();
        assert_eq!(plan.source(), MovementPlanSource::Direct);
        assert_eq!(plan.destination(), Some(destination));
    }

    #[test]
    fn group_area_headquarters_destination_is_retained_then_invalidated_by_control() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 4);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(102), edges);
        state.advance_one_tick();
        let participants = state
            .front_line_order(order_id)
            .unwrap()
            .participating_formations()
            .to_vec();
        let (unit_id, formation, destination) = state
            .orders()
            .find_map(|order| match order.source() {
                MovementPlanSource::HeadquartersPositioning { formation_id, .. }
                    if participants.binary_search(&formation_id).is_ok()
                        && order.status().is_active() =>
                {
                    Some((order.unit_id(), formation_id, order.destination().unwrap()))
                }
                _ => None,
            })
            .expect("one participating HQ requires an automatic destination");

        let CommandResult::GroupAreaMove(group) =
            state.apply_command(&GameCommand::IssueGroupAreaMove {
                unit_ids: vec![unit_id],
                target: destination,
                append: false,
            })
        else {
            panic!("group movement must return its structured result");
        };
        assert_eq!(group.assigned.len(), 1, "{group:?}");
        let group_destination = group.assigned[0].destination;
        assert!(
            state
                .order(unit_id)
                .unwrap()
                .remaining_path()
                .iter()
                .all(|coordinate| {
                    state.control_at(*coordinate)
                        == Some(TerritorialControl::Controlled(FactionId::SideA))
                }),
            "group-area HQ routes must remain in friendly control"
        );
        assert_eq!(
            state.headquarters_manual_preference(formation),
            Some(group_destination)
        );

        for participating in [false, true] {
            assert!(matches!(
                state.apply_command(&GameCommand::SetFrontLineParticipation {
                    issuing_faction: FactionId::SideA,
                    order_id,
                    formation,
                    participating,
                }),
                CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet { .. })
            ));
        }
        state.advance_one_tick();
        let retained = state.order(unit_id).unwrap();
        assert_eq!(retained.source(), MovementPlanSource::GroupArea);
        assert_eq!(retained.destination(), Some(group_destination));
        assert_eq!(
            state.headquarters_manual_preference(formation),
            Some(group_destination)
        );

        state
            .set_control(
                group_destination,
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
        state.advance_one_tick();
        assert_eq!(state.headquarters_manual_preference(formation), None);
        assert!(!state.order(unit_id).is_some_and(|plan| {
            plan.status().is_active()
                && plan.source() == MovementPlanSource::GroupArea
                && plan.destination() == Some(group_destination)
        }));
    }

    #[test]
    fn automatic_headquarters_plan_clears_and_reschedules_on_new_hostile_step() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 4);
        let _order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(102), edges);
        state.advance_one_tick();
        let (unit_id, formation, hostile_step) = state
            .orders()
            .find_map(|order| match order.source() {
                MovementPlanSource::HeadquartersPositioning { formation_id, .. }
                    if order.status().is_active() && order.remaining_path().len() > 2 =>
                {
                    Some((order.unit_id(), formation_id, order.remaining_path()[1]))
                }
                _ => None,
            })
            .expect("one automatic HQ route has an intermediate step");
        let origin = state.unit(unit_id).unwrap().position();
        state
            .set_control(
                hostile_step,
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();

        let mut rejected_at_entry = false;
        for _ in 0..32 {
            state.advance_one_tick();
            if state
                .order(unit_id)
                .is_some_and(|order| order.status() == OrderStatus::Cancelled)
            {
                rejected_at_entry = true;
                break;
            }
        }
        assert!(
            rejected_at_entry,
            "the stale automatic route must be cleared"
        );
        assert_eq!(state.unit(unit_id).unwrap().position(), origin);
        assert_eq!(
            state.control_at(hostile_step),
            Some(TerritorialControl::Controlled(FactionId::SideB))
        );
        assert!(state.headquarters_positioning_is_pending(formation));
        assert!(state.destination_intent(unit_id).is_none());
        assert!(
            state
                .combats()
                .all(|combat| combat.status() != CombatStatus::Active)
        );
    }
}
