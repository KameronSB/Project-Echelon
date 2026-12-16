//! Opt-in Free Play orders. All commanders retain the default Manual policy.
use crate::{
    CommandResult, CorpsCreationResult, CountryId, FactionId, FormationId, FrontLineCommandResult,
    FrontLineEdge, FrontLineOrderId, GameCommand, GameState, HexDirection,
    OffensiveExecutionAction, OffensivePlanCommandResult, OffensivePlanId, ReserveFormationResult,
};
use ech_core::MicroHexCoord;
use std::ops::RangeInclusive;

const SIDE: FactionId = FactionId::SideA;

/// Command and plan identities for the walkthrough. The two roles are suggested
/// player choices, not permissions granted by preparing the scenario.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntelligenceDemo {
    pub assisted: FormationId,
    pub delegated: FormationId,
    pub reporter: FormationId,
    pub corps: FormationId,
    pub reserve: FormationId,
    pub assisted_plan: OffensivePlanId,
    pub delegated_plan: OffensivePlanId,
}

/// Issue ordinary national orders on a fresh Northern Italy Free Play state.
/// No policy changes or time advancement. Publish the entire setup atomically.
pub fn prepare_intelligence_demo(game: &mut GameState) -> Result<IntelligenceDemo, String> {
    if !game.uses_explicit_countries()
        || game.clock().elapsed().value() != 0
        || game.front_line_orders().len() != 0
    {
        return Err("Commander demonstration requires fresh Northern Italy Free Play".into());
    }
    let country = game
        .unique_country_for_faction(SIDE)
        .ok_or("missing Country A")?;
    let mut staged = game.clone();
    let reporter = FormationId::new(112); // Independent Regiment
    let reserve = FormationId::new(115); // Independent Brigade
    let result = issue(
        &mut staged,
        country,
        GameCommand::CreateCorps {
            issuing_faction: SIDE,
            subordinate_formations: vec![reporter, reserve],
        },
    )?;
    let CommandResult::CorpsCreation(CorpsCreationResult::Created {
        corps_id: corps, ..
    }) = result
    else {
        return Err(format!("create demonstration Corps: {result:?}"));
    };
    let result = issue(
        &mut staged,
        country,
        GameCommand::SetReserveFormation {
            issuing_faction: SIDE,
            owner: corps,
            formation: reserve,
            designated: true,
        },
    )?;
    if !matches!(result, CommandResult::ReserveFormation(ReserveFormationResult::Updated(id)) if id == reserve)
    {
        return Err(format!("designate demonstration Brigade: {result:?}"));
    }

    // The Regiment owns its own exposed sector. Giving the Corps the front
    // would let deployment commit the reserve before a request could be made.
    defend(&mut staged, country, reporter, -3..=4)?;
    let assisted = FormationId::new(110);
    let delegated = FormationId::new(140);
    // Each nine-Battalion Division takes ten positions and a separate objective.
    let assisted_plan = attack(&mut staged, country, assisted, -13..=-4)?;
    let delegated_plan = attack(&mut staged, country, delegated, 5..=14)?;
    *game = staged;
    Ok(IntelligenceDemo {
        assisted,
        delegated,
        reporter,
        corps,
        reserve,
        assisted_plan,
        delegated_plan,
    })
}

pub(super) fn issue(
    game: &mut GameState,
    country: CountryId,
    command: GameCommand,
) -> Result<CommandResult, String> {
    game.apply_country_command(country, &command)
        .map_err(|error| format!("demonstration country authority: {error:?}"))
}

pub(super) fn defend(
    game: &mut GameState,
    country: CountryId,
    owner: FormationId,
    rows: RangeInclusive<i32>,
) -> Result<FrontLineOrderId, String> {
    defend_at(game, country, owner, 0, rows)
}

pub(super) fn defend_at(
    game: &mut GameState,
    country: CountryId,
    owner: FormationId,
    q: i32,
    rows: RangeInclusive<i32>,
) -> Result<FrontLineOrderId, String> {
    let across = q.checked_add(1).ok_or("invalid frontage column")?;
    let edges = rows
        .flat_map(|r| {
            let friendly = MicroHexCoord::new(q, r);
            [
                FrontLineEdge::new(
                    friendly,
                    MicroHexCoord::new(across, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(friendly, MicroHexCoord::new(across, r), HexDirection::East),
            ]
        })
        .collect();
    match issue(
        game,
        country,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: owner,
            edges,
        },
    )? {
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => {
            Ok(order_id)
        }
        other => Err(format!("assign frontline to {owner:?}: {other:?}")),
    }
}

pub(crate) fn attack(
    game: &mut GameState,
    country: CountryId,
    owner: FormationId,
    rows: RangeInclusive<i32>,
) -> Result<OffensivePlanId, String> {
    let source = defend(game, country, owner, rows.clone())?;
    let result = issue(
        game,
        country,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SIDE,
            source,
            objective_cells: rows.map(|r| MicroHexCoord::new(2, r)).collect(),
        },
    )?;
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        return Err(format!("create attack for {owner:?}: {result:?}"));
    };
    match issue(
        game,
        country,
        GameCommand::SetOffensiveExecution {
            issuing_faction: SIDE,
            plan_id,
            action: OffensiveExecutionAction::Execute,
        },
    )? {
        CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(id))
            if id == plan_id =>
        {
            Ok(plan_id)
        }
        other => Err(format!("execute attack for {owner:?}: {other:?}")),
    }
}
