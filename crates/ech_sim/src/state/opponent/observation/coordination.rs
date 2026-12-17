//! Weigh fresh Army objectives only after full completion. A bent objective
//! keeps one completed child stroke byte-for-byte, so ordinary partition and
//! Execute leave that Corps defending. No child is paused or reactivated.
use super::*;
use crate::{
    ArmyDelegation, FormationId, OffensiveExecutionPhase as Phase, Opponent, ProgressReason,
};

/// Reject changes in the review-to-launch interval. The defence and the
/// completed lane belong to the same current Corps and must stay in place.
pub(in crate::state::opponent) fn check_wings(
    game: &GameState,
    ai: &Opponent,
) -> Result<(), ProgressReason> {
    let d = ai
        .source
        .and_then(|s| game.army_delegation(s))
        .ok_or(ProgressReason::Topology)?;
    if Some(d.army) != ai.army
        || d.offensive != ai.plan
        || !d.overrides.is_empty()
        || d.children.keys().copied().ne(ai.corps.iter().copied())
        || d.child_objectives.len() != ai.corps.len()
    {
        return Err(ProgressReason::Protected);
    }
    for (&corps, &id) in &d.child_objectives {
        let lane = game.offensive_plan(id).ok_or(ProgressReason::Topology)?;
        if lane.owner != corps
            || lane.faction != ai.faction
            || d.children.get(&corps) != Some(&lane.source)
            || game.offensive_plan_status(id) != Some(crate::OffensivePlanStatus::Ready)
            || game.command_formation_country(corps) != Some(ai.country)
            || game.branch_handoff_pending(corps)
            || !matches!(lane.execution.phase, Phase::Planned | Phase::Completed)
            || game
                .defensive_operation(lane.source)
                .is_none_or(|record| record.suspended || record.owner != corps)
        {
            return Err(ProgressReason::Protected);
        }
        if lane.execution.phase == Phase::Completed {
            if lane
                .objective_cells
                .iter()
                .any(|&cell| !controlled(game, ai.faction, cell))
            {
                return Err(ProgressReason::NoEligibleAttackers);
            }
            if !lane.execution.failed_contacts.is_empty() {
                return Err(ProgressReason::FailedContacts);
            }
        } else if game.opponent_lead_corps() == Some(corps) {
            surplus(game, d, corps)?;
        }
    }
    Ok(())
}

/// A local counterstroke can call this Corps' reserve before an unrelated
/// engagement ends. A neighbouring Corps' reserve is never redirected.
pub(in crate::state::opponent) fn breakthrough(game: &GameState, ai: &Opponent) -> bool {
    let Some(reserve) = ai.reserve.and_then(|id| game.reserve_formation(id)) else {
        return false;
    };
    let Some(d) = ai.source.and_then(|s| game.army_delegation(s)) else {
        return false;
    };
    d.children
        .get(&reserve.owner)
        .and_then(|&s| game.defensive_operation(s))
        .is_some_and(|record| {
            !record.suspended
                && record.owner == reserve.owner
                && game
                    .committed_frontage_topology(record.source)
                    .is_some_and(|t| t.unresolved.is_none())
                && record.threats.values().take(MAX_EDGES).any(|t| {
                    t.quiet_since.is_none()
                        && t.kind == crate::DefensiveThreatKind::Penetration
                        && t.recent_losses > 0
                        && t.severity >= crate::DefensiveSeverity::Serious
                })
        })
}

/// Critical local coverage can mobilise the defending Corps' own reserve.
pub(in crate::state::opponent) fn critical_relief(game: &GameState, ai: &Opponent) -> bool {
    if breakthrough(game, ai) {
        return true;
    }
    let Some(reserve) = ai.reserve.and_then(|id| game.reserve_formation(id)) else {
        return false;
    };
    let Some(d) = ai.source.and_then(|s| game.army_delegation(s)) else {
        return false;
    };
    d.children
        .get(&reserve.owner)
        .and_then(|&source| game.defensive_operation(source))
        .is_some_and(|record| {
            !record.suspended
                && reserve.owner == record.owner
                && game
                    .committed_frontage_topology(record.source)
                    .is_some_and(|topology| topology.unresolved.is_none())
                && record.threats.values().take(MAX_EDGES).any(|threat| {
                    threat.quiet_since.is_none()
                        && threat.severity == crate::DefensiveSeverity::Critical
                        && matches!(
                            threat.kind,
                            crate::DefensiveThreatKind::CoverageGap
                                | crate::DefensiveThreatKind::Penetration
                        )
                })
        })
}

/// Check retained cover and actual power at this Corps, without sharing
/// rosters or inventing a route. Local execution remains the final gate.
fn surplus(
    game: &GameState,
    d: &ArmyDelegation,
    corps: FormationId,
) -> Result<u64, ProgressReason> {
    let units = game
        .operational_summary(corps)
        .ok_or(ProgressReason::Protected)?;
    let defence = d
        .children
        .get(&corps)
        .and_then(|&s| game.defensive_operation(s))
        .ok_or(ProgressReason::Protected)?;
    let usable = units
        .ready_power
        .saturating_sub(units.coverage_required_power)
        .saturating_sub(units.reserve_power);
    if units.ready_power * 3 < units.power * 2 {
        return Err(ProgressReason::Recovering);
    }
    if units.critical_gaps > 0
        || usable == 0
        || defence
            .continuity
            .values()
            .take(MAX_EDGES)
            .any(|r| r.quiet_since.is_none() && !r.rear_connection)
    {
        return Err(ProgressReason::Protected);
    }
    Ok(usable)
}

