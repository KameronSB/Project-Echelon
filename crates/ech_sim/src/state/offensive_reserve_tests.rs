// Included with the existing 25-participant Corps and V2 command fixtures.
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
