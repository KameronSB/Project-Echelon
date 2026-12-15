// Uses the existing physical frontline and combat fixtures.
#[test]
fn deployment_coherent_reserve_watches_a_blocked_intermediate_corridor() {
    let mut state = command_v13_scenario();
    let formation = FormationId::new(115);
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        corps_id: owner, ..
    }) = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
    })
    else {
        panic!("reserve owner");
    };
    state.apply_command(&GameCommand::SetReserveFormation {
        issuing_faction: FactionId::SideA,
        owner,
        formation,
        designated: true,
    });
    state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: owner,
        edges: vec![edge(0)],
    });
    for r in -10..=10 {
        state
            .set_control(MicroHexCoord::new(-4, r), TerritorialControl::Neutral)
            .unwrap();
    }
    state.advance_ticks(30);
    let gap = MicroHexCoord::new(-4, 0);
    assert!(
        state
            .reserve_formation(formation)
            .unwrap()
            .destinations
            .is_empty()
    );
    assert!(
        state
            .command
            .reserve_watched
            .get(&gap)
            .is_some_and(|watched| watched.contains(&formation))
    );
    state
        .set_control(gap, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    assert!(state.command.reserve_pending.contains(&formation));
    state.advance_ticks(180);
    let reserve = state.reserve_formation(formation).unwrap();
    assert_eq!(reserve.owner, owner);
    assert!(!reserve.destinations.is_empty(), "{reserve:?}");
    for (unit, destination) in &reserve.destinations {
        assert_eq!(state.unit(*unit).unwrap().position(), *destination);
    }
}

#[test]
fn deployment_coherent_reserve_stages_against_owner_front_and_retains_arrivals() {
    let mut state = command_v13_scenario();
    let formation = FormationId::new(115);
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        corps_id: owner, ..
    }) = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 112, 115].map(FormationId::new).to_vec(),
    })
    else {
        panic!("reserve owner");
    };
    assert!(matches!(
        state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner,
            formation,
            designated: true,
        }),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(_))
    ));
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: owner,
        edges: vec![edge(0)],
    })
    else {
        panic!("owner front");
    };
    let participants = state
        .reserve_formation(formation)
        .unwrap()
        .participants
        .clone();
    let mut previous = participants
        .iter()
        .map(|unit| (*unit, state.unit(*unit).unwrap().position()))
        .collect::<BTreeMap<_, _>>();
    for _ in 0..160 {
        state.advance_one_tick();
        for unit in &participants {
            let position = state.unit(*unit).unwrap().position();
            assert!(position.distance_to(previous[unit]) <= 1);
            previous.insert(*unit, position);
        }
    }
    let reserve = state.reserve_formation(formation).unwrap();
    assert_eq!(reserve.owner, owner);
    assert_eq!(
        reserve.state,
        crate::ReserveFormationState::Coherent,
        "{reserve:?}"
    );
    assert!(reserve.committed.is_empty());
    assert_eq!(reserve.destinations.len(), participants.len());
    for unit in &participants {
        assert_eq!(
            state.unit(*unit).unwrap().position(),
            reserve.destinations[unit]
        );
        assert!(
            (1..=4).contains(&reserve.destinations[unit].distance_to(MicroHexCoord::new(0, 0)))
        );
        assert!(
            !state
                .order(*unit)
                .is_some_and(|order| order.status().is_active())
        );
        assert_eq!(state.front_line_assignment_by_unit.get(unit), Some(&source));
    }
    let settled = reserve.clone();
    state.advance_ticks(80);
    assert_eq!(state.reserve_formation(formation), Some(&settled));
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

fn command_v13_scenario() -> GameState {
    let mut map = MicroHexMap::new();
    for q in -10..=10 {
        for r in -10..=10 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut state = crate::build_provisional_scenario(map).unwrap();
    for q in -10..=10 {
        for r in -10..=10 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(if q <= 0 {
                        FactionId::SideA
                    } else {
                        FactionId::SideB
                    }),
                )
                .unwrap();
        }
    }
    state
}

fn command_v13_army(state: &mut GameState) -> FormationId {
    let result = state.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
    });
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = result
    else {
        panic!("{result:?}");
    };
    army
}

