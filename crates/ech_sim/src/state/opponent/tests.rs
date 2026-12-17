use super::*;
use crate::{
    OffensivePosture, OpponentAction as Action, OpponentAdmission as Admission,
    OpponentPhase as Stage, RiverCrossings, build_northern_italy_free_play,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

#[test]
#[ignore = "requires Northern Italy V3 assets"]
fn opponent_focus_uses_the_held_wing_of_a_real_completed_objective() {
    use OpponentCorpsRole as Role;
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, crate::RiverCrossingRules::v1())
            .unwrap();
    let mut game = build_northern_italy_free_play(data.map, rivers).unwrap();
    game.enable_free_play_opponent(FactionId::SideA).unwrap();
    // No human orders, position edits, clock jumps or combat overrides.
    for _ in 0..4 * 96 {
        game.advance_one_tick();
        if game.opponent().unwrap().phase == Stage::Recover {
            break;
        }
    }
    let ai = game.opponent().unwrap();
    let id = ai.plan.unwrap();
    let first = game.offensive_plan(id).unwrap();
    assert_eq!(first.execution.phase, Phase::Completed);
    let previous = game
        .execution_plans(first)
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(previous.len(), 2);
    let regroup = ai.last_review;
    for _ in 0..96 {
        game.advance_one_tick();
        if game.offensive_plan(id).unwrap().execution.phase == Phase::Active {
            break;
        }
    }
    let plan = game.offensive_plan(id).unwrap();
    let lead = game.opponent_lead_corps().expect("one active Corps");
    let now = game.clock().elapsed().value();
    assert!(now >= regroup + RETRY);
    println!(
        "New Army launch at tick {now}, lead Corps {lead}, objective {:?}",
        plan.objective_cells
    );
    let before = game.clone();
    let work = game.work_diagnostics();
    let mut seen = BTreeSet::new();
    for child in game.execution_plans(plan) {
        let prior = previous.iter().find(|p| p.owner == child.owner).unwrap();
        assert_eq!(
            (prior.id, prior.source, prior.source_component),
            (child.id, child.source, child.source_component)
        );
        assert!(
            child
                .execution
                .participants
                .iter()
                .all(|p| seen.insert(p.unit_id))
        );
        if child.owner == lead {
            assert_eq!(game.opponent_corps_role(child.owner), Some(Role::Lead));
            assert_ne!(prior.objective_cells, child.objective_cells);
            assert_eq!(child.execution.phase, Phase::Active);
        } else {
            assert_eq!(game.opponent_corps_role(child.owner), Some(Role::Hold));
            assert_eq!(prior, child);
            assert!(
                game.defensive_operation(child.source)
                    .is_some_and(|d| !d.suspended)
            );
        }
    }
    assert_eq!(game.work_diagnostics(), work);
    assert!(game == before);
    game.validate_opponent().unwrap();
    let mut advanced = false;
    let mut battle = false;
    let mut captured = false;
    let held = game.operational_facts(id).unwrap().held;
    let mut twin = game.clone();
    for _ in 0..192 {
        assert_eq!(
            game.advance_one_tick_detailed(),
            twin.advance_one_tick_detailed()
        );
        let facts = game.operational_facts(id).unwrap();
        advanced |= facts.moving > 0;
        battle |= facts.engaged > 0;
        captured |= facts.held > held;
        if advanced && battle && captured {
            break;
        }
    }
    assert!(game == twin);
    assert!(advanced && battle && captured);
    assert_eq!(game.validate_combat_indexes(), Ok(()));
}

