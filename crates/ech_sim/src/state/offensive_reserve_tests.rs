// Included with the existing 25-participant Corps and V2 command fixtures.
#[test]
fn specialised_reserve_prefers_mobile_response_to_withholding_forward_screens() {
    let (mut state, plan) = v2_fixture(4);
    let mobile = UnitId::new(5);
    for (id, kind) in [
        (BATTALION_A, crate::BattalionType::MotorisedRecon),
        (mobile, crate::BattalionType::MotorisedInfantry),
    ] {
        let unit = state.units.get_mut(&id).unwrap();
        *unit = Unit::new_battalion(id, unit.faction(), "Role test", unit.position(), kind);
    }
    reserve_policy_command(&mut state, plan, crate::OffensiveReservePolicy::Percent30);
    execution_command(&mut state, plan, ExecutionAction::Execute);
    state.advance_one_tick();
    let selected = &state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .reserves
        .selected;
    assert_eq!(selected.len(), 1);
    assert!(selected.contains(&mobile));
}

#[test]
fn reserve_point_wake_matches_entire_staging_domain_across_reprojection() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    let mut with_reserves = false;
    for _ in 0..50 {
        let plan = state.offensive_plan(id).unwrap();
        let domain = state.offensive_reserve_staging_cells(plan, &plan.execution);
        with_reserves |= !domain.is_empty();
        for point in state.map.iter().map(|tile| tile.coordinate()).chain([
            MicroHexCoord::new(i32::MIN, 0),
            MicroHexCoord::new(0, i32::MAX),
        ]) {
            assert_eq!(
                state.reserve_staging_wakes_at(plan, &[point]),
                domain.contains(&point),
                "{point:?}"
            );
        }
        state.advance_one_tick();
    }
    assert!(with_reserves);
}

