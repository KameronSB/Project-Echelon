use super::*;
use crate::{
    ArmyFormationResult, FrozenSimulation, RiverCrossings, build_northern_italy_free_play,
    free_play_supply_config,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

const THIRD: FormationId = FormationId::new(140);

fn active_army() -> (GameState, FrontLineOrderId, FrontLineOrderId) {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = RiverCrossings::test_environment(&map, &[]);
    let mut state = build_northern_italy_free_play(map, rivers).unwrap();
    let issuing_faction = FactionId::SideA;
    let country = state.unique_country_for_faction(issuing_faction).unwrap();
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = state
        .apply_country_command(
            country,
            &GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations: [110, 112, 115, 130].map(FormationId::new).to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("form Army")
    };
    assert_eq!(
        state
            .effective_operational_manoeuvre_battalion_ids(army)
            .len(),
        25
    );
    let edges = (-3..=0)
        .flat_map(|r| {
            let friendly = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(
                    friendly,
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(friendly, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = state
        .apply_country_command(
            country,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction,
                commanding_formation: army,
                edges,
            },
        )
        .unwrap();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    let result = state
        .apply_country_command(
            country,
            &GameCommand::CreateOffensivePlan {
                issuing_faction,
                source,
                objective_cells: (-3..=0).map(|r| MicroHexCoord::new(2, r)).collect(),
            },
        )
        .unwrap();
    let CommandResult::OffensivePlan(Result::Created(plan_id)) = result else {
        panic!("{result:?}")
    };
    state
        .apply_country_command(
            country,
            &GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action: Action::Execute,
            },
        )
        .unwrap();
    assert_eq!(
        state.offensive_plan(plan_id).unwrap().execution.phase,
        Phase::Active
    );
    let corps = corps
        .into_iter()
        .min_by_key(|id| {
            state
                .effective_operational_manoeuvre_battalion_ids(*id)
                .len()
        })
        .unwrap();
    let child = state.front_line_order_for_formation(corps).unwrap().id();
    let transfer = state
        .preview_command_transfer(country, &[THIRD], Some(corps))
        .unwrap();
    state.apply_country_command(country, &transfer).unwrap();
    assert_eq!(
        state
            .effective_operational_manoeuvre_battalion_ids(army)
            .len(),
        34
    );
    (state, source, child)
}

#[test]
fn handoff_amendment_adds_only_explicit_division_and_preserves_execution_through_save() {
    let (mut state, army, child) = active_army();
    state.advance_ticks(2);
    let delegation = state.army_delegation(army).unwrap().clone();
    let ids = state.effective_operational_manoeuvre_battalion_ids(THIRD);
    assert_eq!(ids.len(), 9);
    let plan = state.offensive_plan_for_source(child).unwrap().id;
    let target = MicroHexCoord::new(1, 0);
    state
        .offensive
        .records
        .get_mut(&plan)
        .unwrap()
        .execution
        .failed_contacts
        .insert(target);
    let old = state.offensive_plan(plan).unwrap().clone();
    let old_defence = state.defensive_operation(child).unwrap().clone();
    let manual = ids[0];
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: manual,
            destination: MicroHexCoord::new(-5, 0),
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let queued = state.order(manual).unwrap().clone();
    state
        .amend_operation_participation(child, THIRD, true)
        .unwrap();
    assert_eq!(state.army_delegation(army), Some(&delegation));
    assert!(
        state
            .offensive_plan_for_source(army)
            .unwrap()
            .execution
            .participants
            .is_empty()
    );
    let now = state.offensive_plan(plan).unwrap();
    assert_eq!(now.objective_cells, old.objective_cells);
    assert_eq!(now.execution.phase, Phase::Active);
    assert_eq!(now.execution.failed_contacts, old.execution.failed_contacts);
    assert_eq!(now.execution.breakthroughs, old.execution.breakthroughs);
    assert_eq!(now.execution.reorganisation, old.execution.reorganisation);
    assert!(
        now.execution
            .participants
            .starts_with(&old.execution.participants)
    );
    assert_eq!(
        now.execution.participants.len(),
        old.execution.participants.len() + 9
    );
    assert_eq!(state.order(manual), Some(&queued));
    assert!(
        now.execution
            .participants
            .iter()
            .any(|p| p.unit_id == manual && p.status == ParticipantStatus::ManualOverride)
    );
    let defence = state.defensive_operation(child).unwrap();
    assert!(defence.participants.is_superset(&old_defence.participants));
    assert_eq!(
        defence.participants.len(),
        old_defence.participants.len() + 9
    );
    for id in ids {
        assert_eq!(state.offensive.controllers.get(&id), Some(&plan));
        assert_eq!(state.front_line_assignment_by_unit.get(&id), Some(&child));
        assert!(defence.participants.contains(&id));
    }
    let mut loaded = FrozenSimulation::capture(&state)
        .unwrap()
        .restore_with_supply_environment(
            state.map().clone(),
            state.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(loaded == state);
    for _ in 0..4 {
        loaded.advance_one_tick();
        state.advance_one_tick();
        assert!(loaded == state);
        assert!(
            state
                .offensive_plan(plan)
                .unwrap()
                .execution
                .failed_contacts
                .contains(&target)
        );
        assert!(state.validate_combat_indexes().is_ok());
    }
}

#[test]
fn handoff_amendment_upgrades_frontage_only_then_withdraws_and_rejoins_without_duplicates() {
    let (mut state, army, child) = active_army();
    let ids = state.effective_operational_manoeuvre_battalion_ids(THIRD);
    let plan = state.offensive_plan_for_source(child).unwrap().id;
    let sibling = state
        .offensive_plans()
        .find(|p| p.source != child && p.source != army)
        .unwrap()
        .clone();
    let original = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .clone();
    state.set_front_line_participation(FactionId::SideA, child, THIRD, true);
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.participants,
        original
    );
    state
        .amend_operation_participation(child, THIRD, true)
        .unwrap();
    assert!(
        state
            .amend_operation_participation(child, THIRD, true)
            .is_err()
    );
    let failed = ids[0];
    let target = MicroHexCoord::new(1, -1);
    let p = state
        .offensive
        .records
        .get_mut(&plan)
        .unwrap()
        .execution
        .participants
        .iter_mut()
        .find(|p| p.unit_id == failed)
        .unwrap();
    p.status = ParticipantStatus::Failed;
    p.decision.target = Some(target);
    state
        .amend_operation_participation(child, THIRD, false)
        .unwrap();
    for id in &ids {
        assert!(!state.offensive.controllers.contains_key(id));
        assert!(
            !state
                .defensive_operation(child)
                .unwrap()
                .participants
                .contains(id)
        );
        assert!(!state.front_line_assignment_by_unit.contains_key(id));
    }
    assert!(state.army_delegation(army).is_some());
    assert_eq!(state.offensive_plan(sibling.id), Some(&sibling));
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .failed_contacts
            .contains(&target)
    );
    state
        .amend_operation_participation(child, THIRD, true)
        .unwrap();
    let after = &state.offensive_plan(plan).unwrap().execution;
    assert!(after.participants.starts_with(&original));
    assert_eq!(after.participants.len(), original.len() + 9);
    assert!(
        after
            .participants
            .iter()
            .any(|p| p.unit_id == failed && p.status == ParticipantStatus::Failed)
    );
    assert!(after.failed_contacts.contains(&target));
}

#[test]
fn withdrawn_healthy_division_does_not_supply_ready_power() {
    use crate::{CulminationReason, OffensiveLifecycle, OffensivePosture};

    let (mut state, _, child) = active_army();
    let plan_id = state.offensive_plan_for_source(child).unwrap().id;
    let original = &state
        .offensive_plan(plan_id)
        .unwrap()
        .execution
        .participants;
    let remaining = original.iter().map(|p| p.unit_id).collect::<Vec<_>>();
    let admitted_power = remaining
        .iter()
        .map(|&unit| u64::from(state.aggregate_unit_combat_value(&[unit], true)))
        .sum();
    state
        .amend_operation_participation(child, THIRD, true)
        .unwrap();
    let withdrawn = state.effective_operational_manoeuvre_battalion_ids(THIRD);
    let target = MicroHexCoord::new(1, -1);
    let execution = &mut state.offensive.records.get_mut(&plan_id).unwrap().execution;
    execution.posture = OffensivePosture::Aggressive;
    execution.reorganisation.admitted_power = admitted_power;
    let failed = execution
        .participants
        .iter_mut()
        .find(|p| p.unit_id == withdrawn[0])
        .unwrap();
    failed.status = ParticipantStatus::Failed;
    failed.decision.target = Some(target);
    state
        .amend_operation_participation(child, THIRD, false)
        .unwrap();
    for &unit in &remaining {
        state
            .units
            .get_mut(&unit)
            .unwrap()
            .apply_combat_losses(u16::MAX, 0);
    }
    assert!(
        withdrawn
            .iter()
            .all(|id| state.offensive_ready(*id, OffensivePosture::Aggressive))
    );
    state.wake_offensive_source(child);
    state.process_offensive_executions();

    let execution = &state.offensive_plan(plan_id).unwrap().execution;
    assert_eq!(
        execution.reorganisation.lifecycle,
        OffensiveLifecycle::Culminated
    );
    assert_eq!(
        execution.reorganisation.reason,
        Some(CulminationReason::InsufficientReadyPower)
    );
    assert_eq!(execution.reorganisation.admitted_power, admitted_power);
    let deadline = execution.reorganisation.reconsider_at.unwrap();
    assert!(execution.failed_contacts.contains(&target));
    assert!(
        execution
            .participants
            .iter()
            .filter(|p| withdrawn.contains(&p.unit_id))
            .all(|p| p.status == ParticipantStatus::Removed)
    );

    for unit in remaining {
        state
            .units
            .get_mut(&unit)
            .unwrap()
            .recover_organisation(u16::MAX, 0);
    }
    state.clock.advance();
    state.process_reorganisation_timers();
    state.process_offensive_executions();
    assert_eq!(
        state
            .offensive_plan(plan_id)
            .unwrap()
            .execution
            .reorganisation
            .lifecycle,
        OffensiveLifecycle::Reorganising
    );

    state
        .clock
        .advance_by(deadline - state.clock.elapsed().value());
    state.process_reorganisation_timers();
    state.process_offensive_executions();
    let execution = &state.offensive_plan(plan_id).unwrap().execution;
    assert_eq!(
        execution.reorganisation.lifecycle,
        OffensiveLifecycle::Ready
    );
    assert!(execution.failed_contacts.contains(&target));
    assert!(
        withdrawn
            .iter()
            .all(|id| !state.offensive.controllers.contains_key(id))
    );
    state.validate_combat_indexes().unwrap();
}

#[test]
fn handoff_amendment_rejects_loss_of_the_only_physical_holder() {
    let (mut state, _, child) = active_army();
    state
        .amend_operation_participation(child, THIRD, true)
        .unwrap();
    let id = state.effective_operational_manoeuvre_battalion_ids(THIRD)[0];
    let target = state
        .committed_frontage_topology(child)
        .unwrap()
        .primary_component()
        .unwrap()
        .edges[0]
        .friendly();
    let position = state.unit(id).unwrap().position();
    for cell in position.line_to(target).skip(1) {
        let from = state.unit(id).unwrap().position();
        state
            .enter_unit_coordinate(id, from, cell, UnitEntryCause::FrontlineDeployment)
            .unwrap();
    }
    let before = state.clone();
    assert!(state.withdrawal_needs_coverage(child, THIRD));
    let owner = state.unique_country_for_faction(FactionId::SideA).unwrap();
    let preview = state
        .preview_handoff(owner, &[THIRD], crate::HandoffAction::Withdraw(child))
        .unwrap();
    assert_eq!(preview.waiting, Some(crate::HandoffWait::Coverage));
    let mut deferred = state.clone();
    let plan = deferred.offensive_plan_for_source(child).unwrap().clone();
    let CommandResult::Handoff(crate::HandoffResult::Pending(ticket, crate::HandoffWait::Coverage)) =
        deferred
            .apply_country_command(owner, &preview.command())
            .unwrap()
    else {
        panic!("coverage should defer");
    };
    assert_eq!(deferred.offensive_plan_for_source(child), Some(&plan));
    assert_eq!(
        deferred.front_line_assignment_by_unit.get(&id),
        Some(&child)
    );
    assert_eq!(deferred.handoff_for(THIRD).unwrap().id, ticket);
    let unsafe_toggle = GameCommand::SetFrontLineParticipation {
        issuing_faction: FactionId::SideA,
        order_id: child,
        formation: THIRD,
        participating: false,
    };
    assert_eq!(
        deferred
            .apply_country_command(owner, &unsafe_toggle)
            .unwrap(),
        CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
            FrontLineRejection::ConflictingResponsibility
        ))
    );
    assert_eq!(
        state.amend_operation_participation(child, THIRD, false),
        Err("Provide replacement coverage before withdrawing this formation.")
    );
    assert!(state == before);
}

