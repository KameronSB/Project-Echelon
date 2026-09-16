// Included alongside the real V2 deployment/command fixtures. Capture fixtures
// exercise the canonical entry hook; the sustained test uses actual victories.
fn v3_exploitation_policy(
    state: &mut GameState,
    id: OffensivePlanId,
    policy: crate::OffensiveExploitationPolicy,
) {
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveExploitationPolicy {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            policy,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::PolicyChanged(id))
    );
}

fn v3_operational_pass(state: &mut GameState, id: OffensivePlanId) {
    state.reconcile_pending_front_lines();
    let plan = state.offensive_plan(id).unwrap().clone();
    let mut execution = plan.execution.clone();
    let inputs = state.offensive_planner_inputs(&plan, &execution);
    state.coordinate_offensive_breakthroughs(&plan, &mut execution, &inputs);
    state.store_offensive_execution(id, execution);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

fn v3_capture_fixture(
    posture: Posture,
    cause: UnitEntryCause,
) -> (GameState, OffensivePlanId, UnitId, UnitId) {
    let (mut state, id) = v2_fixture(0);
    v2_posture(&mut state, id, posture);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Percent30);
    execution_command(&mut state, id, ExecutionAction::Execute);
    let plan = state.offensive_plan(id).unwrap().clone();
    let mut execution = plan.execution.clone();
    let inputs = state.offensive_planner_inputs(&plan, &execution);
    state.refresh_operational_reserves(&plan, &mut execution, &inputs);
    let reserve = *execution.reserves.selected.first().unwrap();
    let captor = execution
        .participants
        .iter()
        .find(|p| p.unit_id != reserve)
        .unwrap()
        .unit_id;
    state.store_offensive_execution(id, execution);
    let origin = state.unit(captor).unwrap().position();
    assert_eq!(origin, MicroHexCoord::new(0, 0));
    state.install_offensive_intent(&plan, captor, MicroHexCoord::new(1, 0));
    state
        .enter_unit_coordinate(captor, origin, MicroHexCoord::new(1, 0), cause)
        .unwrap();
    state.complete_offensive_step(captor);
    v3_operational_pass(&mut state, id);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .breaches
            .len(),
        1
    );
    (state, id, captor, reserve)
}

#[test]
fn v3_breach_requires_actual_combat_success_and_none_never_commits() {
    for cause in [
        UnitEntryCause::OrdinaryMovement,
        UnitEntryCause::CombatAdvance,
    ] {
        let (mut state, id, _, _) = v3_capture_fixture(Posture::Balanced, cause);
        let execution = &state.offensive_plan(id).unwrap().execution;
        let breach = &execution.breakthroughs.breaches[0];
        if cause == UnitEntryCause::OrdinaryMovement {
            assert_eq!(breach.phase, crate::OffensiveBreachPhase::LocalSuccess);
            assert_eq!(breach.reason, crate::OffensiveBreachReason::OrdinaryCapture);
            v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
            v3_operational_pass(&mut state, id);
        } else {
            assert_eq!(
                breach.phase,
                crate::OffensiveBreachPhase::Exploitable,
                "{breach:?}"
            );
        }
        assert!(
            state
                .offensive_plan(id)
                .unwrap()
                .execution
                .breakthroughs
                .commitments
                .is_empty()
        );
    }
}

