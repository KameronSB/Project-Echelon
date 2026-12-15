// Included in the elastic-frontline fixture module. Exercise the actual command,
// deployment, fixed-tick, movement and combat boundaries, without Bevy.
use crate::{
    OffensiveDecisionReason as LocalReason, OffensiveExposure as Exposure,
    OffensiveLocalRole as LocalRole, OffensivePosture as Posture,
};

fn v2_fixture(defenders: usize) -> (GameState, OffensivePlanId) {
    let mut state = line_state(-2);
    for q in -5..=8 {
        for r in [-1, 1] {
            let cell = MicroHexCoord::new(q, r);
            state
                .map
                .insert(MicroHexTile::new(
                    cell,
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            state.control.insert(
                cell,
                TerritorialControl::Controlled(if q <= 0 {
                    FactionId::SideA
                } else {
                    FactionId::SideB
                }),
            );
        }
    }
    let mut definition = state.oob().definition().clone();
    for id in [4, 5] {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                FactionId::SideA,
                "Local participant",
                MicroHexCoord::new(-3, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        definition.formations.push(FormationRecord::new(
            FormationId::new(10 + id),
            FormationKind::BattalionFormation,
            FactionId::SideA,
            "Local participant",
            Some(OWNER),
            (id - 2) as u16,
            Some(UnitId::new(id)),
            None,
            true,
        ));
    }
    state.install_order_of_battle(definition).unwrap();
    let source = create_front_line(&mut state);
    advance_execution_ticks(&mut state, 60);
    for unit_id in [BATTALION_A, BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id,
            destination: MicroHexCoord::new(0, 0),
        });
    }
    advance_execution_ticks(&mut state, 60);
    let id = create_objective(&mut state, source);
    use_v2_reserve_baseline(&mut state, id);
    for n in 0..defenders {
        state
            .insert_unit(Unit::new(
                UnitId::new(90 + n as u32),
                FactionId::SideB,
                "Observed defence",
                MicroHexCoord::new(1, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    (state, id)
}

fn v2_posture(state: &mut GameState, id: OffensivePlanId, posture: Posture) {
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensivePosture {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            posture
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::PostureChanged(id))
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

fn v2_activate(state: &mut GameState, id: OffensivePlanId) {
    execution_command(state, id, ExecutionAction::Execute);
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .len(),
        4
    );
    // A legal friendly local move changes approach geometry; allocation stays fixed.
    state
        .enter_unit_coordinate(
            BATTALION_B,
            state.unit(BATTALION_B).unwrap().position(),
            MicroHexCoord::new(0, 1),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    advance_execution_ticks(state, 1);
}

#[test]
fn v2_posture_commands_and_planner_state_round_trip_and_validate_ownership() {
    let (mut state, id) = v2_fixture(1);
    for posture in [Posture::Cautious, Posture::Balanced, Posture::Aggressive] {
        let command = GameCommand::SetOffensivePosture {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            posture,
        };
        let encoded = serde_json::to_string(&command).unwrap();
        assert_eq!(
            serde_json::from_str::<GameCommand>(&encoded).unwrap(),
            command
        );
        v2_posture(&mut state, id, posture);
        let before = state.clone();
        v2_posture(&mut state, id, posture);
        assert_eq!(state, before);
    }
    v2_activate(&mut state, id);
    let plan = state.offensive_plan(id).unwrap();
    let encoded = serde_json::to_string(plan).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::OffensivePlan>(&encoded).unwrap(),
        *plan
    );
    let before = state.clone();
    for (faction, plan_id) in [
        (FactionId::SideB, id),
        (FactionId::SideA, OffensivePlanId::new(u64::MAX)),
    ] {
        assert!(matches!(
            state.apply_command(&GameCommand::SetOffensivePosture {
                issuing_faction: faction,
                plan_id,
                posture: Posture::Cautious
            }),
            CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(_))
        ));
        assert_eq!(state, before);
    }
    execution_command(&mut state, id, ExecutionAction::Cancel);
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.posture,
        Posture::Aggressive
    );
    assert_eq!(
        state.apply_command(&GameCommand::EditOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            objective_cells: vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(5, 0)],
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::Edited(id))
    );
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.posture,
        Posture::Aggressive
    );
}

#[test]
fn v2_postures_choose_distinct_commitments_in_identical_geometry() {
    let (baseline, id) = v2_fixture(1);
    for (posture, expected) in [
        (Posture::Cautious, 2),
        (Posture::Balanced, 3),
        (Posture::Aggressive, 4),
    ] {
        let mut state = baseline.clone();
        v2_posture(&mut state, id, posture);
        v2_activate(&mut state, id);
        let combat = state
            .combat(state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap())
            .unwrap();
        assert_eq!(combat.active_attackers().count(), expected);
        assert_eq!(combat.active_attack_axis_count(), 2);
        let participants = &state.offensive_plan(id).unwrap().execution.participants;
        assert_eq!(
            participants
                .iter()
                .filter(|p| p.decision.role == LocalRole::Attack)
                .count(),
            1
        );
        assert_eq!(
            participants
                .iter()
                .filter(|p| p.decision.role == LocalRole::Support)
                .count(),
            expected - 1
        );
        assert_eq!(
            participants
                .iter()
                .filter(|p| p.decision.role == LocalRole::Hold)
                .count(),
            4 - expected
        );
    }
}

#[test]
fn v2_odds_thresholds_stronger_defence_and_concentration_change_selection() {
    // Full Battalion attack/defence are 12/10. Two axes add 10% through
    // CombatRules: two attackers estimate 26, three 39, four 52.
    for defenders in [1, 2, 4] {
        let (baseline, id) = v2_fixture(defenders);
        for posture in [Posture::Cautious, Posture::Balanced, Posture::Aggressive] {
            let mut state = baseline.clone();
            v2_posture(&mut state, id, posture);
            v2_activate(&mut state, id);
            let expected = match posture {
                Posture::Cautious => defenders == 1,
                Posture::Balanced => defenders <= 2,
                Posture::Aggressive => true,
            };
            assert_eq!(
                state.active_combat_at(MicroHexCoord::new(1, 0)).is_some(),
                expected,
                "{posture:?} / {defenders}"
            );
            if !expected {
                assert!(
                    state
                        .offensive_plan(id)
                        .unwrap()
                        .execution
                        .participants
                        .iter()
                        .any(|p| p.decision.reason == LocalReason::InsufficientEstimatedStrength)
                );
            }
        }
    }
}

#[test]
fn v2_estimates_share_combat_scaling_and_stable_admission_with_no_reserve_power() {
    let (mut state, id) = v2_fixture(2);
    execution_command(&mut state, id, ExecutionAction::Execute);
    state
        .enter_unit_coordinate(
            BATTALION_B,
            state.unit(BATTALION_B).unwrap().position(),
            MicroHexCoord::new(0, 1),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    let target = MicroHexCoord::new(1, 0);
    assert_eq!(
        state.estimate_enemy_strength(FactionId::SideA, target),
        crate::EnemyStrengthEstimate {
            defence_power: 20,
            known_defenders: 2
        }
    );
    let ids = [BATTALION_A, BATTALION_B, UnitId::new(4)];
    let estimate = state.estimate_friendly_attack(&ids, target);
    assert_eq!(
        (
            estimate.attack_power,
            estimate.active_axes,
            estimate.active_attackers
        ),
        (39, 2, 3)
    );
    assert_eq!(
        estimate,
        state
            .clone()
            .estimate_friendly_attack(&[ids[2], ids[0], ids[1], ids[0]], target)
    );
    state.combat_rules.maximum_active_attackers_per_axis = crate::ParticipationCapacity::new(1);
    assert_eq!(
        state.estimate_friendly_attack(&ids, target).attack_power,
        26
    );
    state
        .units
        .get_mut(&UnitId::new(90))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(50),
            crate::UnitDisposition::Active,
        );
    assert_eq!(
        state
            .estimate_enemy_strength(FactionId::SideA, target)
            .defence_power,
        15
    );
}

#[test]
fn v2_supporters_hold_their_origins_after_victory_and_allocation_never_crosses() {
    let (mut state, id) = v2_fixture(1);
    state
        .insert_unit(Unit::new(
            UnitId::new(120),
            FactionId::SideA,
            "Distant unrelated",
            MicroHexCoord::new(6, 1),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    v2_activate(&mut state, id);
    let allocation = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .clone();
    let supporters = allocation
        .iter()
        .filter(|p| p.decision.role == LocalRole::Support)
        .map(|p| (p.unit_id, state.unit(p.unit_id).unwrap().position()))
        .collect::<Vec<_>>();
    let holding = allocation
        .iter()
        .find(|p| p.decision.role == LocalRole::Hold)
        .unwrap()
        .unit_id;
    assert!(!state.has_active_destination_intent(holding));
    assert!(state.engagement_for_unit(UnitId::new(120)).is_none());
    let combat_id = state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap();
    for p in state.combat(combat_id).unwrap().attackers() {
        if supporters.iter().any(|(id, _)| *id == p.unit_id()) {
            assert_eq!(p.advance_intent(), crate::AdvanceIntent::SupportOnly);
        }
    }
    state
        .units
        .get_mut(&UnitId::new(90))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(1),
            crate::Strength::new(1),
            crate::UnitDisposition::Active,
        );
    state.resolve_combat_pulse(combat_id);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    advance_execution_ticks(&mut state, 1);
    for (unit, origin) in supporters {
        assert_eq!(state.unit(unit).unwrap().position(), origin);
        assert!(!state.has_active_destination_intent(unit));
    }
    let revision = state.offensive_plan(id).unwrap().execution.planner_revision;
    advance_execution_ticks(&mut state, 1);
    assert!(state.offensive_plan(id).unwrap().execution.planner_revision > revision);
    for (before, after) in allocation
        .iter()
        .zip(&state.offensive_plan(id).unwrap().execution.participants)
    {
        assert_eq!(
            (&before.lane, &before.objectives, before.source_anchor),
            (&after.lane, &after.objectives, after.source_anchor)
        );
    }
    assert!(state.destination_intent(UnitId::new(120)).is_none());
}

#[test]
fn v2_three_attacker_routing_removal_pause_cancel_and_defeat_keep_indexes() {
    let (mut baseline, id) = v2_fixture(1);
    v2_activate(&mut baseline, id);
    let combat_id = baseline.active_combat_at(MicroHexCoord::new(1, 0)).unwrap();
    let supporter = baseline
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|p| p.decision.role == LocalRole::Support)
        .unwrap()
        .unit_id;
    for transition in 0..7 {
        let mut state = baseline.clone();
        match transition {
            0 => {
                state
                    .units
                    .get_mut(&BATTALION_A)
                    .unwrap()
                    .set_combat_state_for_test(
                        crate::Organisation::new(1),
                        crate::Strength::new(1000),
                        crate::UnitDisposition::Active,
                    );
                state.resolve_combat_pulse(combat_id);
                assert_eq!(state.engagement_for_unit(BATTALION_A), None);
                assert_eq!(
                    state.combat(combat_id).unwrap().active_attackers().count(),
                    2
                );
            }
            1 => {
                let mut definition = state.oob().definition().clone();
                definition
                    .formations
                    .retain(|f| f.unit() != Some(supporter));
                state.install_order_of_battle(definition).unwrap();
                advance_execution_ticks(&mut state, 1);
                assert_eq!(state.engagement_for_unit(supporter), None);
                for original in baseline
                    .combat(combat_id)
                    .unwrap()
                    .active_attackers()
                    .filter(|p| p.unit_id() != supporter)
                {
                    assert_eq!(
                        state.engagement_for_unit(original.unit_id()),
                        Some(combat_id)
                    );
                }
                assert!(
                    state
                        .combat(combat_id)
                        .unwrap()
                        .attackers()
                        .any(|p| p.unit_id() == supporter
                            && p.state() == crate::ParticipantState::Withdrawn)
                );
            }
            2 => execution_command(&mut state, id, ExecutionAction::Pause),
            3 => execution_command(&mut state, id, ExecutionAction::Cancel),
            4 => {
                let before = state.clone();
                state.apply_command(&GameCommand::ReplaceMovementPlan {
                    unit_id: supporter,
                    destination: MicroHexCoord::new(-1, 0),
                });
                assert_eq!(state, before); // Existing engaged replacement rejection.
            }
            5 => {
                state.apply_command(&GameCommand::ClearMovementPlan { unit_id: supporter });
                assert_eq!(state.engagement_for_unit(supporter), None);
                assert_eq!(
                    state.combat(combat_id).unwrap().active_attackers().count(),
                    2
                );
            }
            _ => {
                state.combat_rules.organisation_scale = 100;
                let attackers = state
                    .combat(combat_id)
                    .unwrap()
                    .active_attackers()
                    .map(crate::CombatParticipant::unit_id)
                    .collect::<Vec<_>>();
                for unit in attackers {
                    state
                        .units
                        .get_mut(&unit)
                        .unwrap()
                        .set_combat_state_for_test(
                            crate::Organisation::new(1),
                            crate::Strength::new(1000),
                            crate::UnitDisposition::Active,
                        );
                }
                state.resolve_combat_pulse(combat_id);
                assert_eq!(
                    state.combat(combat_id).unwrap().completion_reason(),
                    Some(crate::CombatCompletionReason::AttackersLostCombatCapability)
                );
            }
        }
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        advance_execution_ticks(&mut state, 50);
    }
}

#[test]
fn v2_manual_queues_survive_posture_changes_and_reenter_only_when_exhausted() {
    let (mut state, id) = v2_fixture(0);
    execution_command(&mut state, id, ExecutionAction::Execute);
    for (target, append) in [
        (MicroHexCoord::new(-2, 0), false),
        (MicroHexCoord::new(-3, 0), true),
    ] {
        state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: BATTALION_A,
            destination: target,
            append,
        });
    }
    let manual = state.destination_intent(BATTALION_A).unwrap().clone();
    for posture in [Posture::Cautious, Posture::Aggressive, Posture::Balanced] {
        v2_posture(&mut state, id, posture);
        assert_eq!(state.destination_intent(BATTALION_A), Some(&manual));
        advance_execution_ticks(&mut state, 1);
        let p = state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == BATTALION_A)
            .unwrap();
        assert_eq!(p.decision.role, LocalRole::Hold);
        assert_eq!(p.decision.reason, LocalReason::ManualOverride);
        assert_eq!(
            state
                .destination_intent(BATTALION_A)
                .unwrap()
                .destinations()
                .collect::<Vec<_>>(),
            manual.destinations().collect::<Vec<_>>()
        );
    }
}

