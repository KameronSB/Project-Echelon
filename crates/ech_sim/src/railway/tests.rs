use super::*;
use FactionId::{SideA, SideB};
use ech_core::{SyntheticMapConfig, generate_synthetic_map, imported_map::ImportedMap};

const C: fn(i32, i32) -> MicroHexCoord = MicroHexCoord::new;

fn setup() -> GameState {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let mut game = GameState::new(map);
    game.install_provisional_control();
    game.install_free_play_railway().unwrap();
    game
}

#[test]
fn interrupted_track_rechecks_interior_and_preserves_direction() {
    let mut game = setup();
    let (a, b) = (C(-4, 0), C(-4, 8));
    let before = game.clone();
    let direct = game.rail_route(SideA, a, b).unwrap();
    assert_eq!(direct.ticks, 16);
    assert_eq!(direct.capacity, 3);
    assert_eq!(direct.edges, [RailEdgeId(1), RailEdgeId(2)]);
    assert_eq!(direct.path, a.line_to(b).collect::<Vec<_>>());
    assert_eq!(game.rail_route(SideA, C(-5, 0), b).unwrap(), direct);
    assert_eq!(game.rail_work().cache_hits, 1);
    assert_eq!(game.rail_work().searches, 1);
    assert_eq!(game, before);
    assert_eq!(game.rail_route(SideB, a, b), Err(RailError::InvalidOrigin));
    assert_eq!(
        game.rail_route(SideA, a, C(4, 0)),
        Err(RailError::InvalidDestination)
    );
    assert_eq!(game.rail_route(SideA, a, a), Err(RailError::NoRoute));
    assert_eq!(game.rail_route(SideB, C(4, 0), C(4, -8)).unwrap().ticks, 16);
    assert!(game.set_rail_edge_open(RailEdgeId(1), false).unwrap());
    assert!(!game.set_rail_edge_open(RailEdgeId(1), false).unwrap());
    assert!(!game.rail_route_open(SideA, &direct));
    assert!(game.railway().validate_route(&direct));
    let reverse = game.rail_route(SideA, b, a).unwrap();
    assert_eq!(reverse.embark, b);
    assert_eq!(reverse.disembark, a);
    assert!(reverse.nodes.contains(&RailNodeId(15)));
    assert!(reverse.ticks > direct.ticks);
    assert!(game.rail_route_open(SideA, &reverse));
    assert!(game.railway().validate_route(&reverse));
    let onward = game.rail_route_via(SideA, RailNodeId(15), b).unwrap();
    assert_eq!(onward.embark, C(-8, 4));
    assert!(game.railway().validate_route(&onward));
    game.set_rail_edge_open(RailEdgeId(1), true).unwrap();
    assert_eq!(game.rail_route(SideA, a, b).unwrap(), direct);
    game.set_control(C(-4, 2), TerritorialControl::Controlled(SideB))
        .unwrap();
    assert!(!game.rail_route_open(SideA, &direct));
    assert_ne!(game.rail_route(SideA, a, b).unwrap(), direct);
    game.set_control(C(-8, 2), TerritorialControl::Neutral)
        .unwrap();
    assert_eq!(game.rail_route(SideA, a, b), Err(RailError::NoRoute));
}

#[test]
fn rail_snapshot_reconstructs_indexes_and_rejects_bad_geometry() {
    let mut game = setup();
    let mut route = game.rail_route(SideA, C(-4, 0), C(-4, 8)).unwrap();
    route.path.reverse();
    assert!(!game.railway().validate_route(&route));
    game.set_rail_edge_open(RailEdgeId(2), false).unwrap();
    let encoded = bincode::serialize(game.railway()).unwrap();
    let mut graph: Railway = bincode::deserialize(&encoded).unwrap();
    graph.rebuild_after_load(game.map()).unwrap();
    assert_eq!(&graph, game.railway());
    assert_eq!(graph.station_at(C(-4, 0)).unwrap().id, RailNodeId(1));
    assert!(!graph.edge(RailEdgeId(2)).unwrap().open);
    graph.edges.get_mut(&RailEdgeId(1)).unwrap().ticks += 1;
    assert_eq!(
        graph.rebuild_after_load(game.map()),
        Err(RailError::InvalidGraph)
    );
}

#[test]
fn malformed_custom_railway_cannot_partially_install() {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let mut game = GameState::new(map);
    game.install_provisional_control();
    let a = RailNode::station(RailNodeId(1), C(-9, 2), 1);
    let b = RailNode::station(RailNodeId(2), C(-3, 2), 1);
    let bad = RailEdge::new(RailEdgeId(1), a.id, b.id, vec![a.coord, b.coord], 1);
    assert_eq!(
        game.install_railway(vec![a.clone(), b.clone()], vec![bad]),
        Err(RailError::InvalidGraph)
    );
    assert!(game.railway().is_empty());
    let edge = RailEdge::new(
        RailEdgeId(1),
        a.id,
        b.id,
        a.coord.line_to(b.coord).collect(),
        1,
    );
    game.install_railway(vec![a.clone(), b.clone()], vec![edge])
        .unwrap();
    assert_eq!(
        game.rail_route(SideA, a.coord, b.coord).unwrap().capacity,
        1
    );
    assert_eq!(
        game.rail_route(SideA, C(i32::MIN, 0), b.coord),
        Err(RailError::InvalidOrigin)
    );
}

#[test]
fn parallel_corridors_search_once_per_station_pair() {
    let map = generate_synthetic_map(SyntheticMapConfig::new(32)).unwrap();
    let mut game = GameState::new(map);
    game.install_provisional_control();
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for row in 0..5 {
        let from = RailNodeId(2 * row + 1);
        let to = RailNodeId(2 * row + 2);
        let start = C(8, row as i32);
        let end = C(22, row as i32);
        nodes.push(RailNode::station(from, start, 3));
        nodes.push(RailNode::station(to, end, 3));
        edges.push(RailEdge::new(
            RailEdgeId(row + 1),
            from,
            to,
            start.line_to(end).collect(),
            3,
        ));
    }
    game.install_railway(nodes, edges).unwrap();
    for row in 0..5 {
        for q in 4..=13 {
            let route = game.rail_route(SideB, C(q, row), C(24, row)).unwrap();
            assert_eq!((route.embark, route.disembark), (C(8, row), C(22, row)));
        }
    }
    assert_eq!(game.rail_work().searches, 5);
    assert_eq!(game.rail_work().cache_hits, 45);
}

#[test]
#[ignore = "requires the Northern Italy V3 package"]
fn railway_v3_membership_and_footprint() {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ImportedMap::load(&directory).unwrap();
    let mut game = GameState::new(data.map);
    crate::scenario::deploy_northern_italy_roster(&mut game).unwrap();
    game.install_free_play_railway().unwrap();
    let rail = game.railway();
    assert_eq!(rail.stations().count(), 39);
    assert_eq!(rail.edges().len(), 52);
    for (&q, column) in &rail.index.stations {
        for (&r, stations) in column {
            for &(id, _) in stations {
                let node = rail.node(id).unwrap();
                let parent = &data.macro_details[&data.cells[&node.coord].macro_id];
                assert_eq!(
                    C(q, r),
                    C(
                        parent.center_r - 1939,
                        3574 - parent.center_q - parent.center_r
                    )
                );
            }
        }
    }
    for (side, origin, target) in [(SideA, C(-5, -1), C(-4, 20)), (SideB, C(5, 1), C(4, -20))] {
        let route = game.rail_route(side, origin, target).unwrap();
        assert!(game.rail_route_open(side, &route));
        assert_eq!(route.disembark, target);
    }
}
