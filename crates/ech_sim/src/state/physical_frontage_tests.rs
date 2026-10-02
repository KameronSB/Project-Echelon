fn physical_fixture(usable: usize) -> (GameState, FrontLineOrderId) {
    let mut state = command_v13_scenario();
    let ids = state
        .units()
        .filter(|u| u.faction() == FactionId::SideA && u.is_organised_combat_unit())
        .map(Unit::id)
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 34);
    let army = command_v13_army(&mut state);
    for id in ids.into_iter().skip(usable) {
        state.defeat_unit(id);
        state.note_command_unit_changes(&[id]);
    }
    let mut edges = vec![FrontLineEdge::new(
        MicroHexCoord::new(0, -10),
        MicroHexCoord::new(1, -10),
        HexDirection::East,
    )];
    for r in -9..=10 {
        edges.push(FrontLineEdge::new(
            MicroHexCoord::new(0, r),
            MicroHexCoord::new(1, r - 1),
            HexDirection::NorthEast,
        ));
        edges.push(FrontLineEdge::new(
            MicroHexCoord::new(0, r),
            MicroHexCoord::new(1, r),
            HexDirection::East,
        ));
    }
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    (state, order_id)
}

fn physical_counts(state: &GameState, source: FrontLineOrderId) -> (usize, usize, usize) {
    let mut required = BTreeSet::new();
    let mut occupied = BTreeSet::new();
    let mut incoming = BTreeSet::new();
    for child in state.army_delegation(source).unwrap().children.values() {
        let observation = state.physical_frontage_observation(*child).unwrap();
        assert!(observation.resolved);
        for position in observation.positions {
            required.insert(position.coordinate);
            if position.primary.is_some() {
                occupied.insert(position.coordinate);
            }
            if position.incoming.is_some() {
                incoming.insert(position.coordinate);
            }
            if position.primary.is_none() && position.incoming.is_none() {
                assert!(position.reason.is_some());
            }
        }
    }
    (required.len(), occupied.len(), incoming.len())
}

#[test]
fn physical_surplus_and_exact_force_fill_twenty_one_positions_and_settle() {
    for usable in [34, 21] {
        let (mut state, source) = physical_fixture(usable);
        state.advance_ticks(500);
        assert_eq!(
            physical_counts(&state, source),
            (21, 21, 0),
            "usable={usable}; {:?}",
            state
                .army_delegation(source)
                .unwrap()
                .children
                .values()
                .map(|c| state.physical_frontage_observation(*c))
                .collect::<Vec<_>>()
        );
        let assigned = state
            .army_delegation(source)
            .unwrap()
            .children
            .values()
            .map(|c| {
                state
                    .front_line_order(*c)
                    .unwrap()
                    .deployment()
                    .assignments()
                    .len()
            })
            .sum::<usize>();
        assert_eq!(assigned, 21, "surplus remains available behind the line");
        let before = state.clone();
        for child in state.army_delegation(source).unwrap().children.values() {
            state.physical_frontage_observation(*child);
        }
        assert_eq!(state, before);
        let mut clone = state.clone();
        state.reset_work_diagnostics();
        state.advance_ticks(40);
        clone.advance_ticks(40);
        assert_eq!(state, clone);
        assert_eq!(state.work_diagnostics().front_line_routes, 0);
    }
}

#[test]
fn physical_insufficient_force_reports_shortage_without_inventing_units() {
    let (mut state, source) = physical_fixture(15);
    state.advance_ticks(500);
    let (required, occupied, incoming) = physical_counts(&state, source);
    assert_eq!(required, 21);
    assert_eq!(occupied, 15);
    assert_eq!(incoming, 0);
    assert!(
        state
            .army_delegation(source)
            .unwrap()
            .children
            .values()
            .any(|child| {
                let physical = state.physical_frontage_observation(*child).unwrap();
                let coverage = state.frontage_coverage_observation(*child).unwrap();
                physical.empty() > 0
                    && coverage.count(crate::FrontageCoverageCondition::Covered)
                        > physical.occupied()
            })
    );
}

