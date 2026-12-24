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
fn minimum_edge_bound_still_accepts_a_late_lexicographically_lower_tie() {
    let c = MicroHexCoord::new;
    let (start, end) = (c(-2, -2), c(-1, -1));
    let (low, high) = (c(-2, -1), c(-1, -2));
    // Both cost 17 ticks. The reverse search discovers high first because
    // it pays no ascent to the end, then reaches low with one plains step left.
    let mut state = friendly_map([(start, 0), (low, 0), (high, 500), (end, 500)]);
    let id = add_unit(&mut state, 1, start);
    let field = SharedFormationApproach::search(
        &state,
        state.unit(id).unwrap(),
        BTreeSet::from([start]),
        &BTreeSet::from([end]),
        state.map().len(),
    );
    let route = field.route_from(start).unwrap();
    assert_eq!(route.total_duration(), TravelTicks::new(17));
    assert_eq!(route.path(), &[start, low, end]);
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

/// Synthetic only. Give a coarse corridor every advantage: its construction,
/// parent lookup and clipping happen outside the timed shared micro search.
#[test]
#[ignore = "opt-in long-distance synthetic macro corridor comparison"]
fn redeployment_corridor_probe() {
    let c = MicroHexCoord::new;
    let parent = |cell: MicroHexCoord| {
        let p = cell.macro_parent();
        c(p.q(), p.r())
    };
    let origins = (-2..=2).map(|r| c(-72, r)).collect::<BTreeSet<_>>();
    let target = BTreeSet::from([c(72, 0)]);
    let line = (-72..=72)
        .map(|q| parent(c(q, 0)))
        .chain(origins.iter().copied().map(parent))
        .collect::<BTreeSet<_>>();
    let buffer = line
        .iter()
        .flat_map(|p| p.checked_within_radius(1).unwrap())
        .collect::<BTreeSet<_>>();
    for terrain in ["plain", "ridge", "gap"] {
        let mut reference = None;
        for (name, corridor) in [
            ("full", None),
            ("line", Some(&line)),
            ("buffer", Some(&buffer)),
        ] {
            let cells = (-80..=80).flat_map(|q| (-26..=26).map(move |r| c(q, r)));
            let mut state = friendly_map(
                cells
                    .filter(|cell| {
                        corridor.is_none_or(|mask| mask.contains(&parent(*cell)))
                            && (terrain != "gap" || cell.q() != 0 || cell.r() >= 20)
                    })
                    .map(|cell| {
                        let raised = terrain == "ridge" && cell.q() == 0 && cell.r().abs() < 20;
                        (cell, if raised { 20_000 } else { 0 })
                    }),
            );
            let id = add_unit(&mut state, 1, c(-72, 0));
            let measure = || {
                SharedFormationApproach::search(
                    &state,
                    state.unit(id).unwrap(),
                    origins.clone(),
                    &target,
                    state.map().len(),
                )
            };
            let field = measure();
            let routes = origins
                .iter()
                .map(|&p| field.route_from(p))
                .collect::<Vec<_>>();
            let identical = reference.get_or_insert_with(|| routes.clone()) == &routes;
            let mut elapsed = Vec::new();
            for _ in 0..5 {
                let before = std::time::Instant::now();
                std::hint::black_box(measure());
                elapsed.push(before.elapsed());
            }
            elapsed.sort();
            eprintln!(
                "{terrain} {name}: {} nodes, {} reachable, identical={identical}, median={:?}",
                field.nodes_visited(),
                routes.iter().flatten().count(),
                elapsed[2]
            );
            if corridor.is_none() || terrain == "plain" {
                assert_eq!(routes.iter().flatten().count(), origins.len());
            } else {
                assert!(!identical, "clipping must reveal this fixture's detour");
            }
        }
    }
}
