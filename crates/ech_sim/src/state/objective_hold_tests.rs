fn point_hold_fixture() -> (GameState, FrontLineOrderId) {
    let mut state = line_state(-2);
    let source = create_front_line(&mut state);
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::SetDefensiveIntent {
                issuing_faction: FactionId::SideA,
                source,
                intent: Some(crate::DefensiveIntent {
                    policy: crate::DefensivePolicy::Hold,
                    counterattacks: false,
                    reserve_policy: crate::OffensiveReservePolicy::None,
                    ..Default::default()
                }),
            },
        )
        .unwrap();
    advance_execution_ticks(&mut state, 80);
    (state, source)
}

fn assign_point_hold(
    state: &mut GameState,
    source: FrontLineOrderId,
    target: MicroHexCoord,
    holders: u16,
) {
    let preview = state
        .preview_frontline_objective(crate::FrontLineObjectiveRequest {
            issuing_faction: FactionId::SideA,
            source,
            execution_source: None,
            objective: crate::FrontLineObjectiveSpec {
                target,
                minimum_holders: holders,
                ..Default::default()
            },
            relocation_handoffs: Vec::new(),
            offensive_handoff: None,
        })
        .unwrap();
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::SetFrontLineObjective {
                preview: Box::new(preview),
            },
        )
        .unwrap();
    assert!(
        matches!(
            result,
            CommandResult::FrontLineObjective(
                crate::FrontLineObjectiveCommandResult::Updated { .. }
            )
        ),
        "{result:?}"
    );
}

#[test]
fn point_hold_changes_real_allocation_preserving_required_physical_frontage() {
    let (mut objective, source) = point_hold_fixture();
    let mut baseline = objective.clone();
    let target = MicroHexCoord::new(-1, 0);
    let before = objective.clone();
    let preview = objective
        .preview_frontline_objective(crate::FrontLineObjectiveRequest {
            issuing_faction: FactionId::SideA,
            source,
            execution_source: None,
            objective: crate::FrontLineObjectiveSpec {
                target,
                ..Default::default()
            },
            relocation_handoffs: Vec::new(),
            offensive_handoff: None,
        })
        .unwrap();
    assert_eq!(objective, before, "preview is passive");
    objective
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::SetFrontLineObjective {
                preview: Box::new(preview),
            },
        )
        .unwrap();
    let initial_positions = objective
        .units()
        .map(|u| (u.id(), u.position()))
        .collect::<Vec<_>>();
    assert_eq!(
        initial_positions,
        before
            .units()
            .map(|u| (u.id(), u.position()))
            .collect::<Vec<_>>(),
        "admission never moves a unit"
    );
    advance_execution_ticks(&mut baseline, 80);
    advance_execution_ticks(&mut objective, 80);
    let order = objective.objective_for_source(source).unwrap();
    assert_eq!(order.holders.len(), 1, "{order:#?}");
    let holder = *order.holders.first().unwrap();
    assert_eq!(objective.unit(holder).unwrap().position(), target);
    assert_ne!(
        baseline.unit(holder).unwrap().position(),
        target,
        "priority must change real allocation"
    );
    let front = objective.physical_frontage_observation(source).unwrap();
    assert_eq!(front.occupied(), front.positions.len(), "{front:#?}");
    assert_eq!(
        objective.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Secured
    );
    assert!(
        objective.clock().elapsed() > before.clock().elapsed(),
        "operation success does not freeze time"
    );
}

#[test]
fn point_hold_shortfall_never_strips_the_last_required_frontline_holder() {
    let (mut state, source) = point_hold_fixture();
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 2);
    advance_execution_ticks(&mut state, 120);
    let objective = state.objective_for_source(source).unwrap();
    assert_eq!(objective.holders.len(), 1, "{objective:#?}");
    assert_ne!(objective.status, crate::FrontLineObjectiveStatus::Secured);
    assert_eq!(
        objective.hold_blocked,
        Some(crate::FrontLineObjectiveWaitReason::DonorWouldOpenGap)
    );
    let physical = state.physical_frontage_observation(source).unwrap();
    assert_eq!(
        physical.occupied(),
        physical.positions.len(),
        "{physical:#?}"
    );
}