fn command_v13_front() -> (GameState, FormationId, FrontLineOrderId) {
    let mut state = command_v13_scenario();
    let army = command_v13_army(&mut state);
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges: straight_front(0),
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    (state, army, order_id)
}

#[test]
fn command_v13_form_army_creates_deterministic_corps_and_real_hqs() {
    let mut state = command_v13_scenario();
    let before = state.clone();
    let army = command_v13_army(&mut state);
    assert!(state.oob.administrative_parent(army).is_none());
    assert!(
        !state
            .oob
            .formations()
            .any(|f| f.kind() == FormationKind::Force)
    );
    for id in [110, 130, 140, 112, 115] {
        assert!(
            before
                .oob
                .administrative_parent(FormationId::new(id))
                .is_none()
        );
        assert!(
            before
                .oob
                .effective_parent(FormationId::new(id), before.clock.elapsed())
                .is_none()
        );
    }
    let mut clone = before.clone();
    let reversed = [115, 112, 140, 130, 110, 110]
        .map(FormationId::new)
        .to_vec();
    clone.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: reversed,
    });
    assert_eq!(state, clone);
    let children = state.oob.effective_children(army, state.clock.elapsed());
    assert_eq!(children.len(), 2);
    let mut members = BTreeSet::new();
    for child in children {
        assert_eq!(child.kind(), FormationKind::ArmyCorps);
        assert_eq!(
            state.unit(child.hq_unit().unwrap()).unwrap().role(),
            UnitRole::Headquarters
        );
        for member in state
            .oob
            .effective_children(child.id(), state.clock.elapsed())
        {
            assert!(members.insert(member.id()));
        }
    }
    assert_eq!(
        members,
        [110, 130, 140, 112, 115].map(FormationId::new).into()
    );
    for member in members {
        assert_eq!(
            state.oob.administrative_parent(member),
            before.oob.administrative_parent(member)
        );
    }
}

#[test]
fn command_v13_preserves_existing_corps_and_supports_adhoc_children() {
    let mut state = command_v13_scenario();
    let result = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 130].map(FormationId::new).to_vec(),
    });
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    let result = state.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: vec![
            corps_id,
            FormationId::new(140),
            FormationId::new(115),
            FormationId::new(112),
        ],
    });
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created {
        corps,
        created_corps,
        ..
    }) = result
    else {
        panic!("{result:?}");
    };
    assert!(corps.contains(&corps_id));
    assert_eq!(created_corps.len(), 1);
    assert_eq!(
        state
            .oob
            .effective_children(corps_id, state.clock.elapsed())
            .iter()
            .map(|f| f.id())
            .collect::<Vec<_>>(),
        [110, 130].map(FormationId::new)
    );
    let mut definition = state.oob.definition().clone();
    let record = definition
        .formations
        .iter_mut()
        .find(|f| f.id() == FormationId::new(115))
        .unwrap();
    *record = FormationRecord::new(
        record.id(),
        FormationKind::AdHocGroup,
        record.faction(),
        "Task force",
        record.administrative_parent(),
        record.display_slot(),
        None,
        record.hq_unit(),
        true,
    )
    .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(
        state
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(115))
            .len(),
        4
    );
    let formation = FormationId::new(115);
    let owner = state
        .oob
        .effective_parent(formation, state.clock.elapsed())
        .unwrap()
        .id();
    assert!(matches!(
        state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner,
            formation,
            designated: true
        }),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(_))
    ));
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: owner,
        edges: straight_front(0),
    });
    assert!(
        matches!(
            result,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
        ),
        "{result:?}"
    );
    state.advance_ticks(2);
    assert_eq!(
        state
            .reserve_formation(formation)
            .unwrap()
            .participants
            .len(),
        4
    );
}

