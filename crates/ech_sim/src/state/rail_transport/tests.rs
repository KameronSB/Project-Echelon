use super::*;
use crate::{RailEdge, RailNode};
use ech_core::{Elevation, MicroHexTile, TerrainClass};

fn cell(q: i32) -> MicroHexCoord {
    MicroHexCoord::new(q, -2)
}
const ID: UnitId = UnitId::new(1);
fn train(ids: &[i32]) -> GameState {
    let mut map = MicroHexMap::new();
    for q in -2..=8 {
        map.insert(MicroHexTile::new(
            cell(q),
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut state = GameState::new(map);
    for q in -2..=8 {
        state
            .set_control(cell(q), TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    for (i, &q) in ids.iter().enumerate() {
        state
            .insert_unit(Unit::new(
                UnitId::new(i as u32 + 1),
                FactionId::SideA,
                format!("Train {i}"),
                cell(q),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state
        .install_railway(
            vec![
                RailNode::station(RailNodeId(1), cell(0), 1),
                RailNode::station(RailNodeId(2), cell(3), 1),
                RailNode::station(RailNodeId(3), cell(6), 1),
            ],
            vec![
                RailEdge::new(
                    RailEdgeId(1),
                    RailNodeId(1),
                    RailNodeId(2),
                    (0..=3).map(cell).collect(),
                    1,
                ),
                RailEdge::new(
                    RailEdgeId(2),
                    RailNodeId(2),
                    RailNodeId(3),
                    (3..=6).map(cell).collect(),
                    1,
                ),
            ],
        )
        .unwrap();
    state
}

fn order(state: &mut GameState, units: &[UnitId], q: i32) -> RailReceipt {
    let result = state.apply_command(&GameCommand::RailRedeploy {
        unit_ids: units.to_vec(),
        target: cell(q),
    });
    let CommandResult::RailRedeployment(receipt) = result else {
        panic!("unexpected receipt: {result:?}")
    };
    receipt
}

#[test]
fn rail_timetable_preserves_physical_identity_and_manual_hold() {
    let mut state = train(&[-1]);
    let initial = state.unit(ID).unwrap().clone();
    assert_eq!(order(&mut state, &[ID, ID], 7).accepted, vec![ID]);
    assert_eq!(state.unit(ID), Some(&initial));
    let mut phases = vec![];
    for _ in 0..50 {
        state.validate_rail_transport().unwrap();
        let Some(t) = state.rail_transport(ID) else {
            break;
        };
        if phases.last() != Some(&t.phase) {
            phases.push(t.phase);
        }
        let unit = state.unit(ID).unwrap();
        assert_eq!(unit.is_in_rail_transit(), t.aboard());
        assert_eq!(
            state.occupants_at(unit.position()).contains(&ID),
            !t.aboard()
        );
        assert_eq!(unit.strength(), initial.strength());
        assert_eq!(unit.organisation(), initial.organisation());
        if t.aboard() {
            assert!(!unit.may_manoeuvre());
            assert!(state.attack_readiness(ID).is_err());
            assert_eq!(state.hostile_adjacency_count(FactionId::SideB, cell(-1)), 0);
        }
        state.advance_one_tick();
    }
    use RailPhase::*;
    assert_eq!(
        phases,
        vec![Assembly, Loading, Transit, Unloading, Reassembly]
    );
    assert_eq!(state.occupants_at(cell(7)), &[ID]);
    assert_eq!(state.rail_transport_stats(), RailTransportStats::default());
    assert!(state.has_player_order(ID));
    state.apply_command(&GameCommand::ResumePlan { unit_ids: vec![ID] });
    assert!(!state.has_player_order(ID));
}

#[test]
fn rail_shared_leases_order_congestion_and_restore_indexes() {
    let mut state = train(&[0, 0, 0, 0]);
    let ids: Vec<_> = (1..=4).map(UnitId::new).collect();
    assert_eq!(order(&mut state, &ids, 6).accepted, ids);
    assert_eq!(state.rail_transport.routes.len(), 1);
    state.advance_one_tick();
    assert_eq!(state.rail_transport_stats().queued, 3);
    assert_eq!(state.rail_station_load(RailNodeId(1)), 1);
    state.advance_ticks(2);
    assert_eq!(state.rail_edge_load(RailEdgeId(1)), 1);
    let mut replay = state.clone();
    replay.rail_transport.index = Default::default();
    replay.units.get_mut(&ID).unwrap().set_rail_transit(false);
    replay.restore_rail_transit().unwrap();
    for _ in 0..100 {
        state.validate_rail_transport().unwrap();
        assert!(state.rail_edge_load(RailEdgeId(1)) <= 1);
        assert!(state.rail_edge_load(RailEdgeId(2)) <= 1);
        assert!(state.rail_station_load(RailNodeId(3)) <= 1);
        assert_eq!(state.rail_transport_stats(), replay.rail_transport_stats());
        assert_eq!(state, replay);
        if !state.rail_transport_active() {
            break;
        }
        state.advance_one_tick();
        replay.advance_one_tick();
    }
    assert!(!state.rail_transport_active());
    assert!(
        ids.iter()
            .all(|&id| state.unit(id).unwrap().position().distance_to(cell(6)) <= 1)
    );
}

#[test]
fn rail_rejected_redirect_preserves_committed_edge_then_turns_at_next_node() {
    let mut state = train(&[0]);
    assert_eq!(order(&mut state, &[ID], 6).accepted, [ID]);
    state.advance_ticks(4);
    let snapshot = state.clone();
    assert_eq!(
        order(&mut state, &[ID], 9).excluded,
        vec![(ID, RailRefusal::FriendlyGround)]
    );
    assert_eq!(state, snapshot);
    assert_eq!(order(&mut state, &[ID], 0).accepted, [ID]);
    state.validate_rail_transport().unwrap();
    state.advance_ticks(5);
    assert_eq!(state.rail_edge_load(RailEdgeId(1)), 1);
    assert_eq!(state.rail_edge_load(RailEdgeId(2)), 0);
    assert!(!state.unit(ID).unwrap().is_on_map());
    state.advance_ticks(12);
    assert_eq!(state.occupants_at(cell(0)), &[ID]);
    assert!(state.has_player_order(ID));
}

#[test]
fn rail_cancel_waits_for_unload_and_never_overfills_a_station() {
    let mut state = train(&[0, 3, 3, 3, 3]);
    assert_eq!(order(&mut state, &[ID], 6).accepted, [ID]);
    state.advance_ticks(4);
    assert_eq!(state.cancel_rail_redeployment(&[ID]).accepted, [ID]);
    state.advance_ticks(9);
    assert_eq!(
        state.rail_transport(ID).unwrap().waiting,
        Some(RailRefusal::GroundBlocked)
    );
    assert_eq!(state.occupants_at(cell(3)).len(), 4);
    assert!(state.unit(ID).unwrap().is_in_rail_transit());
    state.defeat_unit(UnitId::new(3));
    state
        .set_control(cell(3), TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.advance_ticks(7);
    assert!(state.unit(ID).unwrap().is_in_rail_transit());
    state
        .set_control(cell(3), TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    state.advance_ticks(9);
    assert!(!state.rail_transport_active());
    assert_eq!(
        state.occupants_at(cell(3)),
        &[ID, UnitId::new(2), UnitId::new(4), UnitId::new(5)]
    );
    assert!(state.has_player_order(ID));
}

#[test]
fn rail_interruptions_do_not_replay_departure_or_cross_a_closed_segment() {
    let mut state = train(&[0]);
    order(&mut state, &[ID], 6);
    state.advance_ticks(4);
    state.set_rail_edge_open(RailEdgeId(2), false).unwrap();
    state.advance_ticks(15);
    state.validate_rail_transport().unwrap();
    assert_eq!(
        state.rail_transport(ID).unwrap().waiting,
        Some(RailRefusal::Closed)
    );
    assert_eq!(state.rail_edge_load(RailEdgeId(2)), 0);
    assert!(state.unit(ID).unwrap().is_in_rail_transit());
    state.set_rail_edge_open(RailEdgeId(2), true).unwrap();
    state.advance_ticks(16);
    assert_eq!(state.occupants_at(cell(6)), &[ID]);
    assert_eq!(state.rail_transport, RailTransportState::default());
}

#[test]
fn rail_ground_orders_supersede_only_after_admission_and_resume_works() {
    let mut state = train(&[-1]);
    order(&mut state, &[ID], 6);
    state.advance_one_tick();
    let snapshot = state.clone();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: ID,
        destination: cell(99),
    });
    assert_eq!(state, snapshot);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: ID,
        destination: cell(-2),
    });
    assert!(!state.rail_transport_active());
    state.advance_ticks(7);
    assert_eq!(state.occupants_at(cell(-2)), &[ID]);
    order(&mut state, &[ID], 6);
    state.apply_command(&GameCommand::ResumePlan { unit_ids: vec![ID] });
    assert!(!state.rail_transport_active());
    assert!(!state.has_player_order(ID));
}

#[test]
fn rail_validation_rejects_corrupt_route_clock_and_lease() {
    let mut state = train(&[0]);
    order(&mut state, &[ID], 6);
    state.advance_ticks(3);
    state.validate_rail_transport().unwrap();
    let mut bad = state.clone();
    bad.rail_transport.routes.values_mut().next().unwrap().ticks = 0;
    assert!(bad.validate_rail_transport().is_err());
    let mut bad = state.clone();
    bad.rail_transport.active.get_mut(&ID).unwrap().due = 1;
    bad.restore_rail_transit().unwrap();
    assert!(bad.validate_rail_transport().is_err());
    state.rail_transport.active.get_mut(&ID).unwrap().edge = Some(RailEdgeId(2));
    state.restore_rail_transit().unwrap();
    assert!(state.validate_rail_transport().is_err());
}

#[test]
fn rail_assembly_start_budget_is_shared_reconstructed_and_reusable() {
    let mut map = MicroHexMap::new();
    for point in cell(0).checked_within_radius(7).unwrap() {
        map.insert(MicroHexTile::new(
            point,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut state = GameState::new(map);
    for point in cell(0).checked_within_radius(7).unwrap() {
        state
            .set_control(point, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state
        .install_railway(
            vec![
                RailNode::station(RailNodeId(1), cell(0), 3),
                RailNode::station(RailNodeId(2), cell(7), 3),
            ],
            vec![RailEdge::new(
                RailEdgeId(1),
                RailNodeId(1),
                RailNodeId(2),
                (0..=7).map(cell).collect(),
                3,
            )],
        )
        .unwrap();
    let mut ids = Vec::new();
    for point in cell(0)
        .checked_within_radius(6)
        .unwrap()
        .filter(|p| p.q() <= 0)
    {
        for _ in 0..3 {
            let id = UnitId::new(ids.len() as u32 + 1);
            state
                .insert_unit(Unit::new(
                    id,
                    FactionId::SideA,
                    format!("Unit {id}"),
                    point,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            ids.push(id);
        }
    }
    let n = ids.len();
    assert!(n > ASSEMBLY_STARTS_PER_TICK);
    for group in ids.chunks(19) {
        assert_eq!(order(&mut state, group, 7).accepted, group);
    }
    state.validate_rail_transport().unwrap();
    assert_eq!(
        state.rail_transport_stats().queued,
        n - ASSEMBLY_STARTS_PER_TICK
    );
    let initial = state.rail_transport.index.clone();
    state.rail_transport.index = Default::default();
    state.restore_rail_transit().unwrap();
    assert_eq!(initial.assembly, state.rail_transport.index.assembly);
    assert_eq!(initial.available, state.rail_transport.index.available);
    state.cancel_rail_redeployment(&[ID]);
    assert_eq!(order(&mut state, &[ID], 7).accepted, [ID]);
    assert_eq!(state.rail_transport(ID).unwrap().due, 1);
    state.advance_one_tick();
    assert_eq!(
        state.rail_transports().filter(|t| !t.unstarted).count(),
        ASSEMBLY_STARTS_PER_TICK
    );
    state.validate_rail_transport().unwrap();
    state.advance_one_tick();
    assert!(state.rail_transports().all(|t| !t.unstarted));
    assert!(state.rail_transport.index.assembly.is_empty());
}

#[test]
fn rail_axial_shortcut_matches_friendly_solver_and_rejects_ties_and_friction() {
    let mut state = train(&[-2]);
    let direct = |state: &GameState, dest| {
        PlannedRoute::direct_station_leg(
            state,
            state.unit(ID).unwrap(),
            dest,
            TravelTicks::new(512),
        )
    };
    let exact = crate::movement::plan_friendly_route_from(
        &state,
        ID,
        cell(-2),
        cell(3),
        TravelTicks::new(512),
    )
    .unwrap();
    assert_eq!(exact, RoutePlan::Found(direct(&state, cell(3)).unwrap()));
    let diagonal = MicroHexCoord::new(-1, -1);
    for point in [diagonal, MicroHexCoord::new(-2, -1)] {
        state
            .map
            .insert(MicroHexTile::new(
                point,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        state
            .control
            .insert(point, TerritorialControl::Controlled(FactionId::SideA));
    }
    assert!(matches!(
        crate::movement::plan_friendly_route_from(
            &state,
            ID,
            cell(-2),
            diagonal,
            TravelTicks::new(512)
        ),
        Ok(RoutePlan::Found(_))
    ));
    assert!(direct(&state, diagonal).is_none());
    state
        .set_control(cell(0), TerritorialControl::Neutral)
        .unwrap();
    assert!(direct(&state, cell(3)).is_none());
    state
        .set_control(cell(0), TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    state
        .insert_unit(Unit::new(
            UnitId::new(2),
            FactionId::SideB,
            "Enemy",
            diagonal,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    assert!(direct(&state, cell(3)).is_none());
}