#[test]
fn v3_breach_posture_security_and_widening_are_local_and_distinct() {
    let (mut state, id, _, _) =
        v3_capture_fixture(Posture::Cautious, UnitEntryCause::CombatAdvance);
    let breach = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .breaches[0];
    assert_eq!(
        breach.phase,
        crate::OffensiveBreachPhase::Candidate,
        "{breach:?}"
    );
    assert_eq!(
        breach.reason,
        crate::OffensiveBreachReason::UnsecuredShoulders
    );
    assert_eq!(breach.shoulders, 1);
    state
        .set_control(
            MicroHexCoord::new(1, -1),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    v3_operational_pass(&mut state, id);
    let breach = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .breaches[0];
    assert!(
        matches!(
            breach.phase,
            crate::OffensiveBreachPhase::Secured | crate::OffensiveBreachPhase::Exploitable
        ),
        "{breach:?}"
    );
    assert!(breach.shoulders >= 2);
    // Remove both shoulders and friendly local support. Cautious/Balanced hold,
    // Aggressive permits only the connected shallow initial penetration.
    let (mut narrow, id, captor, _) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    narrow
        .set_control(
            MicroHexCoord::new(0, 1),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    for unit in narrow
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect::<Vec<_>>()
    {
        if unit != captor {
            narrow
                .units
                .get_mut(&unit)
                .unwrap()
                .set_combat_state_for_test(
                    crate::Organisation::new(0),
                    crate::Strength::new(100),
                    crate::UnitDisposition::Routed,
                );
        }
    }
    for posture in [Posture::Cautious, Posture::Balanced, Posture::Aggressive] {
        v2_posture(&mut narrow, id, posture);
        v3_operational_pass(&mut narrow, id);
        let breach = &narrow
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .breaches[0];
        assert_eq!(breach.support, 0);
        assert_eq!(breach.shoulders, 0);
        assert_eq!(
            breach.phase,
            if posture == Posture::Aggressive {
                crate::OffensiveBreachPhase::Secured
            } else {
                crate::OffensiveBreachPhase::Candidate
            },
            "{posture:?}: {breach:?}"
        );
    }
}

#[test]
fn v3_breach_recapture_or_cut_rear_rejects_exploitation() {
    for cut in [MicroHexCoord::new(1, 0), MicroHexCoord::new(0, 0)] {
        let (mut state, id, _, _) =
            v3_capture_fixture(Posture::Aggressive, UnitEntryCause::CombatAdvance);
        state
            .set_control(cut, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
        v3_operational_pass(&mut state, id);
        let execution = &state.offensive_plan(id).unwrap().execution;
        assert_eq!(
            execution.breakthroughs.breaches[0].reason,
            crate::OffensiveBreachReason::Disconnected
        );
        assert!(execution.breakthroughs.commitments.is_empty());
    }
}

#[test]
fn v3_limited_commitment_has_pinned_same_responsibility_envelope_and_clone_authority() {
    let (mut state, id, _, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    let fixed = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .clone();
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    let mut clone = state.clone();
    v3_operational_pass(&mut state, id);
    v3_operational_pass(&mut clone, id);
    assert_eq!(state, clone);
    let execution = &state.offensive_plan(id).unwrap().execution;
    let commitment = &execution.breakthroughs.commitments[&reserve];
    assert_eq!(commitment.maximum_depth, 2);
    assert_eq!(
        commitment.state,
        crate::OffensiveExploitationState::Exploiting,
        "{commitment:?}"
    );
    let breach = execution
        .breakthroughs
        .breaches
        .iter()
        .find(|b| b.id == commitment.breach_id)
        .unwrap();
    assert_eq!(breach.captured, MicroHexCoord::new(1, 0));
    assert!(commitment.envelope.len() <= 61);
    assert!(commitment.envelope.iter().all(|cell| {
        fixed
            .iter()
            .filter(|p| p.responsibility == breach.responsibility)
            .any(|p| p.lane.contains(cell))
    }));
    assert!(!commitment.envelope.contains(&MicroHexCoord::new(4, 0)));
    let encoded = serde_json::to_string(execution).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::OffensiveExecution>(&encoded).unwrap(),
        *execution
    );
    for (before, after) in fixed.iter().zip(&execution.participants) {
        assert_eq!(before.lane, after.lane);
        assert_eq!(before.objectives, after.objectives);
        assert_eq!(before.responsibility, after.responsibility);
    }
    assert_eq!(
        state
            .destination_intent(reserve)
            .unwrap()
            .current_destination(),
        Some(breach.captured)
    );
}

#[test]
fn v3_active_exploitation_halts_and_withdraws_when_connection_is_cut() {
    let (mut state, id, _, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    assert!(
        state
            .destination_intent(reserve)
            .unwrap()
            .status()
            .is_active()
    );
    state
        .set_control(
            MicroHexCoord::new(1, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    v3_operational_pass(&mut state, id);
    let commitment = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&reserve];
    assert_eq!(commitment.state, crate::OffensiveExploitationState::Halted);
    assert_eq!(
        commitment.halt_reason,
        Some(crate::OffensiveExploitationHaltReason::Disconnected)
    );
    assert!(
        !state
            .destination_intent(reserve)
            .unwrap()
            .status()
            .is_active()
    );
    assert!(!state.order(reserve).is_some_and(|o| o.status().is_active()));
}

#[test]
fn v3_full_commitment_ceiling_defers_reserve_without_failure_latch() {
    let (mut state, id, captor, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    let plan = state.offensive_plan(id).unwrap().clone();
    for unit in plan
        .execution
        .participants
        .iter()
        .filter(|p| p.unit_id != reserve)
        .map(|p| p.unit_id)
    {
        state.install_offensive_intent(&plan, unit, MicroHexCoord::new(2, 0));
    }
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    let commitment = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&reserve];
    assert_eq!(
        commitment.state,
        crate::OffensiveExploitationState::Committed
    );
    assert_eq!(commitment.halt_reason, None);
    assert!(
        !state
            .destination_intent(reserve)
            .is_some_and(|i| i.status().is_active())
    );
    state.complete_offensive_step(captor);
    v3_operational_pass(&mut state, id);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .commitments[&reserve]
            .state,
        crate::OffensiveExploitationState::Exploiting
    );
}

#[test]
fn v3_unsafe_captor_widens_or_holds_before_deepening_and_settles() {
    let (mut state, id, captor, _) =
        v3_capture_fixture(Posture::Cautious, UnitEntryCause::CombatAdvance);
    // Fixed lane contains no shoulder cell: the correct bounded action is hold.
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    assert!(
        !state
            .destination_intent(captor)
            .unwrap()
            .status()
            .is_active()
    );
    let p = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|p| p.unit_id == captor)
        .unwrap();
    assert_eq!(p.decision.reason, LocalReason::ExposedAdvance);
    let before = state.work_diagnostics();
    let decisions = state.offensive_plan(id).unwrap().execution.clone();
    for _ in 0..100 {
        v3_operational_pass(&mut state, id);
    }
    let work = state.work_diagnostics().since(before);
    assert_eq!(work.offensive_breach_evaluations, 0);
    assert_eq!(work.offensive_breach_revisions, 0);
    assert_eq!(work.offensive_exploitation_reconsiderations, 0);
    assert_eq!(work.offensive_path_requests, 0);
    assert_eq!(work.offensive_intent_writes, 0);
    assert_eq!(state.offensive_plan(id).unwrap().execution, decisions);
}

#[test]
fn v3_sustained_corps_workload_measurement() {
    for posture in [Posture::Cautious, Posture::Balanced] {
        let (mut state, id) = sustained_v2_fixture(posture);
        reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
        v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
        let mut clone = state.clone();
        let started = std::time::Instant::now();
        for _ in 0..600 {
            state.advance_one_tick();
            clone.advance_one_tick();
            assert_eq!(state, clone);
            assert_eq!(state.validate_combat_indexes(), Ok(()));
        }
        let execution = &state.offensive_plan(id).unwrap().execution;
        println!(
            "V3 SUSTAINED {posture:?}: {:?}; {:?}; combats={}, failed={}, reserves={}, breaches={:?}, commitments={:?}",
            started.elapsed(),
            state.work_diagnostics(),
            state.combats.len(),
            execution.failed_contacts.len(),
            execution.reserves.selected.len(),
            execution
                .breakthroughs
                .breaches
                .iter()
                .map(|b| (b.id, b.captured, b.phase, b.reason, b.shoulders, b.support))
                .collect::<Vec<_>>(),
            execution
                .breakthroughs
                .commitments
                .iter()
                .map(|(u, c)| (*u, c.breach_id, c.state, c.depth, c.halt_reason))
                .collect::<Vec<_>>()
        );
        println!(
            "V3 ACTIVE {:?}",
            execution
                .breakthroughs
                .commitments
                .keys()
                .map(|u| (
                    *u,
                    state.unit(*u).map(Unit::position),
                    state.order(*u).map(|o| o.status()),
                    state.destination_intent(*u).map(|i| i.status()),
                    state.offensive.controllers.get(u)
                ))
                .collect::<Vec<_>>()
        );
        assert_eq!(execution.participants.len(), 25);
        assert!(
            execution.breakthroughs.breaches.len()
                <= posture.operational_rules().maximum_active_breaches
        );
        assert!(state.work_diagnostics().offensive_reserve_selections < 250);
        assert!(
            state.work_diagnostics().offensive_breach_evaluations
                <= state.work_diagnostics().offensive_planner_revisions
                    * posture.operational_rules().maximum_active_breaches as u64
        );
        assert!(
            state
                .work_diagnostics()
                .offensive_exploitation_path_requests
                < 150
        );
        let measured = state.work_diagnostics();
        assert!(
            measured.offensive_breach_connection_nodes
                <= measured.offensive_breach_connection_searches * 61
        );
        // Coverage reassignment changes the last recovery threshold's timing.
        // Let that material readiness event settle before measuring idle work.
        for _ in 0..200 {
            state.advance_one_tick();
            clone.advance_one_tick();
            assert_eq!(state, clone);
        }
        let before = state.work_diagnostics();
        for _ in 0..200 {
            state.advance_one_tick();
        }
        let settled = state.work_diagnostics().since(before);
        assert_eq!(
            settled.offensive_reserve_selections, 0,
            "{posture:?}: {settled:?}"
        );
        assert_eq!(
            settled.offensive_breach_evaluations, 0,
            "{posture:?}: {settled:?}"
        );
        assert_eq!(
            settled.offensive_exploitation_reconsiderations, 0,
            "{posture:?}: {settled:?}"
        );
        assert_eq!(settled.offensive_exploitation_path_requests, 0);
        assert_eq!(settled.offensive_breach_connection_searches, 0);
        assert_eq!(settled.offensive_breach_connection_nodes, 0);
        assert_eq!(settled.offensive_intent_writes, 0);
    }
}

fn v3_complete_reserved_step(state: &mut GameState, id: OffensivePlanId, reserve: UnitId) {
    let target = state
        .destination_intent(reserve)
        .unwrap()
        .current_destination()
        .unwrap();
    let origin = state.unit(reserve).unwrap().position();
    state
        .enter_unit_coordinate(reserve, origin, target, UnitEntryCause::OrdinaryMovement)
        .unwrap();
    state.complete_offensive_step(reserve);
    v3_operational_pass(state, id);
}

#[test]
fn v3_exploitation_stops_at_two_cells_without_rebasing_after_capture_or_resume() {
    let (mut state, id, _, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    for cell in [MicroHexCoord::new(2, -1), MicroHexCoord::new(3, -1)] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    for _ in 0..3 {
        v3_complete_reserved_step(&mut state, id, reserve);
    }
    let execution = &state.offensive_plan(id).unwrap().execution;
    let commitment = &execution.breakthroughs.commitments[&reserve];
    assert_eq!(
        state.unit(reserve).unwrap().position(),
        MicroHexCoord::new(3, 0)
    );
    assert_eq!(commitment.depth, 2);
    assert_eq!(
        commitment.halt_reason,
        Some(crate::OffensiveExploitationHaltReason::DepthLimit)
    );
    assert_eq!(execution.breakthroughs.breaches.len(), 1);
    let pinned = commitment.clone();
    execution_command(&mut state, id, ExecutionAction::Pause);
    execution_command(&mut state, id, ExecutionAction::Resume);
    v3_operational_pass(&mut state, id);
    let after = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&reserve];
    assert_eq!(after.depth, pinned.depth);
    assert_eq!(after.envelope, pinned.envelope);
    assert_eq!(after.breach_id, pinned.breach_id);
    assert_eq!(
        after.halt_reason,
        Some(crate::OffensiveExploitationHaltReason::DepthLimit)
    );
    assert!(
        !state
            .destination_intent(reserve)
            .unwrap()
            .status()
            .is_active()
    );
}

fn v3_exploitation_contact_fixture(defenders: u32) -> (GameState, OffensivePlanId, UnitId, UnitId) {
    let (mut state, id, captor, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    for offset in 0..defenders {
        state
            .insert_unit(Unit::new(
                UnitId::new(70_000 + offset),
                FactionId::SideB,
                "Shallow exploitation defence",
                MicroHexCoord::new(2, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    v3_complete_reserved_step(&mut state, id, reserve);
    (state, id, captor, reserve)
}

#[test]
fn v3_reserve_shares_existing_combat_authority_with_normal_supporters_and_lifecycle_cleanup() {
    let (baseline, id, captor, reserve) = v3_exploitation_contact_fixture(1);
    let combat = baseline.engagement_for_unit(reserve).unwrap();
    assert_eq!(baseline.engagement_for_unit(captor), Some(combat));
    assert_eq!(
        baseline.combat(combat).unwrap().active_attackers().count(),
        2
    );
    for action in [ExecutionAction::Pause, ExecutionAction::Cancel] {
        let mut state = baseline.clone();
        execution_command(&mut state, id, action);
        assert_eq!(state.engagement_for_unit(reserve), None);
        assert_eq!(state.engagement_for_unit(captor), None);
        assert_eq!(state.active_combat_at(MicroHexCoord::new(2, 0)), None);
        assert!(
            !state
                .destination_intent(reserve)
                .unwrap()
                .status()
                .is_active()
        );
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    let mut victory = baseline.clone();
    victory
        .units
        .get_mut(&UnitId::new(70_000))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(100),
            crate::UnitDisposition::Active,
        );
    victory.resolve_combat_pulse(combat);
    assert_eq!(victory.validate_combat_indexes(), Ok(()));
    assert_eq!(
        victory.unit(reserve).unwrap().position(),
        MicroHexCoord::new(2, 0)
    );
    assert_eq!(
        victory.unit(captor).unwrap().position(),
        MicroHexCoord::new(1, 0)
    );
    v3_operational_pass(&mut victory, id);
    assert_eq!(
        victory
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .breaches
            .len(),
        1
    );
}

#[test]
fn v3_routed_reserve_and_support_withdrawal_leave_shared_indexes_valid() {
    let (mut state, id, captor, reserve) = v3_exploitation_contact_fixture(1);
    let combat = state.engagement_for_unit(reserve).unwrap();
    state
        .units
        .get_mut(&reserve)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(1000),
            crate::UnitDisposition::Active,
        );
    state
        .units
        .get_mut(&UnitId::new(70_000))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(1000),
            crate::UnitDisposition::Active,
        );
    state.resolve_combat_pulse(combat);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    assert_eq!(state.engagement_for_unit(reserve), None);
    assert_eq!(state.engagement_for_unit(captor), Some(combat));
    v3_operational_pass(&mut state, id);
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert!(
        execution
            .failed_contacts
            .contains(&MicroHexCoord::new(2, 0))
    );
    assert_eq!(
        execution.breakthroughs.commitments[&reserve].state,
        crate::OffensiveExploitationState::Halted
    );
    state.withdraw_offensive_attacker(combat, captor);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    assert_eq!(state.active_combat_at(MicroHexCoord::new(2, 0)), None);
}

#[test]
fn v3_excessive_opposition_halts_without_repeated_contact_attempts() {
    let (mut state, id, _, reserve) = v3_exploitation_contact_fixture(4);
    let commitment = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&reserve];
    assert_eq!(
        commitment.halt_reason,
        Some(crate::OffensiveExploitationHaltReason::ExcessiveOpposition)
    );
    assert_eq!(state.active_combat_at(MicroHexCoord::new(2, 0)), None);
    let before = state.work_diagnostics();
    for _ in 0..40 {
        v3_operational_pass(&mut state, id);
    }
    let work = state.work_diagnostics().since(before);
    assert_eq!(work.offensive_exploitation_reconsiderations, 0);
    assert_eq!(work.offensive_exploitation_path_requests, 0);
    assert_eq!(work.offensive_intent_writes, 0);
}

#[test]
fn v3_manual_shift_queue_and_membership_removal_release_only_owned_exploitation() {
    let (mut baseline, id, _, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    v3_exploitation_policy(
        &mut baseline,
        id,
        crate::OffensiveExploitationPolicy::Limited,
    );
    v3_operational_pass(&mut baseline, id);
    let mut manual = baseline.clone();
    for (destination, append) in [
        (MicroHexCoord::new(-2, 0), false),
        (MicroHexCoord::new(-3, 0), true),
    ] {
        manual.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: reserve,
            destination,
            append,
        });
    }
    let queue = manual.destination_intent(reserve).unwrap().clone();
    assert_eq!(queue.destinations().count(), 2);
    v3_operational_pass(&mut manual, id);
    assert_eq!(manual.destination_intent(reserve), Some(&queue));
    assert_eq!(
        manual
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .commitments[&reserve]
            .state,
        crate::OffensiveExploitationState::Released
    );
    execution_command(&mut manual, id, ExecutionAction::Pause);
    execution_command(&mut manual, id, ExecutionAction::Cancel);
    assert_eq!(manual.destination_intent(reserve), Some(&queue));
    let mut removed = baseline;
    let mut oob = removed.oob().definition().clone();
    oob.formations.retain(|f| f.unit() != Some(reserve));
    removed.install_order_of_battle(oob).unwrap();
    v3_operational_pass(&mut removed, id);
    assert_eq!(removed.engagement_for_unit(reserve), None);
    assert!(!removed.offensive.controllers.contains_key(&reserve));
    assert_eq!(
        removed
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .commitments[&reserve]
            .state,
        crate::OffensiveExploitationState::Released
    );
}

#[test]
fn v3_neighbouring_breakthrough_does_not_reactivate_failed_frontal_contact() {
    let (mut state, id, _, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    let failed = MicroHexCoord::new(1, -1);
    state
        .offensive
        .records
        .get_mut(&id)
        .unwrap()
        .execution
        .failed_contacts
        .insert(failed);
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert!(execution.failed_contacts.contains(&failed));
    assert!(execution.breakthroughs.is_committed(reserve));
    assert_ne!(
        state
            .destination_intent(reserve)
            .unwrap()
            .current_destination(),
        Some(failed)
    );
    assert_eq!(state.active_combat_at(failed), None);
}

#[test]
fn v3_multiple_breaches_rank_stably_and_distant_combat_does_not_rebuild_them() {
    let (mut state, id, captor, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    for q in [2, 3] {
        let plan = state.offensive_plan(id).unwrap().clone();
        let target = MicroHexCoord::new(q, 0);
        state.install_offensive_intent(&plan, captor, target);
        let origin = state.unit(captor).unwrap().position();
        state
            .enter_unit_coordinate(captor, origin, target, UnitEntryCause::CombatAdvance)
            .unwrap();
        state.complete_offensive_step(captor);
        state
            .set_control(
                MicroHexCoord::new(q, -1),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
    }
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    let mut clone = state.clone();
    v3_operational_pass(&mut state, id);
    v3_operational_pass(&mut clone, id);
    assert_eq!(state, clone);
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert_eq!(execution.breakthroughs.breaches.len(), 3);
    let committed = execution.breakthroughs.commitments[&reserve].breach_id;
    assert_eq!(
        execution
            .breakthroughs
            .breaches
            .iter()
            .find(|b| b.id == committed)
            .unwrap()
            .captured,
        MicroHexCoord::new(3, 0)
    );
    // Consume the reserve-availability transition before an unrelated event.
    v3_operational_pass(&mut state, id);
    for (unit, faction, cell) in [
        (70_100, FactionId::SideA, MicroHexCoord::new(-4, -1)),
        (70_101, FactionId::SideB, MicroHexCoord::new(-3, -1)),
    ] {
        state
            .insert_unit(Unit::new(
                UnitId::new(unit),
                faction,
                "Distant contact",
                cell,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    let before = state.work_diagnostics();
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(70_100)],
        target: MicroHexCoord::new(-3, -1),
    });
    v3_operational_pass(&mut state, id);
    assert_eq!(
        state
            .work_diagnostics()
            .since(before)
            .offensive_breach_evaluations,
        0
    );
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .commitments[&reserve]
            .breach_id,
        committed
    );
}

#[test]
fn v3_widening_never_reactivates_failed_or_previously_removed_captor() {
    for status in [
        OffensiveParticipantStatus::Failed,
        OffensiveParticipantStatus::Removed,
    ] {
        let (mut state, id, captor, _) =
            v3_capture_fixture(Posture::Cautious, UnitEntryCause::CombatAdvance);
        let p = state
            .offensive
            .records
            .get_mut(&id)
            .unwrap()
            .execution
            .participants
            .iter_mut()
            .find(|p| p.unit_id == captor)
            .unwrap();
        p.status = status;
        p.decision.reason = if status == OffensiveParticipantStatus::Failed {
            LocalReason::FailedContact
        } else {
            LocalReason::Removed
        };
        let decision = p.decision.clone();
        v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
        v3_operational_pass(&mut state, id);
        let p = state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == captor)
            .unwrap();
        assert_eq!(p.status, status);
        assert_eq!(p.decision, decision);
        assert!(
            !state
                .destination_intent(captor)
                .unwrap()
                .status()
                .is_active()
        );
    }
}

#[test]
fn v3_responsibility_support_swap_invalidates_despite_equal_aggregate_friendly_count() {
    let (mut state, id, captor, _) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    state
        .set_control(
            MicroHexCoord::new(0, 1),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    let supporter = UnitId::new(4);
    for unit in state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect::<Vec<_>>()
    {
        if unit != captor {
            state
                .units
                .get_mut(&unit)
                .unwrap()
                .set_combat_state_for_test(
                    crate::Organisation::new(if unit == supporter { 20 } else { 0 }),
                    crate::Strength::new(100),
                    crate::UnitDisposition::Active,
                );
        }
    }
    let outsider = UnitId::new(70_200);
    let mut peer = Unit::new(
        outsider,
        FactionId::SideA,
        "Unassigned support observer",
        MicroHexCoord::new(0, 0),
        MovementProfile::ProvisionalGround,
    );
    peer.set_combat_state_for_test(
        crate::Organisation::new(0),
        crate::Strength::new(100),
        crate::UnitDisposition::Active,
    );
    state.insert_unit(peer).unwrap();
    v3_operational_pass(&mut state, id);
    let before = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .breaches[0];
    assert_eq!(before.shoulders, 0);
    assert_eq!(before.support, 1);
    assert_eq!(before.phase, crate::OffensiveBreachPhase::Secured);
    state
        .units
        .get_mut(&supporter)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(0),
            crate::Strength::new(100),
            crate::UnitDisposition::Active,
        );
    state
        .units
        .get_mut(&outsider)
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(20),
            crate::Strength::new(100),
            crate::UnitDisposition::Active,
        );
    v3_operational_pass(&mut state, id);
    let after = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .breaches[0];
    assert_eq!(after.support, 0);
    assert_eq!(after.phase, crate::OffensiveBreachPhase::Candidate);
}

#[test]
fn v3_resume_acknowledges_old_failed_intent_and_new_contact_can_fail_independently() {
    let (mut state, id, captor, reserve) = v3_exploitation_contact_fixture(1);
    let first_combat = state.engagement_for_unit(reserve).unwrap();
    // A failed contact leaves a terminal intent, not an active one that Pause
    // can cancel. Simulate the existing admitted contact's explicit failure.
    state.withdraw_offensive_attacker(first_combat, reserve);
    state.fail_destination_intent(
        reserve,
        crate::DestinationIntentFailureReason::CombatFailed {
            combat_id: first_combat,
        },
    );
    v3_operational_pass(&mut state, id);
    let failed_revision = state.destination_intent(reserve).unwrap().revision();
    let pinned = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&reserve]
        .clone();
    assert_eq!(
        pinned.halt_reason,
        Some(crate::OffensiveExploitationHaltReason::FailedContact)
    );
    assert_eq!(pinned.acknowledged_failure_revision, Some(failed_revision));
    assert_eq!(state.engagement_for_unit(captor), Some(first_combat));
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert!(matches!(
        state.destination_intent(reserve).unwrap().status(),
        DestinationIntentStatus::Failed { .. }
    ));
    execution_command(&mut state, id, ExecutionAction::Resume);
    v3_operational_pass(&mut state, id);
    let second_combat = state.engagement_for_unit(reserve).unwrap();
    assert_ne!(first_combat, second_combat);
    let intent = state.destination_intent(reserve).unwrap();
    assert!(intent.revision() > failed_revision);
    let active_revision = intent.revision();
    let resumed = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&reserve];
    assert_eq!(resumed.depth, pinned.depth);
    assert_eq!(resumed.envelope, pinned.envelope);
    assert_eq!(resumed.breach_id, pinned.breach_id);
    state.withdraw_offensive_attacker(second_combat, reserve);
    state.fail_destination_intent(
        reserve,
        crate::DestinationIntentFailureReason::CombatFailed {
            combat_id: second_combat,
        },
    );
    let new_failure_revision = state.destination_intent(reserve).unwrap().revision();
    assert!(new_failure_revision > active_revision);
    v3_operational_pass(&mut state, id);
    let failed_again = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&reserve];
    assert_eq!(
        failed_again.state,
        crate::OffensiveExploitationState::Halted
    );
    assert_eq!(
        failed_again.acknowledged_failure_revision,
        Some(new_failure_revision)
    );
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .failed_contacts
            .contains(&MicroHexCoord::new(2, 0))
    );
}