#[test]
fn v2_failed_contact_never_retries_when_posture_or_readiness_changes() {
    let (mut state, id) = v2_fixture(1);
    v2_activate(&mut state, id);
    let combat_id = state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap();
    state.apply_command(&GameCommand::CancelCombat { combat_id });
    advance_execution_ticks(&mut state, 1);
    // The fourth participant also holds the failed contact; remove it to test reactivation of survivors.
    let holding = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|p| p.status != OffensiveParticipantStatus::Failed)
        .unwrap()
        .unit_id;
    state.defeat_unit(holding);
    for posture in [Posture::Aggressive, Posture::Cautious, Posture::Balanced] {
        v2_posture(&mut state, id, posture);
        advance_execution_ticks(&mut state, 30);
        assert_eq!(state.combats.len(), 1);
        assert!(
            state
                .offensive_plan(id)
                .unwrap()
                .execution
                .participants
                .iter()
                .all(|p| matches!(
                    p.status,
                    OffensiveParticipantStatus::Failed | OffensiveParticipantStatus::Removed
                ))
        );
    }
    execution_command(&mut state, id, ExecutionAction::Pause);
    execution_command(&mut state, id, ExecutionAction::Resume);
    advance_execution_ticks(&mut state, 1);
    assert!(state.active_combat_at(MicroHexCoord::new(1, 0)).is_some());
}

