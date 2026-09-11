//! Complete component admission independent of staffing and presentation.
use super::topology::{FrontComponent, FrontComponentKind};
use super::{FactionId, GameState, TerritorialControl};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A component is rejected as a whole; no successful edge subset is published.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum FrontComponentFailureReason {
    InvalidIdentityGeometry,
    InvalidContact,
    InvalidBoundaryAnchor,
    SharedContact,
}

/// Checks exact contact geometry without discovery, projection or unit queries.
/// Candidate ID zero is allowed: identity allocation follows geometry admission.
pub(crate) fn validate_component(
    state: &GameState,
    faction: FactionId,
    component: &FrontComponent,
) -> Result<(), FrontComponentFailureReason> {
    use FrontComponentFailureReason as Failure;
    if component.edges.is_empty()
        || component.vertices.len() != component.edges.len().saturating_add(1)
    {
        return Err(Failure::InvalidIdentityGeometry);
    }
    let closed = component.kind == FrontComponentKind::Closed;
    if (component.vertices.first() == component.vertices.last()) != closed {
        return Err(Failure::InvalidIdentityGeometry);
    }
    let distinct_vertices = component.edges.len() + usize::from(!closed);
    if component
        .vertices
        .iter()
        .take(distinct_vertices)
        .collect::<BTreeSet<_>>()
        .len()
        != distinct_vertices
    {
        return Err(Failure::InvalidIdentityGeometry);
    }
    let mut physical = BTreeSet::new();
    for (edge, pair) in component.edges.iter().zip(component.vertices.windows(2)) {
        let identity = edge
            .physical_edge()
            .ok_or(Failure::InvalidIdentityGeometry)?;
        if !physical.insert(identity)
            || pair[0] == pair[1]
            || !identity.endpoints().contains(&pair[0])
            || !identity.endpoints().contains(&pair[1])
        {
            return Err(Failure::InvalidIdentityGeometry);
        }
        if state.control_at(edge.friendly()) != Some(TerritorialControl::Controlled(faction))
            || state
                .control_at(edge.opposing())
                .is_none_or(|control| control == TerritorialControl::Controlled(faction))
        {
            return Err(Failure::InvalidContact);
        }
    }
    let expected_anchors = component.endpoints().map_or([None; 2], |endpoints| {
        endpoints
            .map(|endpoint| super::boundary_anchor::FrontBoundaryAnchor::at(state.map(), endpoint))
    });
    if component.boundary_anchors != expected_anchors {
        return Err(Failure::InvalidBoundaryAnchor);
    }
    Ok(())
}

/// Primary-first complete components and whole rejected secondary candidates.
/// Rejections retain their original geometry for passive diagnostic attribution.
pub(crate) struct FrontComponentAdmission {
    pub accepted: Vec<FrontComponent>,
    pub rejected: Vec<(FrontComponent, FrontComponentFailureReason)>,
}