fn v2_rear_participant_fixture() -> (GameState, OffensivePlanId) {
    let (mut state, id) = v2_fixture(4);
    let rear = MicroHexCoord::new(-1, 0);
    state
        .enter_unit_coordinate(
            BATTALION_A,
            state.unit(BATTALION_A).unwrap().position(),
            rear,
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    (state, id)
}

#[test]
fn released_stationary_reserve_proposes_its_first_approach_and_preserves_manual_orders() {
    let (mut state, id) = v2_rear_participant_fixture();
    let rear = MicroHexCoord::new(-1, 0);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Percent30);
    execution_command(&mut state, id, ExecutionAction::Execute);
    // Three face the strong defence. The fourth remains in a legal rear
    // position inside its original lane with no proposed next step.
    state.advance_ticks(24);
    let before = &state.offensive_plan(id).unwrap().execution;
    assert_eq!(before.reserves.selected.len(), 1);
    let reserve = *before.reserves.selected.first().unwrap();
    assert_eq!(state.unit(reserve).unwrap().position(), rear);
    let forward = before
        .participants
        .iter()
        .find(|p| p.unit_id != reserve)
        .unwrap()
        .unit_id;
    assert_eq!(
        state.unit(forward).unwrap().position(),
        MicroHexCoord::new(0, 0)
    );
    assert!(!state.has_active_destination_intent(reserve));
    // A manual queue reduces eligible strength from four to three, hence the
    // 30% reserve target from one to zero. No positions have changed yet.
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: forward,
        destination: rear,
    });
    let manual = state.order(forward).unwrap().clone();
    let work = state.work_diagnostics();
    state.process_offensive_executions();
    let after = &state.offensive_plan(id).unwrap().execution;
    assert!(after.reserves.selected.is_empty());
    assert_eq!(state.order(forward), Some(&manual));
    let released = after
        .participants
        .iter()
        .find(|p| p.unit_id == reserve)
        .unwrap();
    assert_eq!(released.decision.role, LocalRole::Attack, "{released:?}");
    assert_eq!(released.decision.target, Some(MicroHexCoord::new(0, 0)));
    assert!(state.has_active_destination_intent(reserve));
    let changed = state.work_diagnostics().since(work);
    assert_eq!(changed.offensive_intent_writes, 1);
    assert_eq!(changed.offensive_route_proposals_reused, 2);
    assert_eq!(changed.offensive_path_requests, 2);
    // The new movement changes physical coverage. Reconcile that one
    // follow-up for the two remaining idle units before testing quiet wakes.
    state.process_offensive_executions();
    let reconciled = state.work_diagnostics();
    assert_eq!(reconciled.since(work).offensive_path_requests, 4);
    assert_eq!(reconciled.since(work).offensive_intent_writes, 1);
    for _ in 0..5 {
        state.wake_offensive_source(state.offensive_plan(id).unwrap().source);
        state.process_offensive_executions();
    }
    let settled = state.work_diagnostics().since(reconciled);
    assert_eq!(settled.offensive_path_requests, 0);
    assert_eq!(settled.offensive_intent_writes, 0);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn ready_rear_participant_reconsiders_approach_after_peers_recover() {
    let (mut state, id) = v2_rear_participant_fixture();
    for unit in [BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state
            .units
            .get_mut(&unit)
            .unwrap()
            .apply_combat_losses(70, 0);
        state.refresh_recovery_candidate(unit);
    }
    execution_command(&mut state, id, ExecutionAction::Execute);
    // Peer recovery crosses the readiness threshold after the minimum dwell.
    // The rear unit's own readiness and lane stay constant throughout.
    advance_execution_ticks(&mut state, 20);
    let operation = &state.offensive_plan(id).unwrap().execution;
    assert_eq!(
        operation.reorganisation.lifecycle,
        crate::OffensiveLifecycle::Reorganising
    );
    assert!(
        operation
            .participants
            .iter()
            .all(|p| p.decision.reason == LocalReason::InsufficientOrganisation)
    );
    let before = state.work_diagnostics();
    for _ in 0..80 {
        state.advance_one_tick();
        if state.has_active_destination_intent(BATTALION_A) {
            break;
        }
    }
    let operation = &state.offensive_plan(id).unwrap().execution;
    let released = operation
        .participants
        .iter()
        .find(|p| p.unit_id == BATTALION_A)
        .unwrap();
    assert_eq!(
        released.decision.target,
        Some(MicroHexCoord::new(0, 0)),
        "{released:?}"
    );
    assert_eq!(released.status, OffensiveParticipantStatus::Advancing);
    assert_eq!(
        state
            .work_diagnostics()
            .since(before)
            .offensive_intent_writes,
        1
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn selected_offensive_reserves_receive_rear_staging_orders() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    state.advance_one_tick();
    let reserves = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .selected
        .clone();
    assert!(!reserves.is_empty());
    for unit in &reserves {
        let unit = *unit;
        let order = state.order(unit);
        assert!(
            order.is_some_and(|order| order.status().is_active()
                && order.source() == (MovementPlanSource::OffensivePlan { plan_id: id })),
            "withheld battalion {unit} at {:?} has no rear staging order: {order:?}",
            state.unit(unit).unwrap().position()
        );
    }
    let mut arrivals = BTreeSet::new();
    let mut clone = state.clone();
    for _ in 0..40 {
        state.advance_one_tick();
        clone.advance_one_tick();
        assert_eq!(state, clone);
        for unit in &reserves {
            let execution = &state.offensive_plan(id).unwrap().execution;
            if execution
                .reserves
                .staging
                .get(unit)
                .is_some_and(|target| state.unit(*unit).unwrap().position() == *target)
            {
                arrivals.insert(*unit);
                let duty = state.unit_duty(*unit).unwrap();
                assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
                assert_eq!(
                    duty.destination,
                    execution.reserves.staging.get(unit).copied()
                );
                assert_eq!(duty.execution, crate::UnitDutyExecution::AtAssignedPosition);
            }
        }
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert!(
        !arrivals.is_empty(),
        "no selected reserve reached a retained rear position through ordinary ticks"
    );
}

#[test]
fn offensive_reserve_blocked_rear_retries_and_preserves_intervening_coverage_duty() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    let rear = state
        .map
        .iter()
        .map(|tile| tile.coordinate())
        .filter(|cell| cell.q() < 0)
        .collect::<Vec<_>>();
    let mut blockers = Vec::new();
    let mut next = 80_000;
    for cell in rear {
        while state.occupants_at(cell).len() < 4 {
            let unit = UnitId::new(next);
            next += 1;
            state
                .insert_unit(Unit::new_with_role(
                    unit,
                    FactionId::SideA,
                    "Rear capacity blocker",
                    cell,
                    MovementProfile::ProvisionalGround,
                    crate::UnitRole::Headquarters,
                ))
                .unwrap();
            blockers.push(unit);
        }
    }
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    state.advance_one_tick();
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert!(!execution.reserves.selected.is_empty());
    assert!(execution.reserves.staging.is_empty());
    let selected = execution.reserves.selected.clone();
    for unit in &selected {
        let duty = state.unit_duty(*unit).unwrap();
        assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
        assert_eq!(duty.destination, None);
        assert_ne!(duty.execution, crate::UnitDutyExecution::AtAssignedPosition);
    }
    // Drain the contact/coverage changes admitted by the same initial tick.
    for _ in 0..10 {
        state.process_offensive_executions();
    }
    let before = state.work_diagnostics();
    for _ in 0..20 {
        state.process_offensive_executions();
    }
    assert_eq!(
        state
            .work_diagnostics()
            .since(before)
            .offensive_path_requests,
        0
    );
    let revision = state.offensive_plan(id).unwrap().execution.planner_revision;
    for blocker in blockers {
        state.defeat_unit(blocker);
    }
    state.advance_one_tick();
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert_eq!(execution.reserves.selected, selected);
    assert!(execution.planner_revision > revision);
    // Ordinary attacking units have now vacated a minimum frontage window.
    // Capacity reopening must not override that higher-priority protection.
    assert!(execution.safety.critical_deficit > 0);
    for unit in selected {
        let participant = execution
            .participants
            .iter()
            .find(|p| p.unit_id == unit)
            .unwrap();
        assert_eq!(participant.decision.reason, LocalReason::FrontageSafety);
        assert_eq!(
            state.unit_duty(unit).unwrap().execution,
            crate::UnitDutyExecution::Holding
        );
    }
}

fn reserve_policy_command(
    state: &mut GameState,
    id: OffensivePlanId,
    policy: crate::OffensiveReservePolicy,
) {
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveReservePolicy {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            policy,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::PolicyChanged(id))
    );
}

