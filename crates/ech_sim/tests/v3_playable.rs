//! Real-package acceptance checks. They are explicitly enabled because the V3
//! package is external ignored local output and must never be fabricated.
use std::path::PathBuf;

use ech_core::imported_map::ImportedMap;
use ech_sim::{
    CommandResult, EncounterOutcome, FactionId, FrontLineObjectiveMode, FrontLineObjectiveRequest,
    FrontLineObjectiveSpec, GameCommand, SimTick, TerritorialControl, UnitId, UnitRole,
    V3_PLAYABLE_CAPTURE_TARGET, V3_PLAYABLE_TARGET, build_v3_playable_encounter,
    v3_playable_objective, v3_playable_rules,
};

fn imported() -> ImportedMap {
    let directory = std::env::var_os("ECH_V3_MAP_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    ImportedMap::load(&directory).expect("existing valid V3 package is required; no fallback")
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn v3_playable_real_roster_routes_and_exact_restart() {
    let map = imported();
    let encounter = build_v3_playable_encounter(&map, v3_playable_rules()).unwrap();
    assert_eq!(encounter.state.units().len(), 20);
    assert_eq!(
        encounter
            .state
            .units()
            .filter(|u| u.role() == UnitRole::Headquarters)
            .count(),
        2
    );
    assert_eq!(
        encounter
            .state
            .effective_operational_manoeuvre_battalion_ids(encounter.player_formation)
            .len(),
        9
    );
    let initial = encounter.state.clone();
    let mut running = encounter.state;
    running.advance_ticks(384);
    eprintln!(
        "V3 idle outcome {:?}; combat records {}; work {:?}",
        running.playable_encounter().unwrap().outcome,
        running.combats().count(),
        running.work_diagnostics()
    );
    assert_eq!(
        running.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::AttackerVictory {
            tick: SimTick::new(81)
        })
    );
    assert_eq!(running.playable_encounter().unwrap().hold_progress, 16);
    assert_eq!(
        running.combats().count(),
        1,
        "ordinary travel reached a real combat"
    );
    assert_eq!(
        running.control_at(V3_PLAYABLE_TARGET),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    assert!(
        running.unit(UnitId::new(2001)).unwrap().position()
            != initial.unit(UnitId::new(2001)).unwrap().position()
    );
    assert!(running.work_diagnostics().movement_searches > 0);
    assert_eq!(
        build_v3_playable_encounter(&map, v3_playable_rules())
            .unwrap()
            .state,
        initial
    );
    assert_eq!(running.map(), initial.map());
    let terminal = running.clone();
    running.advance_ticks(100);
    assert_eq!(running, terminal, "terminal time and authority freeze");
    assert!(matches!(
        running.apply_faction_command(
            FactionId::SideA,
            &GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(1002)
            }
        ),
        Ok(CommandResult::EncounterFinished)
    ));
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn v3_playable_player_reinforcement_and_retreat_have_both_terminal_outcomes() {
    let map = imported();
    let mut defend = build_v3_playable_encounter(&map, v3_playable_rules())
        .unwrap()
        .state;
    let result = defend
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueGroupAreaAdvance {
                unit_ids: (1002..=1009).map(UnitId::new).collect(),
                target: V3_PLAYABLE_TARGET,
                append: false,
            },
        )
        .unwrap();
    assert!(matches!(result, CommandResult::GroupAreaAdvance(_)));
    defend.advance_ticks(384);
    eprintln!(
        "V3 reinforce outcome {:?}; combat records {}",
        defend.playable_encounter().unwrap().outcome,
        defend.combats().count()
    );
    assert_eq!(
        defend.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::DefenderVictory {
            tick: SimTick::new(384)
        })
    );

    let mut withdraw = build_v3_playable_encounter(&map, v3_playable_rules())
        .unwrap()
        .state;
    let result = withdraw
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueGroupAreaMove {
                unit_ids: (1001..=1009).map(UnitId::new).collect(),
                target: ech_core::MicroHexCoord::new(-3, -8),
                append: false,
            },
        )
        .unwrap();
    assert!(matches!(result, CommandResult::GroupAreaMove(_)));
    withdraw.advance_ticks(384);
    eprintln!(
        "V3 withdraw outcome {:?}; combat records {}",
        withdraw.playable_encounter().unwrap().outcome,
        withdraw.combats().count()
    );
    assert!(matches!(
        withdraw.playable_encounter().unwrap().outcome,
        Some(EncounterOutcome::AttackerVictory { .. })
    ));
    assert_eq!(
        withdraw.control_at(V3_PLAYABLE_TARGET),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn v3_playable_hold_and_local_capture_use_existing_objective_admission() {
    let map = imported();
    for (mode, target) in [
        (FrontLineObjectiveMode::Hold, V3_PLAYABLE_TARGET),
        (
            FrontLineObjectiveMode::CaptureAndHold,
            V3_PLAYABLE_CAPTURE_TARGET,
        ),
    ] {
        let mut encounter = build_v3_playable_encounter(&map, v3_playable_rules()).unwrap();
        let initial_units = encounter.state.units().cloned().collect::<Vec<_>>();
        if mode == FrontLineObjectiveMode::CaptureAndHold {
            assert_eq!(
                encounter.state.control_at(target),
                Some(TerritorialControl::Controlled(FactionId::SideB))
            );
        }
        let request = FrontLineObjectiveRequest {
            issuing_faction: FactionId::SideA,
            source: encounter.player_source,
            execution_source: None,
            objective: FrontLineObjectiveSpec {
                target,
                mode,
                minimum_holders: 1,
                secure_ticks: 0,
            },
            relocation_handoffs: Vec::new(),
            offensive_handoff: None,
        };
        let before = encounter.state.clone();
        let preview = encounter
            .state
            .preview_frontline_objective(request)
            .unwrap();
        assert_eq!(
            encounter.state, before,
            "preview cannot mutate authoritative state"
        );
        let result = encounter
            .state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::SetFrontLineObjective {
                    preview: Box::new(preview),
                },
            )
            .unwrap();
        assert!(matches!(result, CommandResult::FrontLineObjective(_)));
        assert_eq!(
            encounter.state.units().cloned().collect::<Vec<_>>(),
            initial_units,
            "admission cannot move units"
        );
        encounter
            .state
            .advance_ticks(if mode == FrontLineObjectiveMode::Hold {
                20
            } else {
                192
            });
        if mode == FrontLineObjectiveMode::Hold {
            // V1 benchmark checkpoint. A two-ring warning at tick 13 once
            // changed reserve work despite an identical terminal result.
            let snapshot = ech_sim::FrozenSimulation::capture(&encounter.state).unwrap();
            assert_eq!(
                snapshot.canonical_digest().unwrap(),
                "420b03d978168c34d6d583a3e2bbb0ddc5ffd866fab33e9f4b45bbe74e79c5e0"
            );
        }
        eprintln!(
            "V3 {mode:?} target {target:?} objective {:?}; control {:?}; battle records {}",
            encounter
                .state
                .objective_for_source(encounter.player_source),
            encounter.state.control_at(target),
            encounter.state.combats().count()
        );
        assert_eq!(
            encounter.state.control_at(target),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        let objective = encounter
            .state
            .objective_for_source(encounter.player_source)
            .unwrap();
        assert_eq!(objective.phase, ech_sim::FrontLineObjectivePhase::Holding);
        assert!(!objective.holders.is_empty());
        assert_eq!(
            encounter
                .state
                .playable_encounter()
                .unwrap()
                .rules
                .objective,
            V3_PLAYABLE_TARGET,
            "optional operational point never replaces the scenario condition"
        );
    }
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn v3_playable_invalid_or_ambiguous_named_bindings_fail_closed() {
    let map = imported();
    let binding = v3_playable_objective(&map).unwrap();
    assert_eq!(binding.name, "Piacenza");
    assert_eq!(binding.target, V3_PLAYABLE_TARGET);
    for mutation in 0..5 {
        let mut bad = map.clone();
        let places = bad
            .candidate_data
            .as_mut()
            .unwrap()
            .places
            .as_mut()
            .unwrap();
        let index = places
            .cities
            .iter()
            .position(|place| place.id == binding.place_id)
            .unwrap();
        match mutation {
            0 => {
                places.cities.remove(index);
            }
            1 => {
                let duplicate = places.cities[index].clone();
                places.cities.push(duplicate);
            }
            2 => places.cities[index].anchor_global_id += 1,
            3 => places.cities[index].name = "Fictional place".into(),
            _ => bad.metadata["candidate"]["scenario_version"] = 2.into(),
        }
        assert!(v3_playable_objective(&bad).is_err());
    }
    let mut rules = v3_playable_rules();
    rules.objective = ech_core::MicroHexCoord::new(0, -3);
    assert!(build_v3_playable_encounter(&map, rules).is_err());
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn v3_playable_player_can_edit_secured_hold_to_local_capture_without_new_scope() {
    let map = imported();
    let mut encounter = build_v3_playable_encounter(&map, v3_playable_rules()).unwrap();
    for (mode, target, ticks) in [
        (FrontLineObjectiveMode::Hold, V3_PLAYABLE_TARGET, 20),
        (
            FrontLineObjectiveMode::CaptureAndHold,
            V3_PLAYABLE_CAPTURE_TARGET,
            172,
        ),
    ] {
        let preview = encounter
            .state
            .preview_frontline_objective(FrontLineObjectiveRequest {
                issuing_faction: FactionId::SideA,
                source: encounter.player_source,
                execution_source: None,
                objective: FrontLineObjectiveSpec {
                    target,
                    mode,
                    minimum_holders: 1,
                    secure_ticks: 0,
                },
                relocation_handoffs: Vec::new(),
                offensive_handoff: None,
            })
            .unwrap();
        let result = encounter
            .state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::SetFrontLineObjective {
                    preview: Box::new(preview),
                },
            )
            .unwrap();
        assert!(matches!(
            result,
            CommandResult::FrontLineObjective(
                ech_sim::FrontLineObjectiveCommandResult::Updated { .. }
            )
        ));
        encounter.state.advance_ticks(ticks);
        let objective = encounter
            .state
            .objective_for_source(encounter.player_source)
            .unwrap();
        eprintln!(
            "V3 edited {mode:?} at tick{} {:?}",
            encounter.state.clock().elapsed().value(),
            objective
        );
        assert_eq!(objective.phase, ech_sim::FrontLineObjectivePhase::Holding);
        assert!(!objective.holders.is_empty());
        assert_eq!(
            encounter.state.control_at(target),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
    }
    assert_eq!(
        encounter
            .state
            .playable_encounter()
            .unwrap()
            .rules
            .objective,
        V3_PLAYABLE_TARGET
    );
}
