// Uses actual deployment, queued commands, combat victories and fixed ticks.
// A wider source keeps a legal reserve approach available at prototype scale.
fn sustained_v3_open_front_fixture() -> (GameState, OffensivePlanId) {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    execution_command(&mut state, id, ExecutionAction::Cancel);
    let source = state.offensive_plan(id).unwrap().source;
    let edges = (-7..=7)
        .flat_map(|r| {
            [
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r),
                    HexDirection::East,
                ),
            ]
        })
        .collect();
    let replacement = state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
        issuing_faction: FactionId::SideA,
        order_id: source,
        edges,
    });
    assert!(
        matches!(
            replacement,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
        ),
        "{replacement:?}"
    );
    let edit = state.apply_command(&GameCommand::EditOffensivePlan {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        objective_cells: (-7..=7).map(|r| MicroHexCoord::new(4, r)).collect(),
    });
    assert!(
        matches!(
            edit,
            CommandResult::OffensivePlan(OffensivePlanCommandResult::Edited(_))
        ),
        "{edit:?}"
    );
    advance_execution_ticks(&mut state, 120);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Percent20);
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    execution_command(&mut state, id, ExecutionAction::Execute);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .len(),
        25
    );
    state.reset_work_diagnostics();
    (state, id)
}

#[test]
fn v3_sustained_open_corps_front_reaches_positive_exploitation_depth_and_settles() {
    let (mut state, id) = sustained_v3_open_front_fixture();
    let mut equivalent = state.clone();
    let before_control = state.control_revision();
    let identity = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| (p.unit_id, p.responsibility))
        .collect::<Vec<_>>();
    let mut initial_reserves = BTreeSet::new();
    let mut observed_admission = BTreeSet::new();
    let mut observed_capture_before_security = false;
    let mut combat_breaches = BTreeSet::new();
    let mut secured_breaches = BTreeSet::new();
    let mut commitments = BTreeSet::new();
    let mut advanced_reserves = BTreeSet::new();
    let mut maximum_simultaneous_combats = 0;
    let mut failed = BTreeSet::new();
    // The wider frontage permits later recovery-driven contacts beyond tick600.
    for tick in 0..1_200 {
        // Disposable caches/counters may differ; retained decision inputs may not.
        equivalent.front_line_sector_partition_cache.clear();
        equivalent.reset_work_diagnostics();
        state.advance_one_tick();
        equivalent.advance_one_tick();
        assert_eq!(state, equivalent, "authoritative divergence at tick {tick}");
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        maximum_simultaneous_combats =
            maximum_simultaneous_combats.max(state.active_combat_ids.len());
        let execution = &state.offensive_plan(id).unwrap().execution;
        assert_eq!(
            execution
                .participants
                .iter()
                .map(|p| (p.unit_id, p.responsibility))
                .collect::<Vec<_>>(),
            identity
        );
        if tick == 0 {
            assert_eq!(execution.posture, Posture::Balanced);
            assert_eq!(
                execution.reserve_policy,
                crate::OffensiveReservePolicy::Percent20
            );
            assert_eq!(
                execution.exploitation_policy,
                crate::OffensiveExploitationPolicy::Limited
            );
            assert_eq!(execution.reserves.target, 5);
            assert_eq!(execution.reserves.selected.len(), 5);
            initial_reserves = execution.reserves.selected.clone();
            println!("V3 initial 20% cohort: {initial_reserves:?}");
        }
        for unit in &execution.reserves.selected {
            if !execution.breakthroughs.commitments.contains_key(unit) {
                let p = execution
                    .participants
                    .iter()
                    .find(|p| p.unit_id == *unit)
                    .unwrap();
                assert_eq!(p.decision.role, LocalRole::Reserve);
                let position = state.unit(*unit).unwrap().position();
                assert_eq!(
                    state.control_at(position),
                    Some(TerritorialControl::Controlled(FactionId::SideA))
                );
                assert_eq!(state.engagement_for_unit(*unit), None);
                assert!(
                    !state
                        .destination_intent(*unit)
                        .is_some_and(|intent| intent.status().is_active())
                );
                if let Some(edges) = state
                    .committed_effective_front_line_result(state.offensive_plan(id).unwrap().source)
                    .and_then(EffectiveFrontLineResult::edges)
                {
                    assert!(
                        edges
                            .iter()
                            .filter(|edge| p.lane.contains(&edge.friendly()))
                            .any(|edge| position.distance_to(edge.friendly()) <= 3)
                    );
                }
            }
        }
        assert!(
            failed.is_subset(&execution.failed_contacts),
            "failed contact retried without a reactivation command"
        );
        failed.extend(execution.failed_contacts.iter().copied());
        for breach in &execution.breakthroughs.breaches {
            observed_capture_before_security |=
                breach.combat_success && breach.observed_reserve_available().is_none();
            if breach.commitment_observation.reason == crate::OffensiveCommitmentReason::Committed {
                assert!(
                    breach.commitment_observation.eligible_reserves
                        >= breach.commitment_observation.attempted_reserves
                );
                assert!(breach.commitment_observation.attempted_reserves > 0);
                observed_admission.insert(breach.id);
            }
            if breach.combat_success {
                combat_breaches.insert(breach.id);
            }
            if matches!(
                breach.phase,
                crate::OffensiveBreachPhase::Secured | crate::OffensiveBreachPhase::Exploitable
            ) {
                secured_breaches.insert(breach.id);
            }
        }
        for (unit, commitment) in &execution.breakthroughs.commitments {
            if commitments.insert((*unit, commitment.breach_id)) {
                assert!(execution.reserves.selected.contains(unit));
            }
            assert!(commitment.depth <= commitment.maximum_depth);
            if commitment.depth > 0 {
                advanced_reserves.insert((*unit, commitment.breach_id));
            }
        }
    }
    let work = state.work_diagnostics();
    let execution = &state.offensive_plan(id).unwrap().execution;
    println!(
        "V3 OPEN FRONT: {work:?}; combats={} simultaneous={maximum_simultaneous_combats}; failed={failed:?}; combat_breaches={combat_breaches:?}; secured={secured_breaches:?}; advanced={advanced_reserves:?}; commitments={:?}",
        state.combats.len(),
        execution
            .breakthroughs
            .commitments
            .iter()
            .map(|(unit, commitment)| (
                *unit,
                commitment.state,
                commitment.depth,
                commitment.halt_reason,
                state.unit(*unit).map(Unit::position)
            ))
            .collect::<Vec<_>>()
    );
    assert_eq!(initial_reserves.len(), 5);
    assert!(observed_capture_before_security);
    // Real rear staging changes arrival times, support and which surplus joins
    // a secured breach. Verify the retained safety contract, not the old
    // trajectory whose reserves waited on their initial frontage cells.
    assert!(state.combats.len() >= 4);
    assert!(maximum_simultaneous_combats >= 2);
    assert!(!failed.is_empty());
    assert!(!commitments.is_empty());
    assert!(combat_breaches.len() >= 2);
    assert!(secured_breaches.len() >= 2);
    assert!(secured_breaches.is_subset(&combat_breaches));
    assert!(
        advanced_reserves
            .iter()
            .any(|(unit, _)| { execution.breakthroughs.commitments[unit].depth == 2 })
    );
    for (unit, breach) in &advanced_reserves {
        assert!(observed_admission.contains(breach));
        let commitment = &execution.breakthroughs.commitments[unit];
        assert!(commitment.depth > 0 && commitment.depth <= 2);
        assert_eq!(commitment.maximum_depth, 2);
        assert_eq!(commitment.state, crate::OffensiveExploitationState::Halted);
        assert_eq!(
            commitment.halt_reason,
            Some(if commitment.depth == 2 {
                crate::OffensiveExploitationHaltReason::DepthLimit
            } else {
                crate::OffensiveExploitationHaltReason::UnsafeShoulders
            })
        );
    }
    assert!(state.control_revision() > before_control);
    assert!(
        !combat_breaches.is_empty(),
        "workload must win actual offensive combat"
    );
    assert!(
        !secured_breaches.is_empty(),
        "workload must secure an actual breach"
    );
    assert!(
        !advanced_reserves.is_empty(),
        "workload must exploit beyond the breach through real ticks"
    );
    assert!(maximum_simultaneous_combats >= 2);
    assert!(
        advanced_reserves.iter().all(
            |(_, breach)| combat_breaches.contains(breach) && secured_breaches.contains(breach)
        )
    );
    assert!(
        state
            .combats
            .values()
            .filter(|combat| combat.attackers().len() > 1)
            .count()
            >= 2
    );
    assert!(
        !failed.is_empty(),
        "a separate stalled frontal contact must remain latched"
    );
    assert!(work.offensive_planner_revisions <= 200);
    // Bounded rear movement adds actual occupancy/arrival inputs and route work.
    assert!(work.offensive_reserve_selections <= 100);
    assert!(work.offensive_path_requests <= 600);
    assert!(work.offensive_candidate_groups <= 450);
    assert!(work.offensive_breach_evaluations <= 500);
    assert!(work.offensive_exploitation_reconsiderations <= 200);
    assert!(work.offensive_exploitation_path_requests <= 40);
    assert!(work.offensive_breach_connection_searches <= 1_500);
    assert!(
        work.offensive_breach_connection_nodes <= 61 * work.offensive_breach_connection_searches
    );
    let before_quiet = state.work_diagnostics();
    for tick in 0..200 {
        equivalent.front_line_sector_partition_cache.clear();
        equivalent.reset_work_diagnostics();
        state.advance_one_tick();
        equivalent.advance_one_tick();
        assert_eq!(state, equivalent, "settled divergence at tick {tick}");
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    let quiet = state.work_diagnostics().since(before_quiet);
    println!("V3 OPEN FRONT settled200: {quiet:?}");
    assert_eq!(quiet, crate::SimulationWorkDiagnostics::default());
}