#[test]
fn physical_strong_reserve_target_cannot_strip_exact_force() {
    let (mut state, source) = physical_fixture(21);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent {
            reserve_policy: crate::OffensiveReservePolicy::Percent30,
            counterattacks: false,
            ..Default::default()
        }),
    });
    state.advance_ticks(350);
    assert_eq!(physical_counts(&state, source), (21, 21, 0));
    for child in state.army_delegation(source).unwrap().children.values() {
        assert_eq!(
            state
                .physical_frontage_observation(*child)
                .unwrap()
                .reserve_available,
            0
        );
    }
}

#[test]
fn physical_manual_move_is_absolute_then_ordinary_stack_repairs_locally() {
    let (mut state, source) = physical_fixture(21);
    state.advance_ticks(300);
    let child = *state
        .army_delegation(source)
        .unwrap()
        .children
        .values()
        .next()
        .unwrap();
    let before = state.physical_frontage_observation(child).unwrap();
    let unit = before.positions[0].primary.unwrap();
    let target = before.positions[1].coordinate;
    let original = before.positions[0].coordinate;
    let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: target,
    });
    assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
    let mut arrived = false;
    for _ in 0..200 {
        if state.defensive_manual(unit) {
            assert_eq!(state.order(unit).unwrap().destination(), Some(target));
            assert_eq!(
                state.order(unit).unwrap().source(),
                MovementPlanSource::Direct
            );
        }
        state.advance_one_tick();
        arrived |= state.unit(unit).unwrap().position() == target;
    }
    assert!(arrived);
    assert_eq!(physical_counts(&state, source), (21, 21, 0));
    assert!(
        state
            .physical_frontage_observation(child)
            .unwrap()
            .positions
            .iter()
            .any(|p| p.coordinate == original && p.primary.is_some())
    );
}

#[test]
fn physical_planned_fallback_keeps_requirement_executing_release_does_not_refill() {
    let (mut state, source, plan) = fallback_fixture();
    let before = state.physical_frontage_observation(source).unwrap();
    assert!(before.required() > 0);
    assert!(
        before
            .positions
            .iter()
            .all(|p| p.reason != Some(crate::PhysicalFrontageReason::IntentionalFallbackRelease))
    );
    fallback_execute(&mut state, plan);
    state.advance_one_tick();
    let during = state.physical_frontage_observation(source).unwrap();
    assert_eq!(during.required(), 0);
    assert!(
        during
            .positions
            .iter()
            .all(|p| p.reason == Some(crate::PhysicalFrontageReason::IntentionalFallbackRelease))
    );
    state.advance_ticks(120);
    assert!(matches!(
        state.fallback_plan(plan).unwrap().phase,
        crate::FallbackPhase::Complete
    ));
    assert!(
        state
            .physical_frontage_observation(source)
            .unwrap()
            .positions
            .iter()
            .all(|p| state
                .fallback_plan(plan)
                .unwrap()
                .cells
                .contains(&p.coordinate))
    );
}

