//! Exercise the reported Free Play reinforcement through national admission.
use ech_core::MicroHexCoord;
use ech_sim::*;
use std::collections::BTreeSet;

fn army_with_orders(
    mut state: GameState,
) -> (
    GameState,
    CountryId,
    FormationId,
    Vec<FormationId>,
    FormationId,
    FrontLineOrderId,
) {
    let issuing_faction = FactionId::SideA;
    let country = state.unique_country_for_faction(issuing_faction).unwrap();
    let mut roots = state
        .independent_commands(country)
        .iter()
        .map(|r| r.formation)
        .collect::<Vec<_>>();
    let arriving = roots.remove(
        roots
            .iter()
            .position(|id| {
                state
                    .oob()
                    .formation(*id)
                    .unwrap()
                    .technical_label()
                    .contains("3rd Infantry")
            })
            .unwrap(),
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = state
        .apply_country_command(
            country,
            &GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations: roots,
            },
        )
        .unwrap()
    else {
        panic!("form Army")
    };
    assert_eq!(corps.len(), 2);
    assert_eq!(
        state
            .effective_operational_manoeuvre_battalion_ids(army)
            .len(),
        25
    );
    let source = defensive_line(&mut state, country, army);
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
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        panic!("{result:?}")
    };
    let result = state
        .apply_country_command(
            country,
            &GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action: OffensiveExecutionAction::Execute,
            },
        )
        .unwrap();
    assert_eq!(
        state.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Active,
        "{result:?}"
    );
    (state, country, army, corps, arriving, source)
}

fn defensive_line(
    state: &mut GameState,
    country: CountryId,
    army: FormationId,
) -> FrontLineOrderId {
    let issuing_faction = FactionId::SideA;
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
    source
}

fn load_free_play_v3() -> (GameState, RiverCrossings) {
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    (
        build_northern_italy_free_play(data.map, rivers.clone()).unwrap(),
        rivers,
    )
}

#[test]
#[ignore = "requires checked-in Northern Italy V3 package"]
fn free_play_v3_army_edit_preserves_active_attack_and_exact_corps_duties() {
    let (initial, rivers) = load_free_play_v3();
    let (mut state, country, _, _, _, source) = army_with_orders(initial);
    let issuing_faction = FactionId::SideA;
    let before = state.clone();
    let mut edges = before
        .front_line_order(source)
        .unwrap()
        .reference_edges()
        .to_vec();
    let friendly = MicroHexCoord::new(0, -4);
    edges.splice(
        ..0,
        [
            FrontLineEdge::new(friendly, MicroHexCoord::new(1, -5), HexDirection::NorthEast),
            FrontLineEdge::new(friendly, MicroHexCoord::new(1, -4), HexDirection::East),
        ],
    );
    let prior = before.army_delegation(source).unwrap();
    let work = state.work_diagnostics();
    assert_eq!(
        state.check_front_line_edit(issuing_faction, source, &edges),
        Ok(())
    );
    assert_eq!(state.work_diagnostics(), work);
    assert!(state == before);
    let result = state
        .apply_country_command(
            country,
            &GameCommand::ReplaceFrontLineGeometry {
                issuing_faction,
                order_id: source,
                edges: edges.clone(),
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { order_id, .. }) if order_id == source),
        "{result:?}"
    );
    let work = state.work_diagnostics().since(work);
    let after = state.army_delegation(source).unwrap();
    assert_eq!(prior.children, after.children);
    assert_eq!(prior.child_objectives, after.child_objectives);
    assert!(before.offensive_plans().eq(state.offensive_plans()));
    let audit = state.army_frontage_audit(source).unwrap();
    assert_eq!(audit.status, ArmyFrontageStatus::Complete);
    assert_eq!(
        audit
            .sectors
            .iter()
            .flat_map(|s| s.edges.iter().copied())
            .collect::<Vec<_>>(),
        edges
    );
    let mut units = BTreeSet::new();
    for sector in &audit.sectors {
        let line = state.front_line_order(sector.source).unwrap();
        let old = before.front_line_order(sector.source).unwrap();
        assert_eq!(
            line.participating_formations(),
            old.participating_formations()
        );
        assert_eq!(line.participation_revision(), old.participation_revision());
        assert_eq!(line.deployment().unit_ids(), old.deployment().unit_ids());
        state.validate_frontage_topology(sector.source).unwrap();
        for &id in line.deployment().unit_ids() {
            assert!(units.insert(id));
            assert_eq!(state.unit_duty(id).unwrap().source, Some(sector.source));
        }
        println!(
            "Corps {:?}, {} edges, {} participants, {} coverage gaps, {} critical",
            sector.corps,
            sector.edges.len(),
            line.deployment().unit_ids().len(),
            sector.coverage_gaps,
            sector.critical_gaps
        );
    }
    println!(
        "V3 edit {} edges / {} units / {} projections / {} reconciliations",
        edges.len(),
        units.len(),
        work.front_line_projections,
        work.front_line_reconciliations
    );
    assert_eq!(units.len(), 25);
    assert_continuation(state, &rivers);
}

