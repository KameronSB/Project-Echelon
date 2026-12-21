//! Ordinary Free Play reserve/rear-support reproduction near Piacenza.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;
use std::path::PathBuf;

fn issue(state: &mut GameState, side: FactionId, command: GameCommand) -> CommandResult {
    let country = state.unique_country_for_faction(side).unwrap();
    state.apply_country_command(country, &command).unwrap()
}

fn report(state: &GameState, side: FactionId, corps: FormationId, source: FrontLineOrderId) {
    let record = state.defensive_operation(source).unwrap();
    let line = state.front_line_order(source).unwrap();
    let effective = state.committed_effective_front_line_result(source).unwrap();
    let sectors = state
        .front_line_subordinate_sector_partition_for_effective(source, effective)
        .unwrap()
        .unwrap();
    println!(
        "PIACENZA {side:?} tick={} owner={corps:?} reserve_target={} available={} local={} surplus={}",
        state.clock().elapsed().value(),
        record.reserve_target_power,
        record.reserve_available_power,
        record.reserves.len(),
        record.surplus.len()
    );
    for sector in sectors.sectors() {
        println!(
            "SECTOR {:?}: {:?}",
            sector.direct_subordinate(),
            sectors.positions_for_sector(*sector)
        );
    }
    for child in state
        .oob()
        .effective_children(corps, state.clock().elapsed())
    {
        let id = child.id();
        let hq = child
            .hq_unit()
            .and_then(|hq| state.unit(hq))
            .map(Unit::position);
        println!("CHILD {id:?} HQ={hq:?}");
        if let Some(reserve) = state.reserve_formation(id) {
            println!(
                "GROUP {:?} phase={:?} anchor={:?} owner={:?}",
                id, reserve.state, reserve.staging, reserve.owner
            );
        }
    }
    for id in line.deployment().unit_ids() {
        let unit = state.unit(*id).unwrap();
        let duty = state.unit_duty(*id).unwrap();
        let branch = state
            .oob()
            .battalion_formation_for_unit(*id)
            .and_then(|leaf| {
                state
                    .oob()
                    .effective_parent(leaf.id(), state.clock().elapsed())
            })
            .map(FormationRecord::id);
        let supply = state.unit_supply_status(*id);
        println!(
            "UNIT {id:?} role={:?} branch={branch:?} sector={:?} group={:?} reserve_owner={:?} at={:?} target={:?} status={:?} supply={:?} {}",
            duty.role,
            duty.frontage.and_then(|front| front.sector),
            duty.reserve_formation,
            duty.reserve_owner,
            unit.position(),
            duty.destination,
            duty.execution,
            supply.map(|s| (s.stock, s.reason)),
            duty.reason
        );
    }
}

fn main() {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&directory).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let base = build_northern_italy_free_play(data.map, rivers).unwrap();
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut state = base.clone();
        let offset = if side == FactionId::SideA { 0 } else { 100 };
        let result = issue(
            &mut state,
            side,
            GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: [110, 112, 115, 130]
                    .map(|n| FormationId::new(n + offset))
                    .to_vec(),
            },
        );
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("{result:?}");
        };
        let edges = (-3..=0)
            .flat_map(|r| {
                let west = MicroHexCoord::new(0, r);
                let northeast = MicroHexCoord::new(1, r - 1);
                let east = MicroHexCoord::new(1, r);
                if side == FactionId::SideA {
                    [
                        FrontLineEdge::new(west, northeast, HexDirection::NorthEast),
                        FrontLineEdge::new(west, east, HexDirection::East),
                    ]
                } else {
                    [
                        FrontLineEdge::new(northeast, west, HexDirection::SouthWest),
                        FrontLineEdge::new(east, west, HexDirection::West),
                    ]
                }
            })
            .collect();
        let result = issue(
            &mut state,
            side,
            GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: side,
                commanding_formation: corps_id,
                edges,
            },
        );
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("{result:?}");
        };
        for target_tick in [0, 200, 600, 700] {
            while state.clock().elapsed().value() < target_tick {
                state.advance_one_tick();
            }
            state.validate_combat_indexes().unwrap();
            state.validate_movement_order_index().unwrap();
            report(&state, side, corps_id, order_id);
        }
    }
}
