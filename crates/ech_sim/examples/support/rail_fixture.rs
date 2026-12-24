//! Shared scripted workload for the headless and native release measurements.
//! Each row of the Presentation V2 personnel fixture contains 100 units per
//! faction. Leave the nearest and furthest Divisions out of rail transport.
use ech_core::MicroHexCoord as Cell;
use ech_sim::{
    CommandAuthorityRejection, CommandResult, FactionId, GameCommand, GameState, RailEdge,
    RailEdgeId, RailNode, RailNodeId, UnitId,
};

pub const WINDOW: usize = 128;
pub const CLOSE: usize = 20;
pub const REOPEN: usize = 56;

fn corridors(count: usize) -> impl Iterator<Item = (i32, i32, u32)> {
    (0..(count / 200) as i32).flat_map(|row| {
        [(-1, 1), (1, 11)]
            .into_iter()
            .map(move |(sign, offset)| (row, sign, 20 * row as u32 + offset))
    })
}

/// Parallel, synthetic, bidirectional corridors with a shared central bottleneck.
/// Node and edge IDs have separate namespaces. Every path includes both ends.
pub fn install(state: &mut GameState) -> Result<(), String> {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for (row, sign, base) in corridors(state.units().len()) {
        for slot in 0..8 {
            let q = 15 + 10 * slot;
            let id = base + slot as u32;
            nodes.push(RailNode::station(
                RailNodeId(id),
                Cell::new(q * sign, row),
                3,
            ));
            if slot < 7 {
                edges.push(RailEdge::new(
                    RailEdgeId(id),
                    RailNodeId(id),
                    RailNodeId(id + 1),
                    (q..=q + 10).map(|x| Cell::new(x * sign, row)).collect(),
                    3,
                ));
            }
        }
    }
    state
        .install_railway(nodes, edges)
        .map_err(|e| format!("rail fixture: {e:?}"))
}

/// Interrupt the through route for both sides on one row in four.
pub fn switch(state: &mut GameState, open: bool) -> Result<(), String> {
    let count = state.units().len();
    for (row, _, base) in corridors(count) {
        if row % 4 == 0
            && !state
                .set_rail_edge_open(RailEdgeId(base + 3), open)
                .map_err(|e| format!("switch: {e:?}"))?
        {
            return Err("rail segment did not change state".into());
        }
    }
    Ok(())
}

type Admission = Result<CommandResult, CommandAuthorityRejection>;

/// Route whole ten-member Divisions including the physical HQ, in both
/// directions. One A Battalion per row also approaches the boundary.
pub fn dispatch(
    count: usize,
    mut submit: impl FnMut(FactionId, &GameCommand) -> Admission,
) -> Result<(), String> {
    for (row, sign, _) in corridors(count) {
        let faction = if sign < 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        let first = row as u32 * 200 + if sign < 0 { 1 } else { 11 };
        if sign < 0
            && !matches!(
                submit(
                    faction,
                    &GameCommand::ReplaceMovementPlan {
                        unit_id: UnitId::new(first),
                        destination: Cell::new(0, row),
                    }
                ),
                Ok(CommandResult::MovementPlanReplaced { .. })
            )
        {
            return Err(format!("contact approach failed at row {row}"));
        }
        for group in 1..=8 {
            let start = first + group * 20;
            let unit_ids = (start..start + 10).map(UnitId::new).collect();
            let destination = 5 + group as i32 * 10 + if group <= 4 { 42 } else { -42 };
            let order = GameCommand::RailRedeploy {
                unit_ids,
                target: Cell::new(sign * destination, row),
            };
            match submit(faction, &order) {
                Ok(CommandResult::RailRedeployment(result))
                    if result.accepted.len() == 10 && result.excluded.is_empty() => {}
                result => {
                    return Err(format!(
                        "partial or rejected rail dispatch {order:?}: {result:?}"
                    ));
                }
            }
        }
    }
    Ok(())
}

pub fn attack(
    count: usize,
    mut submit: impl FnMut(FactionId, &GameCommand) -> Admission,
) -> Result<(), String> {
    for row in 0..count / 200 {
        let order = GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(row as u32 * 200 + 1)],
            target: Cell::new(1, row as i32),
        };
        if !matches!(
            submit(FactionId::SideA, &order),
            Ok(CommandResult::AttackOrder(_))
        ) {
            return Err(format!("contact attack failed at row {row}"));
        }
    }
    Ok(())
}