#[test]
fn command_v13_rejects_flat_army_assignments_and_unsafe_reorganisation_atomically() {
    let mut state = command_v13_scenario();
    let army = command_v13_army(&mut state);
    let before_flat = state.clone();
    let mut definition = state.oob.definition().clone();
    let assignment = definition
        .operational_assignments
        .iter_mut()
        .find(|a| a.assignee == FormationId::new(110))
        .unwrap();
    assignment.operational_parent = army;
    let assignment_id = assignment.assignment_id;
    assert_eq!(
        state.install_order_of_battle(definition),
        Err(crate::OobValidationError::InvalidOperationalAssignment(
            assignment_id,
            "Army operational children must be Corps"
        ))
    );
    assert_eq!(state, before_flat);
    let mut state = command_v13_scenario();
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: FormationId::new(110),
        edges: straight_front(0),
    });
    assert!(matches!(
        result,
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
    ));
    let before = state.clone();
    let result = state.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: vec![FormationId::new(110), FormationId::new(130)],
    });
    assert!(matches!(
        result,
        CommandResult::ArmyFormation(crate::ArmyFormationResult::Rejected(
            crate::CommandHierarchyRejection::OperationalConflict(_)
        ))
    ));
    assert_eq!(state, before);
}

#[test]
fn command_v13_army_defence_and_offence_delegate_without_battalion_ownership() {
    let (mut state, army, source) = command_v13_front();
    let d = state.army_delegation(source).unwrap().clone();
    assert_eq!(d.children.len(), 2);
    assert!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .is_empty()
    );
    let mut owned = BTreeSet::new();
    for child in d.children.values() {
        let line = state.front_line_order(*child).unwrap();
        for unit in line.deployment().unit_ids() {
            assert!(owned.insert(*unit));
        }
        assert!(
            !state
                .defensive_operation(*child)
                .unwrap()
                .participants
                .is_empty()
        );
    }
    state.advance_ticks(120);
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(2, r)).collect(),
    });
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) = result
    else {
        panic!("{result:?}");
    };
    let result = state.apply_command(&GameCommand::SetOffensiveExecution {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        action: crate::OffensiveExecutionAction::Execute,
    });
    assert!(
        matches!(
            result,
            CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::ExecutionChanged(_))
        ),
        "{result:?}"
    );
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .is_empty()
    );
    assert!(
        state
            .offensive
            .controllers
            .values()
            .all(|owner| *owner != id)
    );
    assert_eq!(state.offensive_plan(id).unwrap().owner, army);
    assert_eq!(state.command.armies[&source].child_objectives.len(), 2);
    let mut objectives = BTreeSet::new();
    for child in state.command.armies[&source].child_objectives.values() {
        let plan = state.offensive_plan(*child).unwrap();
        assert!(!plan.execution.participants.is_empty());
        for cell in &plan.objective_cells {
            assert!(objectives.insert(*cell));
        }
    }
    state.advance_ticks(3);
    assert!(state.validate_combat_indexes().is_ok());
}

#[test]
fn command_v13_settled_army_uses_child_summaries_and_diagnostics_are_passive() {
    let (mut state, _, _) = command_v13_front();
    state.advance_ticks(200);
    state.reset_work_diagnostics();
    state.advance_ticks(30);
    assert_eq!(state.work_diagnostics().army_reconsiderations, 0);
    assert_eq!(state.work_diagnostics().command_summary_units, 0);
    let before = state.clone();
    state.reset_work_diagnostics();
    assert_eq!(state, before);
    let encoded = serde_json::to_string(&state.command).unwrap();
    let decoded: crate::operational_command::OperationalCommandState =
        serde_json::from_str(&encoded).unwrap();
    assert_eq!(state.command, decoded);
}

#[test]
fn command_v13_culmination_preserves_objective_and_recovers_same_operation() {
    let (mut state, id) = v2_fixture(0);
    state.apply_command(&GameCommand::SetOffensiveExecution {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        action: crate::OffensiveExecutionAction::Execute,
    });
    let objective = state.offensive_plan(id).unwrap().objective_cells.clone();
    let participants = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect::<Vec<_>>();
    for &unit in &participants {
        state
            .units
            .get_mut(&unit)
            .unwrap()
            .apply_combat_losses(99, 0);
        state.refresh_recovery_candidate(unit);
    }
    state.advance_one_tick();
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .reorganisation
            .lifecycle,
        crate::OffensiveLifecycle::Culminated
    );
    state.advance_one_tick();
    assert_eq!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .reorganisation
            .lifecycle,
        crate::OffensiveLifecycle::Reorganising
    );
    assert_eq!(state.offensive_plan(id).unwrap().objective_cells, objective);
    assert!(state.offensive.controllers.values().all(|p| *p == id));
    state.advance_ticks(180);
    let plan = state.offensive_plan(id).unwrap();
    assert_eq!(plan.objective_cells, objective);
    assert!(matches!(
        plan.execution.reorganisation.lifecycle,
        crate::OffensiveLifecycle::Ready | crate::OffensiveLifecycle::Executing
    ));
}