#[test]
fn v3_reserve_policies_select_withheld_authoritative_roles_and_clone_equivalently() {
    use crate::OffensiveReservePolicy::{Auto, Percent10, Percent20, Percent30};
    for (posture, policy, expected) in [
        (Posture::Cautious, Auto, 7),
        (Posture::Balanced, Auto, 5),
        (Posture::Aggressive, Auto, 2),
        (Posture::Balanced, Percent10, 2),
        (Posture::Balanced, Percent20, 5),
        (Posture::Balanced, Percent30, 7),
    ] {
        let (mut state, id) = sustained_v2_fixture(posture);
        reserve_policy_command(&mut state, id, policy);
        let mut clone = state.clone();
        state.advance_one_tick();
        clone.advance_one_tick();
        assert_eq!(state, clone);
        let execution = &state.offensive_plan(id).unwrap().execution;
        assert_eq!(execution.reserves.target, expected);
        assert_eq!(execution.reserves.selected.len(), expected);
        for unit in &execution.reserves.selected {
            let p = execution
                .participants
                .iter()
                .find(|p| p.unit_id == *unit)
                .unwrap();
            assert_eq!(p.decision.role, LocalRole::Reserve);
            assert_eq!(state.engagement_for_unit(*unit), None);
            assert_eq!(
                state.control_at(state.unit(*unit).unwrap().position()),
                Some(TerritorialControl::Controlled(FactionId::SideA))
            );
            assert!(
                !state
                    .destination_intent(*unit)
                    .is_some_and(|intent| intent.status().is_active())
            );
        }
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

#[test]
fn v3_reserve_identity_does_not_rotate_for_small_organisation_changes_or_settled_queries() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    state.advance_one_tick();
    let selected = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .selected
        .clone();
    let before = state.work_diagnostics();
    for unit in &selected {
        state
            .units
            .get_mut(unit)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(99),
                crate::Strength::new(100),
                crate::UnitDisposition::Active,
            );
    }
    // Force ordinary wakeups without changing a consumed readiness/power boundary.
    for _ in 0..100 {
        state.wake_offensive_source(state.offensive_plan(id).unwrap().source);
        state.process_offensive_executions();
        assert_eq!(
            state
                .offensive_plan(id)
                .unwrap()
                .execution
                .reserves
                .selected,
            selected
        );
    }
    let work = state.work_diagnostics().since(before);
    assert_eq!(work.offensive_reserve_selections, 0);
    assert_eq!(work.offensive_reserve_role_writes, 0);
    assert_eq!(work.offensive_intent_writes, 0);
}

