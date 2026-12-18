//! Exercise the reported Free Play reinforcement through national admission.
use ech_core::MicroHexCoord;
use ech_sim::*;
use std::collections::BTreeSet;

#[path = "command_reinforcement/split.rs"]
mod split;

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

/// Mirror the opt-in native route. Global cell 9654050 is the V3 Milan
/// anchor at (10, -3). Neither side receives a scripted movement order.
#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn free_play_milan_progress() {
    use OffensiveExecutionAction::{Execute, Pause, Resume};
    use OffensivePlanCommandResult as Result;
    let (mut game, _) = load_free_play_v3();
    let issuing_faction = FactionId::SideA;
    let actor = game.unique_country_for_faction(issuing_faction).unwrap();
    let issue =
        |state: &mut GameState, command| state.apply_country_command(actor, &command).unwrap();
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = issue(
        &mut game,
        GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations: [110, 112, 115, 130].map(FormationId::new).to_vec(),
        },
    ) else {
        panic!("Army creation")
    };
    assert_eq!(corps.len(), 2);
    let edges = (-6..=1)
        .flat_map(|r| {
            let home = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(home, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(home, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = issue(
        &mut game,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction,
            commanding_formation: army,
            edges,
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    let result = issue(
        &mut game,
        GameCommand::CreateOffensivePlan {
            issuing_faction,
            source,
            objective_cells: (-6..=-3).map(|r| MicroHexCoord::new(10, r)).collect(),
        },
    );
    let CommandResult::OffensivePlan(Result::Created(plan_id)) = result else {
        panic!("{result:?}")
    };
    assert_eq!(
        issue(
            &mut game,
            GameCommand::SetOffensivePosture {
                issuing_faction,
                plan_id,
                posture: OffensivePosture::Aggressive
            }
        ),
        CommandResult::OffensivePlan(Result::PostureChanged(plan_id))
    );
    assert_eq!(
        issue(
            &mut game,
            GameCommand::SetOffensiveReservePolicy {
                issuing_faction,
                plan_id,
                policy: OffensiveReservePolicy::Percent10
            }
        ),
        CommandResult::OffensivePlan(Result::PolicyChanged(plan_id))
    );
    let action = |game: &mut GameState, action| {
        assert_eq!(
            issue(
                game,
                GameCommand::SetOffensiveExecution {
                    issuing_faction,
                    plan_id,
                    action
                }
            ),
            CommandResult::OffensivePlan(Result::ExecutionChanged(plan_id))
        );
    };
    let lanes = game
        .army_delegation(source)
        .unwrap()
        .child_objectives
        .clone();
    assert_eq!(lanes.len(), 2);
    assert_eq!(
        game.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Planned
    );
    let planned = game.operational_progress(plan_id).unwrap();
    assert_eq!(planned.reason, ProgressReason::Planned);
    assert_eq!(planned.participants, 0);
    action(&mut game, Execute);
    let mut roster = BTreeSet::new();
    for (child, &plan) in &lanes {
        let p = game.offensive_plan(plan).unwrap();
        assert_eq!(p.owner, *child);
        assert_eq!(p.execution.phase, OffensiveExecutionPhase::Active);
        assert!(!p.execution.participants.is_empty());
        for u in &p.execution.participants {
            assert!(roster.insert(u.unit_id));
        }
        println!(
            "Corps {child:?} source {:?}, plan {plan} with {} admitted",
            p.source,
            p.execution.participants.len()
        );
    }
    assert!(
        game.offensive_plan(plan_id)
            .unwrap()
            .execution
            .participants
            .is_empty()
    );
    assert_eq!(roster.len(), 25);
    let admitted = game.operational_progress(plan_id).unwrap();
    assert_eq!((admitted.participants, admitted.active_lanes), (25, 2));
    assert!(
        roster.is_subset(
            &game
                .offensive_execution_affected_units(plan_id)
                .into_iter()
                .collect()
        )
    );
    let mut positions = roster
        .iter()
        .map(|&id| game.unit(id).unwrap().position())
        .collect::<Vec<_>>();
    let mut steps = 0;
    let mut control = game.control_revision();
    let mut captures = 0;
    let mut battles = 0;
    let mut reprojections = 0;
    let generations = |game: &GameState| {
        lanes
            .values()
            .map(|&id| {
                game.front_line_effective_generation(game.offensive_plan(id).unwrap().source)
            })
            .collect::<Vec<_>>()
    };
    let mut previous = generations(&game);
    let mut checkpoint = None;
    let mut at_split = None;
    for tick in 1..=384 {
        game.advance_one_tick();
        for (&id, at) in roster.iter().zip(&mut positions) {
            let next = game.unit(id).unwrap().position();
            steps += usize::from(*at != next);
            *at = next;
        }
        if tick == 4 {
            action(&mut game, Pause);
            assert_eq!(
                game.operational_progress(plan_id).unwrap().reason,
                ProgressReason::Paused
            );
            assert!(
                lanes
                    .values()
                    .all(|&id| game.offensive_plan(id).unwrap().execution.phase
                        == OffensiveExecutionPhase::Paused)
            );
            action(&mut game, Resume);
        }
        let new_contact = game.combats().len() > battles;
        let gained = game.control_revision() != control;
        let next = generations(&game);
        reprojections += usize::from(previous != next);
        previous = next;
        captures += usize::from(gained);
        battles = game.combats().len();
        control = game.control_revision();
        if tick == 102 {
            let topology = game.committed_frontage_topology(source).unwrap();
            let audit = game.army_frontage_audit(source).unwrap();
            assert_eq!(audit.status, ArmyFrontageStatus::Complete);
            assert_eq!(topology.generation, 14);
            let report = game.operational_progress(plan_id).unwrap();
            assert_eq!((report.active_lanes, report.participants), (2, 25));
            assert!(report.moving > 0 && report.engaged > 0);
            split::assert_split(&game, source, &roster);
            checkpoint = Some(split::save(&game));
            at_split = Some((steps, captures, battles));
        }
        if matches!(tick, 1 | 4 | 32 | 64 | 96 | 102 | 103 | 192 | 384) || gained || new_contact {
            let work = game.work_diagnostics();
            let report = game.operational_progress(plan_id).unwrap();
            assert_eq!(game.work_diagnostics(), work);
            println!("  progress={report:?}");
            if new_contact {
                assert_eq!(report.reason, ProgressReason::Combat);
            }
            let orders = roster
                .iter()
                .filter(|&&id| game.order(id).is_some_and(|o| o.status().is_active()))
                .count();
            println!(
                "tick={tick} steps={steps} orders={orders} battles={battles} control_changes={captures} reprojections={reprojections}"
            );
            println!(
                "  Army phase {:?} audit {:?} topology {:?}",
                game.offensive_plan(plan_id).unwrap().execution.phase,
                game.army_frontage_audit(source).map(|a| a.status),
                game.committed_frontage_topology(source).map(|t| (
                    t.generation,
                    t.primary,
                    t.components
                        .iter()
                        .map(|c| (c.id, c.edges.len(), c.kind))
                        .collect::<Vec<_>>(),
                    t.unresolved
                ))
            );
            for &id in lanes.values() {
                let p = game.offensive_plan(id).unwrap();
                let topo = game.committed_frontage_topology(p.source);
                let parts = topo.map(|t| {
                    (
                        t.generation,
                        t.primary,
                        t.components
                            .iter()
                            .map(|c| (c.id, c.edges.len()))
                            .collect::<Vec<_>>(),
                    )
                });
                println!(
                    "  plan={id} phase={:?} source={:?} status={:?} committed={parts:?} suspended={:?} failed={:?} recovery={:?}",
                    p.execution.phase,
                    p.source_component,
                    game.offensive_plan_status(id),
                    p.execution.suspended,
                    p.execution.failed_contacts,
                    p.execution.reorganisation
                );
            }
        }
    }
    for combat in game.combats() {
        println!(
            "contact {} at {:?} ended {:?}, advances {:?}",
            combat.started_at(),
            combat.target(),
            combat.completion_reason(),
            combat.advanced_attackers()
        );
    }
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    assert!(steps > 0 && battles > 0 && captures > 0 && reprojections > 0);
    assert!(game.combats().any(|c| !c.advanced_attackers().is_empty()));
    let (early_steps, early_captures, early_battles) = at_split.unwrap();
    assert!(steps > early_steps && captures > early_captures && battles > early_battles);
    let current = game.operational_progress(plan_id).unwrap();
    assert_eq!(current.primary, Some(FrontComponentId::new(1)));
    assert_eq!(current.active_lanes, 2);
    assert!(current.held > 0 && current.held < current.objectives);
    assert_eq!(current.reason, ProgressReason::Stalled);
    assert!(current.failed_contacts > 0 && current.capacity_blocks > 0);
    assert_eq!(
        game.army_delegation(source).unwrap().child_objectives,
        lanes
    );
    split::compare_in_new_process(&game, checkpoint.unwrap());

    // Keep the same Army and its continuing lanes. Let the player turn off
    // production and recover using the ordinary national ledger.
    for (assigned, ticks) in [(0, 2208), (4, 864)] {
        assert_eq!(
            issue(
                &mut game,
                GameCommand::SetSupplyFactories {
                    issuing_faction,
                    assigned
                }
            ),
            CommandResult::SupplyFactories(AllocationResult::Applied(assigned))
        );
        game.advance_ticks(ticks);
        let report = game.operational_progress(plan_id).unwrap();
        println!(
            "factories={assigned} tick={} stock={}/{} low={} disconnected={}",
            game.clock().elapsed(),
            report.stock,
            report.capacity,
            report.low_supply,
            report.unconnected
        );
        if assigned == 0 {
            assert!(report.low_supply > 0);
        } else {
            assert!(report.stock * 2 > report.capacity);
        }
    }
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

/// Combined authority and conservation run using the ordinary opening roster.
#[test]
#[ignore = "requires checked-in Northern Italy V3 package"]
fn sustainability_live_army() {
    let (initial, rivers) = load_free_play_v3();
    let (mut game, country, army, corps, division, source) = army_with_orders(initial);
    let [first, second] = corps.as_slice() else {
        panic!("two Army lanes")
    };
    let (first, second) = (*first, *second);
    let line = game.army_delegation(source).unwrap().children[&first];
    let issuing_faction = FactionId::SideA;
    handoff(&mut game, country, division, HandoffAction::ReportTo(first));
    assert_eq!(game.operation_participation(division).offensive, 0);
    handoff(&mut game, country, division, HandoffAction::Join(line));
    assert_eq!(game.operation_participation(division).offensive, 9);
    let issue = |s: &mut GameState, command| s.apply_country_command(country, &command).unwrap();
    for command in [
        GameCommand::SetReserveFormation {
            issuing_faction,
            owner: first,
            formation: division,
            designated: true,
        },
        GameCommand::CommitReserveFormation {
            issuing_faction,
            owner: first,
            formation: division,
        },
    ] {
        assert_eq!(
            issue(&mut game, command),
            CommandResult::ReserveFormation(ReserveFormationResult::Updated(division))
        );
    }
    assert_eq!(
        game.preview_handoff(country, &[division], HandoffAction::Withdraw(line)),
        Err(HandoffRejection::Reserve)
    );
    assert_eq!(
        issue(
            &mut game,
            GameCommand::SetReserveFormation {
                issuing_faction,
                owner: first,
                formation: division,
                designated: false
            }
        ),
        CommandResult::ReserveFormation(ReserveFormationResult::Removed(division))
    );
    handoff(&mut game, country, division, HandoffAction::Withdraw(line));
    let hq = game.oob().formation(division).unwrap().hq_unit().unwrap();
    let at = game.unit(hq).unwrap().position();
    let relocation = (0..=2)
        .flat_map(|r| at.checked_ring(r).unwrap())
        .find_map(|hq_destination| {
            game.preview_formation_relocation(RelocationRequest {
                issuing_faction,
                formation: division,
                hq_destination,
                facing: HexDirection::East,
            })
            .ok()
            .filter(|p| p.participants.iter().any(|u| u.origin != u.destination))
        })
        .unwrap();
    assert!(matches!(
        issue(
            &mut game,
            GameCommand::RepositionFormation {
                preview: Box::new(relocation)
            }
        ),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    let request = game
        .preview_handoff(country, &[division], HandoffAction::ReportTo(second))
        .unwrap();
    let CommandResult::Handoff(HandoffResult::Pending(ticket, HandoffWait::Relocation)) =
        issue(&mut game, request.command())
    else {
        panic!("pending relocation")
    };
    for (formation, policy) in [
        (first, CommanderPolicy::assisted()),
        (
            second,
            CommanderPolicy {
                mode: CommanderMode::Delegated,
                permissions: CommanderPermissions {
                    manage_operations: true,
                    suspend: true,
                    resume: true,
                    commit_reserves: true,
                    request_support: true,
                },
            },
        ),
    ] {
        assert_eq!(
            issue(
                &mut game,
                GameCommand::SetCommanderPolicy {
                    issuing_faction,
                    formation,
                    policy
                }
            ),
            CommandResult::Intelligence(IntelligenceResult::Configured)
        );
    }
    let checkpoint = |game: &GameState| {
        let frozen = FrozenSimulation::capture(game).unwrap();
        let metadata = SaveMetadata {
            name: "Sustainability".into(),
            scenario: FREE_PLAY_SCENARIO_ID.into(),
            map_fingerprint: frozen.map_fingerprint().into(),
            content_fingerprint: free_play_content_fingerprint(),
            player_faction: Some(issuing_faction),
            objective_demo: None,
        };
        let bytes = encode_save(&metadata, &frozen).unwrap();
        let start = std::time::Instant::now();
        let restored = decode_save(&bytes)
            .unwrap()
            .1
            .restore_with_supply_environment(
                game.map().clone(),
                rivers.clone(),
                free_play_supply_config(),
            )
            .unwrap();
        println!(
            "tick={} bytes={} load_us={} pending={} intelligence={:?}",
            game.clock().elapsed(),
            bytes.len(),
            start.elapsed().as_micros(),
            game.pending_handoffs().count(),
            game.intelligence_diagnostics()
        );
        assert!(game == &restored);
        restored
    };
    assert_eq!(game.pending_handoffs().count(), 1);
    let mut restored = checkpoint(&game);
    let roster = |s: &GameState| {
        s.units()
            .map(|u| (u.id(), s.unit_country(u.id())))
            .collect::<Vec<_>>()
    };
    let opening = roster(&game);
    let officers = game
        .command_personnel_state()
        .officers()
        .map(|o| (o.id, o.faction, o.name.clone()))
        .collect::<Vec<_>>();
    let formations = game
        .oob()
        .formations()
        .map(FormationRecord::id)
        .collect::<BTreeSet<_>>();
    let mut timings = Vec::new();
    let mut consumed = 0_u64;
    let mut observed_demand = 0_u64;
    let mut moved = 0;
    let mut recommendations = 0;
    let mut last_decision = None;
    let mut positions = game.units().map(|u| u.position()).collect::<Vec<_>>();
    let mut peak = 0;
    let mut combat_ticks = 0;
    let mut changes = 0;
    let mut requests = 0;
    for tick in 1..=2880 {
        // Explicit player orders for the opposing side provide repeated contact.
        if matches!(tick, 1 | 385 | 769 | 1153 | 1537 | 1921 | 2305 | 2689) {
            let side = FactionId::SideB;
            let b = game.unique_country_for_faction(side).unwrap();
            let ids = game
                .units()
                .filter(|u| u.faction() == side && u.role() == UnitRole::Battalion && u.is_on_map())
                .map(|u| u.id())
                .collect();
            let command = GameCommand::IssueGroupAreaAdvance {
                unit_ids: ids,
                target: MicroHexCoord::new(-3, -1),
                append: false,
            };
            let result = game.apply_country_command(b, &command).unwrap();
            assert_eq!(restored.apply_country_command(b, &command).unwrap(), result);
            assert!(matches!(result, CommandResult::GroupAreaAdvance(_)));
        }
        let start = std::time::Instant::now();
        let a = game.advance_one_tick_detailed();
        if tick > 96 {
            timings.push(start.elapsed().as_nanos());
        }
        for (previous, u) in positions.iter_mut().zip(game.units()) {
            moved += usize::from(*previous != u.position());
            *previous = u.position();
            if tick % 4 == 0
                && game.unit_country(u.id()) == Some(country)
                && let Some(status) = game.unit_supply_status(u.id())
            {
                consumed += u64::from(status.last_consumed);
                observed_demand += u64::from(status.last_demand);
            }
        }
        if let Some(decision) = game.commander_decision(first)
            && decision.can_dismiss()
            && last_decision != Some(decision.id)
        {
            recommendations += 1;
            last_decision = Some(decision.id);
        }
        assert_eq!(a, restored.advance_one_tick_detailed());
        game.validate_combat_indexes().unwrap();
        combat_ticks += usize::from(game.combats().len() > 0);
        changes += a.changed_units().len();
        requests = requests.max(game.intelligence_diagnostics().requests);
        let p = game.production_report(country).unwrap();
        peak = peak.max(p.recent.delivered);
        let c = game.country(country).unwrap();
        assert_eq!(
            32000 + p.total_produced,
            c.national_supply + c.delivered_supply()
        );
        if matches!(tick, 96 | 384 | 1440 | 2880) {
            assert!(game == restored);
            assert_eq!(opening, roster(&game));
            assert_eq!(
                formations,
                game.oob().formations().map(FormationRecord::id).collect()
            );
            for (id, faction, name) in &officers {
                let current = game.command_personnel_state().officer(*id).unwrap();
                assert_eq!((current.faction, &current.name), (*faction, name));
            }
            println!(
                "movement={moved} recommendations={recommendations} consumed={consumed} demand_samples={observed_demand} sources={:?}",
                game.supply_sources_status().collect::<Vec<_>>()
            );
            // Checkpoint restore validates country, personnel and commander invariants.
            println!(
                "army={army:?} handoff={:?} combat_ticks={combat_ticks} changed={changes} losses={} pools={:?} delivered={} stock={} peak={peak} max_requests={requests} recent={:?}",
                game.handoff(ticket).map(|r| &r.status),
                game.country_personnel_losses(country),
                game.country_personnel_pools(country),
                c.delivered_supply(),
                c.national_supply,
                p.recent
            );
            restored = checkpoint(&game);
        }
    }
    timings.sort_unstable();
    println!(
        "warm_ticks=96 median_ns={} p95_ns={} samples={}",
        timings[timings.len() / 2],
        timings[timings.len() * 95 / 100],
        timings.len()
    );
    assert!(game.intelligence_diagnostics().submissions > 0 && requests > 0);
    assert!(moved > 0 && consumed > 0 && recommendations > 0);
    assert_eq!(
        game.handoff(ticket).map(|r| &r.status),
        Some(&HandoffStatus::Rejected(HandoffRejection::Expired))
    );
    assert!(observed_demand > consumed);
    let closing_local: u64 = game
        .units()
        .filter(|u| game.unit_country(u.id()) == Some(country))
        .map(|u| u64::from(game.unit_supply_status(u.id()).unwrap().stock))
        .sum();
    assert_eq!(
        4280 + game.country(country).unwrap().delivered_supply(),
        closing_local + consumed
    );
    assert!(peak > 2400 && combat_ticks > 0 && game.country_personnel_losses(country) > 0);
    assert_eq!(game.pending_handoffs().count(), 0);
}

#[test]
#[ignore = "requires checked-in Northern Italy V3 package"]
fn free_play_v3_rapid_assignment_both_countries_preserves_accepted_operations() {
    let (initial, rivers) = load_free_play_v3();
    let (mut state, country_a, army_a, corps_a, division_a, _) = army_with_orders(initial);
    let country_b = state.unique_country_for_faction(FactionId::SideB).unwrap();
    let mut roots = state
        .independent_commands(country_b)
        .iter()
        .map(|row| row.formation)
        .collect::<Vec<_>>();
    let division_b = roots.remove(
        roots
            .iter()
            .position(|&id| state.oob().formation(id).unwrap().kind() == FormationKind::Division)
            .unwrap(),
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created {
        army: army_b,
        corps: corps_b,
        ..
    }) = state
        .apply_country_command(
            country_b,
            &GameCommand::FormArmy {
                issuing_faction: FactionId::SideB,
                subordinate_formations: roots,
            },
        )
        .unwrap()
    else {
        panic!("form B Army")
    };
    let before = state.clone();
    for (country, army, corps, division) in [
        (country_a, army_a, corps_a, division_a),
        (country_b, army_b, corps_b, division_b),
    ] {
        let rapid = state
            .preview_rapid_assignment(country, &[division], Some(army))
            .unwrap();
        assert!(!rapid.requires_review);
        let GameCommand::Reorganise { preview, .. } = &rapid.command else {
            panic!("handoff")
        };
        let destination = preview.destination_for(division).unwrap();
        assert!(corps.contains(&destination));
        assert!(matches!(
            state
                .apply_country_command(country, &rapid.command)
                .unwrap(),
            CommandResult::Handoff(HandoffResult::Completed(_))
        ));
        assert_eq!(
            state
                .oob()
                .effective_parent(division, state.clock().elapsed())
                .unwrap()
                .id(),
            destination
        );
        assert_eq!(
            state.operation_participation(division),
            HandoffDuties::default()
        );
        assert!(state.offensive_plans().eq(before.offensive_plans()));
        let detach = state
            .preview_rapid_assignment(country, &[division], Some(destination))
            .unwrap();
        assert!(!detach.requires_review);
        assert!(matches!(
            state
                .apply_country_command(country, &detach.command)
                .unwrap(),
            CommandResult::Handoff(HandoffResult::Completed(_))
        ));
        assert!(
            state
                .oob()
                .effective_parent(division, state.clock().elapsed())
                .is_none()
        );
        assert!(state.offensive_plans().eq(before.offensive_plans()));
    }
    assert!(state.units().eq(before.units()));
    assert_eq!(state.personnel_state(), before.personnel_state());
    assert_eq!(state.supply_state(), before.supply_state());
    state.validate_combat_indexes().unwrap();
    assert_continuation(state, &rivers);
}