#[test]
fn point_hold_retains_orders_and_deterministic_continuation_without_new_routes() {
    let (mut state, source) = point_hold_fixture();
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 1);
    advance_execution_ticks(&mut state, 80);
    let mut repeated = state.clone();
    let saved = serde_json::to_string(state.objective_for_source(source).unwrap()).unwrap();
    let decoded: crate::FrontLineObjective = serde_json::from_str(&saved).unwrap();
    assert_eq!(&decoded, state.objective_for_source(source).unwrap());
    let holder = *decoded.holders.first().unwrap();
    // Resume with the decoded authoritative record, retaining the simulation's
    // existing clone-based continuation boundary rather than a new save format.
    repeated
        .frontline_objectives
        .records
        .insert(source, decoded);
    let order = state.order(holder).cloned();
    state.reset_work_diagnostics();
    repeated.reset_work_diagnostics();
    for _ in 0..80 {
        state.advance_one_tick();
        repeated.advance_one_tick();
        assert_eq!(state, repeated);
    }
    assert_eq!(state.work_diagnostics(), repeated.work_diagnostics());
    assert_eq!(state.order(holder), order.as_ref());
    assert_eq!(state.work_diagnostics().movement_searches, 0);
    assert_eq!(state.work_diagnostics().objective_hold_commands, 0);
    assert!(state.work_diagnostics().objective_hold_reconsiderations <= 10);
}

#[test]
fn point_hold_later_manual_supersession_and_cancel_preserve_new_manual_task() {
    let (mut state, source) = point_hold_fixture();
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 1);
    advance_execution_ticks(&mut state, 80);
    let holder = *state
        .objective_for_source(source)
        .unwrap()
        .holders
        .first()
        .unwrap();
    let rejected = state.clone();
    let invalid = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ReplaceMovementPlan {
                unit_id: holder,
                destination: MicroHexCoord::new(-999, 0),
            },
        )
        .unwrap();
    assert!(matches!(invalid, CommandResult::InvalidDestination { .. }));
    assert_eq!(state, rejected);
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ReplaceMovementPlan {
                unit_id: holder,
                destination: MicroHexCoord::new(-3, 0),
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
    assert!(
        state
            .objective_for_source(source)
            .unwrap()
            .released
            .contains(&holder)
    );
    let manual = state.order(holder).cloned();
    let revision = state.objective_for_source(source).unwrap().revision;
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ClearFrontLineObjective {
                issuing_faction: FactionId::SideA,
                source,
                expected_revision: revision,
            },
        )
        .unwrap();
    assert_eq!(state.order(holder), manual.as_ref());
    assert_eq!(
        state.order(holder).unwrap().source(),
        MovementPlanSource::Direct
    );
    advance_execution_ticks(&mut state, 30);
    assert_eq!(
        state.unit(holder).unwrap().position(),
        MicroHexCoord::new(-3, 0)
    );
}