#[test]
fn v3_reserve_policy_commands_serialize_reject_other_factions_and_preserve_failed_contacts() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    let failed = MicroHexCoord::new(1, -1);
    state
        .offensive
        .records
        .get_mut(&id)
        .unwrap()
        .execution
        .failed_contacts
        .insert(failed);
    for policy in [
        crate::OffensiveReservePolicy::Auto,
        crate::OffensiveReservePolicy::Percent10,
        crate::OffensiveReservePolicy::Percent20,
        crate::OffensiveReservePolicy::Percent30,
    ] {
        let command = GameCommand::SetOffensiveReservePolicy {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            policy,
        };
        let encoded = serde_json::to_string(&command).unwrap();
        assert_eq!(
            serde_json::from_str::<GameCommand>(&encoded).unwrap(),
            command
        );
        state.apply_command(&command);
        assert!(
            state
                .offensive_plan(id)
                .unwrap()
                .execution
                .failed_contacts
                .contains(&failed)
        );
    }
    for policy in [
        crate::OffensiveExploitationPolicy::None,
        crate::OffensiveExploitationPolicy::Limited,
    ] {
        let command = GameCommand::SetOffensiveExploitationPolicy {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            policy,
        };
        let encoded = serde_json::to_string(&command).unwrap();
        assert_eq!(
            serde_json::from_str::<GameCommand>(&encoded).unwrap(),
            command
        );
        state.apply_command(&command);
        assert!(
            state
                .offensive_plan(id)
                .unwrap()
                .execution
                .failed_contacts
                .contains(&failed)
        );
        let unchanged = state.clone();
        state.apply_command(&command);
        assert_eq!(
            state, unchanged,
            "identical policy commands do not rewrite authority"
        );
    }
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveReservePolicy {
            issuing_faction: FactionId::SideB,
            plan_id: id,
            policy: crate::OffensiveReservePolicy::None,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(
            OffensivePlanRejection::WrongFaction
        ))
    );
    assert_eq!(state, before);
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveExploitationPolicy {
            issuing_faction: FactionId::SideB,
            plan_id: id,
            policy: crate::OffensiveExploitationPolicy::None,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(
            OffensivePlanRejection::WrongFaction
        ))
    );
    assert_eq!(state, before);

    state.advance_one_tick();
    let execution = &state.offensive_plan(id).unwrap().execution;
    let encoded = serde_json::to_string(execution).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::OffensiveExecution>(&encoded).unwrap(),
        *execution
    );
}

