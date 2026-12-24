//! One writer continues uninterrupted. Two independent readers must restore
//! the same suspended railway, supply and combat state using only the save,
//! immutable terrain and supply policy. Compare every subsequent tick.
use std::{collections::BTreeSet, fs, path::PathBuf, process::Command};

use ech_core::{Elevation, MicroHexCoord as Cell, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    CommandResult, FactionId, FrozenSimulation, GameCommand, GameState, MovementProfile, RailEdge,
    RailEdgeId, RailNode, RailNodeId, RiverCrossings, SaveMetadata, SupplyConfig, SupplySource,
    SupplySourceId, TerritorialControl, Unit, UnitId, decode_save, encode_save, map_fingerprint,
};

const SIDES: [(FactionId, i32, u32); 2] = [(FactionId::SideA, -1, 1), (FactionId::SideB, 1, 4)];

fn environment() -> (MicroHexMap, SupplyConfig) {
    let mut map = MicroHexMap::new();
    for q in -16..=16 {
        map.insert(MicroHexTile::new(
            Cell::new(q, 0),
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let sources = SIDES.map(|(faction, sign, first)| SupplySource {
        id: SupplySourceId::new(first),
        faction,
        location: Cell::new(sign * 5, 0),
        output_per_cycle: 1,
        range_cost: 12,
    });
    (map, SupplyConfig::v1(sources.to_vec()))
}

fn interrupt(state: &mut GameState, open: bool) {
    for (_, _, first) in SIDES {
        assert!(
            state
                .set_rail_edge_open(RailEdgeId(first + 1), open)
                .unwrap()
        );
    }
}

fn setup(map: MicroHexMap, config: SupplyConfig) -> GameState {
    let mut state = GameState::new(map);
    for q in -16..=16 {
        let side = if q <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(Cell::new(q, 0), TerritorialControl::Controlled(side))
            .unwrap();
    }
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for (side, sign, first) in SIDES {
        for n in 0..3 {
            let id = first + n;
            let q = 5 + 4 * n as i32;
            nodes.push(RailNode::station(RailNodeId(id), Cell::new(sign * q, 0), 1));
            if n < 2 {
                edges.push(RailEdge::new(
                    RailEdgeId(id),
                    RailNodeId(id),
                    RailNodeId(id + 1),
                    (q..=q + 4).map(|x| Cell::new(sign * x, 0)).collect(),
                    1,
                ));
            }
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    side,
                    "Passenger",
                    Cell::new(sign * 5, 0),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
    }
    for (id, side, q) in [(7, FactionId::SideA, 0), (8, FactionId::SideB, 1)] {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                side,
                "Contact",
                Cell::new(q, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state.install_railway(nodes, edges).unwrap();
    state.enable_supply(config).unwrap();
    let attack = GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(7)],
        target: Cell::new(1, 0),
    };
    assert!(matches!(
        state.apply_faction_command(FactionId::SideA, &attack),
        Ok(CommandResult::AttackOrder(_))
    ));
    for (side, sign, first) in SIDES {
        let unit_ids: Vec<_> = (first..first + 3).map(UnitId::new).collect();
        // Mix the active attacker or defender into the rail selection.
        // Refusing that one member must preserve the battle on both sides.
        let engaged = UnitId::new(if sign < 0 { 7 } else { 8 });
        let combat = state.engagement_for_unit(engaged).unwrap();
        let order = GameCommand::RailRedeploy {
            unit_ids: unit_ids.iter().copied().chain([engaged]).collect(),
            target: Cell::new(sign * 13, 0),
        };
        let before = frozen(&state);
        assert!(
            state
                .apply_faction_command(side.opposite(), &order)
                .is_err()
        );
        assert_eq!(before, frozen(&state));
        let CommandResult::RailRedeployment(receipt) =
            state.apply_faction_command(side, &order).unwrap()
        else {
            panic!("unexpected rail receipt")
        };
        assert_eq!(receipt.accepted, unit_ids);
        assert_eq!(receipt.excluded, [(engaged, ech_sim::RailRefusal::Engaged)]);
        assert_eq!(state.engagement_for_unit(engaged), Some(combat));
        assert!(state.rail_transport(engaged).is_none() && !state.has_player_order(engaged));
        state.validate_combat_indexes().unwrap();
    }
    for _ in 0..24 {
        advance(&mut state);
        if SIDES.iter().all(|&(_, _, first)| {
            (first..first + 3).any(|id| state.unit(UnitId::new(id)).unwrap().is_in_rail_transit())
        }) {
            break;
        }
    }
    assert!(state.combats().next().is_some());
    assert!(state.rail_transport_stats().queued > 0);
    assert!(state.units().filter(|u| u.is_in_rail_transit()).count() >= 2);
    interrupt(&mut state, false);
    state
}

fn frozen(state: &GameState) -> Vec<u8> {
    FrozenSimulation::capture(state)
        .unwrap()
        .canonical_bytes()
        .unwrap()
}

fn advance(state: &mut GameState) {
    let stocks: Vec<_> = (1..=6)
        .map(|n| {
            let id = UnitId::new(n);
            (id, state.unit_supply_status(id).unwrap().stock)
        })
        .collect();
    state.advance_one_tick();
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
    assert_eq!(state.units().len(), 8);
    let mut occupied = BTreeSet::new();
    for tile in state.map().iter() {
        let at = tile.coordinate();
        let occupants = state.occupants_at(at);
        assert!(occupants.len() <= 4);
        for &id in occupants {
            assert!(occupied.insert(id));
            assert_eq!(state.unit(id).unwrap().position(), at);
        }
    }
    for (id, previous) in stocks {
        let unit = state.unit(id).unwrap();
        assert_eq!(unit.strength(), unit.maximum_strength());
        assert_eq!(unit.organisation(), unit.maximum_organisation());
        assert_eq!(unit.is_on_map(), !unit.is_in_rail_transit());
        assert_eq!(occupied.contains(&id), unit.is_on_map());
        if unit.is_in_rail_transit() {
            assert!(!unit.may_manoeuvre());
            assert!(state.attack_eligibility(id, Cell::new(1, 0)).is_err());
            assert!(!unit.can_capture_territory());
        }
        let supply = state.unit_supply_status(id).unwrap();
        let expected = if state.clock().elapsed().value().is_multiple_of(4) {
            previous - supply.last_consumed + supply.last_refill
        } else {
            previous
        };
        assert_eq!(supply.stock, expected);
        assert!(supply.stock <= supply.capacity);
    }
    for node in state.railway().stations() {
        assert!(state.rail_station_load(node.id) <= node.capacity);
    }
    for edge in state.railway().edges() {
        assert!(state.rail_edge_load(edge.id) <= edge.capacity);
    }
}

#[test]
#[ignore = "requires the Northern Italy V3 package"]
fn rail_v3_cross_border_segment_requires_continuous_friendly_control() {
    use ech_core::imported_map::ImportedMap;
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    // Load the actual registered map and authored network. Use a single
    // passenger to isolate interior control changes from station congestion.
    let mut base = GameState::new(ImportedMap::load(&directory).unwrap().map);
    base.install_free_play_railway().unwrap();
    let bridge = RailEdgeId(200);
    let edge = base.railway().edge(bridge).unwrap();
    assert_eq!((edge.capacity, edge.ticks), (2, 16));
    let footprint = edge.path.clone();
    let gate = Cell::new(0, 0);
    assert!(footprint.contains(&gate));
    for &cell in &footprint {
        let side = if cell.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        base.set_control(cell, TerritorialControl::Controlled(side))
            .unwrap();
    }
    for (side, sign, first) in SIDES {
        let origin = Cell::new(4 * sign, 0);
        let target = Cell::new(-4 * sign, 0);
        let id = UnitId::new(first);
        let mut state = base.clone();
        state
            .insert_unit(Unit::new(
                id,
                side,
                "Border passenger",
                origin,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        assert!(!state.rail_edge_open(side, bridge));
        for &cell in &footprint {
            let controller = if cell == gate { side.opposite() } else { side };
            state
                .set_control(cell, TerritorialControl::Controlled(controller))
                .unwrap();
        }
        // Friendly stations alone are insufficient. A later capture must also
        // invalidate any previously retained negative route lookup.
        assert!(state.rail_route(side, origin, target).is_err());
        state
            .set_control(gate, TerritorialControl::Controlled(side))
            .unwrap();
        assert_eq!(
            state.rail_route(side, origin, target).unwrap().edges,
            [bridge]
        );
        let command = GameCommand::RailRedeploy {
            unit_ids: vec![id],
            target,
        };
        assert!(matches!(state.apply_faction_command(side, &command),
            Ok(CommandResult::RailRedeployment(receipt)) if receipt.accepted == [id]));
        for _ in 0..16 {
            state.advance_one_tick();
            if state.rail_edge_load(bridge) == 1 {
                break;
            }
        }
        assert_eq!(state.rail_edge_load(bridge), 1);
        state
            .set_control(gate, TerritorialControl::Controlled(side.opposite()))
            .unwrap();
        state.advance_ticks(24);
        assert_eq!(
            state.control_at(gate),
            Some(TerritorialControl::Controlled(side.opposite()))
        );
        assert!(state.unit(id).unwrap().is_in_rail_transit());
        assert!(state.occupants_at(origin).is_empty() && state.occupants_at(target).is_empty());
        assert!(!state.rail_edge_open(side, bridge));
        state
            .set_control(gate, TerritorialControl::Controlled(side))
            .unwrap();
        state.advance_ticks(32);
        assert_eq!(state.occupants_at(target), &[id]);
        assert_eq!(state.rail_edge_load(bridge), 0);
        assert!(state.has_player_order(id) && state.rail_transport(id).is_none());
    }
}

#[test]
fn shared_rail_routes_and_paused_reads_preserve_batched_continuation() {
    let (map, config) = environment();
    let mut live = setup(map, config);
    let mut batched = live.clone();
    let before = frozen(&live);
    let work = live.rail_work();
    // Each opposing three-passenger group shares one pair of stations.
    assert_eq!(work.searches, 2);
    for _ in 0..100 {
        std::hint::black_box(live.rail_transport_stats());
        for t in live.rail_transports() {
            std::hint::black_box(live.rail_transport_route(t.unit_id));
        }
        for edge in live.railway().edges() {
            std::hint::black_box(live.rail_edge_load(edge.id));
        }
    }
    assert_eq!(work, live.rail_work());
    assert_eq!(before, frozen(&live));
    for ticks in [12, 116] {
        batched.advance_ticks(ticks);
        for _ in 0..ticks {
            advance(&mut live);
        }
        assert_eq!(frozen(&live), frozen(&batched));
        if ticks == 12 {
            interrupt(&mut live, true);
            interrupt(&mut batched, true);
        }
    }
}

#[test]
fn rail_replay_mid_interruption_in_two_fresh_processes() {
    let root = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    let dir = root.join(format!("rail-replay-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut traces = Vec::new();
    for phase in ["write", "reader1", "reader2"] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "rail_process_worker", "--ignored", "--nocapture"])
            .env("ECH_RAIL_REPLAY_PHASE", phase)
            .env("ECH_RAIL_REPLAY_DIR", &dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{phase}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let trace = fs::read_to_string(dir.join(format!("{phase}.txt"))).unwrap();
        assert_eq!(trace.lines().count(), 128);
        traces.push(trace);
    }
    assert!(traces.windows(2).all(|pair| pair[0] == pair[1]));
    eprintln!(
        "Project Echelon matched 128 continuation ticks in two fresh readers at {}",
        dir.display()
    );
}

#[test]
#[ignore = "launched by rail_replay_mid_interruption_in_two_fresh_processes"]
fn rail_process_worker() {
    let Ok(phase) = std::env::var("ECH_RAIL_REPLAY_PHASE") else {
        return;
    };
    let dir = PathBuf::from(std::env::var_os("ECH_RAIL_REPLAY_DIR").unwrap());
    let (map, config) = environment();
    let metadata = SaveMetadata {
        name: "Rail interruption".into(),
        scenario: "rail-interruption-test-v1".into(),
        map_fingerprint: map_fingerprint(&map),
        content_fingerprint: config.fingerprint(),
        player_faction: None,
        objective_demo: None,
    };
    let checkpoint = dir.join("interrupted.echsave");
    let mut state = if phase == "write" {
        let state = setup(map, config);
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let mut mismatched = metadata.clone();
        mismatched.scenario = ech_sim::FREE_PLAY_SCENARIO_ID.into();
        assert!(encode_save(&mismatched, &snapshot).is_err());
        let bytes = encode_save(&metadata, &snapshot).unwrap();
        assert_eq!(
            &bytes[8..12],
            &ech_sim::RAIL_SAVE_FORMAT_VERSION.to_le_bytes()
        );
        fs::write(checkpoint, bytes).unwrap();
        fs::write(
            dir.join("canonical.bin"),
            snapshot.canonical_bytes().unwrap(),
        )
        .unwrap();
        state
    } else {
        let (identity, snapshot) = decode_save(&fs::read(checkpoint).unwrap()).unwrap();
        assert_eq!(identity, metadata);
        let state = snapshot
            .restore_with_supply_environment(map, RiverCrossings::default(), config)
            .unwrap();
        assert_eq!(frozen(&state), fs::read(dir.join("canonical.bin")).unwrap());
        state
    };
    assert_eq!(state.railway().edges().filter(|edge| !edge.open).count(), 2);
    let mut trace = Vec::new();
    let mut departed = BTreeSet::new();
    for step in 0..128 {
        if step == 12 {
            interrupt(&mut state, true);
        }
        for unit in state.units().filter(|u| u.is_in_rail_transit()) {
            departed.insert(unit.id());
        }
        advance(&mut state);
        trace.push(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    assert_eq!(departed.len(), 6);
    assert_eq!(state.rail_transport_stats().active, 0);
    for (_, sign, first) in SIDES {
        for id in (first..first + 3).map(UnitId::new) {
            let unit = state.unit(id).unwrap();
            assert!(unit.is_on_map() && state.has_player_order(id));
            assert!(unit.position().distance_to(Cell::new(sign * 13, 0)) <= 2);
        }
    }
    fs::write(dir.join(format!("{phase}.txt")), trace.join("\n")).unwrap();
}
