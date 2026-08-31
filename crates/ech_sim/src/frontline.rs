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
    #[must_use]
    pub fn technical_label(&self) -> Option<&str> {
        self.technical_label.as_deref()
    }
    #[must_use]
    pub const fn deployment(&self) -> &FrontLineDeployment {
        &self.deployment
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
    OrderNotFound,
    OwningFormationInvalid(FrontLineRejection),
    UnsupportedProjectionPolicy(FrontLineProjectionPolicyVersion),
    UnsupportedDeploymentPolicy(FrontLineDeploymentPolicyVersion),
    InvalidProjectionPolicy(FrontLineProjectionPolicyError),
    InvalidReferenceTopology,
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
    NoConnectedBoundaryPath,
    DeviationExceeded {
        minimum: BoundaryDeviation,
        maximum: BoundaryDeviation,
    },
    ImplausibleEffectiveLength {
        shortest: usize,
        maximum: usize,
    },
}

/// Pure deterministic result derived from one order and current control.
#[derive(Clone, Debug, Eq, PartialEq)]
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
    if !record.capabilities().is_independently_commandable() {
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

fn offset_coordinate(coordinate: MicroHexCoord, direction: HexDirection) -> Option<MicroHexCoord> {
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

    /// Reprojects a stored frontline through its recorded code-owned policy.
    #[must_use]
    pub fn effective_front_line(&self, order_id: FrontLineOrderId) -> EffectiveFrontLineResult {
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
        self.effective_front_line_with_policy(order_id, FrontLineProjectionPolicy::PROVISIONAL)
    }

    /// Reprojects using explicit code-owned limits. This is useful for scenario
    /// policy selection and deterministic boundary-condition tests.
    #[must_use]
    pub fn effective_front_line_with_policy(
        &self,
        order_id: FrontLineOrderId,
        policy: FrontLineProjectionPolicy,
    ) -> EffectiveFrontLineResult {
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

        let boundary = self.territorial_boundary(order.owning_faction());
        let Ok(graph) = BoundaryGraph::new(boundary) else {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::NonManifoldCurrentBoundary,
            );
        };
        let start_candidates = match graph
            .anchor_candidates(start_anchor, policy.maximum_start_anchor_displacement())
        {
            AnchorCandidates::Absent => {
                return unresolved(
                    order_id,
                    EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearStartAnchor,
                );
            }
            AnchorCandidates::BeyondLimit(nearest) => {
                return unresolved(
                    order_id,
                    EffectiveFrontLineUnresolvedReason::StartAnchorDisplacementExceeded {
                        nearest,
                        maximum: policy.maximum_start_anchor_displacement(),
                    },
                );
            }
            AnchorCandidates::Within(candidates) => candidates,
        };
        let end_candidates =
            match graph.anchor_candidates(end_anchor, policy.maximum_end_anchor_displacement()) {
                AnchorCandidates::Absent => {
                    return unresolved(
                        order_id,
                        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearEndAnchor,
                    );
                }
                AnchorCandidates::BeyondLimit(nearest) => {
                    return unresolved(
                        order_id,
                        EffectiveFrontLineUnresolvedReason::EndAnchorDisplacementExceeded {
                            nearest,
                            maximum: policy.maximum_end_anchor_displacement(),
                        },
                    );
                }
                AnchorCandidates::Within(candidates) => candidates,
            };

        let mut paths = graph.candidate_paths(&start_candidates, &end_candidates);
        if paths.is_empty() {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath,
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
        for path in &mut paths {
            let Some((total, maximum)) =
                projection_deviation(&path.identities, &reference_physical)
            else {
                return unresolved(
                    order_id,
                    EffectiveFrontLineUnresolvedReason::InvalidReferenceTopology,
                );
            };
            path.reference_deviation = total;
            path.maximum_reference_deviation = maximum;
        }
        let minimum_deviation = paths
            .iter()
            .map(|path| path.maximum_reference_deviation)
            .min()
            .unwrap_or(BoundaryDeviation::new(u128::MAX));
        paths.retain(|path| {
            path.maximum_reference_deviation <= policy.maximum_reference_deviation()
        });
        if paths.is_empty() {
            return unresolved(
                order_id,
                EffectiveFrontLineUnresolvedReason::DeviationExceeded {
                    minimum: minimum_deviation,
                    maximum: policy.maximum_reference_deviation(),
                },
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
        paths.sort_by(|first, second| compare_paths(first, second, reference_edges.len(), policy));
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
            .cached_effective_front_line_result(order_id)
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
                            && self.order(unit_id).is_some_and(|plan| {
                                plan.status().is_active()
                                    && matches!(
                                        plan.source(),
                                        MovementPlanSource::Direct | MovementPlanSource::GroupArea
                                    )
                            }) =>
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
        let mut seen = BTreeSet::new();
        for start in starts {
            let Some(first_edges) = self.adjacency.get(&start.endpoint) else {
                continue;
            };
            for end in ends {
                if start.endpoint == end.endpoint {
                    continue;
                }
                for first_edge in first_edges {
                    let Some(identities) =
                        self.walk_path(start.endpoint, *first_edge, end.endpoint)
                    else {
                        continue;
                    };
                    let Some(edges) = identities
                        .iter()
                        .map(|identity| self.edges.get(identity).copied())
                        .collect::<Option<Vec<_>>>()
                    else {
                        continue;
                    };
                    let key = (start.endpoint, end.endpoint, identities.clone());
                    if seen.insert(key) {
                        paths.push(CandidatePath {
                            identities,
                            edges,
                            endpoint_displacement: start
                                .displacement
                                .saturating_add(end.displacement),
                            reference_deviation: BoundaryDeviation::new(0),
                            maximum_reference_deviation: BoundaryDeviation::new(0),
                        });
                    }
                }
            }
        }
        paths
    }

    fn walk_path(
        &self,
        start: BoundaryEndpoint,
        first_edge: PhysicalBoundaryEdge,
        end: BoundaryEndpoint,
    ) -> Option<Vec<PhysicalBoundaryEdge>> {
        let mut current_endpoint = start;
        let mut current_edge = first_edge;
        let mut visited = BTreeSet::new();
        let mut path = Vec::new();
        loop {
            if !visited.insert(current_edge) {
                return None;
            }
            path.push(current_edge);
            let next_endpoint = current_edge.other_endpoint(current_endpoint)?;
            if next_endpoint == end {
                return Some(path);
            }
            let next_edges = self.adjacency.get(&next_endpoint)?;
            let mut onward = next_edges
                .iter()
                .copied()
                .filter(|candidate| *candidate != current_edge);
            let next_edge = onward.next()?;
            if onward.next().is_some() {
                return None;
            }
            current_endpoint = next_endpoint;
            current_edge = next_edge;
        }
    }
}

struct CandidatePath {
    identities: Vec<PhysicalBoundaryEdge>,
    edges: Vec<FrontLineEdge>,
    endpoint_displacement: BoundaryDisplacement,
    reference_deviation: BoundaryDeviation,
    maximum_reference_deviation: BoundaryDeviation,
}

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
) -> Ordering {
    first
        .endpoint_displacement
        .cmp(&second.endpoint_displacement)
        .then_with(|| first.reference_deviation.cmp(&second.reference_deviation))
        .then_with(|| {
            first
                .edges
                .len()
                .abs_diff(reference_length)
                .cmp(&second.edges.len().abs_diff(reference_length))
        })
        .then_with(|| first.edges.len().cmp(&second.edges.len()))
        .then_with(|| match policy.tie_break() {
            FrontLineProjectionTieBreak::LexicographicEdgeSequence => {
                first.edges.cmp(&second.edges)
            }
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
        CommandResult, FormationCapabilities, FormationKind, FormationRecord,
        FrontLineCommandResult, GameCommand, MovementProfile, OobStructuralPolicy,
        OrderOfBattleDefinition, Organisation, OrganisationRecoveryRules, RoutePlan, Strength,
        Unit, UnitDisposition, UnitId, UnitRole, build_provisional_scenario,
    };

    fn state() -> GameState {
        build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap()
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
            FormationId::new(110),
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
    fn deviation_and_implausible_length_limits_have_typed_failures() {
        let (state, order_id, _) = captured_single_edge_fixture();
        let deviation_policy = FrontLineProjectionPolicy::new(
            FrontLineProjectionPolicyVersion::CURRENT,
            BoundaryDisplacement::new(0),
            BoundaryDisplacement::new(0),
            BoundaryDeviation::new(0),
            6,
            FrontLineProjectionTieBreak::LexicographicEdgeSequence,
        );
        assert!(matches!(
            state
                .effective_front_line_with_policy(order_id, deviation_policy)
                .unresolved_reason(),
            Some(EffectiveFrontLineUnresolvedReason::DeviationExceeded { .. })
        ));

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

        assert!(matches!(
            result.unresolved_reason(),
            Some(
                EffectiveFrontLineUnresolvedReason::StartAnchorDisplacementExceeded { .. }
                    | EffectiveFrontLineUnresolvedReason::EndAnchorDisplacementExceeded { .. }
            )
        ));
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
            Some(EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearStartAnchor)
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
            FormationId::new(101),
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
            FormationId::new(110),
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
                .effective_descendant_unit_ids(FormationId::new(110), state.clock().elapsed())
        );
        assert_eq!(assigned, vec![UnitId::new(1001), UnitId::new(1002)]);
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

        assert_eq!(assignments.len(), 4);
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
            BTreeSet::from([0, 1, 2, 3])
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

        assert_eq!(deployment.unit_ids().len(), 4);
        assert_eq!(deployment.assignments().len(), 3);
        assert_eq!(
            deployment
                .assignments()
                .iter()
                .map(|assignment| assignment.stack_slot())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([1, 2, 3])
        );
        let no_capacity = state
            .front_line_deployment_units(order_id)
            .into_iter()
            .filter(|deployment| deployment.status() == FrontLineUnitDeploymentStatus::NoCapacity)
            .collect::<Vec<_>>();
        assert_eq!(no_capacity.len(), 1);
        assert_eq!(no_capacity[0].assigned_target(), None);
        assert_eq!(
            state
                .front_line_coverage(order_id)
                .unwrap()
                .assigned_unit_count(),
            4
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
            1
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
            4
        );
        assert_eq!(
            state.front_line_route_search_count(),
            searches_before_retry + 1
        );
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
        let edge = boundary_edges(&state, FactionId::SideA)
            .into_iter()
            .find(|edge| state.occupants_at(edge.friendly()).is_empty())
            .unwrap();
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(90_002),
                FactionId::SideA,
                "Frontage blocker",
                edge.friendly(),
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let corps_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(102),
            vec![edge],
        );
        let division_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            vec![edge],
        );
        state.advance_one_tick();

        assert_eq!(
            state
                .front_line_order(corps_id)
                .unwrap()
                .deployment()
                .assignments()
                .len(),
            1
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
                    && *coordinate != edge.friendly()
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
            1
        );
        state.advance_one_tick();

        assert_eq!(
            state
                .front_line_order(corps_id)
                .unwrap()
                .deployment()
                .assignments()
                .len(),
            2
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
        let newly_ready = UnitId::new(1001);
        let already_assigned = UnitId::new(1002);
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
            FormationId::new(110),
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
            assignments
                .iter()
                .any(|assignment| assignment.unit_id() == newly_ready)
        );
        assert_eq!(state.front_line_route_search_count(), searches_before + 1);
    }

    #[test]
    fn settled_ticks_perform_no_repeated_frontline_reconciliation_work() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        settle_front_line_deployment(&mut state, order_id);
        let work_before = state.front_line_reconciliation_work_count();

        state.advance_ticks(12);

        assert_eq!(state.front_line_reconciliation_work_count(), work_before);
    }

    #[test]
    fn unrelated_distant_movement_performs_no_frontline_reconciliation_work() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
        settle_front_line_deployment(&mut state, order_id);

        let mover = UnitId::new(2090);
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
        let isolated = UnitId::new(1001);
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
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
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
        assert!(deployment.assigned_target().is_some());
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
                .assignments()
                .len(),
            4
        );
        let division_edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let division_id = create_front_line(
            &mut state,
            FactionId::SideA,
            FormationId::new(110),
            division_edges,
        );
        let division_units = state
            .front_line_order(division_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| assignment.unit_id())
            .collect::<Vec<_>>();
        let corps_units = state
            .front_line_order(corps_id)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .map(|assignment| assignment.unit_id())
            .collect::<Vec<_>>();

        assert_eq!(division_units, vec![UnitId::new(1001), UnitId::new(1002)]);
        assert_eq!(corps_units, vec![UnitId::new(1003), UnitId::new(1004)]);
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
        assert!(deployment.assigned_target().is_some());
        assert!(matches!(
            deployment.status(),
            FrontLineUnitDeploymentStatus::Aligned
                | FrontLineUnitDeploymentStatus::Moving
                | FrontLineUnitDeploymentStatus::Waiting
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
        let routed = UnitId::new(1001);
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
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);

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
            1
        );
    }

    #[test]
    fn routed_battalion_retries_deployment_after_recovery_reactivates_it() {
        let mut state = state();
        let routed = UnitId::new(1001);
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
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);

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
        assert!(after.assigned_target().is_some());
        assert!(matches!(
            after.status(),
            FrontLineUnitDeploymentStatus::Aligned
                | FrontLineUnitDeploymentStatus::Moving
                | FrontLineUnitDeploymentStatus::Waiting
        ));
    }

    #[test]
    fn unresolved_reprojection_releases_membership_and_cancels_owned_movement() {
        let mut state = state();
        let edges = connected_boundary_chain(&state, FactionId::SideA, 3);
        let order_id =
            create_front_line(&mut state, FactionId::SideA, FormationId::new(110), edges);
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

        state.advance_one_tick();

        let deployment = state.front_line_order(order_id).unwrap().deployment();
        assert!(deployment.unit_ids().is_empty());
        assert!(deployment.assignments().is_empty());
        assert!(deployment.is_unresolved());
        assert_eq!(
            state.order(moving).unwrap().status(),
            OrderStatus::Cancelled
        );
        assert_eq!(state.front_line_coverage(order_id).unwrap().level(), None);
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
            [UnitId::new(1001), UnitId::new(1002)]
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
        assert_eq!(
            corps.unit_ids(),
            [
                UnitId::new(1001),
                UnitId::new(1002),
                UnitId::new(1003),
                UnitId::new(1004),
            ]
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
        assert_eq!(
            state
                .front_line_order(corps_id)
                .unwrap()
                .deployment()
                .assignments()
                .len(),
            4
        );
    }
}