#[test]
fn command_v13_posture_reorganisation_rules_have_hysteresis() {
    for posture in [Posture::Cautious, Posture::Balanced, Posture::Aggressive] {
        let rules = posture.reorganisation_rules();
        assert!(rules.resume_ready_percent > rules.culminate_ready_percent);
    }
    assert!(
        Posture::Cautious.reorganisation_rules().minimum_ticks
            > Posture::Aggressive.reorganisation_rules().minimum_ticks
    );
}

#[test]
fn command_v13_corps_override_retains_parent_identity_and_rejoins() {
    let (mut state, _, source) = command_v13_front();
    state.advance_ticks(100);
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(3, r)).collect(),
    });
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(parent)) = result
    else {
        panic!("{result:?}");
    };
    state.apply_command(&GameCommand::SetOffensiveExecution {
        issuing_faction: FactionId::SideA,
        plan_id: parent,
        action: crate::OffensiveExecutionAction::Execute,
    });
    let d = state.command.armies[&source].clone();
    let corps = d.scope_order[0];
    let original = d.child_objectives[&corps];
    let objective = state
        .offensive_plan(parent)
        .unwrap()
        .objective_cells
        .clone();
    let result = state.apply_command(&GameCommand::SetCorpsObjective {
        issuing_faction: FactionId::SideA,
        corps,
        objective_cells: vec![MicroHexCoord::new(1, -2), MicroHexCoord::new(1, -1)],
    });
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(child)) = result
    else {
        panic!("{result:?}");
    };
    assert_ne!(child, original);
    assert_eq!(
        state.offensive_plan(original).unwrap().execution.phase,
        crate::OffensiveExecutionPhase::Paused
    );
    assert!(
        state
            .offensive
            .controllers
            .values()
            .all(|p| *p != original && *p != parent)
    );
    for cell in [MicroHexCoord::new(1, -2), MicroHexCoord::new(1, -1)] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state.advance_ticks(5);
    assert_eq!(
        state.offensive_plan(parent).unwrap().objective_cells,
        objective
    );
    assert!(!state.command.armies[&source].overrides.contains_key(&corps));
    assert_eq!(
        state
            .offensive_plan_for_source(d.children[&corps])
            .unwrap()
            .id,
        original
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn command_v13_army_fallback_has_only_corps_execution_snapshots() {
    let (mut state, army, source) = command_v13_front();
    state.advance_ticks(100);
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: army,
        source,
        cells: (-3..=3).map(|r| MicroHexCoord::new(-2, r)).collect(),
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    assert!(state.fallback_plan(id).unwrap().segments.is_empty());
    let children = state.command.armies[&source].fallback.clone();
    let mut units = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for child in children.values() {
        for segment in &state.fallback_plan(*child).unwrap().segments {
            for unit in &segment.participants {
                assert!(units.insert(*unit));
            }
            for cell in &segment.cells {
                assert!(targets.insert(*cell));
            }
        }
    }
    let result = state.apply_command(&GameCommand::SetFallbackExecution {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        action: crate::FallbackAction::Execute,
    });
    assert!(
        matches!(
            result,
            CommandResult::Fallback(crate::FallbackCommandResult::Updated(_))
        ),
        "{result:?}"
    );
    state.advance_ticks(4);
    assert!(
        state
            .orders
            .values()
            .all(|o| o.source() != (MovementPlanSource::Fallback { plan_id: id }))
    );
    assert!(state.orders.values().any(|o| matches!(o.source(), MovementPlanSource::Fallback { plan_id } if children.values().any(|child| *child == plan_id))));
}

#[test]
fn command_v13_distant_unit_does_not_wake_army_and_one_child_change_is_local() {
    let (mut state, _, source) = command_v13_front();
    state.advance_ticks(200);
    state.reset_work_diagnostics();
    state
        .insert_unit(Unit::new(
            UnitId::new(900000),
            FactionId::SideB,
            "Distant",
            MicroHexCoord::new(10, 10),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state.advance_one_tick();
    assert_eq!(state.work_diagnostics().army_reconsiderations, 0);
    let d = state.command.armies[&source].clone();
    let child_source = *d.children.values().next().unwrap();
    let unit = state
        .front_line_order(child_source)
        .unwrap()
        .deployment()
        .unit_ids()[0];
    state
        .units
        .get_mut(&unit)
        .unwrap()
        .apply_combat_losses(99, 50);
    state.note_command_unit_changes(&[unit]);
    state.refresh_operational_summaries();
    state.reset_work_diagnostics();
    state.process_army_intent();
    assert_eq!(state.work_diagnostics().army_reconsiderations, 1);
    assert_eq!(
        state.work_diagnostics().army_child_summaries,
        d.children.len() as u64
    );
    assert_eq!(state.work_diagnostics().command_summary_units, 0);
}

#[test]
fn command_v13_gap_reasons_distinguish_planned_and_executing_fallback() {
    let (mut state, source) = cohesion_fixture();
    let owner = state
        .front_line_order(source)
        .unwrap()
        .commanding_formation();
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner,
        source,
        cells: vec![MicroHexCoord::new(-2, 0), MicroHexCoord::new(-2, 1)],
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(id)) = result else {
        panic!("{result:?}");
    };
    assert!(state.critical_gap_diagnostics(source).iter().all(|d| {
        !d.reasons
            .contains(&crate::GapRepairReason::IntentionalFallbackRelease)
    }));
    state.apply_command(&GameCommand::SetFallbackExecution {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        action: crate::FallbackAction::Execute,
    });
    assert!(state.critical_gap_diagnostics(source).iter().any(|d| {
        d.reasons
            .contains(&crate::GapRepairReason::IntentionalFallbackRelease)
    }));
    let before = state.clone();
    state.critical_gap_diagnostics(source);
    assert_eq!(state, before);
}

#[test]
fn command_v13_reserve_designation_tracks_emergency_and_manual_priority() {
    let mut state = command_v13_scenario();
    let formation = FormationId::new(115);
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        corps_id: owner, ..
    }) = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
    })
    else {
        panic!("reserve owner creation");
    };
    let result = state.apply_command(&GameCommand::SetReserveFormation {
        issuing_faction: FactionId::SideA,
        owner,
        formation,
        designated: true,
    });
    assert_eq!(
        result,
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(formation))
    );
    state.advance_ticks(100);
    let r = state.reserve_formation(formation).unwrap().clone();
    assert_eq!(r.participants.len(), 4);
    assert_eq!(r.state, crate::ReserveFormationState::Coherent);
    let unit = *r.participants.first().unwrap();
    state.commit_reserve_unit(owner, unit);
    assert_eq!(
        state.reserve_formation(formation).unwrap().state,
        crate::ReserveFormationState::PartiallyCommitted
    );
    let target = MicroHexCoord::new(-8, 4);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: target,
    });
    state.apply_command(&GameCommand::AppendMovementWaypoint {
        unit_id: unit,
        destination: MicroHexCoord::new(-9, 4),
    });
    let manual = state.orders[&unit].clone();
    state.command.reserve_pending.insert(formation);
    state.process_reserve_formations();
    assert_eq!(state.orders[&unit], manual);
    assert!(
        !state.reserve_authority_permits(FormationId::new(101), *r.participants.last().unwrap())
    );
}