/// Invalid primary geometry fails the generation. An invalid independent
/// secondary is excluded in full, while every accepted component remains valid.
pub(crate) fn admit_components(
    state: &GameState,
    faction: FactionId,
    candidates: Vec<FrontComponent>,
) -> Result<FrontComponentAdmission, FrontComponentFailureReason> {
    let mut candidates = candidates.into_iter();
    let primary = candidates
        .next()
        .ok_or(FrontComponentFailureReason::InvalidIdentityGeometry)?;
    validate_component(state, faction, &primary)?;
    let mut physical: BTreeSet<_> = primary
        .edges
        .iter()
        .filter_map(|e| e.physical_edge())
        .collect();
    let mut admitted = FrontComponentAdmission {
        accepted: vec![primary],
        rejected: Vec::new(),
    };
    for candidate in candidates {
        let result = validate_component(state, faction, &candidate).and_then(|()| {
            if candidate
                .edges
                .iter()
                .filter_map(|edge| edge.physical_edge())
                .any(|edge| physical.contains(&edge))
            {
                Err(FrontComponentFailureReason::SharedContact)
            } else {
                Ok(())
            }
        });
        match result {
            Ok(()) => {
                physical.extend(
                    candidate
                        .edges
                        .iter()
                        .filter_map(|edge| edge.physical_edge()),
                );
                admitted.accepted.push(candidate);
            }
            Err(reason) => admitted.rejected.push((candidate, reason)),
        }
    }
    Ok(admitted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontline::topology::{
        anchor_component, component_from_chain, connected_components,
    };
    use crate::frontline::{BoundaryEndpoint, BoundaryGraph, FrontLineEdge, HexDirection};
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    fn state_and_components() -> (GameState, Vec<FrontComponent>) {
        let mut map = MicroHexMap::new();
        let mut edges = Vec::new();
        for q in [-8, 0, 8] {
            let friendly = MicroHexCoord::new(q, -3);
            let opposing = MicroHexCoord::new(q + 1, -3);
            for coordinate in [friendly, opposing] {
                map.insert(MicroHexTile::new(
                    coordinate,
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
            edges.push(FrontLineEdge::new(friendly, opposing, HexDirection::East));
        }
        let mut state = GameState::new(map);
        for edge in &edges {
            state
                .set_control(
                    edge.friendly(),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
            state
                .set_control(
                    edge.opposing(),
                    TerritorialControl::Controlled(FactionId::SideB),
                )
                .unwrap();
        }
        let components = edges
            .iter()
            .map(|edge| {
                let mut component = component_from_chain(&[*edge]);
                anchor_component(&state, &mut component);
                component
            })
            .collect();
        (state, components)
    }

    #[test]
    fn component_failure_rejects_secondary_whole_and_retains_valid_generation_members() {
        let (state, mut components) = state_and_components();
        let primary = components[0].clone();
        let independent = components[2].clone();
        components[1].vertices.pop();
        let rejected = components[1].clone();
        let work = state.work_diagnostics();
        let admitted = admit_components(&state, FactionId::SideA, components.clone()).unwrap();
        assert_eq!(admitted.accepted, vec![primary, independent]);
        assert_eq!(
            admitted.rejected,
            vec![(
                rejected,
                FrontComponentFailureReason::InvalidIdentityGeometry
            )]
        );
        assert_eq!(
            state.work_diagnostics(),
            work,
            "structural validation runs no solvers"
        );
        let twin = admit_components(&state.clone(), FactionId::SideA, components).unwrap();
        assert_eq!(twin.accepted, admitted.accepted);
        assert_eq!(twin.rejected, admitted.rejected);
    }

    #[test]
    fn component_failure_in_primary_invalidates_whole_generation() {
        let (state, mut components) = state_and_components();
        components[0].vertices.clear();
        assert!(matches!(
            admit_components(&state, FactionId::SideA, components),
            Err(FrontComponentFailureReason::InvalidIdentityGeometry)
        ));
    }

    #[test]
    fn component_failure_shared_secondary_edge_never_duplicates_primary_contact() {
        let (state, components) = state_and_components();
        let primary = components[0].clone();
        let admitted = admit_components(
            &state,
            FactionId::SideA,
            vec![primary.clone(), primary.clone()],
        )
        .unwrap();
        assert_eq!(admitted.accepted, vec![primary.clone()]);
        assert_eq!(
            admitted.rejected,
            vec![(primary, FrontComponentFailureReason::SharedContact)]
        );
    }

    #[test]
    fn component_validator_checks_current_contact_and_exact_boundary_witnesses() {
        let (mut state, components) = state_and_components();
        let mut component = components[0].clone();
        assert_eq!(
            validate_component(&state, FactionId::SideA, &component),
            Ok(())
        );
        component.boundary_anchors[0] = None;
        assert_eq!(
            validate_component(&state, FactionId::SideA, &component),
            Err(FrontComponentFailureReason::InvalidBoundaryAnchor)
        );
        component = components[0].clone();
        component.boundary_anchors[0].as_mut().unwrap().endpoint = BoundaryEndpoint::new(0, 0);
        assert_eq!(
            validate_component(&state, FactionId::SideA, &component),
            Err(FrontComponentFailureReason::InvalidBoundaryAnchor)
        );
        component = components[0].clone();
        state
            .set_control(
                component.edges[0].opposing(),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        assert_eq!(
            validate_component(&state, FactionId::SideA, &component),
            Err(FrontComponentFailureReason::InvalidContact)
        );
    }

    #[test]
    fn component_validator_rejects_missing_closed_seam_and_repeated_vertices() {
        let centre = MicroHexCoord::new(-3, -5);
        let mut map = MicroHexMap::new();
        for coordinate in centre.checked_within_radius(1).unwrap() {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for coordinate in centre.checked_within_radius(1).unwrap() {
            state
                .set_control(
                    coordinate,
                    TerritorialControl::Controlled(if coordinate == centre {
                        FactionId::SideA
                    } else {
                        FactionId::SideB
                    }),
                )
                .unwrap();
        }
        let graph = BoundaryGraph::new(state.territorial_boundary(FactionId::SideA)).unwrap();
        let cycle = connected_components(&graph).remove(0);
        assert_eq!(cycle.kind, FrontComponentKind::Closed);
        assert_eq!(validate_component(&state, FactionId::SideA, &cycle), Ok(()));
        let mut broken = cycle.clone();
        broken.edges.pop();
        broken.vertices.pop();
        assert_eq!(
            validate_component(&state, FactionId::SideA, &broken),
            Err(FrontComponentFailureReason::InvalidIdentityGeometry)
        );
        broken = cycle;
        broken.vertices[1] = broken.vertices[0];
        assert_eq!(
            validate_component(&state, FactionId::SideA, &broken),
            Err(FrontComponentFailureReason::InvalidIdentityGeometry)
        );
    }
}
