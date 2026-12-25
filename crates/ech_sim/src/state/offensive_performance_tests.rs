// Representative sustained workload uses actual deployment, command admission,
// local contacts, territory capture and authoritative fixed ticks.
fn sustained_v2_fixture(posture: Posture) -> (GameState, OffensivePlanId) {
    let mut state = corps_line_state();
    let mut definition = state.oob().definition().clone();
    let mut next = 0_u32;
    for (regiment, count) in [4, 5, 5, 5].into_iter().enumerate() {
        let formation = FormationId::new(61_000 + regiment as u32);
        definition.formations.push(FormationRecord::new(
            formation,
            FormationKind::Regiment,
            FactionId::SideA,
            "Sustained local regiment",
            Some(DIVISION),
            1 + regiment as u16,
            None,
            None,
            true,
        ));
        for slot in 0..count {
            let id = UnitId::new(62_000 + next);
            state
                .insert_unit(Unit::new(
                    id,
                    FactionId::SideA,
                    "Sustained Corps participant",
                    MicroHexCoord::new(-1, -3 + (next % 7) as i32),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            definition.formations.push(FormationRecord::new(
                FormationId::new(63_000 + next),
                FormationKind::BattalionFormation,
                FactionId::SideA,
                "Sustained Corps battalion",
                Some(formation),
                slot,
                Some(id),
                None,
                true,
            ));
            next += 1;
        }
    }
    state.install_order_of_battle(definition).unwrap();
    let source = create_corps_front_line(&mut state);
    advance_execution_ticks(&mut state, 100);
    let effective = state.effective_front_line(source);
    let sectors = sector_positions(&state, source, &effective);
    for (owner, positions) in sectors {
        let mut slots = (0..4)
            .flat_map(|depth| {
                positions
                    .iter()
                    .enumerate()
                    .map(move |(index, cell)| (depth, index, *cell))
            })
            .collect::<Vec<_>>();
        let units = state.effective_operational_manoeuvre_battalion_ids(owner);
        for (index, unit_id) in units.iter().copied().enumerate() {
            let ideal = (2 * index + 1) * positions.len() / (2 * units.len());
            slots.sort_by_key(|(depth, index, cell)| (*depth, index.abs_diff(ideal), *cell));
            let (_, _, destination) = slots.remove(0);
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination,
            });
        }
    }
    advance_execution_ticks(&mut state, 100);
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(4, r)).collect(),
    });
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) = result else {
        panic!("sustained objective should be accepted: {result:?}");
    };
    // Several separated stacks permit coordination, loss, territorial advance and
    // conservative holds. The second rank sustains contact after initial capture.
    let mut defender = 64_000;
    for (q, r, count) in [
        (1, -3, 1),
        (1, -1, 2),
        (1, 1, 1),
        (1, 3, 3),
        (2, -2, 4),
        (2, 0, 2),
        (2, 2, 3),
    ] {
        for _ in 0..count {
            state
                .insert_unit(Unit::new(
                    UnitId::new(defender),
                    FactionId::SideB,
                    "Sustained local defence",
                    MicroHexCoord::new(q, r),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            defender += 1;
        }
    }
    v2_posture(&mut state, id, posture);
    use_v2_reserve_baseline(&mut state, id);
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
fn v2_sustained_corps_workload_measurement() {
    for posture in [Posture::Cautious, Posture::Balanced] {
        let (mut state, id) = sustained_v2_fixture(posture);
        let initial_control_revision = state.control_revision();
        let started = std::time::Instant::now();
        for _ in 0..600 {
            state.advance_one_tick();
            assert_eq!(state.validate_combat_indexes(), Ok(()));
        }
        println!(
            "SUSTAINED {posture:?}: {:?}; {:?}; phase={:?}, combats={}, failed={}, revision={}",
            started.elapsed(),
            state.work_diagnostics(),
            state.offensive_plan(id).unwrap().execution.phase,
            state.combats.len(),
            state
                .offensive_plan(id)
                .unwrap()
                .execution
                .failed_contacts
                .len(),
            state.offensive_plan(id).unwrap().execution.planner_revision
        );
        assert!(state.control_revision() > initial_control_revision);
        assert!(
            state
                .combats
                .values()
                .filter(|combat| combat.attackers().len() > 1)
                .count()
                >= 2
        );
        assert_eq!(
            state
                .offensive_plan(id)
                .unwrap()
                .execution
                .failed_contacts
                .len(),
            if posture == Posture::Cautious { 0 } else { 5 }
        );
        let participants = &state.offensive_plan(id).unwrap().execution.participants;
        let reasons = [
            LocalReason::InsufficientEstimatedStrength,
            LocalReason::InsufficientOrganisation,
            LocalReason::FrontageHold,
            LocalReason::ExposedAdvance,
            LocalReason::FailedContact,
            LocalReason::ObjectiveSatisfied,
        ]
        .map(|reason| {
            (
                reason,
                participants
                    .iter()
                    .filter(|p| p.decision.reason == reason)
                    .count(),
            )
        });
        println!("HOLD REASONS {posture:?}: {reasons:?}");
        let diagnostics = state.work_diagnostics();
        // Safety and completed-task return movement change the old V2 exact
        // trajectory. Keep bounded work and the forced-replanning oracle below.
        assert!(diagnostics.offensive_intent_writes <= 150);
        assert!((2..=25).contains(&state.combats.len()));
        assert!(diagnostics.offensive_planner_revisions <= 200);
        assert!(diagnostics.offensive_path_requests <= 750);
        assert!(diagnostics.offensive_candidate_groups <= 650);
        assert!(diagnostics.offensive_enemy_estimates <= 4_000);
        assert!(diagnostics.front_line_deviation_comparisons <= 40_000);
        assert!(diagnostics.front_line_projections <= 25);
        let settled = state.work_diagnostics();
        advance_execution_ticks(&mut state, 200);
        let quiet = state.work_diagnostics().since(settled);
        assert_eq!(
            quiet.offensive_planner_revisions, 0,
            "{posture:?}: {quiet:?}"
        );
        assert_eq!(quiet.offensive_intent_writes, 0);
        assert_eq!(quiet.offensive_path_requests, 0);
    }
}

#[test]
fn v2_local_route_reuse_matches_full_reconsideration_over_600_ticks() {
    for posture in [Posture::Cautious, Posture::Balanced] {
        let (mut state, id) = sustained_v2_fixture(posture);
        let mut full = state.clone();
        for tick in 0..600 {
            // Test oracle intentionally discards retry inputs before each tick,
            // forcing every pending local route through the original search.
            full.offensive
                .records
                .get_mut(&id)
                .unwrap()
                .execution
                .last_inputs = None;
            state.advance_one_tick();
            full.advance_one_tick();
            assert_eq!(state.units, full.units);
            assert_eq!(state.orders, full.orders);
            assert_eq!(state.destination_intents, full.destination_intents);
            assert_eq!(state.combats, full.combats);
            assert_eq!(state.engagements, full.engagements);
            assert_eq!(state.control, full.control);
            let execution = &state.offensive_plan(id).unwrap().execution;
            let reference = &full.offensive_plan(id).unwrap().execution;
            assert_eq!(execution.participants.len(), reference.participants.len());
            for (left, right) in execution.participants.iter().zip(&reference.participants) {
                assert_eq!(left, right, "{posture:?} tick {tick}");
            }
            assert_eq!(execution.failed_contacts, reference.failed_contacts);
            assert_eq!(execution.phase, reference.phase);
            assert_eq!(state.validate_combat_indexes(), Ok(()));
            assert_eq!(full.validate_combat_indexes(), Ok(()));
        }
    }
}

#[test]
fn v2_combat_schedule_and_nonmaterial_attrition_settle_for_500_ticks() {
    let (mut state, id) = v2_fixture(1);
    v2_activate(&mut state, id);
    advance_execution_ticks(&mut state, 1);
    let target = MicroHexCoord::new(1, 0);
    let combat = state.active_combat_at(target).unwrap();
    let combatants = state
        .combat(combat)
        .unwrap()
        .participants()
        .map(crate::CombatParticipant::unit_id)
        .collect::<Vec<_>>();
    state.reset_work_diagnostics();
    let before = state.offensive_plan(id).unwrap().execution.clone();
    for tick in 0..500 {
        // Scheduling changes are real combat revisions but are not tactical
        // state changes. Attrition remains inside exact combat-value/readiness bands.
        state
            .combats
            .get_mut(&combat)
            .unwrap()
            .schedule_next(crate::SimTick::new(u64::MAX));
        for unit in &combatants {
            state
                .units
                .get_mut(unit)
                .unwrap()
                .set_combat_state_for_test(
                    crate::Organisation::new(100 - (tick.min(20) as u16)),
                    crate::Strength::new(100 - (tick.min(7) as u16)),
                    crate::UnitDisposition::Active,
                );
        }
        state.wake_offensives_at(&[target]);
        state.advance_one_tick();
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert_eq!(state.offensive_plan(id).unwrap().execution, before);
    let work = state.work_diagnostics();
    assert_eq!(work.offensive_planner_revisions, 0);
    assert_eq!(work.offensive_candidate_groups, 0);
    assert_eq!(work.offensive_path_requests, 0);
    assert_eq!(work.offensive_intent_writes, 0);
}

#[test]
fn v2_local_combat_power_changes_reuse_distant_frontage_routes() {
    let (mut state, id) = sustained_v2_fixture(Posture::Cautious);
    advance_execution_ticks(&mut state, 1);
    let combat = *state.active_combat_ids.first().unwrap();
    let target = state.combat(combat).unwrap().target();
    let defender = state
        .combat(combat)
        .unwrap()
        .active_defenders()
        .next()
        .unwrap()
        .unit_id();
    let intents = state.destination_intents.clone();
    state.reset_work_diagnostics();
    for strength in [89, 79, 69, 59] {
        state
            .units
            .get_mut(&defender)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(strength),
                crate::UnitDisposition::Active,
            );
        state.wake_offensives_at(&[target]);
        state.process_offensive_executions();
    }
    assert_eq!(state.destination_intents, intents);
    let work = state.work_diagnostics();
    assert_eq!(work.offensive_planner_revisions, 4);
    assert_eq!(
        work.offensive_path_requests, 12,
        "three local proposals per changed combat estimate; distant lanes are reused: {work:?}"
    );
    assert!(work.offensive_route_proposals_reused >= 36);
    assert_eq!(work.front_line_routes, 0);
    assert_eq!(work.offensive_intent_writes, 0);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .len(),
        25
    );
}

// Wall-clock attribution is supplementary; never assert machine-specific limits.
// Compare every profiled tick with the real integration point to keep this
// measurement helper honest if stage ordering changes later.
#[test]
fn v2_sustained_corps_stage_profile() {
    for posture in [Posture::Cautious, Posture::Balanced] {
        let (mut actual, _) = sustained_v2_fixture(posture);
        let mut profiled = actual.clone();
        let mut durations = [std::time::Duration::ZERO; 6];
        for _ in 0..600 {
            actual.advance_one_tick();
            profile_sustained_tick(&mut profiled, &mut durations);
            assert_eq!(actual, profiled);
        }
        println!(
            "STAGES {posture:?} [frontline_and_cohesion,offensive,HQ,movement_intents,combat,recovery] {durations:?}"
        );
    }
}

#[test]
fn v2_route_reuse_reconsiders_explicit_movement_rule_changes() {
    let (mut state, id) = sustained_v2_fixture(Posture::Cautious);
    advance_execution_ticks(&mut state, 1);
    let revision = state.offensive_plan(id).unwrap().execution.planner_revision;
    state.reset_work_diagnostics();
    state.set_contact_friction(crate::ContactFrictionRule::new(crate::TravelTicks::new(7)));
    state.process_offensive_executions();
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.planner_revision,
        revision + 1
    );
    assert!(state.work_diagnostics().offensive_path_requests > 0);
}