#[test]
fn v3_reserve_pause_resume_preserves_identity_cancel_releases_it_and_keeps_policy() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Percent20);
    state.advance_one_tick();
    let selected = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .selected
        .clone();
    let staging = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .staging
        .clone();
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .reserves
            .selected,
        selected
    );
    for unit in &selected {
        assert!(!state.offensive.controllers.contains_key(unit));
    }
    execution_command(&mut state, id, ExecutionAction::Resume);
    state.advance_one_tick();
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.reserves.staging,
        staging
    );
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .reserves
            .selected,
        selected
    );
    execution_command(&mut state, id, ExecutionAction::Cancel);
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert!(execution.reserves.selected.is_empty());
    assert_eq!(
        execution.reserve_policy,
        crate::OffensiveReservePolicy::Percent20
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn v3_reserve_manual_shift_queue_survives_selection_pause_and_cancel() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    state.advance_one_tick();
    let unit = *state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .selected
        .first()
        .unwrap();
    let row = state.unit(unit).unwrap().position().r();
    for (destination, append) in [
        (MicroHexCoord::new(-4, row), false),
        (MicroHexCoord::new(-3, row), true),
    ] {
        state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: unit,
            destination,
            append,
        });
    }
    let manual = state.destination_intent(unit).unwrap().clone();
    assert_eq!(manual.destinations().count(), 2);
    assert_eq!(manual.source(), DestinationIntentSource::Direct);
    state.process_offensive_executions();
    assert!(
        !state
            .offensive_plan(id)
            .unwrap()
            .execution
            .reserves
            .selected
            .contains(&unit)
    );
    assert_eq!(state.destination_intent(unit), Some(&manual));
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert_eq!(state.destination_intent(unit), Some(&manual));
    execution_command(&mut state, id, ExecutionAction::Cancel);
    assert_eq!(state.destination_intent(unit), Some(&manual));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn v3_reserve_membership_removal_is_not_silently_reabsorbed() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    state.advance_one_tick();
    let original = state.oob().definition().clone();
    // Keep the prototype Regiment's minimum two-Battalion OOB invariant valid.
    let unit = *state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .selected
        .iter()
        .find(|unit| {
            original
                .formations
                .iter()
                .find(|formation| formation.unit() == Some(**unit))
                .and_then(FormationRecord::administrative_parent)
                .is_some_and(|parent| {
                    original
                        .formations
                        .iter()
                        .filter(|formation| formation.administrative_parent() == Some(parent))
                        .count()
                        > 2
                })
        })
        .expect("the 25-participant fixture has a reserve in a larger Regiment");
    let mut definition = original.clone();
    definition
        .formations
        .retain(|formation| formation.unit() != Some(unit));
    state.install_order_of_battle(definition).unwrap();
    state.advance_one_tick();
    assert!(
        !state
            .offensive_plan(id)
            .unwrap()
            .execution
            .reserves
            .selected
            .contains(&unit)
    );
    assert!(!state.offensive.controllers.contains_key(&unit));
    state.install_order_of_battle(original).unwrap();
    state.advance_one_tick();
    assert!(
        !state
            .offensive_plan(id)
            .unwrap()
            .execution
            .reserves
            .selected
            .contains(&unit)
    );
    assert!(!state.offensive.controllers.contains_key(&unit));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn v3_reserve_completion_releases_ownership_without_hostile_staging_or_hq_work() {
    let (mut state, id) = sustained_v2_fixture(Posture::Balanced);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    state.advance_one_tick();
    let selected = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .reserves
        .selected
        .clone();
    let positions = selected
        .iter()
        .map(|unit| (*unit, state.unit(*unit).unwrap().position()))
        .collect::<BTreeMap<_, _>>();
    let hq_work = state.work_diagnostics().headquarters_solves;
    for _ in 0..20 {
        state.process_offensive_executions();
    }
    assert_eq!(state.work_diagnostics().headquarters_solves, hq_work);
    for (unit, position) in positions {
        assert_eq!(state.unit(unit).unwrap().position(), position);
    }
    for cell in state.offensive_plan(id).unwrap().objective_cells.clone() {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state.advance_one_tick();
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert_eq!(execution.phase, ExecutionPhase::Completed);
    assert!(execution.reserves.selected.is_empty());
    assert_eq!(execution.reserves.target, 0);
    for unit in selected {
        assert!(!state.offensive.controllers.contains_key(&unit));
    }
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn v3_reserve_target_reconciles_failures_created_during_the_coordination_pass() {
    let (mut state, id) = v2_fixture(1);
    state
        .units
        .get_mut(&UnitId::new(90))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(0),
            crate::Strength::new(100),
            crate::UnitDisposition::Routed,
        );
    v2_posture(&mut state, id, Posture::Cautious);
    reserve_policy_command(&mut state, id, crate::OffensiveReservePolicy::Auto);
    v2_activate(&mut state, id);
    advance_execution_ticks(&mut state, 4);
    let execution = &state.offensive_plan(id).unwrap().execution;
    let eligible = execution
        .participants
        .iter()
        .filter(|p| {
            !matches!(
                p.status,
                OffensiveParticipantStatus::Failed | OffensiveParticipantStatus::Removed
            ) && state
                .unit(p.unit_id)
                .is_some_and(Unit::is_organised_combat_unit)
        })
        .count();
    assert_eq!(
        execution.reserves.target,
        execution
            .reserve_policy
            .target_count(execution.posture, eligible)
    );
    assert!(!execution.failed_contacts.is_empty());
    let before = state.work_diagnostics();
    for _ in 0..20 {
        state.process_offensive_executions();
    }
    assert_eq!(
        state
            .work_diagnostics()
            .since(before)
            .offensive_reserve_selections,
        0
    );
}

#[test]
fn v3_released_commitments_return_to_ordinary_work_without_refilling_reserve_pool() {
    let (mut state, id, _, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .breakthroughs
            .is_committed(reserve)
    );
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::None);
    for _ in 0..4 {
        state.process_offensive_executions();
    }
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert_eq!(
        execution.breakthroughs.commitments[&reserve].state,
        crate::OffensiveExploitationState::Released
    );
    assert!(!execution.reserves.selected.contains(&reserve));
    assert_ne!(
        execution
            .participants
            .iter()
            .find(|p| p.unit_id == reserve)
            .unwrap()
            .decision
            .role,
        LocalRole::Reserve
    );
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    for _ in 0..4 {
        state.process_offensive_executions();
    }
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert!(!execution.reserves.selected.contains(&reserve));
    assert_eq!(
        execution.breakthroughs.commitments[&reserve].state,
        crate::OffensiveExploitationState::Released
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}