/// Stage through the normal scheduler and all national admissions. Stop on
/// launch before movement or a contact can make a suspension unsafe.
fn launched() -> (GameState, OffensivePlanId) {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = RiverCrossings::test_environment(&map, &[]);
    let mut game = build_northern_italy_free_play(map, rivers).unwrap();
    game.enable_free_play_opponent(FactionId::SideA).unwrap();
    for _ in 0..64 {
        game.advance_one_tick();
        if game.opponent().unwrap().phase == Stage::Monitor {
            break;
        }
    }
    let ai = game.opponent().unwrap();
    let id = ai.plan.unwrap();
    assert_eq!(ai.last_command.as_ref().unwrap().action, Action::Launch);
    let plan = game.offensive_plan(id).unwrap();
    assert!(game.command_offensive(plan.owner, plan).safe);
    assert!(game.operational_facts(id).unwrap().capacity > 0);
    (game, id)
}

/// Isolate national review deadlines from combat, movement and depot refills.
/// Commands still go through process_opponent and the country dispatcher.
fn review_after(game: &mut GameState, ticks: u64) {
    game.clock.advance_by(ticks);
    game.process_opponent(&mut Vec::new());
}

#[test]
fn doctrine_relief_can_commit_the_existing_local_reserve_before_an_objective() {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = RiverCrossings::test_environment(&map, &[]);
    let mut game = build_northern_italy_free_play(map, rivers).unwrap();
    game.enable_free_play_opponent_v31(FactionId::SideA, ForcePosture::Preservation)
        .unwrap();
    game.advance_ticks(16);
    let policy = game.opponent().unwrap().clone();
    assert!(policy.plan.is_none());
    let reserve = policy.reserve.unwrap();
    let owner = game.reserve_formation(reserve).unwrap().owner;
    let child_source = game
        .army_delegation(policy.source.unwrap())
        .unwrap()
        .children[&owner];
    let primary = game
        .committed_frontage_topology(child_source)
        .unwrap()
        .primary_component()
        .unwrap();
    let component = primary.id;
    let anchor = primary.edges.first().unwrap().friendly();
    assert!(
        game.observe_owned_reserve(policy.faction, owner, reserve)
            .unwrap()
            .eligible
    );
    for id in game.effective_operational_manoeuvre_battalion_ids(policy.army.unwrap()) {
        game.supply.stocks.get_mut(&id).unwrap().stock = 0;
    }
    game.defensive
        .records
        .get_mut(&child_source)
        .unwrap()
        .threats
        .insert(
            anchor,
            crate::DefensiveThreat {
                started_at: game.clock.elapsed().value(),
                anchor,
                component,
                kind: crate::DefensiveThreatKind::CoverageGap,
                severity: crate::DefensiveSeverity::Critical,
                friendly_power: 0,
                enemy_power: 0,
                recent_losses: 0,
                peak_depth: 0,
                quiet_since: None,
            },
        );
    review_after(&mut game, policy.next_review - 16);
    let after = game.opponent().unwrap();
    assert_eq!(after.submissions, policy.submissions + 1);
    assert!(after.plan.is_none());
    assert!(
        after.last_command.as_ref().is_some_and(|d| {
            d.action == Action::Reinforce && d.admission == Admission::Accepted
        })
    );
    let committed = game.reserve_formation(reserve).unwrap();
    assert_eq!(committed.owner, owner);
    assert_eq!(committed.committed.len(), committed.participants.len());
    let submissions = after.submissions;
    review_after(&mut game, RETRY);
    assert_eq!(game.opponent().unwrap().submissions, submissions);
    game.validate_opponent().unwrap();
}

fn participants(game: &GameState, id: OffensivePlanId) -> Vec<UnitId> {
    game.execution_plans(game.offensive_plan(id).unwrap())
        .into_iter()
        .flat_map(|p| p.execution.participants.iter().map(|unit| unit.unit_id))
        .collect()
}

fn stock_percent(game: &mut GameState, id: OffensivePlanId, percent: u32) {
    for unit in participants(game, id) {
        let capacity = game
            .supply_config()
            .unwrap()
            .capacity(game.unit(unit).unwrap().role());
        game.supply.stocks.get_mut(&unit).unwrap().stock = capacity * percent / 100;
    }
}

