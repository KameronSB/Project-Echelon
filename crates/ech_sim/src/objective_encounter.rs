//! Separate point-objective demonstration on the caller's unchanged V2 map.
//! Forces are selected from the existing prototype hierarchy builder. Opening
//! intent enters the same faction-authorised command path as player intent.

use std::collections::BTreeSet;

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    CommandResult, FactionId, FormationId, FrontLineCommandResult, FrontLineEdge,
    FrontLineObjectiveMode, FrontLineObjectiveRequest, FrontLineObjectiveSpec, FrontLineOrderId,
    GameCommand, GameState, HexDirection, MovementProfile, OrderOfBattleDefinition,
    TerritorialControl, Unit, UnitId, UnitRole,
};

pub const OBJECTIVE_DEMO_PLAYER: FormationId = FormationId::new(110);
pub const OBJECTIVE_DEMO_OPPONENT: FormationId = FormationId::new(212);
pub const OBJECTIVE_DEMO_HOLD: MicroHexCoord = MicroHexCoord::new(-2, -5);
pub const OBJECTIVE_DEMO_CAPTURE: MicroHexCoord = MicroHexCoord::new(1, -3);

/// Fresh paused-session data. No encounter timer or recurring commander from
/// the separately accepted playable encounter is installed on this roster.
pub struct ObjectiveEncounter {
    pub state: GameState,
    pub player_formation: FormationId,
    pub player_source: FrontLineOrderId,
    pub opponent_source: FrontLineOrderId,
    pub focus: MicroHexCoord,
    pub hold_target: MicroHexCoord,
    pub capture_target: MicroHexCoord,
    pub opponent_opening_commands: Vec<GameCommand>,
    pub opponent_opening_results: Vec<CommandResult>,
}

/// One real Division (three Regiments of three Battalions) and one existing
/// independent three-Battalion Regiment, each with only its actual physical HQ.
pub fn build_objective_encounter(map: MicroHexMap) -> Result<ObjectiveEncounter, String> {
    let mut state = GameState::new(map);
    for coordinate in state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>()
    {
        state
            .set_control(
                coordinate,
                TerritorialControl::Controlled(if coordinate.q() <= 0 {
                    FactionId::SideA
                } else {
                    FactionId::SideB
                }),
            )
            .map_err(|error| format!("objective demo control: {error:?}"))?;
    }

    // Preserve actual hierarchy records and names from the ordinary builder.
    // Selecting two existing independent roots does not invent an echelon/HQ.
    let template = crate::scenario::provisional_oob_definition(false);
    let mut included = BTreeSet::from([OBJECTIVE_DEMO_PLAYER, OBJECTIVE_DEMO_OPPONENT]);
    for _ in 0..template.formations.len() {
        let before = included.len();
        for record in &template.formations {
            if record
                .administrative_parent()
                .is_some_and(|parent| included.contains(&parent))
            {
                included.insert(record.id());
            }
        }
        if before == included.len() {
            break;
        }
    }
    let formations = template
        .formations
        .into_iter()
        .filter(|record| included.contains(&record.id()))
        .collect();
    for (id, faction, role, q, r) in [
        (1001, FactionId::SideA, UnitRole::Battalion, 0, -4),
        (1002, FactionId::SideA, UnitRole::Battalion, 0, -3),
        (1003, FactionId::SideA, UnitRole::Battalion, 0, -2),
        (1004, FactionId::SideA, UnitRole::Battalion, -3, -5),
        (1005, FactionId::SideA, UnitRole::Battalion, -3, -4),
        (1006, FactionId::SideA, UnitRole::Battalion, -3, -3),
        (1007, FactionId::SideA, UnitRole::Battalion, -3, -2),
        (1008, FactionId::SideA, UnitRole::Battalion, -3, -1),
        (1009, FactionId::SideA, UnitRole::Battalion, -3, 0),
        (1090, FactionId::SideA, UnitRole::Headquarters, -4, -3),
        (2010, FactionId::SideB, UnitRole::Battalion, 1, -4),
        (2011, FactionId::SideB, UnitRole::Battalion, 1, -3),
        (2012, FactionId::SideB, UnitRole::Battalion, 2, -2),
        (2190, FactionId::SideB, UnitRole::Headquarters, 4, -3),
    ] {
        let coordinate = MicroHexCoord::new(q, r);
        if !state
            .map()
            .get(coordinate)
            .is_some_and(|tile| tile.is_traversable())
        {
            return Err(format!(
                "Objective demo requires traversable V2 cell ({q},{r})"
            ));
        }
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(id),
                faction,
                format!("{faction} objective demo {id}"),
                coordinate,
                MovementProfile::ProvisionalGround,
                role,
            ))
            .map_err(|error| format!("objective demo unit: {error}"))?;
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: template.policy,
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(|error| format!("objective demo hierarchy: {error}"))?;

    let mut edges = Vec::new();
    for r in -4..=-2 {
        edges.push(FrontLineEdge::new(
            MicroHexCoord::new(0, r),
            MicroHexCoord::new(1, r - 1),
            HexDirection::NorthEast,
        ));
        edges.push(FrontLineEdge::new(
            MicroHexCoord::new(0, r),
            MicroHexCoord::new(1, r),
            HexDirection::East,
        ));
    }
    edges.pop();
    let player_source = create_source(&mut state, FactionId::SideA, OBJECTIVE_DEMO_PLAYER, edges)?;
    let opponent_source = create_source(
        &mut state,
        FactionId::SideB,
        OBJECTIVE_DEMO_OPPONENT,
        vec![FrontLineEdge::new(
            OBJECTIVE_DEMO_CAPTURE,
            MicroHexCoord::new(0, -3),
            HexDirection::West,
        )],
    )?;
    let request = FrontLineObjectiveRequest {
        issuing_faction: FactionId::SideB,
        source: opponent_source,
        execution_source: None,
        objective: FrontLineObjectiveSpec {
            target: MicroHexCoord::new(1, -4),
            mode: FrontLineObjectiveMode::Hold,
            minimum_holders: 1,
            secure_ticks: 0,
        },
        relocation_handoffs: Vec::new(),
        offensive_handoff: None,
    };
    let preview = state
        .preview_frontline_objective(request)
        .map_err(|error| format!("objective demo opponent preview: {error}"))?;
    let command = GameCommand::SetFrontLineObjective {
        preview: Box::new(preview),
    };
    let result = state
        .apply_faction_command(FactionId::SideB, &command)
        .map_err(|error| format!("objective demo opponent authority: {error:?}"))?;
    if !matches!(
        result,
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated { .. })
    ) {
        return Err(format!("objective demo opponent admission: {result:?}"));
    }
    Ok(ObjectiveEncounter {
        state,
        player_formation: OBJECTIVE_DEMO_PLAYER,
        player_source,
        opponent_source,
        focus: MicroHexCoord::new(0, -3),
        hold_target: OBJECTIVE_DEMO_HOLD,
        capture_target: OBJECTIVE_DEMO_CAPTURE,
        opponent_opening_commands: vec![command],
        opponent_opening_results: vec![result],
    })
}

fn create_source(
    state: &mut GameState,
    faction: FactionId,
    owner: FormationId,
    edges: Vec<FrontLineEdge>,
) -> Result<FrontLineOrderId, String> {
    let result = state
        .apply_faction_command(
            faction,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: faction,
                commanding_formation: owner,
                edges,
            },
        )
        .map_err(|error| format!("objective demo source authority: {error:?}"))?;
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        return Err(format!("objective demo source: {result:?}"));
    };
    Ok(order_id)
}
