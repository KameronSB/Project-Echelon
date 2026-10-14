use super::*;
use ech_core::{Elevation, MicroHexTile, TerrainClass};

#[test]
fn encounter_approach_configuration_preserves_original_exact_cells() {
    assert_eq!(
        encounter_approaches(EncounterRules::default().objective),
        Some([
            MicroHexCoord::new(1, -4),
            MicroHexCoord::new(1, -3),
            MicroHexCoord::new(0, -2),
        ])
    );
    assert_eq!(
        encounter_approaches(crate::V3_PLAYABLE_TARGET),
        Some([
            MicroHexCoord::new(2, -6),
            MicroHexCoord::new(2, -5),
            MicroHexCoord::new(1, -4),
        ])
    );
    assert_eq!(encounter_approaches(MicroHexCoord::new(i32::MAX, 0)), None);
    assert_eq!(encounter_approaches(MicroHexCoord::new(0, i32::MIN)), None);
}

pub(super) fn fixture() -> GameState {
    let mut map = MicroHexMap::new();
    for q in -9..=9 {
        for r in -9..=4 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    build_playable_encounter(map, EncounterRules::default())
        .unwrap()
        .state
}

#[test]
fn recurring_commander_legal_capture_and_terminal_freeze() {
    let mut state = fixture();
    let mut combat_seen = false;
    for _ in 0..384 {
        state.advance_one_tick();
        combat_seen |= state
            .active_combat_at(EncounterRules::default().objective)
            .is_some();
        if state.playable_encounter().unwrap().terminal() {
            break;
        }
    }
    assert!(combat_seen);
    assert!(matches!(
        state.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::AttackerVictory { .. })
    ));
    let before = state.clone();
    state.advance_ticks(30);
    assert_eq!(state, before);
    assert_eq!(
        state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(1001)
            }
        ),
        Ok(CommandResult::EncounterFinished)
    );
    assert_eq!(state, before);
}

#[test]
fn recurring_commander_reinforcement_changes_later_intent() {
    let mut baseline = fixture();
    let mut reinforced = baseline.clone();
    baseline.advance_ticks(8);
    reinforced.advance_ticks(8);
    let command = GameCommand::IssueGroupAreaAdvance {
        unit_ids: vec![UnitId::new(1002), UnitId::new(1003), UnitId::new(1004)],
        target: EncounterRules::default().objective,
        append: false,
    };
    let result = reinforced
        .apply_faction_command(FactionId::SideA, &command)
        .unwrap();
    assert!(matches!(result, CommandResult::GroupAreaAdvance(_)));
    baseline.advance_ticks(80);
    reinforced.advance_ticks(80);
    assert!(
        reinforced
            .playable_encounter()
            .unwrap()
            .commander
            .decisions
            .iter()
            .any(|d| d.intent == CommanderIntent::CommitReserve)
    );
    assert_ne!(
        baseline.playable_encounter().unwrap().commander.decisions,
        reinforced.playable_encounter().unwrap().commander.decisions
    );
}

#[test]
fn recurring_commander_repeated_runs_restart_and_serde_match() {
    let initial = fixture();
    assert_eq!(initial, fixture());
    let mut first = initial.clone();
    let mut second = initial;
    for _ in 0..140 {
        first.advance_one_tick();
        // Rendering, wall speed and pause are absent from authoritative inputs.
        for _ in 0..3 {
            let _ = second.playable_encounter();
        }
        second.advance_one_tick();
        assert_eq!(first, second);
    }
    let encoded = serde_json::to_string(first.playable_encounter().unwrap()).unwrap();
    let decoded: EncounterState = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&decoded, first.playable_encounter().unwrap());
    first.reset_work_diagnostics();
    assert_eq!(first, second);
}

#[test]
fn recurring_commander_bounds_and_equivalent_order_retention() {
    let mut state = fixture();
    state.advance_ticks(24);
    let work = state.work_diagnostics();
    assert!(work.encounter_retained_orders > 0);
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .decisions
            .iter()
            .all(|d| d.commands.len() <= 3)
    );
    assert!(work.encounter_candidates <= 3 * work.encounter_decisions);
    assert!(work.encounter_commands <= 3 * work.encounter_decisions);
}