fn paused() -> (GameState, OffensivePlanId) {
    let (mut game, id) = launched();
    let original = game.opponent().unwrap().clone();
    stock_percent(&mut game, id, 0);
    review_after(&mut game, REVIEW - 1);
    assert_eq!(game.opponent(), Some(&original));
    review_after(&mut game, 1);
    let ai = game.opponent().unwrap();
    let pause = ai.last_command.as_ref().unwrap();
    assert_eq!(pause.action, Action::Suspend);
    assert_eq!(pause.admission, Admission::Accepted);
    assert_eq!(pause.tick, original.next_review);
    assert_eq!(ai.phase, Stage::Recover);
    assert_eq!(ai.submissions, original.submissions + 1);
    assert_eq!(ai.recover_until, pause.tick + 48);
    assert_eq!(ai.next_review, pause.tick + REVIEW);
    let plan = game.offensive_plan(id).unwrap();
    let check = game.command_offensive(plan.owner, plan);
    assert_eq!(plan.execution.phase, Phase::Paused);
    assert!(check.safe && !check.children.is_empty());
    assert_eq!(ai.suspended, Some((check.revision, check.children)));
    (game, id)
}

#[test]
fn opponent_recovery_requires_elapsed_dwell_stock_and_ready_participants() {
    let (mut game, id) = paused();
    let paused = game.opponent().unwrap().clone();
    stock_percent(&mut game, id, 100);
    for _ in 1..48 / REVIEW {
        review_after(&mut game, REVIEW);
        assert_eq!(game.opponent().unwrap().submissions, paused.submissions);
    }
    // Dwell alone cannot release an operation still short of supplies.
    stock_percent(&mut game, id, 40);
    review_after(&mut game, REVIEW);
    assert_eq!(game.clock.elapsed().value(), paused.recover_until);
    assert_eq!(game.opponent().unwrap().submissions, paused.submissions);
    stock_percent(&mut game, id, 100);
    for unit in participants(&game, id) {
        game.units
            .get_mut(&unit)
            .unwrap()
            .apply_combat_losses(90, 0);
    }
    review_after(&mut game, REVIEW);
    assert_eq!(game.opponent().unwrap().submissions, paused.submissions);
    for unit in participants(&game, id) {
        game.units
            .get_mut(&unit)
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(100),
                crate::UnitDisposition::Active,
            );
    }
    review_after(&mut game, REVIEW);
    let ai = game.opponent().unwrap();
    let resume = ai.last_command.as_ref().unwrap();
    assert_eq!(resume.action, Action::Resume);
    assert_eq!(resume.admission, Admission::Accepted);
    assert_eq!(resume.tick, paused.recover_until + 2 * REVIEW);
    assert_eq!(ai.submissions, paused.submissions + 1);
    assert_eq!(ai.rejections, 0);
    assert_eq!(ai.phase, Stage::Monitor);
    assert_eq!(ai.suspended, None);
    assert_eq!(ai.objective, paused.objective);
    assert_eq!(
        game.offensive_plan(id).unwrap().execution.phase,
        Phase::Active
    );
    assert_eq!(game.validate_combat_indexes(), Ok(()));
}

#[test]
fn opponent_recovery_rejects_stale_or_failed_child_without_reactivation() {
    let (mut base, id) = paused();
    stock_percent(&mut base, id, 100);
    let token = base.opponent().unwrap().clone();
    let (_, child, _) = *token.suspended.as_ref().unwrap().1.first().unwrap();
    let target = *base
        .offensive_plan(child)
        .unwrap()
        .objective_cells
        .first()
        .unwrap();
    for stale in [true, false] {
        let mut game = base.clone();
        if stale {
            // The owner revises posture while the suspension is outstanding.
            let result = game
                .apply_opponent_command(
                    token.country,
                    &GameCommand::SetOffensivePosture {
                        issuing_faction: token.faction,
                        plan_id: id,
                        posture: OffensivePosture::Cautious,
                    },
                )
                .unwrap();
            assert_eq!(
                result,
                CommandResult::OffensivePlan(PlanResult::PostureChanged(id))
            );
            let plan = game.offensive_plan(id).unwrap();
            let check = game.command_offensive(plan.owner, plan);
            assert!(check.safe);
            assert_ne!(token.suspended, Some((check.revision, check.children)));
        } else {
            // Same revisions, but a retained contact latch forbids Resume.
            game.offensive
                .records
                .get_mut(&child)
                .unwrap()
                .execution
                .failed_contacts
                .insert(target);
        }
        for _ in 0..10 {
            review_after(&mut game, REVIEW);
        }
        let ai = game.opponent().unwrap();
        assert_eq!(ai.assessment, Some(Reason::Protected));
        assert_eq!(ai.submissions, token.submissions);
        assert_eq!(
            game.offensive_plan(id).unwrap().execution.phase,
            Phase::Paused
        );
        assert_eq!(
            game.offensive_plan(child)
                .unwrap()
                .execution
                .failed_contacts
                .contains(&target),
            !stale
        );
    }
}

