//! Passive observations captured during reconciliation, never retry/planner inputs.
use super::topology::{EffectiveFrontageTopology, FrontComponentId, FrontComponentKind};
use super::*;

/// Why a locally examined contact does not belong to this authored responsibility.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FrontContactOmission {
    ComponentRejected(crate::FrontComponentFailureReason),
    OutsidePrimarySpan,
    OutsideRetainedSpan,
    NoLocalLineage,
    InvalidLocalGraph,
    UnresolvedTopology,
}

/// Passive explanation of why local ownership history was not used for this solve.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontContinuationRejection {
    IncompleteResponsibilityReplacement,
    ProjectionAdmitsNewSpan,
    ExcessiveLocalChange,
    InvalidCurrentContact,
    NoOpenPrimary,
    AmbiguousPrimary,
}

/// Eligibility is geometry-only. Staffing and combat roles cannot reject an edge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontContactObservation {
    pub edge: FrontLineEdge,
    pub omission: Option<FrontContactOmission>,
    pub component: Option<(FrontComponentId, FrontComponentKind)>,
}

/// Last complete solver observation. Absence after clearing disposable state is
/// reported as unavailable; diagnostic reads never reconstruct it with a solver.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FrontContactAudit {
    pub generation: u64,
    pub control_revision: u64,
    pub unresolved: Option<EffectiveFrontLineUnresolvedReason>,
    pub primary_projection_rejection: Option<EffectiveFrontLineUnresolvedReason>,
    pub continuation_edges: usize,
    pub used_contact_continuation: bool,
    pub continuation_rejection: Option<FrontContinuationRejection>,
    pub edges: Vec<FrontContactObservation>,
}

impl FrontContactAudit {
    pub(super) fn examine(&mut self, boundary: &TerritorialBoundary) {
        self.edges = boundary
            .edges()
            .iter()
            .map(|&edge| FrontContactObservation {
                edge,
                omission: Some(FrontContactOmission::InvalidLocalGraph),
                component: None,
            })
            .collect();
    }

    pub(super) fn classify(
        &mut self,
        edges: &[FrontLineEdge],
        reason: Option<FrontContactOmission>,
    ) {
        let identities: BTreeSet<_> = edges.iter().filter_map(|e| e.physical_edge()).collect();
        for observation in &mut self.edges {
            if observation
                .edge
                .physical_edge()
                .is_some_and(|e| identities.contains(&e))
            {
                observation.omission = reason;
            }
        }
    }

    pub(crate) fn committed(
        &mut self,
        topology: &EffectiveFrontageTopology,
        control_revision: u64,
    ) {
        self.generation = topology.generation;
        self.control_revision = control_revision;
        self.unresolved = topology.unresolved;
        let components: BTreeMap<_, _> = topology
            .components
            .iter()
            .flat_map(|c| c.edges.iter().map(move |e| (*e, (c.id, c.kind))))
            .collect();
        for observation in &mut self.edges {
            observation.component = components.get(&observation.edge).copied();
            if topology.unresolved.is_some() {
                observation.omission = Some(FrontContactOmission::UnresolvedTopology);
            }
        }
    }
}
