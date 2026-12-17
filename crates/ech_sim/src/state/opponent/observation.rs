//! Northern Italy observation boundary. Control and terrain are public. In
//! the absence of fog of war, only the faction-aware estimator supplies enemy
//! numbers and power, for individual nearby hexes. Never inspect enemy orders,
//! formation membership, reserves or stocks. No projection or route searches.
use crate::{
    FactionId, FrontComponentKind, FrontLineEdge, FrontLineOrderId, GameState, HexDirection,
    TerritorialControl, validate_front_line_edges, validate_offensive_objective,
};
use ech_core::MicroHexCoord;
use std::collections::{BTreeMap, BTreeSet};

const MAX_EDGES: usize = 48;
const MAX_ROWS: usize = 8;
const MAX_DEPTH: u64 = 5;

pub(super) mod coordination;

/// The Free Play deployment places A west and B east of the central valley.
fn forward(side: FactionId) -> i32 {
    match side {
        FactionId::SideA => 1,
        FactionId::SideB => -1,
    }
}

pub(super) fn controlled(game: &GameState, side: FactionId, cell: MicroHexCoord) -> bool {
    game.control_at(cell) == Some(TerritorialControl::Controlled(side))
}

fn traversable(game: &GameState, cell: MicroHexCoord) -> bool {
    game.map()
        .get(cell)
        .is_some_and(|tile| tile.is_traversable())
}

/// Opening only. Search 13 columns by nine possible centres for a connected
/// five-position sector. V2 favours ready Army battalions within two steps
/// of the crossing. Retain V1's centre-first survey for older games.
pub(super) fn front(
    game: &GameState,
    side: FactionId,
    staged_army: Option<crate::FormationId>,
) -> Vec<FrontLineEdge> {
    let available = staged_army.map(|army| {
        game.effective_operational_manoeuvre_battalion_ids(army)
            .into_iter()
            .filter(|&id| {
                game.unit(id)
                    .is_some_and(|unit| unit.faction() == side && unit.is_organised_combat_unit())
                    && !game.coherent_reserve_holds(id)
                    && !game.defensive_manual(id)
                    && game.engagement_for_unit(id).is_none()
            })
            .collect::<BTreeSet<_>>()
    });
    let step = forward(side);
    let mut candidates = Vec::new();
    for q in -6..=6 {
        for centre in -4_i32..=4 {
            let mut edges = Vec::with_capacity(10);
            let mut support = 0;
            for r in centre - 2..=centre + 2 {
                let origin = MicroHexCoord::new(q, r);
                let across = MicroHexCoord::new(q + step, r);
                let corner = MicroHexCoord::new(q + step, r - step);
                if !controlled(game, side, origin)
                    || !controlled(game, side.opposite(), across)
                    || !controlled(game, side.opposite(), corner)
                    || !traversable(game, origin)
                    || !traversable(game, across)
                {
                    break;
                }
                let (first, second) = match side {
                    FactionId::SideA => (
                        FrontLineEdge::new(origin, corner, HexDirection::NorthEast),
                        FrontLineEdge::new(origin, across, HexDirection::East),
                    ),
                    FactionId::SideB => (
                        FrontLineEdge::new(origin, across, HexDirection::West),
                        FrontLineEdge::new(origin, corner, HexDirection::SouthWest),
                    ),
                };
                edges.extend([first, second]);
                for back in 0..=2 {
                    let cell = MicroHexCoord::new(q - back * step, r);
                    if controlled(game, side, cell) {
                        let here = game.occupants_at(cell);
                        support += if let Some(ids) = &available {
                            here.iter().filter(|&id| ids.contains(id)).count()
                        } else {
                            here.len()
                        };
                    }
                }
            }
            if edges.len() == 10
                && let Ok(chain) = validate_front_line_edges(game, side, &edges)
            {
                // Within equally staffed sectors, keep the more central
                // crossing. A signed row provides the final stable tie-break.
                let priority = if available.is_some() { 0 } else { centre.abs() };
                candidates.push((
                    priority,
                    std::cmp::Reverse(support),
                    centre.abs(),
                    q,
                    centre,
                    chain,
                ));
            }
        }
    }
    candidates
        .into_iter()
        .min()
        .map(|c| c.5)
        .unwrap_or_default()
}

/// Only the current, complete Army primary can provide a new axis. Select the
/// leading friendly position per authored row so success moves the next search
/// forward. Reject a missing row, a split, or an oversized contact generation.
fn anchors(
    game: &GameState,
    side: FactionId,
    source: FrontLineOrderId,
) -> Option<BTreeMap<i32, MicroHexCoord>> {
    let line = game.front_line_order(source)?;
    let topology = game.committed_frontage_topology(source)?;
    let primary = topology.primary_component()?;
    if line.owning_faction() != side
        || topology.unresolved.is_some()
        || topology.components.len() != 1
        || primary.kind != FrontComponentKind::Open
        || primary.edges.len() > MAX_EDGES
        || line.reference_edges().len() > MAX_EDGES
    {
        return None;
    }
    let rows = line
        .reference_edges()
        .iter()
        .map(|e| e.friendly().r())
        .collect::<BTreeSet<_>>();
    if !(4..=MAX_ROWS).contains(&rows.len()) {
        return None;
    }
    let mut anchors = BTreeMap::new();
    for edge in &primary.edges {
        let cell = edge.friendly();
        if rows.contains(&cell.r()) && controlled(game, side, cell) && traversable(game, cell) {
            let lead = anchors.entry(cell.r()).or_insert(cell);
            if (side == FactionId::SideA && cell.q() > lead.q())
                || (side == FactionId::SideB && cell.q() < lead.q())
            {
                *lead = cell;
            }
        }
    }
    (anchors.len() == rows.len()).then_some(anchors)
}

