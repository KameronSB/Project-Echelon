use super::*;
use ech_core::{Elevation, MicroHexTile, TerrainClass};

#[test]
fn march_deployment_uses_one_shared_search_and_reports_an_isolated_member() {
    let origin = MicroHexCoord::new(-18, 0);
    let isolated = MicroHexCoord::new(-23, 8);
    let anchor = MicroHexCoord::new(0, 0);
    let mut map = MicroHexMap::new();
    for cell in anchor.checked_within_radius(20).unwrap().chain([isolated]) {
        map.insert(MicroHexTile::new(
            cell,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let cells = map.iter().map(|tile| tile.coordinate()).collect::<Vec<_>>();
    let mut state = GameState::new(map);
    for cell in cells {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    let unit_id = |index: u32| UnitId::new(index + 100);
    for (index, cell, role) in [
        (0, origin, UnitRole::Headquarters),
        (1, MicroHexCoord::new(-17, 0), UnitRole::Battalion),
        (2, MicroHexCoord::new(-17, 1), UnitRole::Battalion),
        (3, isolated, UnitRole::Battalion),
    ] {
        state
            .insert_unit(Unit::new_with_role(
                unit_id(index),
                FactionId::SideB,
                "March fixture",
                cell,
                MovementProfile::ProvisionalGround,
                role,
            ))
            .unwrap();
    }
    let request = RelocationRequest {
        issuing_faction: FactionId::SideB,
        formation: FormationId::new(1),
        hq_destination: anchor,
        facing: HexDirection::East,
    };
    let eligible = [0, 1, 2, 3]
        .map(|index| (unit_id(index), FormationId::new(2)))
        .into_iter()
        .collect();
    let before = state.clone();
    let deployment = state
        .plan_formation_march_deployment(request, Some(unit_id(0)), &eligible, &BTreeMap::new())
        .unwrap();
    assert_eq!(state, before);
    assert_eq!(deployment.participants.len(), 3);
    assert_eq!(deployment.participants[0].destination, anchor);
    assert_eq!(deployment.excluded.len(), 1);
    assert_eq!(deployment.excluded[0].unit_id, unit_id(3));
    assert_eq!(deployment.routing_work.shared_searches, 1);
    assert_eq!(deployment.routing_work.shared_routes, 3);
    for assignment in deployment.participants {
        let mut cost = TravelTicks::ZERO;
        let unit = state.unit(assignment.unit_id).unwrap();
        for edge in assignment.route.path().windows(2) {
            assert_eq!(edge[0].distance_to(edge[1]), 1);
            assert_eq!(
                state.control_at(edge[1]),
                Some(TerritorialControl::Controlled(FactionId::SideB))
            );
            assert!(state.blocking_occupant_for(unit.id(), edge[1]).is_none());
            cost = cost
                .checked_add(crate::movement::edge_duration(
                    &state, unit, edge[0], edge[1],
                ))
                .unwrap();
        }
        assert_eq!(assignment.route.total_duration(), cost);
    }
}

#[test]
fn march_deployment_does_not_fill_a_cell_needed_by_another_route() {
    let anchor = MicroHexCoord::new(0, 0);
    let pass_through = MicroHexCoord::new(3, 0);
    let mut map = MicroHexMap::new();
    for q in 0..=9 {
        for r in 0..=1 {
            let cell = MicroHexCoord::new(q, r);
            map.insert(MicroHexTile::new(
                cell,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut state = GameState::new(map);
    for q in 0..=9 {
        for r in 0..=1 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
    }
    let headquarters = UnitId::new(100);
    let battalion = UnitId::new(101);
    for (id, cell, role) in [
        (
            headquarters,
            MicroHexCoord::new(8, 0),
            UnitRole::Headquarters,
        ),
        (battalion, MicroHexCoord::new(7, 0), UnitRole::Battalion),
        (UnitId::new(102), pass_through, UnitRole::Battalion),
        (UnitId::new(103), pass_through, UnitRole::Battalion),
        (UnitId::new(104), pass_through, UnitRole::Battalion),
    ] {
        state
            .insert_unit(Unit::new_with_role(
                id,
                FactionId::SideA,
                "Congestion fixture",
                cell,
                MovementProfile::ProvisionalGround,
                role,
            ))
            .unwrap();
    }
    let request = RelocationRequest {
        issuing_faction: FactionId::SideA,
        formation: FormationId::new(1),
        hq_destination: anchor,
        facing: HexDirection::East,
    };
    let eligible = BTreeMap::from([
        (headquarters, request.formation),
        (battalion, FormationId::new(2)),
    ]);
    let deployment = state
        .plan_formation_march_deployment(request, Some(headquarters), &eligible, &BTreeMap::new())
        .unwrap();
    assert!(deployment.excluded.is_empty());
    assert!(
        deployment.participants[0]
            .route
            .path()
            .contains(&pass_through)
    );
    assert_ne!(deployment.participants[1].destination, pass_through);
}