#[test]
fn command_v13_army_reserve_requires_explicit_commitment_and_keeps_corps_authority() {
    let mut state = command_v13_scenario();
    let army = command_v13_army(&mut state);
    let corps = state.oob.effective_children(army, state.clock.elapsed())[0].id();
    let result = state.apply_command(&GameCommand::SetReserveFormation {
        issuing_faction: FactionId::SideA,
        owner: army,
        formation: corps,
        designated: true,
    });
    assert!(matches!(
        result,
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(_))
    ));
    let units = state.reserve_formation(corps).unwrap().participants.clone();
    assert!(
        units
            .iter()
            .all(|u| !state.reserve_authority_permits(corps, *u))
    );
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges: straight_front(0),
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}");
    };
    state.advance_ticks(4);
    assert!(
        units
            .iter()
            .all(|u| state.order(*u).is_none_or(|o| !o.status().is_active()
                || o.source() == (MovementPlanSource::OperationalReserve { formation: corps })))
    );
    assert!(
        units
            .iter()
            .all(|unit| !state.reserve_authority_permits(corps, *unit))
    );
    assert!(
        units
            .iter()
            .all(|unit| !state.offensive.controllers.contains_key(unit))
    );
    state.advance_ticks(100);
    let reserve = state.reserve_formation(corps).unwrap();
    assert_eq!(reserve.owner, army);
    assert!(reserve.committed.is_empty());
    assert_eq!(
        reserve.state,
        crate::ReserveFormationState::Coherent,
        "{reserve:?}"
    );
    for unit in &units {
        assert_eq!(
            reserve.destinations.get(unit).copied(),
            state.unit(*unit).map(Unit::position)
        );
        assert_eq!(state.unit_duty(*unit).unwrap().controller, Some(corps));
    }
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: (-3..=3).map(|r| MicroHexCoord::new(3, r)).collect(),
    });
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(parent)) = result
    else {
        panic!("{result:?}");
    };
    use crate::{OffensiveExecutionAction as Action, OffensiveExecutionPhase as Execution};
    let execute = |s: &mut GameState, action| {
        assert_eq!(
            s.apply_command(&GameCommand::SetOffensiveExecution {
                issuing_faction: FactionId::SideA,
                plan_id: parent,
                action,
            }),
            CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::ExecutionChanged(
                parent
            ))
        );
    };
    let child = state.army_delegation(source).unwrap().child_objectives[&corps];
    let release = GameCommand::CommitReserveFormation {
        issuing_faction: FactionId::SideA,
        owner: army,
        formation: corps,
    };
    for paused in [false, true] {
        let mut deferred = state.clone();
        if paused {
            execute(&mut deferred, Action::Execute);
            execute(&mut deferred, Action::Pause);
        }
        let phase = deferred.offensive_plan(parent).unwrap().execution.phase;
        assert_eq!(
            deferred.apply_command(&release),
            CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(corps))
        );
        assert_eq!(
            deferred.offensive_plan(parent).unwrap().execution.phase,
            phase
        );
        assert_eq!(
            deferred.offensive_plan(child).unwrap().execution.phase,
            Execution::Planned,
            "parent {phase:?}"
        );
        assert!(
            units
                .iter()
                .all(|u| !deferred.offensive.controllers.contains_key(u))
        );
        execute(
            &mut deferred,
            if paused {
                Action::Resume
            } else {
                Action::Execute
            },
        );
        assert_eq!(
            deferred.offensive_plan(child).unwrap().execution.phase,
            Execution::Active
        );
        deferred.validate_combat_indexes().unwrap();
    }
    execute(&mut state, Action::Execute);
    // Mimic a deferred plan whose pinned primary no longer exists. Admission
    // must fail as a whole, preserving the physical staging and command duty.
    let mut blocked = state.clone();
    blocked
        .offensive
        .records
        .get_mut(&child)
        .unwrap()
        .source_component = Some(crate::FrontComponentId::new(u64::MAX));
    let before = blocked.clone();
    assert_eq!(
        blocked.apply_command(&release),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Rejected(
            crate::CommandHierarchyRejection::ChildOperationRejected
        ))
    );
    assert_eq!(blocked, before);
    assert_eq!(
        state.offensive_plan(child).unwrap().execution.phase,
        crate::OffensiveExecutionPhase::Planned
    );
    state.apply_command(&release);
    assert_eq!(
        state.offensive_plan(child).unwrap().execution.phase,
        crate::OffensiveExecutionPhase::Active,
        "{:?}",
        state.offensive_plan_status(child)
    );
    assert!(
        units
            .iter()
            .all(|u| state.reserve_authority_permits(corps, *u))
    );
    assert!(
        units
            .iter()
            .all(|u| !state.reserve_authority_permits(FormationId::new(100), *u))
    );
    assert!(
        state
            .offensive_plan(parent)
            .unwrap()
            .execution
            .participants
            .is_empty()
    );
}

