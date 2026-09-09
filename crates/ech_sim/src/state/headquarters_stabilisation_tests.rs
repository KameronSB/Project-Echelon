// Included in elastic_front_line_state_tests to reuse its authoritative geometry fixtures.

#[test]
fn headquarters_diagnostics_follow_current_generation_without_solver_or_authority_changes() {
    use crate::{HeadquartersPositioningDecision as Decision, HeadquartersResponsibility};
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    state.advance_one_tick();
    let before = state.clone();
    let work = state.headquarters_positioning_work_count();
    let searches = state.headquarters_positioning_route_search_count();
    for _ in 0..20 {
        for formation in [CORPS, DIVISION, BRIGADE] {
            let diagnostic = state
                .headquarters_positioning_diagnostic(formation)
                .unwrap();
            assert_eq!(diagnostic.decision, Decision::Stay);
            assert!(diagnostic.current_position_acceptable);
            assert_eq!(diagnostic.distance_outside_acceptable_band, Some(0));
            assert!(!diagnostic.offensive_controls_headquarters);
            let HeadquartersResponsibility::Resolved {
                order_id,
                effective_generation,
                subordinate_sector,
                edges,
                ..
            } = diagnostic.responsibility
            else {
                panic!("resolved responsibility expected");
            };
            assert_eq!(order_id, source);
            assert_eq!(
                Some(effective_generation),
                state.front_line_effective_generation(source)
            );
            assert_eq!(subordinate_sector, formation != CORPS);
            let effective = state.committed_effective_front_line_result(source).unwrap();
            assert!(
                edges
                    .iter()
                    .all(|edge| effective.edges().unwrap().contains(edge))
            );
            if formation == CORPS {
                assert_eq!(edges, effective.edges().unwrap());
            }
        }
    }
    assert_eq!(state, before);
    assert_eq!(state.headquarters_positioning_work_count(), work);
    assert_eq!(
        state.headquarters_positioning_route_search_count(),
        searches
    );
    capture_column(&mut state, 1);
    assert!(
        matches!(state.headquarters_positioning_diagnostic(CORPS).unwrap().responsibility,
        HeadquartersResponsibility::ProjectionPending(id) if id == source)
    );
    state.advance_one_tick();
    assert!(matches!(
        state
            .headquarters_positioning_diagnostic(CORPS)
            .unwrap()
            .responsibility,
        HeadquartersResponsibility::Resolved {
            effective_generation: 2,
            ..
        }
    ));
    let mut without_observations = state.clone();
    without_observations
        .headquarters_positioning_outcomes
        .clear();
    assert_eq!(
        state, without_observations,
        "solver observations are never authority"
    );
    let settled_work = state.work_diagnostics();
    for _ in 0..500 {
        state.advance_one_tick();
        without_observations.advance_one_tick();
        assert_eq!(state, without_observations);
    }
    let interval = state.work_diagnostics().since(settled_work);
    assert_eq!(interval.headquarters_solves, 0);
    assert_eq!(interval.headquarters_reservation_visits, 0);
    assert_eq!(interval.headquarters_candidates, 0);
    assert_eq!(interval.headquarters_routes, 0);
    assert_eq!(state.headquarters_positioning_work_count(), work);
    assert_eq!(
        state.headquarters_positioning_route_search_count(),
        searches
    );
}

#[test]
fn headquarters_one_wing_advance_only_moves_the_hq_outside_its_own_sector_band() {
    use crate::HeadquartersPositioningDecision as Decision;
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    state.advance_one_tick();
    let corps_position = state.unit(CORPS_HEADQUARTERS).unwrap().position();
    let division_position = state.unit(DIVISION_HEADQUARTERS).unwrap().position();
    let brigade_position = state.unit(BRIGADE_HEADQUARTERS).unwrap().position();
    let mut brigade_moved = false;
    for q in 1..=4 {
        for r in -2..=8 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
        state.advance_one_tick();
        assert!(matches!(
            state.committed_effective_front_line_result(source),
            Some(EffectiveFrontLineResult::Resolved { .. })
        ));
        assert_eq!(
            state
                .headquarters_positioning_diagnostic(CORPS)
                .unwrap()
                .decision,
            Decision::Stay
        );
        assert_eq!(
            state
                .headquarters_positioning_diagnostic(DIVISION)
                .unwrap()
                .decision,
            Decision::Stay
        );
        assert_eq!(
            state.unit(CORPS_HEADQUARTERS).unwrap().position(),
            corps_position
        );
        assert_eq!(
            state.unit(DIVISION_HEADQUARTERS).unwrap().position(),
            division_position
        );
        if let Some(plan) = state
            .order(BRIGADE_HEADQUARTERS)
            .filter(|plan| plan.status().is_active())
        {
            assert!(matches!(
                plan.source(),
                MovementPlanSource::HeadquartersPositioning {
                    formation_id: BRIGADE,
                    ..
                }
            ));
            assert!(
                plan.remaining_path()
                    .iter()
                    .all(|coordinate| state.control_at(*coordinate)
                        == Some(TerritorialControl::Controlled(FactionId::SideA)))
            );
            brigade_moved = true;
        }
        advance_execution_ticks(&mut state, 64);
    }
    assert!(brigade_moved);
    assert_ne!(
        state.unit(BRIGADE_HEADQUARTERS).unwrap().position(),
        brigade_position
    );
}