fn available(
    game: &GameState,
    d: &ArmyDelegation,
    corps: FormationId,
) -> Result<u64, ProgressReason> {
    let facts = d
        .child_objectives
        .get(&corps)
        .and_then(|&id| game.operational_facts(id))
        .ok_or(ProgressReason::Topology)?;
    if facts.stock * 2 < facts.capacity {
        return Err(ProgressReason::Supply);
    }
    if facts.manual > 0 || facts.participants <= facts.protected {
        return Err(ProgressReason::Protected);
    }
    surplus(game, d, corps)
}

/// A broader follow-up needs available power in every participating
/// Corps. Never offer a previous objective after retaking the same ground.
pub(in crate::state::opponent) fn next_objective(
    game: &GameState,
    ai: &Opponent,
) -> Result<Vec<MicroHexCoord>, ProgressReason> {
    let source = ai.source.ok_or(ProgressReason::Topology)?;
    let d = game
        .army_delegation(source)
        .ok_or(ProgressReason::Topology)?;
    let mut eligible = BTreeMap::new();
    let mut blocked = None;
    for &corps in d.children.keys() {
        match available(game, d, corps) {
            Ok(power) => {
                eligible.insert(corps, power);
            }
            Err(reason) => {
                blocked.get_or_insert(reason);
            }
        }
    }
    if let Some(stroke) = focus(game, ai, d, &eligible) {
        return Ok(stroke);
    }
    if let Some(reason) = blocked {
        return Err(reason);
    }
    let step = i64::from(forward(ai.faction));
    let leading = ai
        .objective
        .iter()
        .map(|c| i64::from(c.q()) * step)
        .max()
        .ok_or(ProgressReason::UnsupportedObjective)?;
    objective(game, ai.faction, source, ai.attempts)
        .filter(|cells| {
            cells
                .iter()
                .all(|cell| i64::from(cell.q()) * step > leading)
        })
        .ok_or(ProgressReason::UnsupportedObjective)
}

/// Keep the current partition of a two-Corps stroke. Sample no more than
/// three advances per wing, from the lead's actual primary contact rows.
fn focus(
    game: &GameState,
    ai: &Opponent,
    d: &ArmyDelegation,
    eligible: &BTreeMap<FormationId, u64>,
) -> Option<Vec<MicroHexCoord>> {
    let [first, second] = d.scope_order.as_slice() else {
        return None;
    };
    let step = forward(ai.faction);
    let topology = game.committed_frontage_topology(d.source)?;
    if topology.components.len() > MAX_ROWS
        || topology
            .components
            .iter()
            .map(|c| c.edges.len())
            .sum::<usize>()
            > MAX_EDGES
    {
        return None;
    }
    let excluded = game.secondary_frontage_contact_cells(d.source);
    let previous = ai.objective.first()?.q();
    if ai.objective.iter().any(|c| c.q() != previous) {
        return None;
    }
    let ranges = game.army_delegated_ranges(d, ai.objective.len(), 2).ok()?;
    let mut candidates = Vec::new();
    for (&corps, range) in [first, second].into_iter().zip(ranges) {
        let Some(&spare) = eligible.get(&corps) else {
            continue;
        };
        let lane = game.offensive_plan(*d.child_objectives.get(&corps)?)?;
        if lane.objective_cells != ai.objective.get(range.clone())? {
            continue;
        }
        let positions = d.scopes.get(&corps)?;
        if positions.is_empty() || positions.len() > MAX_EDGES {
            continue;
        }
        let from_start = corps == *first;
        let direction = if from_start { -1 } else { 1 };
        let orders = lane.objective_cells.as_slice();
        for depth in 1..=3 {
            let mut stroke = ai.objective.clone();
            let mut reach = 0;
            let mut stack = 0;
            let mut power = 0u64;
            let mut advance = false;
            let mut seen = BTreeSet::new();
            for offset in 0..range.len() {
                let index = if from_start {
                    range.len() - 1 - offset
                } else {
                    offset
                };
                // One diagonal follows the axial grid. The opposite wing
                // must turn through its already held shoulder before moving.
                let origin = *orders.get(if direction == -step {
                    index
                } else if from_start {
                    range.len() - 1
                } else {
                    0
                })?;
                let distance =
                    depth.min(i32::try_from(offset).ok()? + i32::from(direction == -step));
                let target = MicroHexCoord::new(previous.checked_add(step * distance)?, origin.r());
                let Some(start) = positions
                    .iter()
                    .map(|e| e.friendly())
                    .filter(|cell| cell.r() == origin.r())
                    .min_by_key(|c| c.distance_to(target))
                else {
                    break;
                };
                if start.distance_to(target) > MAX_DEPTH
                    || !start
                        .line_to(target)
                        .all(|c| traversable(game, c) && !excluded.contains(&c))
                {
                    break;
                }
                for c in start.line_to(target).skip(1) {
                    if seen.insert(c) && !controlled(game, ai.faction, c) {
                        let enemy = game.estimate_enemy_strength(ai.faction, c);
                        stack = stack.max(enemy.known_defenders);
                        power += u64::from(enemy.defence_power);
                    }
                }
                advance |= !controlled(game, ai.faction, target);
                *stroke.get_mut(range.start + index)? = target;
                reach += 1;
            }
            if reach == range.len()
                && advance
                && power <= spare
                && validate_offensive_objective(game.map(), &stroke).is_ok()
            {
                candidates.push((
                    stack.saturating_sub(1),
                    std::cmp::Reverse(spare),
                    std::cmp::Reverse(depth),
                    power,
                    corps,
                    stroke,
                ));
            }
        }
    }
    candidates.into_iter().min().map(|c| c.5)
}
