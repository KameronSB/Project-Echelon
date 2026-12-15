//! Reproducible, opt-in openings. The caller owns the ordinary Free Play clock.
use super::intelligence_demo::{defend, issue};
use crate::{
    ArmyFormationResult, CommandResult, CountryId, FactionId, FormationId, GameCommand, GameState,
    OffensiveExecutionAction as Action, OffensivePlanCommandResult as Plan, OffensivePosture,
    OffensiveReservePolicy,
};
use ech_core::MicroHexCoord;

/// Orders for a fresh manual Free Play game. The simulation determines the outcome.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontageDemo {
    Milan,
    /// Add explicit player orders for the independent 3rd Division at tick 102.
    Reduction,
    /// Country B tries to restore a link to the isolated position.
    Rejoin,
    Breakthrough,
}

/// Reproduce the player walkthroughs using ordinary country admission.
/// Either publish the entire opening or leave the original session untouched.
pub fn prepare_frontage_demo(game: &mut GameState, demo: FrontageDemo) -> Result<(), String> {
    if game.clock().elapsed().value() != 0
        || game.front_line_orders().len() != 0
        || game.opponent().is_some()
        || !game.uses_explicit_countries()
    {
        return Err("Frontage review needs fresh manual Free Play".into());
    }
    let actor = game
        .unique_country_for_faction(FactionId::SideA)
        .ok_or("missing Country A")?;
    let mut staged = game.clone();
    match demo {
        FrontageDemo::Milan => milan(&mut staged, actor)?,
        FrontageDemo::Reduction | FrontageDemo::Rejoin => {
            milan(&mut staged, actor)?;
            staged.advance_ticks(98);
            let (issuer, division, columns) = if demo == FrontageDemo::Rejoin {
                (
                    staged
                        .unique_country_for_faction(FactionId::SideB)
                        .ok_or("missing Country B")?,
                    240,
                    [3, 3],
                )
            } else {
                (actor, 140, [1, 2])
            };
            let units =
                staged.effective_operational_manoeuvre_battalion_ids(FormationId::new(division));
            if units.is_empty() {
                return Err("missing independent Division".into());
            }
            for (i, unit_id) in units.into_iter().enumerate() {
                if staged.engagement_for_unit(unit_id).is_some() {
                    continue;
                }
                let result = issue(
                    &mut staged,
                    issuer,
                    GameCommand::IssueAdvanceTo {
                        unit_id,
                        destination: MicroHexCoord::new(columns[i % 2], -3),
                        append: false,
                    },
                )?;
                if !matches!(result, CommandResult::DestinationIntentSet { .. }) {
                    return Err(format!("pocket order rejected {result:?}"));
                }
            }
        }
        FrontageDemo::Breakthrough => {
            let other = staged
                .unique_country_for_faction(FactionId::SideB)
                .ok_or("missing Country B")?;
            defend(&mut staged, actor, FormationId::new(110), -3..=0)?;
            staged.advance_ticks(96);
            let members =
                staged.effective_operational_manoeuvre_battalion_ids(FormationId::new(210));
            if members.is_empty() {
                return Err("missing opposing Division".into());
            }
            for unit_id in members {
                let result = issue(
                    &mut staged,
                    other,
                    GameCommand::IssueAdvanceTo {
                        unit_id,
                        destination: MicroHexCoord::new(0, -2),
                        append: false,
                    },
                )?;
                if !matches!(result, CommandResult::DestinationIntentSet { .. }) {
                    return Err(format!("advance rejected {result:?}"));
                }
            }
        }
    }
    *game = staged;
    Ok(())
}

fn army_plan(
    game: &mut GameState,
    actor: CountryId,
    q: i32,
    rows: std::ops::RangeInclusive<i32>,
    objective_cells: Vec<MicroHexCoord>,
) -> Result<crate::OffensivePlanId, String> {
    let issuing_faction = FactionId::SideA;
    let result = issue(
        game,
        actor,
        GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations: [110, 112, 115, 130].map(FormationId::new).to_vec(),
        },
    )?;
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result else {
        return Err(format!("Army creation rejected {result:?}"));
    };
    let source = super::intelligence_demo::defend_at(game, actor, army, q, rows)?;
    let result = issue(
        game,
        actor,
        GameCommand::CreateOffensivePlan {
            issuing_faction,
            source,
            objective_cells,
        },
    )?;
    let CommandResult::OffensivePlan(Plan::Created(plan_id)) = result else {
        return Err(format!("objective rejected {result:?}"));
    };
    Ok(plan_id)
}

/// At the two-day decision point, let the human side contest the captured
/// positions. This opt-in opening never issues an order for the opponent.
pub fn prepare_counteroffensive_demo(game: &mut GameState) -> Result<(), String> {
    if game.clock().elapsed().value() != 192
        || game
            .opponent()
            .is_none_or(|ai| ai.faction != FactionId::SideB)
    {
        return Err("Counteroffensive review requires two days against Country B".into());
    }
    let issuing_faction = FactionId::SideA;
    let actor = game
        .unique_country_for_faction(issuing_faction)
        .ok_or("missing Country A")?;
    let mut staged = game.clone();
    let plan_id = army_plan(
        &mut staged,
        actor,
        -3,
        0..=3,
        (0..=3).map(|r| MicroHexCoord::new(0, r)).collect(),
    )?;
    let result = issue(
        &mut staged,
        actor,
        GameCommand::SetOffensiveExecution {
            issuing_faction,
            plan_id,
            action: Action::Execute,
        },
    )?;
    if result != CommandResult::OffensivePlan(Plan::ExecutionChanged(plan_id)) {
        return Err(format!("counteroffensive rejected {result:?}"));
    }
    *game = staged;
    Ok(())
}

fn milan(game: &mut GameState, actor: CountryId) -> Result<(), String> {
    let issuing_faction = FactionId::SideA;
    let plan_id = army_plan(
        game,
        actor,
        0,
        -6..=1,
        (-6..=-3).map(|r| MicroHexCoord::new(10, r)).collect(),
    )?;
    let execution = |action| GameCommand::SetOffensiveExecution {
        issuing_faction,
        plan_id,
        action,
    };
    for (command, expected) in [
        (
            GameCommand::SetOffensivePosture {
                issuing_faction,
                plan_id,
                posture: OffensivePosture::Aggressive,
            },
            Plan::PostureChanged(plan_id),
        ),
        (
            GameCommand::SetOffensiveReservePolicy {
                issuing_faction,
                plan_id,
                policy: OffensiveReservePolicy::Percent10,
            },
            Plan::PolicyChanged(plan_id),
        ),
        (execution(Action::Execute), Plan::ExecutionChanged(plan_id)),
        (execution(Action::Pause), Plan::ExecutionChanged(plan_id)),
        (execution(Action::Resume), Plan::ExecutionChanged(plan_id)),
    ] {
        if issue(game, actor, command)? != CommandResult::OffensivePlan(expected) {
            return Err("Milan plan command rejected".into());
        }
        if game.clock().elapsed().value() == 0
            && game
                .offensive_plan(plan_id)
                .is_some_and(|p| p.execution.phase == crate::OffensiveExecutionPhase::Active)
        {
            game.advance_ticks(4);
        }
    }
    Ok(())
}