#[test]
#[ignore = "requires checked-in Northern Italy V3 package"]
fn free_play_v3_reinforcement() {
    let (initial, rivers) = load_free_play_v3();
    let (state, country, army, corps, arriving, source) = army_with_orders(initial);
    let arriving_units = state.effective_operational_manoeuvre_battalion_ids(arriving);
    assert_eq!(arriving_units.len(), 9);
    assert_eq!(state.independent_commands(country)[0].blocked, None);
    assert_eq!(
        state.preview_command_transfer(country, &[arriving], Some(army)),
        Err(CommandAssignmentRejection::InvalidEchelon)
    );
    let candidates = state.country_command_parents(country, arriving);
    assert_eq!(candidates.len(), 2);
    for corps_id in corps {
        assert!(candidates.contains(&corps_id));
        let command = state
            .preview_command_transfer(country, &[arriving], Some(corps_id))
            .unwrap();
        let mut assigned = state.clone();
        let admission = assigned.apply_country_command(country, &command).unwrap();
        assert!(
            matches!(
                admission,
                CommandResult::CommandAssignment(CommandAssignmentResult::Transferred { .. })
            ),
            "{admission:?}"
        );
        let line = state.front_line_order_for_formation(corps_id).unwrap().id();
        assert_eq!(assigned.reinforcement_front(arriving), Some(line));
        assert_eq!(
            assigned
                .effective_operational_manoeuvre_battalion_ids(army)
                .len(),
            34
        );
        assert_eq!(
            assigned.army_delegation(source),
            state.army_delegation(source)
        );
        assert!(assigned.front_line_orders().eq(state.front_line_orders()));
        assert!(assigned.offensive_plans().eq(state.offensive_plans()));
        assert_eq!(
            assigned.defensive_operation(line),
            state.defensive_operation(line)
        );
        assert!(assigned.units().eq(state.units()));
        assert!(assigned.orders().eq(state.orders()));
        assert_eq!(assigned.personnel_state(), state.personnel_state());
        for id in &arriving_units {
            assert_eq!(assigned.unit_duty(*id), state.unit_duty(*id));
        }
        assert_eq!(
            assigned.apply_country_command(country, &command).unwrap(),
            CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
                CommandAssignmentRejection::StaleMembership
            ))
        );
        let mut reloaded = FrozenSimulation::capture(&assigned)
            .unwrap()
            .restore_with_supply_environment(
                state.map().clone(),
                rivers.clone(),
                free_play_supply_config(),
            )
            .unwrap();
        assert!(assigned == reloaded);
        for _ in 0..12 {
            assigned.advance_one_tick();
            reloaded.advance_one_tick();
            assert!(assigned == reloaded);
            assert_eq!(assigned.reinforcement_front(arriving), Some(line));
            for &id in &arriving_units {
                assert!(assigned.unit_duty(id).unwrap().source.is_none());
                assert!(
                    !assigned
                        .defensive_operation(line)
                        .unwrap()
                        .participants
                        .contains(&id)
                );
                assert!(assigned.offensive_plans().all(|p| {
                    p.execution
                        .participants
                        .iter()
                        .all(|part| part.unit_id != id)
                }));
            }
        }
        let plans = assigned.offensive_plans().cloned().collect::<Vec<_>>();
        let join = GameCommand::SetFrontLineParticipation {
            issuing_faction: FactionId::SideA,
            order_id: line,
            formation: arriving,
            participating: true,
        };
        let result = assigned.apply_country_command(country, &join).unwrap();
        assert!(
            matches!(
                result,
                CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet {
                    participating: true,
                    ..
                })
            ),
            "{result:?}"
        );
        assert!(assigned.reinforcement_front(arriving).is_none());
        assert!(
            assigned
                .front_line_order(line)
                .unwrap()
                .participating_formations()
                .contains(&arriving)
        );
        for plan in &plans {
            assert_eq!(
                assigned
                    .offensive_plan(plan.id)
                    .unwrap()
                    .execution
                    .participants,
                plan.execution.participants
            );
        }
        let mut legacy = state.clone();
        let result = legacy
            .apply_country_command(
                country,
                &GameCommand::AssignFormation {
                    issuing_faction: FactionId::SideA,
                    formation: arriving,
                    parent: corps_id,
                    expected_membership_revision: state.operational_membership_revision(),
                },
            )
            .unwrap();
        assert!(matches!(
            result,
            CommandResult::CommandAssignment(CommandAssignmentResult::Assigned { .. })
        ));
        assert!(legacy.front_line_orders().eq(state.front_line_orders()));
    }
}