#[test]
fn command_v13_critical_repair_reports_manual_exclusion_without_mutating_diagnostics() {
    let (mut state, source, plan) = ownership_fixture();
    let units = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect::<Vec<_>>();
    for unit in units {
        let position = state.unit(unit).unwrap().position();
        let target = MicroHexCoord::new(position.q() - 2, position.r());
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: unit,
            destination: target,
        });
    }
    state.process_offensive_executions();
    let reasons = state.critical_gap_diagnostics(source);
    assert!(!reasons.is_empty());
    assert!(
        reasons
            .iter()
            .any(|r| r.reasons.contains(&crate::GapRepairReason::ManualOrder)),
        "{reasons:?}"
    );
    let before = state.clone();
    let work = state.work_diagnostics();
    assert_eq!(state.critical_gap_diagnostics(source), reasons);
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
}

#[test]
fn command_v13_reserve_reintegrates_after_retained_emergency_without_churn() {
    let mut state = command_v13_scenario();
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        corps_id: owner, ..
    }) = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
    })
    else {
        panic!("reserve owner creation");
    };
    let formation = FormationId::new(115);
    state.apply_command(&GameCommand::SetReserveFormation {
        issuing_faction: FactionId::SideA,
        owner,
        formation,
        designated: true,
    });
    state.advance_ticks(100);
    let unit = *state
        .reserve_formation(formation)
        .unwrap()
        .participants
        .first()
        .unwrap();
    state.commit_reserve_unit(owner, unit);
    state.advance_ticks(23);
    assert!(
        state
            .reserve_formation(formation)
            .unwrap()
            .committed
            .contains(&unit)
    );
    state.advance_ticks(2);
    assert!(
        state
            .reserve_formation(formation)
            .unwrap()
            .committed
            .is_empty()
    );
    let reserve = state.reserve_formation(formation).unwrap().clone();
    state.advance_ticks(50);
    assert_eq!(state.reserve_formation(formation), Some(&reserve));
}