#[test]
fn opponent_authority_closes_public_actor_and_unbound_bypasses_before_mutation() {
    let (mut game, id) = launched();
    let ai = game.opponent().unwrap().clone();
    let side = ai.faction.opposite();
    let human = game.unique_country_for_faction(side).unwrap();
    let player = UnitId::new(1001);
    let enemy = *participants(&game, id).first().unwrap();
    let before = game.clone();
    for command in [
        GameCommand::ClearMovementPlan { unit_id: enemy },
        GameCommand::IssueGroupAreaMove {
            unit_ids: vec![player, enemy],
            target: MicroHexCoord::new(-3, 0),
            append: false,
        },
        GameCommand::IssueAttackOrder {
            attacker_ids: vec![enemy, player],
            target: MicroHexCoord::new(0, 0),
        },
        GameCommand::SetSupplyFactories {
            issuing_faction: ai.faction,
            assigned: 0,
        },
        GameCommand::SetCommanderPolicy {
            issuing_faction: ai.faction,
            formation: ai.army.unwrap(),
            policy: crate::CommanderPolicy::assisted(),
        },
        GameCommand::CreateCorps {
            issuing_faction: side,
            subordinate_formations: vec![FormationId::new(110), FormationId::new(210)],
        },
        GameCommand::SetOffensiveExecution {
            issuing_faction: ai.faction,
            plan_id: id,
            action: Execution::Pause,
        },
        // A forged issuing side must not authorize a live opponent plan.
        GameCommand::SetOffensiveExecution {
            issuing_faction: side,
            plan_id: id,
            action: Execution::Pause,
        },
        GameCommand::DeleteFrontLineOrder {
            issuing_faction: side,
            order_id: ai.source.unwrap(),
        },
    ] {
        for actor in [human, ai.country] {
            assert!(!game.command_belongs_to_country(actor, &command));
            assert!(game.apply_country_command(actor, &command).is_err());
        }
        for faction in [side, ai.faction] {
            assert!(!game.command_belongs_to_faction(faction, &command));
            assert!(game.apply_faction_command(faction, &command).is_err());
        }
        assert_eq!(
            game.apply_command(&command),
            CommandResult::HierarchyRejected(
                crate::CommandHierarchyRejection::CountryAuthorityRequired
            )
        );
        assert!(game == before, "{command:?}");
    }
    let manual = GameCommand::ReplaceMovementPlan {
        unit_id: player,
        destination: MicroHexCoord::new(-4, -1),
    };
    assert!(game.apply_opponent_command(human, &manual).is_err());
    assert!(game.apply_opponent_command(ai.country, &manual).is_err());
    assert!(game == before);
    let mut by_faction = game.clone();
    let mut unbound = game.clone();
    let result = game.apply_country_command(human, &manual).unwrap();
    assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
    assert_eq!(
        by_faction.apply_faction_command(side, &manual),
        Ok(result.clone())
    );
    assert_eq!(unbound.apply_command(&manual), result);
    assert!(game == by_faction && game == unbound);
}

