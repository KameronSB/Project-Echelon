use super::*;
use ech_core::{Elevation, MicroHexMap, MicroHexTile};

fn friendly_map(tiles: impl IntoIterator<Item = (MicroHexCoord, i32)>) -> GameState {
    let mut map = MicroHexMap::new();
    for (cell, elevation) in tiles {
        map.insert(MicroHexTile::new(
            cell,
            TerrainClass::Plains,
            Elevation::new(elevation),
            true,
        ))
        .unwrap();
    }
    let cells = map.iter().map(|tile| tile.coordinate()).collect::<Vec<_>>();
    let mut state = GameState::new(map);
    for cell in cells {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state
}

fn add_unit(state: &mut GameState, number: u32, cell: MicroHexCoord) -> UnitId {
    let id = UnitId::new(number);
    state
        .insert_unit(Unit::new(
            id,
            FactionId::SideA,
            "Movement test",
            cell,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    id
}

#[test]
fn shared_formation_route_uses_forward_cost_on_directed_edges() {
    let start = MicroHexCoord::new(-3, 0);
    let middle = MicroHexCoord::new(-2, 0);
    let end = MicroHexCoord::new(-1, 0);
    let mut state = friendly_map([(start, 0), (middle, 700), (end, 0)]);
    let id = add_unit(&mut state, 1, start);
    let approach = SharedFormationApproach::search(
        &state,
        state.unit(id).unwrap(),
        BTreeSet::from([start]),
        &BTreeSet::from([end]),
        10,
    );
    let route = approach.route_from(start).unwrap();
    assert_eq!(route.path(), &[start, middle, end]);
    assert_eq!(route.total_duration(), TravelTicks::new(19));
    let RoutePlan::Found(exact) =
        plan_friendly_route_from(&state, id, start, end, UNBOUNDED_ROUTE_HORIZON).unwrap()
    else {
        panic!("the same friendly exact route must exist");
    };
    assert_eq!(route, exact);
}

#[test]
fn shared_formation_route_avoids_an_expensive_canonical_river_crossing() {
    let start = MicroHexCoord::new(0, 0);
    let alternate = MicroHexCoord::new(0, 1);
    let end = MicroHexCoord::new(1, 0);
    let mut state = friendly_map([(start, 0), (alternate, 0), (end, 0)]);
    let rivers = crate::RiverCrossings::test_environment(state.map(), &[([start, end], 3)]);
    state.set_river_crossings(rivers).unwrap();
    let id = add_unit(&mut state, 1, start);
    let approach = SharedFormationApproach::search(
        &state,
        state.unit(id).unwrap(),
        BTreeSet::from([start]),
        &BTreeSet::from([end]),
        10,
    );
    let route = approach.route_from(start).unwrap();
    assert_eq!(route.path(), &[start, alternate, end]);
    assert_eq!(route.total_duration(), TravelTicks::new(12));
}

#[test]
fn shared_formation_route_exits_full_origins_without_using_them_as_transit() {
    let start = MicroHexCoord::new(-2, 0);
    let full = MicroHexCoord::new(-1, 0);
    let end = MicroHexCoord::new(0, 0);
    let mut state = friendly_map([(start, 0), (full, 0), (end, 0)]);
    let id = add_unit(&mut state, 1, start);
    for n in 2..=5 {
        add_unit(&mut state, n, full);
    }
    let approach = SharedFormationApproach::search(
        &state,
        state.unit(id).unwrap(),
        BTreeSet::from([start, full]),
        &BTreeSet::from([end]),
        10,
    );
    assert!(approach.route_from(start).is_none());
    assert_eq!(approach.route_from(full).unwrap().path(), &[full, end]);
}

#[test]
fn shared_formation_route_only_publishes_settled_origins() {
    let start = MicroHexCoord::new(-3, 0);
    let end = MicroHexCoord::new(-2, 0);
    let mut state = friendly_map([(start, 0), (end, 0)]);
    let id = add_unit(&mut state, 1, start);
    let approach = SharedFormationApproach::search(
        &state,
        state.unit(id).unwrap(),
        BTreeSet::from([start]),
        &BTreeSet::from([end]),
        1,
    );
    assert!(approach.route_from(start).is_none());
    assert_eq!(approach.nodes_visited(), 1);
    assert!(approach.is_exhausted());
}
