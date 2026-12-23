//! Read the current selection only on a toolbar refresh or explicit action.
//! Command recipients are a stable snapshot, never a live hierarchy binding.
use super::*;
use ech_sim::{FormationId, FormationKind, GameState, UnitId};

pub(super) fn parents(
    state: &GameState,
    units: &MapSelection,
    formations: &FormationSelection,
) -> Option<Vec<FormationId>> {
    let oob = state.oob();
    let tick = state.clock().elapsed();
    let mut parents = Vec::new();
    let mut add = |record: &ech_sim::FormationRecord| {
        if !record.is_active() || record.kind() == FormationKind::Force {
            return None;
        }
        parents.push(record.id());
        Some(())
    };
    if units.units().is_empty() || units.explicit_mixed(formations) {
        for id in formations.iter() {
            add(oob.effective_parent(id, tick)?)?;
        }
    }
    for id in units.units().iter() {
        let unit = state.unit(id).filter(|u| u.is_on_map())?;
        if unit.role() == UnitRole::Headquarters {
            add(oob.hq_formation_for_unit(id)?)?;
        } else {
            let child = oob.battalion_formation_for_unit(id)?;
            add(oob.effective_parent(child.id(), tick)?)?;
        }
    }
    (!parents.is_empty()).then(|| oob.canonicalise_operational_selection(&parents, tick))
}

pub(super) fn controlled(
    sim: &SimulationResource,
    units: &MapSelection,
    formations: &FormationSelection,
) -> Vec<UnitId> {
    let state = sim.state();
    let mut ids = if units.units().is_empty() || units.explicit_mixed(formations) {
        crate::selection::player_order_recipients(state, formations.iter(), units.units().iter())
    } else {
        units.units().iter().collect()
    };
    ids.retain(|&id| {
        state.has_player_order(id)
            && state
                .unit(id)
                .is_some_and(|unit| unit.is_on_map() && sim.can_command_faction(unit.faction()))
    });
    ids
}

pub(super) fn status(state: &GameState, ids: &[UnitId]) -> String {
    use ech_sim::{
        DestinationIntentSource as Source, DestinationIntentStatus as Intent,
        MovementBlockReason as Block, OrderStatus,
    };
    let mut executing = 0;
    let mut combat = 0;
    let mut blocked = 0;
    let mut warning = None;
    for &id in ids {
        let order = state.order(id);
        let intent = state
            .destination_intent(id)
            .filter(|intent| matches!(intent.source(), Source::Direct | Source::GroupArea))
            .map(ech_sim::DestinationIntent::status);
        if state.engagement_for_unit(id).is_some() {
            combat += 1;
        } else if let Some(move_order) = order.filter(|o| o.status() == OrderStatus::Blocked) {
            blocked += 1;
            warning.get_or_insert_with(|| match move_order.block_reason() {
                Some(Block::OccupiedEdge { occupant, .. }) => {
                    format!("{id} blocked by {occupant} · wait or redirect")
                }
                Some(Block::InvalidLaterWaypoint { .. }) => {
                    format!("{id} invalid waypoint · redirect")
                }
                None => format!("{id} blocked · inspect route"),
            });
        } else if order.is_some_and(|o| o.status().is_active())
            || intent.is_some_and(Intent::is_active)
        {
            executing += 1;
        } else if let Some(Intent::Failed { reason }) = intent {
            blocked += 1;
            warning.get_or_insert_with(|| format!("{id} {}", failure(reason)));
        }
    }
    let holding = ids.len() - executing - combat - blocked;
    let mut line =
        format!("Manual · {executing} executing · {combat} in combat · {holding} holding");
    if let Some(reason) = warning {
        line.push_str(&format!(" · {blocked} blocked · {reason}"));
    }
    line
}

fn failure(reason: ech_sim::DestinationIntentFailureReason) -> &'static str {
    use ech_sim::DestinationIntentFailureReason::*;
    match reason {
        InvalidDestination { .. } => "invalid destination · choose passable ground",
        NoRoute => "no route · choose a nearer target",
        UnitCannotManoeuvre => "unable to move · check readiness",
        UnitRouted => "routed · wait for recovery",
        UnitDefeated => "defeated · select a fresh unit",
        ContactAttackRejected => "attack rejected · check combat readiness",
        CombatFailed { .. } => "attack failed · regroup and retry",
        ContinuationBlocked => "route blocked · redirect",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_selection_uses_effective_command_and_removes_duplicates() {
        let sim = SimulationResource::provisional();
        let mut map = MapSelection::default();
        let mut selected = FormationSelection::default();
        let division = FormationId::new(110);
        let ids = sim
            .state()
            .effective_operational_manoeuvre_battalion_ids(division);
        map.select_units(&ids, &sim, false);
        let roots = parents(sim.state(), &map, &selected).unwrap();
        assert_eq!(roots.len(), 3);
        assert!(
            roots
                .iter()
                .all(|id| sim.state().oob().formation(*id).unwrap().kind()
                    == FormationKind::Regiment)
        );
        selected.replace_commands(&roots, None);
        map.clear_units();
        assert_eq!(parents(sim.state(), &map, &selected), Some(vec![division]));
        map.select_units(&ids, &sim, false);
        map.select_unit(UnitId::new(1090), ech_sim::FactionId::SideA, true);
        assert_eq!(parents(sim.state(), &map, &selected), Some(vec![division]));
    }
}