#[test]
fn handoff_amendment_paused_roster_waits_for_resume_and_preserves_manual_queue() {
    let (mut state, _, child) = active_army();
    let plan = state.offensive_plan_for_source(child).unwrap().id;
    state.set_offensive_execution(FactionId::SideA, plan, Action::Pause);
    let ids = state.effective_operational_manoeuvre_battalion_ids(THIRD);
    let manual = ids[0];
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: manual,
        destination: MicroHexCoord::new(-5, 0),
    });
    let queued = state.order(manual).unwrap().clone();
    state
        .amend_operation_participation(child, THIRD, true)
        .unwrap();
    assert!(
        ids.iter()
            .all(|id| !state.offensive.controllers.contains_key(id))
    );
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.phase,
        Phase::Paused
    );
    state.set_offensive_execution(FactionId::SideA, plan, Action::Resume);
    assert!(
        ids.iter()
            .all(|id| state.offensive.controllers.get(id) == Some(&plan))
    );
    assert_eq!(state.order(manual), Some(&queued));
    state
        .amend_operation_participation(child, THIRD, false)
        .unwrap();
    assert_eq!(state.order(manual), Some(&queued));
}

#[test]
fn handoff_amendment_releases_a_paused_reserve_without_rebasing_depth() {
    use crate::{
        OffensiveBreachId, OffensiveExploitationCommitment, OffensiveExploitationHaltReason,
        OffensiveExploitationState,
    };
    let (mut state, _, child) = active_army();
    let plan = state.offensive_plan_for_source(child).unwrap().id;
    let unit = state.effective_operational_manoeuvre_battalion_ids(THIRD)[0];
    state
        .amend_operation_participation(child, THIRD, true)
        .unwrap();
    let execution = &mut state.offensive.records.get_mut(&plan).unwrap().execution;
    execution.reserves.selected.insert(unit);
    execution.breakthroughs.commitments.insert(
        unit,
        OffensiveExploitationCommitment {
            breach_id: OffensiveBreachId(3),
            state: OffensiveExploitationState::Exploiting,
            halt_reason: None,
            depth: 2,
            maximum_depth: 2,
            envelope: BTreeSet::from([MicroHexCoord::new(1, -1), MicroHexCoord::new(2, -1)]),
            reached_breach: true,
            acknowledged_failure_revision: Some(4),
            last_inputs: None,
        },
    );
    state.set_offensive_execution(FactionId::SideA, plan, Action::Pause);
    let mut expected = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .breakthroughs
        .commitments[&unit]
        .clone();
    expected.state = OffensiveExploitationState::Released;
    expected.halt_reason = Some(OffensiveExploitationHaltReason::MembershipRemoved);
    state
        .amend_operation_participation(child, THIRD, false)
        .unwrap();
    state.set_offensive_execution(FactionId::SideA, plan, Action::Resume);
    let after = &state.offensive_plan(plan).unwrap().execution;
    assert_eq!(after.breakthroughs.commitments.get(&unit), Some(&expected));
    assert!(!after.reserves.selected.contains(&unit));
    assert!(!state.offensive.controllers.contains_key(&unit));
}