/// Issue the same country-owned command as the organisation window. No tick
/// separates preview and admission, so all physical and economic state must match.
fn handoff(
    state: &mut GameState,
    country: CountryId,
    formation: FormationId,
    action: HandoffAction,
) {
    let before = state.clone();
    let preview = state
        .preview_handoff(country, &[formation], action)
        .unwrap();
    state.reset_work_diagnostics();
    let start = std::time::Instant::now();
    for _ in 0..32 {
        assert_eq!(
            state
                .preview_handoff(country, &[formation], action)
                .unwrap(),
            preview
        );
    }
    let reviews = start.elapsed();
    let work = state.work_diagnostics();
    assert_eq!(work.front_topology_rebuilds, 0);
    assert_eq!(work.command_summary_units, 0);
    assert_eq!(work.defensive_reconsiderations, 0);
    assert!(*state == before, "preview changed simulation state");
    let command = preview.command();
    state.reset_work_diagnostics();
    let start = std::time::Instant::now();
    let result = state.apply_country_command(country, &command).unwrap();
    let elapsed = start.elapsed();
    let work = state.work_diagnostics();
    println!(
        "Handoff {action:?} selected={} reviews32_us={} admission_us={} command_units={} summary_children={} topology_rebuilds={} coverage_evaluations={}",
        preview.battalions,
        reviews.as_micros(),
        elapsed.as_micros(),
        work.command_summary_units,
        work.command_summary_children,
        work.front_topology_rebuilds,
        work.coverage_evaluations
    );
    assert!(
        matches!(result, CommandResult::Handoff(HandoffResult::Completed(_))),
        "{result:?}"
    );
    assert!(state.units().eq(before.units()));
    assert_eq!(state.personnel_state(), before.personnel_state());
    assert_eq!(state.supply_state(), before.supply_state());
    assert_eq!(state.country(country), before.country(country));
    for unit in state.units() {
        assert_eq!(
            state.unit_country(unit.id()),
            before.unit_country(unit.id())
        );
    }
    state.validate_combat_indexes().unwrap();
    let mut deployed = BTreeSet::new();
    for line in state.front_line_orders() {
        for &id in line.deployment().unit_ids() {
            assert!(deployed.insert(id), "two deployment owners for {id:?}");
            assert_eq!(state.unit_duty(id).unwrap().source, Some(line.id()));
        }
    }
    let mut attacking = BTreeSet::new();
    for plan in state
        .offensive_plans()
        .filter(|p| p.execution.phase == OffensiveExecutionPhase::Active)
    {
        for participant in plan
            .execution
            .participants
            .iter()
            .filter(|p| p.status != OffensiveParticipantStatus::Removed)
        {
            let id = participant.unit_id;
            assert!(attacking.insert(id), "two active attack lanes for {id:?}");
            let duty = state.unit_duty(id).unwrap();
            assert_eq!(duty.offensive, Some(plan.id));
            assert_eq!(duty.source, Some(plan.source));
            assert_eq!(duty.controller, Some(plan.owner));
        }
    }
}