fn physical_blocked_preference_fixture() -> (GameState, UnitId) {
    let mut state = corps_line_state();
    let donor = DIVISION_BATTALIONS[0];
    let destination = MicroHexCoord::new(-1, 1);
    let initial = state.unit(donor).unwrap().position();
    for cell in initial.line_to(destination).skip(1) {
        let origin = state.unit(donor).unwrap().position();
        state
            .enter_unit_coordinate(donor, origin, cell, UnitEntryCause::FrontlineDeployment)
            .unwrap();
    }
    for unit in BRIGADE_BATTALIONS.iter().take(3) {
        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: *unit,
            destination: MicroHexCoord::new(-6, -3),
        });
        assert!(
            matches!(result, CommandResult::MovementPlanReplaced { .. }),
            "{result:?}"
        );
    }
    // Friendly nonparticipants occupy a complete cross-map row. Contact
    // responsibility remains one component, but this donor cannot reach its
    // preferred subordinate span across the occupied transit corridor.
    let mut next = 900_000;
    for q in -8..=0 {
        let cell = MicroHexCoord::new(q, 0);
        while state.stack_load(cell).value() < state.stack_capacity(cell).value() {
            state
                .insert_unit(Unit::new(
                    UnitId::new(next),
                    FactionId::SideA,
                    format!("Transit blocker {next}"),
                    cell,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            next += 1;
        }
    }
    (state, donor)
}

#[test]
fn physical_unreachable_preferred_span_can_fill_reachable_same_component_gap() {
    let (mut state, donor) = physical_blocked_preference_fixture();
    let manual_orders = BRIGADE_BATTALIONS[..3]
        .iter()
        .map(|id| (*id, state.order(*id).unwrap().clone()))
        .collect::<BTreeMap<_, _>>();
    let source = create_corps_front_line(&mut state);
    let effective = state.committed_effective_front_line_result(source).unwrap();
    let sectors = sector_positions(&state, source, effective);
    let preferred = &sectors[&DIVISION];
    assert!(preferred.iter().all(|target| !matches!(
        crate::movement::plan_front_line_deployment_route(&state, donor, *target),
        Ok(crate::RoutePlan::Found(_))
    )));
    let assignments = assignment_map(&state, source);
    let assigned_positions = assignments
        .values()
        .map(|(coordinate, _)| *coordinate)
        .collect::<BTreeSet<_>>();
    let reachable = sectors[&BRIGADE]
        .iter()
        .copied()
        .find(|target| {
            !assigned_positions.contains(target)
                && state.physical_component_contains(source, donor, *target)
                && matches!(
                    crate::movement::plan_front_line_deployment_route(&state, donor, *target),
                    Ok(crate::RoutePlan::Found(_))
                )
        })
        .expect("same authority/component has a reachable position");
    println!(
        "donor={donor:?} preferred={preferred:?} reachable={reachable:?} assignments={assignments:?} waiting={:?}",
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .route_waiting_unit_ids()
    );
    assert!(
        assignments
            .get(&donor)
            .is_some_and(|(target, _)| !preferred.contains(target)),
        "unreachable preferred candidates must not suppress a reachable same-component primary slot"
    );
    assert!(state.front_line_route_search_count() <= 6);
    for (unit, order) in manual_orders {
        assert_eq!(state.order(unit), Some(&order));
    }
    let routes = state.front_line_route_search_count();
    state.reconcile_front_line_deployment(source, super::FrontLineReconcileRequest::occupancy());
    assert_eq!(assignment_map(&state, source), assignments);
    assert_eq!(state.front_line_route_search_count(), routes);
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn physical_failed_routes_preserve_authority_and_retry_watched_occupancy() {
    let (mut state, donor) = physical_blocked_preference_fixture();
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: BRIGADE_BATTALIONS[3],
            destination: MicroHexCoord::new(-6, -3),
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: CORPS,
        edges: straight_front(0).into_iter().take(4).collect(),
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    let nearby = MicroHexCoord::new(0, 1);
    assert!(matches!(
        crate::movement::plan_front_line_deployment_route(&state, donor, nearby),
        Ok(crate::RoutePlan::Found(_))
    ));
    assert!(!state.physical_component_contains(order_id, donor, nearby));
    assert!(!assignment_map(&state, order_id).contains_key(&donor));
    assert!(
        state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .route_waiting_unit_ids()
            .contains(&donor)
    );
    assert!(state.front_line_route_search_count() <= 6);
    assert!(
        state
            .physical_frontage_observation(order_id)
            .unwrap()
            .positions
            .iter()
            .any(|p| p.reason == Some(crate::PhysicalFrontageReason::RouteUnavailableWithinBudget))
    );
    let before = assignment_map(&state, order_id);
    let gap = MicroHexCoord::new(-1, 0);
    assert!(
        state
            .front_line_occupancy_dependencies
            .get(&gap)
            .is_some_and(|sources| sources.contains(&order_id))
    );
    let blocker = state
        .occupants_at(gap)
        .iter()
        .copied()
        .find(|id| *id >= UnitId::new(900_000))
        .unwrap();
    state
        .enter_unit_coordinate(
            blocker,
            gap,
            MicroHexCoord::new(-1, -1),
            UnitEntryCause::FrontlineDeployment,
        )
        .unwrap();
    assert!(
        state
            .pending_front_line_reconciliation
            .get(&order_id)
            .is_some_and(|r| r.occupancy)
    );
    state.reconcile_front_line_deployment(order_id, super::FrontLineReconcileRequest::occupancy());
    let after = assignment_map(&state, order_id);
    assert!(
        after.contains_key(&donor),
        "watched opening must retry the waiting donor"
    );
    assert!(
        before
            .iter()
            .all(|(unit, target)| after.get(unit) == Some(target))
    );
    assert!(after.values().all(|(target, _)| target.r() < 0));
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn physical_blocked_frontline_order_is_not_reported_as_incoming() {
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    let assignment = state
        .front_line_order(source)
        .unwrap()
        .deployment()
        .assignments()
        .iter()
        .copied()
        .find(|a| {
            state.order(a.unit_id()).is_some_and(|o| {
                matches!(
                    o.status(),
                    crate::OrderStatus::Waiting | crate::OrderStatus::Moving
                )
            })
        })
        .unwrap();
    state
        .orders
        .get_mut(&assignment.unit_id())
        .unwrap()
        .set_status(crate::OrderStatus::Blocked);
    let observation = state.physical_frontage_observation(source).unwrap();
    let position = observation
        .positions
        .iter()
        .find(|p| p.coordinate == assignment.target())
        .unwrap();
    assert_eq!(position.incoming, None);
    assert_eq!(
        position.reason,
        Some(crate::PhysicalFrontageReason::BlockedIncoming)
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn physical_arrived_replacement_is_protected_before_deployment_reassignment() {
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    let replacement = DIVISION_BATTALIONS[0];
    let target = MicroHexCoord::new(0, 3);
    state.clear_owned_front_line_movement_plan(replacement, source);
    let origin = state.unit(replacement).unwrap().position();
    for cell in origin.line_to(target).skip(1) {
        let from = state.unit(replacement).unwrap().position();
        state
            .enter_unit_coordinate(replacement, from, cell, UnitEntryCause::FrontlineDeployment)
            .unwrap();
    }
    assert!(state.physical_component_contains(source, replacement, target));
    assert!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .assignments()
            .iter()
            .all(|a| a.unit_id() != replacement || a.target() != target)
    );
    assert!(
        !state.physical_donors_safe(source, &BTreeSet::from([replacement])),
        "the actual sole holder must not become a reserve while its deployment assignment catches up"
    );
    let original = BRIGADE_BATTALIONS[3];
    state.clear_owned_front_line_movement_plan(original, source);
    state
        .enter_unit_coordinate(
            original,
            state.unit(original).unwrap().position(),
            target,
            UnitEntryCause::FrontlineDeployment,
        )
        .unwrap();
    state
        .units
        .get_mut(&original)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(8),
            crate::Strength::new(100),
            crate::UnitDisposition::Routed,
        );
    assert!(
        !state.physical_donors_safe(source, &BTreeSet::from([replacement])),
        "a routed original is not a ready replacement"
    );
    state
        .units
        .get_mut(&original)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(100),
            crate::UnitDisposition::Active,
        );
    assert!(
        state.physical_donors_safe(source, &BTreeSet::from([replacement])),
        "ordinary rotation is safe once another organised holder is physically ready"
    );
    assert!(!state.physical_donors_safe(source, &BTreeSet::from([replacement, original])));
}