#[test]
fn v2_cohesion_is_local_posture_sensitive_and_reacts_to_shoulders() {
    let (mut state, id) = v2_fixture(0);
    execution_command(&mut state, id, ExecutionAction::Execute);
    let p = state.offensive_plan(id).unwrap().execution.participants[0].clone();
    assert_eq!(
        state.offensive_exposure(FactionId::SideA, &p, MicroHexCoord::new(1, 0)),
        Exposure::Supported
    );
    state
        .enter_unit_coordinate(
            p.unit_id,
            state.unit(p.unit_id).unwrap().position(),
            MicroHexCoord::new(1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    assert_eq!(
        state.offensive_exposure(FactionId::SideA, &p, MicroHexCoord::new(2, 0)),
        Exposure::Exposed
    );
    state
        .enter_unit_coordinate(
            p.unit_id,
            state.unit(p.unit_id).unwrap().position(),
            MicroHexCoord::new(2, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    let target = MicroHexCoord::new(3, 0);
    assert_eq!(
        state.offensive_exposure(FactionId::SideA, &p, target),
        Exposure::DangerouslyExposed
    );
    for (cell, expected) in [
        (MicroHexCoord::new(2, 1), Exposure::Exposed),
        (MicroHexCoord::new(3, -1), Exposure::Supported),
    ] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        assert_eq!(
            state.offensive_exposure(FactionId::SideA, &p, target),
            expected
        );
    }
    assert!(
        Posture::Cautious.rules().maximum_exposure < Posture::Balanced.rules().maximum_exposure
    );
    assert!(
        Posture::Balanced.rules().maximum_exposure < Posture::Aggressive.rules().maximum_exposure
    );
}

#[test]
fn v2_posture_cannot_legalise_impassable_lane_and_settled_planner_does_not_churn() {
    let (mut baseline, id) = v2_fixture(1);
    let tile = *baseline.map.get(MicroHexCoord::new(1, 0)).unwrap();
    let mut replacement = MicroHexMap::new();
    for old in baseline.map.iter() {
        replacement
            .insert(if old.coordinate() == tile.coordinate() {
                MicroHexTile::new(
                    tile.coordinate(),
                    TerrainClass::Mountains,
                    Elevation::new(0),
                    false,
                )
            } else {
                *old
            })
            .unwrap();
    }
    baseline.map = replacement;
    for posture in [Posture::Cautious, Posture::Balanced, Posture::Aggressive] {
        let mut state = baseline.clone();
        v2_posture(&mut state, id, posture);
        v2_activate(&mut state, id);
        assert!(state.combats.is_empty());
        assert!(state.destination_intents.is_empty());
        let plan = state.offensive_plan(id).unwrap().clone();
        let searches = *state.destination_intent_route_search_count;
        advance_execution_ticks(&mut state, 100);
        assert_eq!(
            state.operational_progress(id).unwrap().reason,
            crate::ProgressReason::UnsupportedObjective
        );
        assert_eq!(state.offensive_plan(id), Some(&plan));
        assert_eq!(*state.destination_intent_route_search_count, searches);
    }
}

#[test]
fn v2_command_order_clone_and_disposable_cache_rebuilds_are_reproducible_long_run() {
    let (mut state, id) = v2_fixture(2);
    v2_activate(&mut state, id);
    let mut twin = state.clone();
    for tick in 0..500 {
        if tick % 71 == 0 {
            for posture in [Posture::Cautious, Posture::Aggressive, Posture::Balanced] {
                v2_posture(&mut state, id, posture);
                v2_posture(&mut twin, id, posture);
            }
        }
        twin.front_line_sector_partition_cache.clear();
        advance_execution_ticks(&mut state, 1);
        advance_execution_ticks(&mut twin, 1);
        assert_eq!(state, twin);
    }
}

#[test]
fn v2_recovery_wakes_at_posture_threshold_without_retrying_every_recovery_point() {
    let (mut state, id) = v2_fixture(1);
    for unit in [BATTALION_A, BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state
            .units
            .get_mut(&unit)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(38),
                crate::Strength::new(100),
                crate::UnitDisposition::Active,
            );
        state.refresh_recovery_candidate(unit);
    }
    v2_activate(&mut state, id);
    assert!(state.combats.is_empty());
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .all(|p| p.decision.reason == LocalReason::InsufficientOrganisation)
    );
    advance_execution_ticks(&mut state, 1); // Culminated -> Reorganising is one explicit lifecycle wakeup.
    let revision = state.offensive_plan(id).unwrap().execution.planner_revision;
    advance_execution_ticks(&mut state, 4); // First hostile-adjacent pulse: 38 -> 39.
    assert!(state.combats.is_empty());
    assert_eq!(
        state.offensive_plan(id).unwrap().execution.planner_revision,
        revision
    );
    advance_execution_ticks(&mut state, 4); // Second pulse crosses Balanced's 40%.
    assert!(state.active_combat_at(MicroHexCoord::new(1, 0)).is_none());
    advance_execution_ticks(&mut state, 8); // Minimum reorganisation dwell also gates restart.
    assert!(state.active_combat_at(MicroHexCoord::new(1, 0)).is_some());
}

#[test]
fn v2_aggressive_accepts_marginal_odds_but_rejects_terminally_weak_attacks() {
    let (mut baseline, id) = v2_fixture(4);
    for unit in [BATTALION_A, BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        baseline
            .units
            .get_mut(&unit)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(70),
                crate::UnitDisposition::Active,
            );
    }
    for posture in [Posture::Balanced, Posture::Aggressive] {
        let mut state = baseline.clone();
        v2_posture(&mut state, id, posture);
        v2_activate(&mut state, id);
        assert_eq!(!state.combats.is_empty(), posture == Posture::Aggressive);
    }
    for unit in [BATTALION_A, BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        baseline
            .units
            .get_mut(&unit)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(10),
                crate::UnitDisposition::Active,
            );
    }
    v2_posture(&mut baseline, id, Posture::Aggressive);
    v2_activate(&mut baseline, id);
    advance_execution_ticks(&mut baseline, 100);
    assert!(baseline.combats.is_empty());
}