/// Evaluate three strokes from the current median front, at most 3 × 8 × 5
/// sampled cells. Avoid concentrated resistance, prefer observed contact to
/// empty ground, then prefer a three-step advance with lower total opposition.
/// The ordinary command path still owns delegation, routes and admission.
pub(super) fn objective(
    game: &GameState,
    side: FactionId,
    source: FrontLineOrderId,
    skip: usize,
) -> Option<Vec<MicroHexCoord>> {
    let starts = anchors(game, side, source)?;
    let mut columns = starts.values().map(|cell| cell.q()).collect::<Vec<_>>();
    columns.sort_unstable();
    let median = *columns.get(columns.len() / 2)?;
    let mut candidates = Vec::new();
    for depth in 2_i32..=4 {
        let Some(q) = median.checked_add(forward(side) * depth) else {
            continue;
        };
        let mut cells = Vec::new();
        let mut largest_stack = 0;
        let mut resistance = 0_u64;
        let mut outstanding = false;
        for (&r, &start) in &starts {
            let target = MicroHexCoord::new(q, r);
            if start.distance_to(target) > MAX_DEPTH
                || (side == FactionId::SideA && q < start.q())
                || (side == FactionId::SideB && q > start.q())
            {
                break;
            }
            if !start.line_to(target).all(|cell| traversable(game, cell)) {
                break;
            }
            for cell in start.line_to(target).skip(1) {
                if !controlled(game, side, cell) {
                    let enemy = game.estimate_enemy_strength(side, cell);
                    largest_stack = largest_stack.max(enemy.known_defenders);
                    resistance += u64::from(enemy.defence_power);
                }
            }
            outstanding |= !controlled(game, side, target);
            cells.push(target);
        }
        if outstanding
            && cells.len() == starts.len()
            && validate_offensive_objective(game.map(), &cells).is_ok()
        {
            candidates.push((
                largest_stack.saturating_sub(1),
                resistance == 0,
                depth.abs_diff(3),
                resistance,
                cells,
            ));
        }
    }
    candidates.sort_unstable();
    candidates
        .into_iter()
        .nth(skip)
        .map(|candidate| candidate.4)
}

/// Recheck every outstanding objective against the committed primary and the
/// parent exclusions. Count a sampled hostile cell once across all corridors.
pub(super) fn objective_resistance(
    game: &GameState,
    side: FactionId,
    source: FrontLineOrderId,
    cells: &[MicroHexCoord],
) -> Option<u64> {
    if cells.is_empty() || cells.len() > MAX_ROWS {
        return None;
    }
    let starts = anchors(game, side, source)?;
    let excluded = game.secondary_frontage_contact_cells(source);
    let mut hostile = BTreeSet::new();
    let mut outstanding = false;
    for &target in cells {
        if excluded.contains(&target) {
            return None;
        }
        if controlled(game, side, target) {
            continue;
        }
        outstanding = true;
        let &start = starts.get(&target.r())?;
        if start.distance_to(target) > MAX_DEPTH
            || !start
                .line_to(target)
                .all(|c| traversable(game, c) && !excluded.contains(&c))
        {
            return None;
        }
        hostile.extend(
            start
                .line_to(target)
                .skip(1)
                .filter(|&c| !controlled(game, side, c)),
        );
    }
    outstanding.then(|| {
        hostile
            .into_iter()
            .map(|cell| u64::from(game.estimate_enemy_strength(side, cell).defence_power))
            .sum()
    })
}

/// Loss of a reference position or its rear, active defence, or a concentrated
/// adjacent enemy with over 3:2 local power. Inspect at most 48 authored
/// edges and 48 current opposing cells, using only adjacent own defenders.
pub(super) fn threatened(game: &GameState, side: FactionId, source: FrontLineOrderId) -> bool {
    let Some(line) = game
        .front_line_order(source)
        .filter(|l| l.owning_faction() == side)
    else {
        return false;
    };
    for edge in line.reference_edges().iter().take(MAX_EDGES) {
        let cell = edge.friendly();
        if controlled(game, side.opposite(), cell)
            || cell
                .q()
                .checked_sub(forward(side))
                .is_some_and(|q| controlled(game, side.opposite(), MicroHexCoord::new(q, cell.r())))
        {
            return true;
        }
    }
    let Some(primary) = game
        .committed_frontage_topology(source)
        .and_then(|t| t.primary_component())
    else {
        return false;
    };
    let mut observed = BTreeSet::new();
    for edge in primary.edges.iter().take(MAX_EDGES) {
        if game
            .active_combat_at(edge.friendly())
            .and_then(|id| game.combat(id))
            .is_some_and(|combat| combat.defending_faction() == side)
        {
            return true;
        }
        let target = edge.opposing();
        if !observed.insert(target) {
            continue;
        }
        let enemy = game.estimate_enemy_strength(side, target);
        if enemy.known_defenders < 2 {
            continue;
        }
        let nearby = target
            .checked_neighbours()
            .into_iter()
            .flatten()
            .filter(|cell| controlled(game, side, *cell))
            .flat_map(|cell| game.occupants_at(cell).iter().copied())
            .filter(|&id| {
                game.unit(id)
                    .is_some_and(|unit| unit.faction() == side && unit.is_organised_combat_unit())
            })
            .collect::<Vec<_>>();
        let defence = game.aggregate_unit_combat_value(&nearby, false);
        if u64::from(enemy.defence_power) * 2 > u64::from(defence) * 3 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests;