#[test]
fn command_v13_critical_offensive_safety_can_break_adhoc_coherent_reserve() {
    let (mut state, source, plan) = ownership_fixture();
    let mut definition = state.oob.definition().clone();
    let reserve = FormationId::new(70000);
    for record in &mut definition.formations {
        if record.id() == OWNER {
            *record = FormationRecord::new(
                OWNER,
                FormationKind::AdHocGroup,
                record.faction(),
                "Operational task force",
                None,
                0,
                None,
                record.hq_unit(),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        } else if [FormationId::new(14), FormationId::new(15)].contains(&record.id()) {
            *record = FormationRecord::new(
                record.id(),
                record.kind(),
                record.faction(),
                record.technical_label(),
                Some(reserve),
                record.display_slot(),
                record.unit(),
                None,
                true,
            );
        }
    }
    definition.formations.push(
        FormationRecord::new(
            reserve,
            FormationKind::AdHocGroup,
            FactionId::SideA,
            "Coherent reserve group",
            Some(OWNER),
            5,
            None,
            None,
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
        .with_command_host(OWNER),
    );
    state.install_order_of_battle(definition).unwrap();
    let result = state.apply_command(&GameCommand::SetReserveFormation {
        issuing_faction: FactionId::SideA,
        owner: OWNER,
        formation: reserve,
        designated: true,
    });
    assert!(
        matches!(
            result,
            CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(_))
        ),
        "{result:?}"
    );
    // Put the still-idle reserve member within the northern emergency's local radius.
    let unit = UnitId::new(5);
    let position = state.unit(unit).unwrap().position();
    for cell in position.line_to(MicroHexCoord::new(-1, 2)).skip(1) {
        let origin = state.unit(unit).unwrap().position();
        state
            .enter_unit_coordinate(unit, origin, cell, UnitEntryCause::OrdinaryMovement)
            .unwrap();
    }
    state.reconcile_pending_front_lines();
    state.process_offensive_executions();
    let package = state.reserve_formation(reserve).unwrap();
    assert_eq!(
        package.state,
        crate::ReserveFormationState::PartiallyCommitted,
        "{package:?}"
    );
    assert!(
        package
            .committed
            .iter()
            .all(|u| state.offensive.controllers.get(u) == Some(&plan))
    );
    assert!(
        state
            .frontage_coverage_observation(source)
            .unwrap()
            .windows
            .iter()
            .any(|w| w.incoming_power > 0)
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}