#[test]
fn v2_adhoc_capability_uses_same_planner_without_nominal_echelon_branching() {
    let (mut state, id) = v2_fixture(1);
    let mut definition = state.oob().definition().clone();
    for record in &mut definition.formations {
        if record.id() == OWNER {
            *record = FormationRecord::new(
                OWNER,
                FormationKind::AdHocGroup,
                FactionId::SideA,
                "Capability fixture",
                None,
                0,
                None,
                Some(HEADQUARTERS),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        }
    }
    state.install_order_of_battle(definition).unwrap();
    advance_execution_ticks(&mut state, 1);
    v2_activate(&mut state, id);
    assert_eq!(
        state
            .combat(state.active_combat_at(MicroHexCoord::new(1, 0)).unwrap())
            .unwrap()
            .active_attackers()
            .count(),
        3
    );
    assert_eq!(state.offensive_plan(id).unwrap().owner, OWNER);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn v2_unrelated_distant_combat_does_not_replan_or_search_local_lanes() {
    let (mut state, id) = v2_fixture(4);
    v2_posture(&mut state, id, Posture::Cautious);
    v2_activate(&mut state, id);
    let before = state.offensive_plan(id).unwrap().clone();
    let searches = *state.destination_intent_route_search_count;
    for (unit, faction, q) in [(200, FactionId::SideA, 7), (201, FactionId::SideB, 8)] {
        let cell = MicroHexCoord::new(q, 4);
        state
            .map
            .insert(MicroHexTile::new(
                cell,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        state
            .control
            .insert(cell, TerritorialControl::Controlled(faction));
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
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(200)],
        target: MicroHexCoord::new(8, 4),
    });
    let unrelated = state.engagement_for_unit(UnitId::new(200)).unwrap();
    advance_execution_ticks(&mut state, 40);
    state.apply_command(&GameCommand::CancelCombat {
        combat_id: unrelated,
    });
    advance_execution_ticks(&mut state, 1);
    assert_eq!(state.offensive_plan(id), Some(&before));
    assert_eq!(*state.destination_intent_route_search_count, searches);
}

#[test]
fn v2_unexpected_contact_during_a_step_returns_to_coordinated_admission() {
    let (mut state, id) = v2_fixture(0);
    v2_activate(&mut state, id);
    for n in 90..94 {
        state
            .insert_unit(Unit::new(
                UnitId::new(n),
                FactionId::SideB,
                "New local contact",
                MicroHexCoord::new(1, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    advance_execution_ticks(&mut state, 30);
    assert!(state.combats.is_empty()); // Balanced's available local group lacks the required odds.
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .any(|p| p.decision.reason == LocalReason::InsufficientEstimatedStrength)
    );
    assert_eq!(state.validate_destination_intent_index(), Ok(()));
}

#[test]
fn v2_automatic_tendril_gate_obeys_posture_and_never_runs_deep_unsupported() {
    let (mut baseline, id) = v2_fixture(0);
    execution_command(&mut baseline, id, ExecutionAction::Execute);
    for unit in [BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        baseline.defeat_unit(unit);
    }
    baseline
        .enter_unit_coordinate(
            BATTALION_A,
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    for posture in [Posture::Cautious, Posture::Balanced, Posture::Aggressive] {
        let mut state = baseline.clone();
        v2_posture(&mut state, id, posture);
        advance_execution_ticks(&mut state, 40);
        assert_eq!(
            state.unit(BATTALION_A).unwrap().position(),
            MicroHexCoord::new(if posture == Posture::Aggressive { 2 } else { 1 }, 0)
        );
        let participant = state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == BATTALION_A)
            .unwrap();
        assert_eq!(participant.decision.role, LocalRole::Hold);
        assert_eq!(participant.decision.reason, LocalReason::ExposedAdvance);
    }
}

#[test]
fn v2_destroyed_attackers_still_latch_failure_for_the_remaining_hold_unit() {
    let (mut state, id) = v2_fixture(1);
    v2_activate(&mut state, id);
    let target = MicroHexCoord::new(1, 0);
    let combat_id = state.active_combat_at(target).unwrap();
    let attackers = state
        .combat(combat_id)
        .unwrap()
        .active_attackers()
        .map(crate::CombatParticipant::unit_id)
        .collect::<Vec<_>>();
    for unit in attackers {
        state.defeat_unit(unit);
    }
    state.resolve_combat_pulse(combat_id);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    v2_posture(&mut state, id, Posture::Aggressive);
    advance_execution_ticks(&mut state, 40);
    assert_eq!(state.combats.len(), 1);
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .failed_contacts
            .contains(&target)
    );
    let encoded = serde_json::to_string(state.offensive_plan(id).unwrap()).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::OffensivePlan>(&encoded).unwrap(),
        *state.offensive_plan(id).unwrap()
    );
}