#[test]
fn v2_organisation_attrition_reconsiders_exact_cautious_eligibility_boundary() {
    let (mut state, id) = v2_fixture(4);
    v2_posture(&mut state, id, Posture::Cautious);
    v2_activate(&mut state, id);
    state.reset_work_diagnostics();
    for (organisation, revisions) in [(99, 0), (61, 0), (60, 0), (59, 1)] {
        state
            .units
            .get_mut(&BATTALION_A)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(organisation),
                crate::Strength::new(100),
                crate::UnitDisposition::Active,
            );
        state.wake_offensives_at(&[MicroHexCoord::new(0, 0)]);
        state.process_offensive_executions();
        assert_eq!(
            state.work_diagnostics().offensive_planner_revisions,
            revisions
        );
    }
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == BATTALION_A)
            .unwrap()
            .decision
            .reason,
        LocalReason::InsufficientOrganisation
    );
}

#[test]
fn v2_routing_unassigned_neighbour_wakes_cohesion_at_origin_outside_combat_shell() {
    let (mut state, id) = v2_fixture(0);
    v2_posture(&mut state, id, Posture::Cautious);
    execution_command(&mut state, id, ExecutionAction::Execute);
    for unit in [BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state.defeat_unit(unit);
    }
    state
        .enter_unit_coordinate(
            BATTALION_A,
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    let peer = UnitId::new(65_000);
    let origin = MicroHexCoord::new(0, 1);
    let target = MicroHexCoord::new(-1, 2);
    state
        .map
        .insert(MicroHexTile::new(
            target,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    state
        .control
        .insert(target, TerritorialControl::Controlled(FactionId::SideB));
    let mut neighbour = Unit::new(
        peer,
        FactionId::SideA,
        "Unassigned cohesion neighbour",
        origin,
        MovementProfile::ProvisionalGround,
    );
    neighbour.set_combat_state_for_test(
        crate::Organisation::new(1),
        crate::Strength::new(100),
        crate::UnitDisposition::Active,
    );
    state.insert_unit(neighbour).unwrap();
    state
        .insert_unit(Unit::new(
            UnitId::new(65_001),
            FactionId::SideB,
            "Outside-shell defender",
            target,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state
        .set_organisation_recovery_rules(crate::OrganisationRecoveryRules {
            active_stationary_per_pulse: 0,
            routed_stationary_per_pulse: 0,
            ..crate::OrganisationRecoveryRules::default()
        })
        .unwrap();
    advance_execution_ticks(&mut state, 3);
    let before = state.offensive_plan(id).unwrap().execution.clone();
    let participant = before
        .participants
        .iter()
        .find(|p| p.unit_id == BATTALION_A)
        .unwrap();
    assert_eq!(participant.decision.exposure, Exposure::Exposed);
    assert!(
        participant
            .lane
            .iter()
            .all(|cell| cell.distance_to(target) > 1)
    );
    assert!(!state.offensive.controllers.contains_key(&peer));
    assert!(!state.front_line_assignment_by_unit.contains_key(&peer));
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![peer],
        target,
    });
    let combat = state.engagement_for_unit(peer).unwrap();
    state.process_offensive_executions();
    // V1.2 also observes this nearby separated group's combat. The subsequent
    // routing notification must cause exactly one additional consumed revision.
    let before_routing_revision = state.offensive_plan(id).unwrap().execution.planner_revision;
    assert!(!state.offensive.pending.contains(&BATTALION_A));
    state.reset_work_diagnostics();
    state.apply_loss_budget(&[peer], 0, 1);
    assert!(!state.offensive.pending.contains(&BATTALION_A));
    state.resolve_combat_pulse(combat);
    assert!(!state.unit(peer).unwrap().is_organised_combat_unit());
    assert!(state.offensive.pending.contains(&BATTALION_A));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    state.process_offensive_executions();
    let execution = &state.offensive_plan(id).unwrap().execution;
    assert_eq!(execution.planner_revision, before_routing_revision + 1);
    let participant = execution
        .participants
        .iter()
        .find(|p| p.unit_id == BATTALION_A)
        .unwrap();
    assert_eq!(participant.decision.reason, LocalReason::ExposedAdvance);
    assert_eq!(participant.decision.exposure, Exposure::DangerouslyExposed);
    assert_eq!(state.work_diagnostics().offensive_path_requests, 0);
    assert_eq!(state.work_diagnostics().offensive_intent_writes, 0);
}

#[test]
fn v2_enemy_origin_estimate_wakes_on_outside_shell_engagement_transitions() {
    let (mut state, id) = v2_fixture(0);
    v2_posture(&mut state, id, Posture::Cautious);
    execution_command(&mut state, id, ExecutionAction::Execute);
    for unit in [BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state.defeat_unit(unit);
    }
    state
        .enter_unit_coordinate(
            BATTALION_A,
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    let origin = MicroHexCoord::new(0, 1);
    let target = MicroHexCoord::new(-1, 2);
    state
        .map
        .insert(MicroHexTile::new(
            target,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    state
        .control
        .insert(target, TerritorialControl::Controlled(FactionId::SideA));
    for id in [65_100, 65_101] {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                FactionId::SideB,
                "Observed enemy origin",
                origin,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state
        .insert_unit(Unit::new(
            UnitId::new(65_102),
            FactionId::SideA,
            "Outside-shell friendly defender",
            target,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    advance_execution_ticks(&mut state, 3);
    let before = state.offensive_plan(id).unwrap().execution.clone();
    let participant = before
        .participants
        .iter()
        .find(|p| p.unit_id == BATTALION_A)
        .unwrap();
    assert!(
        participant
            .lane
            .iter()
            .all(|cell| cell.distance_to(target) > 1)
    );
    assert_eq!(
        state
            .estimate_enemy_strength(FactionId::SideA, origin)
            .defence_power,
        20
    );
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(65_100), UnitId::new(65_101)],
        target,
    });
    let combat = state.engagement_for_unit(UnitId::new(65_100)).unwrap();
    let mut expected_revision = before.planner_revision;
    for (transition, power) in [(0, 0), (1, 10), (2, 20)] {
        match transition {
            1 => state.withdraw_offensive_attacker(combat, UnitId::new(65_100)),
            2 => state.finish_combat(combat, crate::CombatCompletionReason::AttackersCancelled),
            _ => {}
        }
        assert_eq!(
            state
                .estimate_enemy_strength(FactionId::SideA, origin)
                .defence_power,
            power
        );
        assert!(state.offensive.pending.contains(&BATTALION_A));
        state.process_offensive_executions();
        expected_revision += 1;
        assert_eq!(
            state.offensive_plan(id).unwrap().execution.planner_revision,
            expected_revision
        );
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

fn profile_sustained_tick(state: &mut GameState, totals: &mut [std::time::Duration; 6]) {
    let mut started = std::time::Instant::now();
    state.clock.advance();
    state.refresh_front_line_operational_revision();
    state.refresh_command_graph();
    state.process_army_intent();
    state.process_reserve_formations();
    state.process_operational_reintegration();
    let mut changed = state.reconcile_pending_front_lines();
    changed.extend(state.process_fallback_plans());
    changed.extend(state.process_defensive_operations());
    totals[0] += started.elapsed();
    started = std::time::Instant::now();
    state.process_reorganisation_timers();
    changed.extend(state.process_offensive_executions());
    totals[1] += started.elapsed();
    started = std::time::Instant::now();
    changed.extend(state.process_pending_headquarters_positioning());
    totals[2] += started.elapsed();
    started = std::time::Instant::now();
    changed.extend(state.process_movement());
    changed.extend(state.suspend_blocked_offensives());
    changed.extend(state.process_destination_intents());
    totals[3] += started.elapsed();
    started = std::time::Instant::now();
    let revision = state.combat_revision;
    changed.extend(state.process_combats());
    changed.extend(state.suspend_blocked_offensives());
    if state.combat_revision != revision {
        changed.extend(state.process_destination_intents());
    }
    totals[4] += started.elapsed();
    started = std::time::Instant::now();
    for id in changed.iter().copied() {
        state.refresh_recovery_candidate(id);
    }
    let mut progress_only = Vec::new();
    changed.extend(state.process_organisation_recovery(&mut progress_only));
    changed.extend(progress_only);
    changed.sort_unstable();
    changed.dedup();
    state.note_command_unit_changes(&changed);
    state.refresh_operational_summaries();
    totals[5] += started.elapsed();
}
