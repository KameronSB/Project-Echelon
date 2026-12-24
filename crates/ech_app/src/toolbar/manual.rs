//! Read the current selection only on a toolbar refresh or explicit action.
//! Command recipients are a stable snapshot, never a live hierarchy binding.
use super::*;
use ech_sim::{FormationId, FormationKind, GameState, UnitId};

pub(super) fn can_redeploy(
    sim: &SimulationResource,
    units: &MapSelection,
    formations: &FormationSelection,
) -> bool {
    let physical = units.units();
    if physical
        .faction()
        .is_some_and(|f| !sim.can_command_faction(f))
    {
        return false;
    }
    if physical.is_empty() || units.explicit_mixed(formations) {
        return !formations.is_empty()
            && formations.iter().all(|id| {
                sim.state()
                    .oob()
                    .formation(id)
                    .is_some_and(|f| f.is_active() && sim.can_command_faction(f.faction()))
            });
    }
    true
}

pub(super) fn toggle_redeploy(mode: &mut ActiveMapTool) {
    *mode = if *mode == ActiveMapTool::Redeploy {
        ActiveMapTool::None
    } else {
        ActiveMapTool::Redeploy
    };
}

pub(super) fn redeploy_shortcut(world: &mut World) {
    let keys = world.resource::<ButtonInput<KeyCode>>();
    if !matches!(
        world.resource::<ToolbarState>().context(),
        ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
    ) || keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
    ]) || world
        .get_resource::<crate::ui_theme::UiInputCapture>()
        .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
        || crate::hierarchy_input::gesture::modal(world)
        || crate::personnel_ui::review_visible(world)
        || world
            .get_resource::<crate::relocation::RelocationUi>()
            .is_some_and(|ui| ui.blocks_map_orders())
        || world.resource::<FrontLineToolState>().blocks_map_orders()
        || world
            .query_filtered::<&Window, With<PrimaryWindow>>()
            .single(world)
            .is_ok_and(|w| !w.focused)
    {
        return;
    }
    let mode = *world.resource::<ActiveMapTool>();
    if mode == ActiveMapTool::Redeploy
        || (matches!(
            mode,
            ActiveMapTool::None | ActiveMapTool::Move | ActiveMapTool::Attack
        ) && can_redeploy(world.resource(), world.resource(), world.resource()))
    {
        toggle_redeploy(&mut world.resource_mut::<ActiveMapTool>());
    }
}

/// Report progress across current legs. A blocked member makes the group ETA unknown.
pub(super) fn transport_status(
    state: &GameState,
    ids: &[UnitId],
    mode: ActiveMapTool,
) -> Option<String> {
    use ech_sim::RedeploymentPhase::*;
    let armed = mode == ActiveMapTool::Redeploy;
    let mut count = 0;
    let mut arrived = 0;
    let mut moving = 0;
    let mut preparing = 0;
    let mut total = 0;
    let mut done = 0;
    let mut eta = ech_sim::TravelTicks::ZERO;
    let mut organisation = None::<u32>;
    let mut interruption = None;
    let mut congestion = None;
    for &id in ids {
        let Some(status) = state.redeployment(id) else {
            continue;
        };
        count += 1;
        total += status.total_edges;
        done += status.completed_edges;
        eta = eta.max(status.eta);
        match status.phase {
            Preparing => preparing += 1,
            Travelling => {
                moving += 1;
                congestion = congestion.or(status.blocked_at);
            }
            Reassembling => {}
            Interrupted => {
                interruption = interruption
                    .or(status.blocked_at)
                    .or(Some(status.destination))
            }
            Arrived => arrived += 1,
        }
        if let Some(unit) = state.unit(id)
            && unit.role() != UnitRole::Headquarters
            && unit.maximum_organisation().value() > 0
        {
            let org = u32::from(unit.organisation().value()) * 100
                / u32::from(unit.maximum_organisation().value());
            organisation = Some(organisation.map_or(org, |prev| prev.min(org)));
        }
    }
    if count == 0 {
        return armed.then(|| format!(
            "Redeploy ON [B] · Right-click friendly ground · Shift queues · {}% Battalion ORG cap",
            state.redeployment_rules().organisation_cap_percent
        ));
    }
    let title = if armed {
        "Redeploy ON [B]"
    } else {
        "Transport"
    };
    let progress = if let Some(cell) = interruption {
        format!(
            "Interrupted at ({}, {}) · redirect on friendly ground",
            cell.q(),
            cell.r()
        )
    } else if let Some(cell) = congestion {
        format!("Blocked at ({}, {}) · wait or redirect", cell.q(), cell.r())
    } else if arrived == count {
        format!("{arrived} arrived · holding")
    } else {
        let phase = if preparing > 0 {
            "Preparing"
        } else if moving > 0 {
            "Travelling"
        } else {
            "Reassembling"
        };
        let percent = (done * 100usize).checked_div(total).unwrap_or(0);
        format!(
            "{phase} {percent}% · ETA ~{} · {arrived}/{count} arrived",
            crate::movement::format_travel_time(eta)
        )
    };
    let readiness = organisation.map_or_else(String::new, |org| format!(" · min ORG {org}%"));
    Some(format!("{title} · {progress}{readiness}"))
}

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