#[test]
fn opponent_handover_retires_pending_resume_and_preserves_orders_on_replay() {
    let (mut game, id) = paused();
    stock_percent(&mut game, id, 100);
    let mut stale = game.opponent().unwrap().clone();
    let human = game
        .unique_country_for_faction(stale.faction.opposite())
        .unwrap();
    let mut replay = game.clone();
    for (actor, target) in [
        (stale.country, stale.faction),
        (CountryId::new(u32::MAX), stale.faction),
        (human, stale.faction.opposite()),
    ] {
        assert!(game.take_over_opponent(actor, target).is_err());
        assert!(game == replay);
    }
    game.take_over_opponent(human, stale.faction).unwrap();
    let mut expected = replay.clone();
    expected.opponent = None;
    assert!(game == expected);
    assert!(game.take_over_opponent(human, stale.faction).is_err());
    let resume = GameCommand::SetOffensiveExecution {
        issuing_faction: stale.faction,
        plan_id: id,
        action: Execution::Resume,
    };
    assert_eq!(
        stale.submit(&mut game, Action::Resume, resume.clone()),
        None
    );
    assert!(game == expected);
    replay.take_over_opponent(human, stale.faction).unwrap();
    for _ in 0..64 {
        assert_eq!(
            game.advance_one_tick_detailed(),
            replay.advance_one_tick_detailed()
        );
    }
    assert!(game == replay);
    assert!(game.opponent().is_none());
    assert_eq!(
        game.offensive_plan(id).unwrap().execution.phase,
        Phase::Paused
    );
    assert_eq!(
        game.apply_country_command(stale.country, &resume),
        Ok(CommandResult::OffensivePlan(PlanResult::ExecutionChanged(
            id
        )))
    );
    assert_eq!(
        game.offensive_plan(id).unwrap().execution.phase,
        Phase::Active
    );
}

#[test]
fn opponent_leaves_human_assistance_subject_to_review_and_manual_pause() {
    // Give the existing three independent demonstration sectors room.
    let map = generate_synthetic_map(SyntheticMapConfig::new(20)).unwrap();
    let rivers = RiverCrossings::test_environment(&map, &[]);
    let mut game = build_northern_italy_free_play(map, rivers).unwrap();
    let side = FactionId::SideA;
    let actor = game.unique_country_for_faction(side).unwrap();
    game.enable_free_play_opponent(side).unwrap();
    let demo = crate::prepare_intelligence_demo(&mut game).unwrap();
    let formation = demo.assisted;
    let plan_id = demo.assisted_plan;
    assert_eq!(
        game.commander_policy(formation),
        crate::CommanderPolicy::default()
    );
    game.apply_country_command(
        actor,
        &GameCommand::SetCommanderPolicy {
            issuing_faction: side,
            formation,
            policy: crate::CommanderPolicy::assisted(),
        },
    )
    .unwrap();
    game.advance_one_tick();
    let proposal = game.commander_decision(formation).unwrap();
    assert!(proposal.can_approve());
    let decision = proposal.id;
    assert_eq!(
        game.offensive_plan(plan_id).unwrap().execution.phase,
        Phase::Active
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 0);
    assert_eq!(
        game.apply_country_command(
            actor,
            &GameCommand::SetOffensiveExecution {
                issuing_faction: side,
                plan_id,
                action: Execution::Pause,
            }
        ),
        Ok(CommandResult::OffensivePlan(PlanResult::ExecutionChanged(
            plan_id
        )))
    );
    let approval = GameCommand::ReviewCommanderDecision {
        issuing_faction: side,
        formation,
        decision,
        approve: true,
    };
    assert_eq!(
        game.apply_country_command(actor, &approval),
        Ok(CommandResult::Intelligence(
            crate::IntelligenceResult::Rejected(crate::IntelligenceReason::Stale)
        ))
    );
    game.advance_ticks(8);
    assert_eq!(
        game.offensive_plan(plan_id).unwrap().execution.phase,
        Phase::Paused
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 0);
}
