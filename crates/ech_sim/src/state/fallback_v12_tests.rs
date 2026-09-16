// V1.2 uses real fallback command/provenance boundaries and deterministic fixtures.
fn fallback_successor(
    state: &mut GameState,
    old: crate::FallbackPlanId,
    q: i32,
) -> crate::FallbackPlanId {
    let result = state.apply_command(&GameCommand::SupersedeFallbackLine {
        issuing_faction: FactionId::SideA,
        plan_id: old,
        cells: (-1..=1).map(|r| MicroHexCoord::new(q, r)).collect(),
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    id
}

#[test]
fn fallback_v12_active_supersession_reconciles_once_preserving_manual_queue() {
    let (mut state, source, old) = fallback_fixture();
    fallback_execute(&mut state, old);
    state.advance_one_tick();
    let manual = state.fallback_plan(old).unwrap().segments[0].participants[0];
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: manual,
        destination: MicroHexCoord::new(-4, 0),
    });
    state.apply_command(&GameCommand::AppendMovementWaypoint {
        unit_id: manual,
        destination: MicroHexCoord::new(-5, 0),
    });
    let manual_order = state.order(manual).unwrap().clone();
    let geometry = state.committed_frontage_topology(source).unwrap().clone();
    let mut twin = state.clone();
    let new = fallback_successor(&mut state, old, -3);
    assert_eq!(fallback_successor(&mut twin, old, -3), new);
    assert_eq!(state, twin);
    assert_ne!(old, new);
    let previous = state.fallback_plan(old).unwrap();
    assert_eq!(previous.phase, crate::FallbackPhase::Superseded);
    assert_eq!(previous.successor, Some(new));
    assert!(previous.segments.iter().all(|s| s.moving.is_none()));
    assert_eq!(state.fallback_for_source(source).unwrap().id, new);
    assert_eq!(state.fallback_plan(new).unwrap().predecessor, Some(old));
    assert!(state.fallback_plan(new).unwrap().released.contains(&manual));
    assert_eq!(state.order(manual), Some(&manual_order));
    assert!(state.orders.values().all(|o| o.source()
        != MovementPlanSource::Fallback { plan_id: old }
        || !o.status().is_active()));
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components,
        geometry.components
    );
    for _ in 0..12 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
        assert_ne!(
            state.order(manual).unwrap().source(),
            MovementPlanSource::Fallback { plan_id: new }
        );
        assert_eq!(state.validate_movement_order_index(), Ok(()));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

#[test]
fn fallback_v12_successor_admission_is_transactional_and_all_live_phases_allow_reauthoring() {
    let (mut baseline, _, old) = fallback_fixture();
    fallback_execute(&mut baseline, old);
    baseline.advance_one_tick();
    for phase in [
        crate::FallbackPhase::Planned,
        crate::FallbackPhase::Preparing,
        crate::FallbackPhase::Executing,
        crate::FallbackPhase::Establishing,
        crate::FallbackPhase::Suspended,
    ] {
        let mut state = baseline.clone();
        state.fallback.records.get_mut(&old).unwrap().phase = phase;
        let before = state.clone();
        assert_eq!(
            state.apply_command(&GameCommand::SupersedeFallbackLine {
                issuing_faction: FactionId::SideA,
                plan_id: old,
                cells: vec![]
            }),
            CommandResult::Fallback(crate::FallbackCommandResult::Rejected(
                crate::FallbackReason::InvalidLine
            ))
        );
        assert_eq!(state, before);
        let new = fallback_successor(&mut state, old, -3);
        assert_eq!(
            state.fallback_plan(new).unwrap().phase,
            if phase == crate::FallbackPhase::Planned {
                crate::FallbackPhase::Planned
            } else {
                crate::FallbackPhase::Preparing
            }
        );
        assert_eq!(
            state.apply_command(&GameCommand::SupersedeFallbackLine {
                issuing_faction: FactionId::SideA,
                plan_id: old,
                cells: vec![]
            }),
            CommandResult::Fallback(crate::FallbackCommandResult::Rejected(
                crate::FallbackReason::InvalidTransition
            ))
        );
        let plan = state.fallback_plan(new).unwrap();
        assert_eq!(
            serde_json::from_str::<crate::FallbackPlan>(&serde_json::to_string(plan).unwrap())
                .unwrap(),
            *plan
        );
    }
}