#[test]
fn recurring_commander_timeout_is_authoritative_and_reachable() {
    let mut state = fixture();
    state.encounter.as_mut().unwrap().rules.deadline_ticks = 2;
    state.advance_ticks(10);
    assert_eq!(
        state.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::DefenderVictory {
            tick: SimTick::new(2)
        })
    );
    assert_eq!(state.clock().elapsed(), SimTick::new(2));
}

fn objective_fixture(role: UnitRole) -> GameState {
    let initial = fixture();
    let mut state = GameState::new(initial.map().clone());
    let objective = EncounterRules::default().objective;
    state
        .set_control(objective, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state
        .insert_unit(Unit::new_with_role(
            UnitId::new(1),
            FactionId::SideB,
            "Holder",
            objective,
            MovementProfile::ProvisionalGround,
            role,
        ))
        .unwrap();
    let mut encounter = initial.encounter.unwrap();
    encounter.commander.participants.clear();
    encounter.commander.committed = 0;
    encounter.rules.hold_ticks = 4;
    encounter.rules.deadline_ticks = 5;
    state.encounter = Some(encounter);
    state
}

#[test]
fn encounter_full_intervals_success_precedes_same_tick_deadline_and_hq_cannot_hold() {
    let mut state = objective_fixture(UnitRole::Battalion);
    state.advance_ticks(4);
    assert_eq!(state.playable_encounter().unwrap().hold_progress, 3);
    assert!(!state.playable_encounter().unwrap().terminal());
    state.advance_one_tick();
    assert_eq!(
        state.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::AttackerVictory {
            tick: SimTick::new(5)
        })
    );
    let mut hq = objective_fixture(UnitRole::Headquarters);
    hq.advance_ticks(5);
    assert_eq!(hq.playable_encounter().unwrap().hold_progress, 0);
    assert_eq!(
        hq.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::DefenderVictory {
            tick: SimTick::new(5)
        })
    );
}