#[test]
fn point_hold_blocked_friendly_routes_exhaust_bounded_retries_without_capture() {
    let (mut state, source) = point_hold_fixture();
    // Put both candidates on the same side of the later blocker through an
    // ordinary admitted move. A rear surplus unit otherwise has a legal route
    // to the rear objective and correctly succeeds.
    for unit_id in [BATTALION_A, BATTALION_B] {
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ReplaceMovementPlan {
                    unit_id,
                    destination: MicroHexCoord::new(0, 0),
                },
            )
            .unwrap();
    }
    advance_execution_ticks(&mut state, 60);
    for unit_id in [BATTALION_A, BATTALION_B] {
        assert_eq!(
            state.unit(unit_id).unwrap().position(),
            MicroHexCoord::new(0, 0)
        );
    }
    state
        .insert_unit(Unit::new(
            UnitId::new(99),
            FactionId::SideB,
            "Blocking test Battalion",
            MicroHexCoord::new(-1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let target = MicroHexCoord::new(-3, 0);
    assign_point_hold(&mut state, source, target, 1);
    state.reset_work_diagnostics();
    advance_execution_ticks(&mut state, 200);
    let objective = state.objective_for_source(source).unwrap();
    assert!(objective.holders.is_empty());
    assert!(
        objective
            .hold_attempts
            .values()
            .all(|attempts| *attempts <= 3)
    );
    assert!(
        objective
            .hold_attempts
            .values()
            .any(|attempts| *attempts == 3),
        "{objective:#?}"
    );
    assert_eq!(
        state.control_at(target),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    assert!(
        state.work_diagnostics().objective_hold_candidates
            <= 4 * state.work_diagnostics().objective_hold_reconsiderations
    );
    assert!(
        state.work_diagnostics().objective_hold_commands
            <= 3 * state.work_diagnostics().objective_hold_reconsiderations
    );
    assert!(
        state
            .combats()
            .all(|combat| combat.status() != crate::CombatStatus::Active),
        "Hold did not authorise attack"
    );
}

#[test]
fn point_hold_eligibility_loss_resets_progress_and_exposes_frontage_conflict() {
    let (mut state, source) = point_hold_fixture();
    let target = MicroHexCoord::new(-1, 0);
    assign_point_hold(&mut state, source, target, 1);
    assert!(
        state
            .objective_for_source(source)
            .unwrap()
            .holders
            .is_empty()
    );
    advance_execution_ticks(&mut state, 80);
    let holder = *state
        .objective_for_source(source)
        .unwrap()
        .holders
        .first()
        .unwrap();
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Secured
    );
    // Authoritative unit-test casualty fixture, not an evidence-driver action.
    // A defeated physical holder cannot satisfy the retained operation.
    state.defeat_unit(holder);
    advance_execution_ticks(&mut state, 16);
    let objective = state.objective_for_source(source).unwrap();
    assert!(objective.holders.is_empty());
    assert!(!objective.assigned_holders.contains(&holder));
    assert_eq!(objective.secure_started_at, None);
    assert_eq!(objective.secure_progress, 0);
    assert_ne!(objective.status, crate::FrontLineObjectiveStatus::Secured);
    assert_eq!(
        objective.hold_blocked,
        Some(crate::FrontLineObjectiveWaitReason::DonorWouldOpenGap)
    );
    let frontage = state.physical_frontage_observation(source).unwrap();
    assert_eq!(frontage.occupied(), frontage.required());
}

#[test]
fn point_objective_serialized_command_uses_the_same_faction_boundary() {
    let (mut player, source) = point_hold_fixture();
    let preview = player
        .preview_frontline_objective(crate::FrontLineObjectiveRequest {
            issuing_faction: FactionId::SideA,
            source,
            execution_source: None,
            objective: crate::FrontLineObjectiveSpec {
                target: MicroHexCoord::new(-1, 0),
                ..Default::default()
            },
            relocation_handoffs: Vec::new(),
            offensive_handoff: None,
        })
        .unwrap();
    let command = GameCommand::SetFrontLineObjective {
        preview: Box::new(preview),
    };
    let wire = serde_json::to_string(&command).unwrap();
    let decoded: GameCommand = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded, command);
    let mut agent = player.clone();
    assert_eq!(
        player.apply_faction_command(FactionId::SideA, &command),
        agent.apply_faction_command(FactionId::SideA, &decoded)
    );
    assert_eq!(player, agent);
    for _ in 0..80 {
        player.advance_one_tick();
        agent.advance_one_tick();
        assert_eq!(player, agent);
    }
}
