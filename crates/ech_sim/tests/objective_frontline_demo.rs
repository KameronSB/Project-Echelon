//! Self-contained authoritative fixtures; imported assets are used only by the
//! separately invoked example and native demonstration.
use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    CommandResult, FactionId, FormationKind, FrontLineObjectiveCommandResult,
    FrontLineObjectiveMode, FrontLineObjectivePhase, FrontLineObjectiveRequest,
    FrontLineObjectiveSpec, FrontLineObjectiveStatus, GameCommand, ObjectiveEncounter,
    TerritorialControl, UnitRole, build_objective_encounter,
};

fn fixture() -> ObjectiveEncounter {
    let mut map = MicroHexMap::new();
    for q in -10..=10 {
        for r in -9..=5 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    build_objective_encounter(map).unwrap()
}

fn author(encounter: &mut ObjectiveEncounter, mode: FrontLineObjectiveMode) {
    let target = match mode {
        FrontLineObjectiveMode::Hold => encounter.hold_target,
        FrontLineObjectiveMode::CaptureAndHold => encounter.capture_target,
    };
    let before = encounter.state.clone();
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
    assert_eq!(encounter.state, before, "preview is passive");
    let physical_before = encounter.state.units().cloned().collect::<Vec<_>>();
    let command = GameCommand::SetFrontLineObjective {
        preview: Box::new(preview),
    };
    assert!(matches!(
        encounter
            .state
            .apply_faction_command(FactionId::SideA, &command),
        Ok(CommandResult::FrontLineObjective(
            FrontLineObjectiveCommandResult::Updated { .. }
        ))
    ));
    assert_eq!(
        encounter.state.units().cloned().collect::<Vec<_>>(),
        physical_before,
        "admission must not move or alter physical units"
    );
}

#[test]
fn objective_demo_uses_actual_hierarchy_and_one_faction_admitted_opponent_objective() {
    let encounter = fixture();
    assert!(encounter.state.playable_encounter().is_none());
    assert_eq!(encounter.state.units().len(), 14);
    assert_eq!(
        encounter
            .state
            .units()
            .filter(|unit| unit.role() == UnitRole::Headquarters)
            .count(),
        2
    );
    let division = encounter
        .state
        .oob()
        .formation(encounter.player_formation)
        .unwrap();
    assert_eq!(division.kind(), FormationKind::Division);
    let regiments = encounter
        .state
        .oob()
        .children(division.id())
        .collect::<Vec<_>>();
    assert_eq!(regiments.len(), 3);
    assert!(
        regiments
            .iter()
            .all(|regiment| regiment.kind() == FormationKind::Regiment
                && encounter.state.oob().children(regiment.id()).count() == 3)
    );
    assert_eq!(
        encounter
            .state
            .effective_operational_manoeuvre_battalion_ids(division.id())
            .len(),
        9
    );
    assert_eq!(encounter.opponent_opening_commands.len(), 1);
    assert!(
        encounter
            .state
            .command_belongs_to_faction(FactionId::SideB, &encounter.opponent_opening_commands[0])
    );
    assert!(
        !encounter
            .state
            .command_belongs_to_faction(FactionId::SideA, &encounter.opponent_opening_commands[0])
    );
    assert!(
        encounter
            .state
            .objective_for_source(encounter.opponent_source)
            .is_some()
    );
    assert!(
        encounter
            .state
            .objective_for_source(encounter.player_source)
            .is_none()
    );
}

#[test]
fn objective_demo_hold_changes_real_allocation_preserves_frontage_and_settles() {
    let mut baseline = fixture();
    let mut directed = fixture();
    let administrative = directed.state.oob().definition().clone();
    author(&mut directed, FrontLineObjectiveMode::Hold);
    let mut unobserved = directed.state.clone();
    for _ in 0..180 {
        let before = directed.state.clone();
        let work = directed.state.work_diagnostics();
        let _ = directed
            .state
            .observe_objective_cell(FactionId::SideA, directed.hold_target);
        let _ = directed.state.objective_for_source(directed.player_source);
        assert_eq!(directed.state, before);
        assert_eq!(directed.state.work_diagnostics(), work);
        directed.state.advance_one_tick();
        unobserved.advance_one_tick();
        baseline.state.advance_one_tick();
        assert_eq!(directed.state, unobserved);
        directed.state.validate_movement_order_index().unwrap();
        directed.state.validate_combat_indexes().unwrap();
    }
    let objective = directed
        .state
        .objective_for_source(directed.player_source)
        .unwrap();
    assert_eq!(objective.phase, FrontLineObjectivePhase::Holding);
    assert_eq!(objective.status, FrontLineObjectiveStatus::Secured);
    assert!(!objective.holders.is_empty());
    assert!(
        directed
            .state
            .observe_objective_cell(FactionId::SideA, directed.hold_target)
            .is_held()
    );
    let baseline_holders = baseline
        .state
        .observe_objective_cell(FactionId::SideA, baseline.hold_target)
        .eligible_holders;
    assert!(
        baseline_holders.is_empty(),
        "fixture should expose a real baseline allocation difference: {baseline_holders:?}"
    );
    let physical = directed
        .state
        .physical_frontage_observation(directed.player_source)
        .unwrap();
    assert_eq!(physical.required(), 3);
    assert_eq!(physical.occupied(), 3);
    assert_eq!(directed.state.oob().definition(), &administrative);
    let retained = objective.assigned_holders.clone();
    directed.state.advance_ticks(80);
    assert_eq!(
        directed
            .state
            .objective_for_source(directed.player_source)
            .unwrap()
            .assigned_holders,
        retained
    );
    assert!(
        directed
            .state
            .observe_objective_cell(FactionId::SideA, directed.hold_target)
            .is_held()
    );
}

#[test]
fn objective_demo_capture_uses_ordinary_contact_then_retains_a_real_holder() {
    let mut encounter = fixture();
    let map = encounter.state.map().clone();
    let administrative = encounter.state.oob().definition().clone();
    assert_eq!(
        encounter.state.control_at(encounter.capture_target),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    author(&mut encounter, FrontLineObjectiveMode::CaptureAndHold);
    let mut saw_contact = false;
    let mut capture_tick = None;
    let mut handoff_tick = None;
    let mut handoff_holders = None;
    for _ in 0..600 {
        encounter.state.advance_one_tick();
        saw_contact |= encounter
            .state
            .active_combat_at(encounter.capture_target)
            .is_some();
        encounter.state.validate_movement_order_index().unwrap();
        encounter.state.validate_combat_indexes().unwrap();
        if encounter
            .state
            .observe_objective_cell(FactionId::SideA, encounter.capture_target)
            .is_held()
        {
            capture_tick.get_or_insert(encounter.state.clock().elapsed());
        }
        let objective = encounter
            .state
            .objective_for_source(encounter.player_source)
            .unwrap();
        if objective.phase == FrontLineObjectivePhase::Holding && handoff_tick.is_none() {
            assert_eq!(
                objective.status,
                FrontLineObjectiveStatus::Waiting(
                    ech_sim::FrontLineObjectiveWaitReason::SourceUnresolved
                )
            );
            assert!(!objective.holders.is_empty());
            assert!(objective.assigned_holders.is_subset(&objective.holders));
            assert!(!objective.assigned_holders.is_empty());
            assert_eq!(objective.secure_started_at, None);
            assert_eq!(objective.secure_progress, 0);
            assert_eq!(objective.hold_blocked, None);
            assert_eq!(
                encounter
                    .state
                    .offensive_plan(objective.offensive_plan.unwrap())
                    .unwrap()
                    .execution
                    .phase,
                ech_sim::OffensiveExecutionPhase::Completed
            );
            assert!(
                encounter
                    .state
                    .physical_frontage_observation(encounter.player_source)
                    .is_none(),
                "capture changed control after this tick's source reconciliation"
            );
            handoff_tick = Some(encounter.state.clock().elapsed());
            handoff_holders = Some(objective.assigned_holders.clone());
        }
        if objective.status == FrontLineObjectiveStatus::Secured {
            break;
        }
    }
    assert!(
        saw_contact,
        "capture should encounter the physically present ordinary defender; objective={:?}; plan={:?}; units={:?}; combats={:?}",
        encounter
            .state
            .objective_for_source(encounter.player_source),
        encounter
            .state
            .objective_for_source(encounter.player_source)
            .and_then(|objective| objective.offensive_plan)
            .and_then(|plan| encounter.state.offensive_plan(plan)),
        encounter
            .state
            .units()
            .map(|unit| (unit.id(), unit.position()))
            .collect::<Vec<_>>(),
        encounter.state.combats().collect::<Vec<_>>()
    );
    assert!(
        capture_tick.is_some(),
        "ordinary movement/combat should actually capture the point"
    );
    let objective = encounter
        .state
        .objective_for_source(encounter.player_source)
        .unwrap();
    assert_eq!(objective.phase, FrontLineObjectivePhase::Holding);
    assert_eq!(objective.status, FrontLineObjectiveStatus::Secured);
    assert!(!objective.holders.is_empty());
    let captured_at = capture_tick.unwrap();
    assert_eq!(handoff_tick, Some(captured_at));
    assert_eq!(
        objective.secure_started_at.unwrap().value(),
        captured_at.value() + 1,
        "zero-interval securing begins when the new source authority commits"
    );
    assert_eq!(
        objective.assigned_holders,
        handoff_holders.unwrap(),
        "the real captor remains retained across the projection boundary"
    );
    let holders = objective.assigned_holders.clone();
    encounter.state.advance_ticks(80);
    let held = encounter
        .state
        .objective_for_source(encounter.player_source)
        .unwrap();
    assert_eq!(held.phase, FrontLineObjectivePhase::Holding);
    assert_eq!(held.assigned_holders, holders);
    assert!(
        encounter
            .state
            .observe_objective_cell(FactionId::SideA, encounter.capture_target)
            .is_held()
    );
    assert_eq!(encounter.state.map(), &map);
    assert_eq!(encounter.state.oob().definition(), &administrative);
}