#[test]
fn fallback_v12_planned_compromise_is_visible_without_claiming_execution() {
    let (mut state, source, id) = fallback_fixture();
    state.process_fallback_plans();
    let target = state.fallback_plan(id).unwrap().cells[0];
    state
        .set_control(target, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    assert!(state.fallback.pending.contains(&id));
    state.process_fallback_plans();
    let plan = state.fallback_plan(id).unwrap();
    assert_eq!(plan.phase, crate::FallbackPhase::Planned);
    assert_eq!(plan.reason, Some(crate::FallbackReason::DestinationLost));
    assert!(
        plan.segments
            .iter()
            .any(|s| s.compromised == Some(crate::FallbackReason::DestinationLost))
    );
    assert!(!state.fallback_holds_unit(source, plan.segments[0].participants[0]));
    assert_eq!(
        state.set_fallback_execution(FactionId::SideA, id, crate::FallbackAction::Execute),
        crate::FallbackCommandResult::Rejected(crate::FallbackReason::DestinationLost)
    );
}

#[test]
fn fallback_v12_hostile_destination_occupancy_stops_owned_work_without_capture() {
    let (mut state, _, id) = fallback_fixture();
    fallback_execute(&mut state, id);
    state.process_fallback_plans();
    let target = state
        .fallback_plan(id)
        .unwrap()
        .cells
        .iter()
        .copied()
        .find(|cell| state.occupants_at(*cell).is_empty())
        .unwrap();
    state
        .insert_unit(Unit::new(
            UnitId::new(80001),
            FactionId::SideB,
            "Enemy on rear intent",
            target,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    assert_eq!(
        state.control_at(target),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    state.process_fallback_plans();
    assert_eq!(
        state.fallback_plan(id).unwrap().reason,
        Some(crate::FallbackReason::DestinationCompromised)
    );
    assert!(state.orders.values().all(|order| order.source()
        != MovementPlanSource::Fallback { plan_id: id }
        || !order.status().is_active()));
    assert_eq!(state.unit(UnitId::new(80001)).unwrap().position(), target);
}

#[test]
fn fallback_v12_forward_contact_is_legal_but_rear_contact_overtakes_intent() {
    let (mut state, _, id) = fallback_fixture();
    let facing = state.fallback_plan(id).unwrap().facing[1];
    state
        .set_control(
            facing.opposing(),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state.process_fallback_plans();
    assert_eq!(state.fallback_plan(id).unwrap().reason, None);
    let cell = facing.friendly();
    let rear = MicroHexCoord::new(
        2 * cell.q() - facing.opposing().q(),
        2 * cell.r() - facing.opposing().r(),
    );
    state
        .set_control(rear, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.process_fallback_plans();
    assert_eq!(
        state.fallback_plan(id).unwrap().reason,
        Some(crate::FallbackReason::EnemyReachedLine)
    );
}

#[test]
fn fallback_v12_active_route_cells_are_watched_and_route_loss_suspends() {
    let (mut state, _, old) = fallback_fixture();
    let id = fallback_successor(&mut state, old, -5);
    fallback_execute(&mut state, id);
    state.process_fallback_plans();
    let moving = state.fallback_plan(id).unwrap().segments[0].moving.unwrap();
    let watched_route = state
        .order(moving)
        .unwrap()
        .remaining_path()
        .iter()
        .copied()
        .find(|cell| cell.q() == -3)
        .unwrap();
    assert!(
        state
            .fallback
            .watched
            .get(&watched_route)
            .is_some_and(|ids| ids.contains(&id))
    );
    for r in -1..=1 {
        state
            .insert_unit(Unit::new(
                UnitId::new((80100 + r) as u32),
                FactionId::SideB,
                "Route obstruction",
                MicroHexCoord::new(-3, r),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state.process_fallback_plans();
    assert_eq!(
        state.fallback_plan(id).unwrap().reason,
        Some(crate::FallbackReason::RouteLost)
    );
    assert_eq!(
        state.fallback_plan(id).unwrap().segments[0].compromised,
        Some(crate::FallbackReason::RouteLost)
    );
    assert!(
        state
            .order(moving)
            .is_none_or(|order| !order.status().is_active())
    );
    state.reset_work_diagnostics();
    state.process_fallback_plans();
    assert_eq!(state.work_diagnostics().fallback_routes, 0);
}

#[test]
fn fallback_v12_automatic_compromise_holds_without_global_replanning() {
    let (mut state, _, id) = fallback_fixture();
    state.fallback.records.get_mut(&id).unwrap().automatic = true;
    fallback_execute(&mut state, id);
    state.advance_one_tick();
    let target = state.fallback_plan(id).unwrap().cells[0];
    state
        .set_control(target, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.reset_work_diagnostics();
    state.advance_ticks(12);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
    assert_eq!(state.fallback_plans().count(), 1);
    assert_eq!(state.work_diagnostics().fallback_candidates, 0);
    assert!(state.orders.values().all(|order| order.source()
        != MovementPlanSource::Fallback { plan_id: id }
        || !order.status().is_active()));
}

#[test]
fn fallback_v12_capture_stops_later_id_mover_in_the_same_movement_pass() {
    let (mut state, _, old) = fallback_fixture();
    let id = fallback_successor(&mut state, old, -5);
    fallback_execute(&mut state, id);
    state.process_fallback_plans();
    let moving = state.fallback_plan(id).unwrap().segments[0].moving.unwrap();
    let origin = state.unit(moving).unwrap().position();
    let destination = MicroHexCoord::new(-5, 1);
    let hostile = UnitId::new(0);
    assert!(hostile < moving);
    state
        .insert_unit(Unit::new(
            hostile,
            FactionId::SideB,
            "Earlier mover",
            MicroHexCoord::new(-4, 1),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: hostile,
        destination,
    });
    for unit in [hostile, moving] {
        state
            .orders
            .get_mut(&unit)
            .unwrap()
            .set_status(crate::OrderStatus::Moving);
        state
            .orders
            .get_mut(&unit)
            .unwrap()
            .active_route_mut()
            .unwrap()
            .set_ticks_remaining(crate::TravelTicks::new(1));
    }
    let mut twin = state.clone();
    state.process_movement();
    twin.process_movement();
    assert_eq!(state, twin);
    assert_eq!(state.unit(hostile).unwrap().position(), destination);
    assert_eq!(
        state.control_at(destination),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    assert_eq!(state.unit(moving).unwrap().position(), origin);
    assert_eq!(
        state.fallback_plan(id).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
    assert!(
        state
            .order(moving)
            .is_none_or(|order| !order.status().is_active())
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn fallback_v12_replan_after_real_split_merge_uses_current_responsibility_and_completes() {
    let (mut state, source) = topology_fixture();
    state.advance_ticks(30);
    let owner = state
        .front_line_order(source)
        .unwrap()
        .commanding_formation();
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner,
        source,
        cells: vec![MicroHexCoord::new(-2, -1), MicroHexCoord::new(-2, 0)],
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(old)) = result else {
        panic!("{result:?}");
    };
    fallback_execute(&mut state, old);
    let mut saw_split = false;
    for (q, r, faction) in [
        (1, -1, FactionId::SideA),
        (2, -1, FactionId::SideA),
        (2, 0, FactionId::SideA),
        (2, 1, FactionId::SideA),
        (1, 2, FactionId::SideA),
        (2, 1, FactionId::SideB),
    ] {
        state
            .set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(faction),
            )
            .unwrap();
        state.advance_one_tick();
        saw_split |= state
            .committed_frontage_topology(source)
            .unwrap()
            .components
            .len()
            > 1;
    }
    assert!(saw_split);
    assert_eq!(
        state.fallback_plan(old).unwrap().phase,
        crate::FallbackPhase::Suspended
    );
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components
            .len(),
        1
    );
    let result = state.apply_command(&GameCommand::SupersedeFallbackLine {
        issuing_faction: FactionId::SideA,
        plan_id: old,
        cells: vec![MicroHexCoord::new(-3, -1), MicroHexCoord::new(-3, 0)],
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(new)) = result else {
        panic!("{result:?}");
    };
    let primary = state
        .committed_frontage_topology(source)
        .unwrap()
        .primary_component()
        .unwrap()
        .id;
    assert!(
        state
            .fallback_plan(new)
            .unwrap()
            .segments
            .iter()
            .all(|segment| segment.component == primary)
    );
    assert!(!state.fallback.pending.contains(&old));
    assert!(
        state
            .fallback
            .watched
            .values()
            .all(|ids| !ids.contains(&old))
    );
    let mut twin = state.clone();
    for _ in 0..120 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
    }
    assert_eq!(
        state.fallback_plan(new).unwrap().phase,
        crate::FallbackPhase::Complete
    );
    assert_eq!(state.fallback_for_source(source).unwrap().id, new);
    assert_eq!(state.fallback_plan(old).unwrap().successor, Some(new));
    assert!(state.orders.values().all(|order| order.source()
        != MovementPlanSource::Fallback { plan_id: old }
        || !order.status().is_active()));
}
