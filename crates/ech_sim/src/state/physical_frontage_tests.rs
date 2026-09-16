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