#[test]
fn encounter_active_combat_resets_hold_using_ordinary_attack() {
    let mut state = objective_fixture(UnitRole::Battalion);
    state.encounter.as_mut().unwrap().rules.deadline_ticks = 100;
    let objective = EncounterRules::default().objective;
    state
        .insert_unit(Unit::new(
            UnitId::new(2),
            FactionId::SideA,
            "Counterattack",
            MicroHexCoord::new(-1, -3),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.advance_ticks(3);
    assert_eq!(state.playable_encounter().unwrap().hold_progress, 2);
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueAttackOrder {
                attacker_ids: vec![UnitId::new(2)],
                target: objective,
            },
        )
        .unwrap();
    assert!(matches!(result, CommandResult::AttackOrder(_)));
    assert!(state.active_combat_at(objective).is_some());
    state.advance_one_tick();
    assert_eq!(state.playable_encounter().unwrap().hold_progress, 0);
    assert_eq!(state.playable_encounter().unwrap().hold_started_at, None);
}

#[test]
fn recurring_commander_blocked_routes_have_bounded_retries_and_wait() {
    let initial = fixture();
    let mut map = MicroHexMap::new();
    for tile in initial.map().iter() {
        map.insert(MicroHexTile::new(
            tile.coordinate(),
            tile.terrain(),
            tile.elevation(),
            tile.coordinate().q() != 2,
        ))
        .unwrap();
    }
    let mut state = build_playable_encounter(map, EncounterRules::default())
        .unwrap()
        .state;
    state.advance_ticks(180);
    let encounter = state.playable_encounter().unwrap();
    assert!(
        encounter
            .commander
            .decisions
            .iter()
            .any(|d| d.intent == CommanderIntent::AlternateApproach)
    );
    assert_eq!(encounter.commander.intent, CommanderIntent::Wait);
    assert!(state.work_diagnostics().encounter_commands <= 9);
    for id in [2001, 2002, 2003] {
        assert!(state.unit(UnitId::new(id)).unwrap().position().q() > 2);
    }
}

#[test]
fn recurring_commander_low_committed_readiness_stops_new_commitment() {
    let initial = fixture();
    let mut state = GameState::new(initial.map().clone());
    for (cell, control) in initial.control() {
        state.set_control(cell, control).unwrap();
    }
    for unit in initial.units() {
        let mut unit = unit.clone();
        if (2001..=2003).contains(&unit.id().value()) {
            unit.apply_combat_losses(90, 0);
        }
        state.insert_unit(unit).unwrap();
    }
    state
        .install_order_of_battle(initial.oob().definition().clone())
        .unwrap();
    state.encounter = initial.encounter;
    state.advance_ticks(9);
    let commander = &state.playable_encounter().unwrap().commander;
    assert_eq!(commander.intent, CommanderIntent::Regroup);
    assert!(
        commander
            .decisions
            .last()
            .unwrap()
            .observation
            .available_reserves
            >= 3
    );
    assert_eq!(state.work_diagnostics().encounter_commands, 0);
}

#[test]
fn encounter_invalid_command_and_same_tick_supersession_preserve_authority() {
    let mut state = fixture();
    state.advance_ticks(9);
    let before = state.clone();
    let result = state.apply_faction_command(
        FactionId::SideB,
        &GameCommand::IssueAdvanceTo {
            unit_id: UnitId::new(2001),
            destination: MicroHexCoord::new(999, 999),
            append: false,
        },
    );
    assert!(matches!(
        result,
        Ok(CommandResult::InvalidDestination { .. })
    ));
    assert_eq!(state, before);
    let command = GameCommand::IssueAdvanceTo {
        unit_id: UnitId::new(2001),
        destination: MicroHexCoord::new(1, -4),
        append: false,
    };
    assert!(matches!(
        state.apply_faction_command(FactionId::SideB, &command),
        Ok(CommandResult::DestinationIntentSet { .. })
    ));
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .released
            .contains(&UnitId::new(2001))
    );
    assert!(
        !state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .contains_key(&UnitId::new(2001))
    );
}

#[test]
fn recurring_commander_player_concentration_can_defend_until_default_deadline() {
    let mut state = fixture();
    let command = GameCommand::IssueGroupAreaAdvance {
        unit_ids: (1002..=1009).map(UnitId::new).collect(),
        target: EncounterRules::default().objective,
        append: false,
    };
    let result = state
        .apply_faction_command(FactionId::SideA, &command)
        .unwrap();
    assert!(matches!(result, CommandResult::GroupAreaAdvance(_)));
    state.advance_ticks(384);
    assert_eq!(
        state.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::DefenderVictory {
            tick: SimTick::new(384)
        })
    );
}

#[test]
fn encounter_admitted_external_relocation_releases_ai_snapshot_leases() {
    let mut state = fixture();
    state.advance_ticks(9);
    assert!(
        !state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .is_empty()
    );
    let preview = state
        .preview_formation_relocation(crate::RelocationRequest {
            issuing_faction: FactionId::SideB,
            formation: FormationId::new(210),
            hq_destination: MicroHexCoord::new(7, -2),
            facing: crate::HexDirection::West,
        })
        .unwrap();
    let result = state.apply_faction_command(
        FactionId::SideB,
        &GameCommand::RepositionFormation {
            preview: Box::new(preview),
        },
    );
    assert!(matches!(
        result,
        Ok(CommandResult::FormationRelocation(
            crate::RelocationCommandResult::Accepted { .. }
        ))
    ));
    let commander = &state.playable_encounter().unwrap().commander;
    assert!(commander.orders.is_empty());
    assert_eq!(commander.released.len(), 9);
    state.advance_ticks(16);
    assert!(
        state
            .playable_encounter()
            .unwrap()
            .commander
            .orders
            .is_empty()
    );
}