fn assert_continuation(mut state: GameState, rivers: &RiverCrossings) {
    let mut restored = FrozenSimulation::capture(&state)
        .unwrap()
        .restore_with_supply_environment(
            state.map().clone(),
            rivers.clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(restored == state);
    for _ in 0..4 {
        restored.advance_one_tick();
        state.advance_one_tick();
        assert!(restored == state);
    }
}

#[test]
#[ignore = "requires checked-in Northern Italy V3 package"]
fn free_play_v3_handoff_reinforce_join_withdraw_and_transfer_division() {
    let (initial, rivers) = load_free_play_v3();
    let (mut state, country, army, corps, division, source) = army_with_orders(initial);
    let [first, second] = corps.as_slice() else {
        panic!("expected two Corps")
    };
    let original = state.army_delegation(source).unwrap().clone();
    let line = original.children[first];
    let child = original.child_objectives[first];
    let other = original.child_objectives[second];
    let master = original.offensive.unwrap();
    let initial_state = state.clone();
    let soldiers = state.effective_operational_manoeuvre_battalion_ids(division);
    assert_eq!(soldiers.len(), 9);
    let parent = |game: &GameState| {
        game.oob()
            .effective_parent(division, game.clock().elapsed())
            .map(FormationRecord::id)
    };
    let counts = |game: &GameState| {
        let duties = game.operation_participation(division);
        (duties.frontage, duties.defensive, duties.offensive)
    };

    // A. Hierarchy and explicit operational admission remain separate.
    handoff(
        &mut state,
        country,
        division,
        HandoffAction::ReportTo(*first),
    );
    assert_eq!(parent(&state), Some(*first));
    assert_eq!(
        state
            .effective_operational_manoeuvre_battalion_ids(army)
            .len(),
        34
    );
    assert_eq!(counts(&state), (0, 0, 0));
    assert!(state.offensive_plans().eq(initial_state.offensive_plans()));
    handoff(&mut state, country, division, HandoffAction::Join(line));
    assert_eq!(counts(&state), (9, 9, 9));
    for &id in &soldiers {
        let duty = state.unit_duty(id).unwrap();
        assert_eq!(
            (duty.controller, duty.source, duty.offensive),
            (Some(*first), Some(line), Some(child))
        );
        assert!(
            state
                .defensive_operation(line)
                .unwrap()
                .participants
                .contains(&id)
        );
    }
    assert_continuation(state.clone(), &rivers);

    // A live transfer does both releases in a single reviewed generation.
    let mut live = state.clone();
    handoff(
        &mut live,
        country,
        division,
        HandoffAction::ReportTo(*second),
    );
    assert_eq!(parent(&live), Some(*second));
    assert_eq!(counts(&live), (0, 0, 0));
    assert_eq!(live.offensive_plan(other), state.offensive_plan(other));
    assert_eq!(live.offensive_plan(master), state.offensive_plan(master));
    assert_continuation(live, &rivers);

    // E. Only this Division relinquishes duties. Both Army attack lanes survive.
    handoff(&mut state, country, division, HandoffAction::Withdraw(line));
    assert_eq!(parent(&state), Some(*first));
    assert_eq!(counts(&state), (0, 0, 0));
    assert!(soldiers.iter().all(|&id| {
        let duty = state.unit_duty(id).unwrap();
        duty.source.is_none()
            && duty.offensive.is_none()
            && !state
                .defensive_operation(line)
                .unwrap()
                .participants
                .contains(&id)
    }));
    assert_eq!(
        state.army_delegation(source).unwrap().child_objectives,
        original.child_objectives
    );
    assert_eq!(
        state.offensive_plan(child).unwrap().execution.phase,
        OffensiveExecutionPhase::Active
    );
    assert_eq!(
        state.offensive_plan(master),
        initial_state.offensive_plan(master)
    );
    assert_eq!(
        state.offensive_plan(other),
        initial_state.offensive_plan(other)
    );

    // B. Reparenting a released Division preserves its units and both operations.
    let before_transfer = state.clone();
    handoff(
        &mut state,
        country,
        division,
        HandoffAction::ReportTo(*second),
    );
    assert_eq!(parent(&state), Some(*second));
    assert_eq!(counts(&state), (0, 0, 0));
    assert!(
        state
            .offensive_plans()
            .eq(before_transfer.offensive_plans())
    );
    let former = state.effective_operational_manoeuvre_battalion_ids(*first);
    let current = state.effective_operational_manoeuvre_battalion_ids(*second);
    assert_eq!(former.len() + current.len(), 34);
    for id in soldiers {
        assert!(!former.contains(&id) && current.contains(&id));
        assert_eq!(state.unit_country(id), Some(country));
        assert_eq!(state.unit(id), initial_state.unit(id));
    }
    assert_continuation(state, &rivers);
}

#[test]
#[ignore = "requires checked-in Northern Italy V3 package"]
fn free_play_v3_handoff_admit_and_release_delegated_corps() {
    let (mut state, rivers) = load_free_play_v3();
    let issuing_faction = FactionId::SideA;
    let country = state.unique_country_for_faction(issuing_faction).unwrap();
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = state
        .apply_country_command(
            country,
            &GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations: [110, 112, 115].map(FormationId::new).to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("form Army")
    };
    let source = defensive_line(&mut state, country, army);
    let original = state.army_delegation(source).unwrap().clone();
    let master = state.front_line_order(source).unwrap().clone();
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = state
        .apply_country_command(
            country,
            &GameCommand::CreateCorps {
                issuing_faction,
                subordinate_formations: [130, 140].map(FormationId::new).to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("create incoming Corps")
    };

    // G. The Army front remains the sole source of the exact contiguous scopes.
    handoff(&mut state, country, corps_id, HandoffAction::ReportTo(army));
    assert_eq!(state.army_delegation(source), Some(&original));
    assert!(state.front_line_order_for_formation(corps_id).is_none());
    let check = |game: &GameState| {
        assert_eq!(game.front_line_order(source), Some(&master));
        assert!(master.deployment().unit_ids().is_empty());
        let audit = game.army_frontage_audit(source).unwrap();
        assert_eq!(audit.status, ArmyFrontageStatus::Complete);
        assert!(audit.overlaps.is_empty() && audit.delegation_gaps.is_empty());
        assert_eq!(
            audit
                .sectors
                .iter()
                .flat_map(|s| s.edges.iter().copied())
                .collect::<Vec<_>>(),
            game.committed_frontage_topology(source)
                .unwrap()
                .primary_component()
                .unwrap()
                .edges
        );
        for sector in audit.sectors {
            game.validate_frontage_topology(sector.source).unwrap();
        }
    };
    handoff(&mut state, country, corps_id, HandoffAction::Join(source));
    check(&state);
    let delegation = state.army_delegation(source).unwrap();
    assert_eq!(delegation.children.len(), original.children.len() + 1);
    let extra = delegation.children[&corps_id];
    let units = state.effective_operational_manoeuvre_battalion_ids(corps_id);
    assert!(!units.is_empty());
    assert_eq!(
        state.operation_participation(corps_id).frontage,
        units.len()
    );
    for &id in &units {
        assert_eq!(state.unit_duty(id).unwrap().source, Some(extra));
    }
    assert_continuation(state.clone(), &rivers);
    handoff(
        &mut state,
        country,
        corps_id,
        HandoffAction::Withdraw(source),
    );
    check(&state);
    assert_eq!(
        state.army_delegation(source).unwrap().children,
        original.children
    );
    assert!(state.front_line_order(extra).is_none());
    assert!(state.defensive_operation(extra).is_none());
    assert_eq!(state.operation_participation(corps_id).frontage, 0);
    assert!(
        units
            .iter()
            .all(|&id| state.unit_duty(id).unwrap().source.is_none())
    );
    assert_continuation(state, &rivers);
}
