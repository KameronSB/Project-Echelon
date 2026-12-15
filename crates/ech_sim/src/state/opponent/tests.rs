use super::*;
use crate::{
    OffensivePosture, OpponentAction as Action, OpponentAdmission as Admission,
    OpponentPhase as Stage, RiverCrossings, build_northern_italy_free_play,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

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
                .apply_country_command(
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