#[test]
fn headquarters_manual_destination_survives_small_advance_then_releases_outside_hysteresis() {
    use crate::HeadquartersPositioningDecision as Decision;
    let mut state = line_state(-2);
    let source = create_front_line(&mut state);
    state.advance_one_tick();
    let manual = MicroHexCoord::new(-1, 0);
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: HEADQUARTERS,
            destination: manual,
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    advance_execution_ticks(&mut state, 32);
    for q in 1..=2 {
        state
            .set_control(
                MicroHexCoord::new(q, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        state.advance_one_tick();
        let diagnostic = state.headquarters_positioning_diagnostic(OWNER).unwrap();
        assert_eq!(diagnostic.decision, Decision::Stay);
        assert!(diagnostic.manual_suppresses_repositioning);
        assert_eq!(diagnostic.manual_destination, Some(manual));
    }
    state
        .set_control(
            MicroHexCoord::new(3, 0),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    state.advance_one_tick();
    assert!(matches!(
        state.committed_effective_front_line_result(source),
        Some(EffectiveFrontLineResult::Resolved { .. })
    ));
    let diagnostic = state.headquarters_positioning_diagnostic(OWNER).unwrap();
    assert_eq!(diagnostic.manual_destination, None);
    assert!(!diagnostic.manual_suppresses_repositioning);
    assert_eq!(
        diagnostic.last_solver_outcome.unwrap().decision,
        Decision::Move
    );
    assert!(diagnostic.active_destination_acceptable);
}

#[test]
fn headquarters_large_corps_advance_remains_independent_of_active_offensive_roles() {
    use crate::HeadquartersPositioningDecision as Decision;
    let mut state = corps_line_state();
    let source = create_corps_front_line(&mut state);
    advance_execution_ticks(&mut state, 64);
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(12, r)).collect(),
    });
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        panic!("offensive objective should be accepted: {result:?}");
    };
    execution_command(&mut state, plan_id, ExecutionAction::Execute);
    let mut moved = BTreeSet::new();
    for q in 1..=9 {
        capture_column(&mut state, q);
        state.advance_one_tick();
        for formation in [CORPS, DIVISION, BRIGADE] {
            let diagnostic = state
                .headquarters_positioning_diagnostic(formation)
                .unwrap();
            assert_eq!(diagnostic.source_offensive, Some(plan_id));
            assert!(!diagnostic.offensive_controls_headquarters);
            assert!(diagnostic.last_solver_outcome.is_some());
            if diagnostic.last_solver_outcome.unwrap().decision == Decision::Move {
                moved.insert(formation);
            }
            if let Some(destination) = diagnostic.active_destination {
                assert_eq!(
                    state.control_at(destination),
                    Some(TerritorialControl::Controlled(FactionId::SideA))
                );
            }
        }
        assert_eq!(
            state.offensive_plan(plan_id).unwrap().execution.phase,
            ExecutionPhase::Active
        );
    }
    assert_eq!(moved, [CORPS, DIVISION, BRIGADE].into());
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn headquarters_diagnostic_distinguishes_no_legal_from_no_reachable_friendly_destination() {
    use crate::HeadquartersPositioningDecision as Decision;
    for blocked_route in [false, true] {
        let mut state = line_state(-5);
        let source = create_front_line(&mut state);
        for q in if blocked_route { -4..=-4 } else { -4..=-1 } {
            state
                .set_control(MicroHexCoord::new(q, 0), TerritorialControl::Neutral)
                .unwrap();
        }
        state.advance_one_tick();
        // The authored boundary remains legal; non-front rear cells cannot supply a legal HQ destination.
        assert!(matches!(
            state.committed_effective_front_line_result(source),
            Some(EffectiveFrontLineResult::Resolved { .. })
        ));
        let diagnostic = state.headquarters_positioning_diagnostic(OWNER).unwrap();
        let expected = if blocked_route {
            Decision::NoReachableFriendlyDestination
        } else {
            Decision::NoLegalFriendlyDestination
        };
        assert_eq!(diagnostic.decision, expected);
        assert_eq!(diagnostic.last_solver_outcome.unwrap().decision, expected);
        assert_eq!(
            diagnostic.last_solver_outcome.unwrap().route_searches > 0,
            blocked_route
        );
        assert_eq!(diagnostic.active_destination, None);
    }
}
