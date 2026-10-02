//! Small, opt-in defensive encounters. Scenario construction installs a finite
//! opening script through ordinary commands; normal simulation owns everything
//! after tick zero. No map edits, render timers or opponent planner are involved.

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    CombatId, CombatStatus, CommandResult, DefensiveResponse, DefensiveThreat, FactionId,
    FormationCapabilities, FormationId, FormationKind, FormationRecord, FrontLineCommandResult,
    FrontLineEdge, FrontLineOrderId, FrontageCoverageObservation, GameCommand, GameState,
    HexDirection, MovementPlanSource, MovementProfile, OobStructuralPolicy,
    OrderOfBattleDefinition, OrderStatus, PhysicalFrontageObservation, SimTick,
    SimulationWorkDiagnostics, TerritorialControl, Unit, UnitDisposition, UnitId, UnitRole,
};

/// Reproducible force/placement differences, with unchanged combat rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefensiveEncounterCase {
    Adequate,
    Reinforcement,
    Overextended,
}

impl DefensiveEncounterCase {
    pub const ALL: [Self; 3] = [Self::Adequate, Self::Reinforcement, Self::Overextended];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Adequate => "adequate",
            Self::Reinforcement => "gap",
            Self::Overextended => "overextended",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Adequate => "Adequate defensive coverage",
            Self::Reinforcement => "Reachable local reinforcement",
            Self::Overextended => "Overextended defensive frontage",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|case| case.slug() == slug)
    }
}

/// Initial conditions and the complete admitted enemy opening script. The
/// metadata is explanatory; the returned GameState already contains its orders.
pub struct DefensiveEncounter {
    pub state: GameState,
    pub case: DefensiveEncounterCase,
    pub player_faction: FactionId,
    pub opponent_faction: FactionId,
    pub player_formation: FormationId,
    pub source: FrontLineOrderId,
    pub focus: MicroHexCoord,
    pub opening_commands: Vec<GameCommand>,
    pub opening_results: Vec<CommandResult>,
}

/// Builds a fresh tick-zero encounter on the caller's unchanged map. Coordinates
/// refer to the normal imported-map local grid; missing/impassable cells reject
/// the encounter explicitly instead of moving it elsewhere or replacing terrain.
pub fn build_defensive_encounter(
    map: MicroHexMap,
    case: DefensiveEncounterCase,
) -> Result<DefensiveEncounter, String> {
    let mut state = GameState::new(map);
    let cells = state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    for cell in cells {
        let faction = if cell.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(cell, TerritorialControl::Controlled(faction))
            .map_err(|error| format!("encounter control: {error:?}"))?;
    }

    let player_positions = match case {
        DefensiveEncounterCase::Adequate => vec![
            (0, -5),
            (0, -4),
            (0, -3),
            (0, -2),
            (-1, -5),
            (-1, -4),
            (-1, -3),
            (-1, -2),
            (-2, -4),
        ],
        DefensiveEncounterCase::Reinforcement => vec![
            (0, -5),
            (0, -4),
            (-2, -3),
            (0, -2),
            (-1, -5),
            (-1, -4),
            (-1, -3),
            (-1, -2),
            (-2, -4),
        ],
        DefensiveEncounterCase::Overextended => vec![(0, -6), (0, -3), (0, -1)],
    };
    let division = case != DefensiveEncounterCase::Overextended;
    let mut records = Vec::new();
    add_force(
        &mut state,
        &mut records,
        FactionId::SideA,
        1000,
        110,
        division,
        &player_positions,
        (-3, -4),
    )?;
    add_force(
        &mut state,
        &mut records,
        FactionId::SideB,
        2000,
        210,
        false,
        &[(4, -3), (4, -4), (4, -2)],
        (5, -4),
    )?;
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations: records,
            operational_assignments: Vec::new(),
        })
        .map_err(|error| format!("encounter OOB: {error}"))?;

    let (start, end) = if division { (-5, -2) } else { (-6, -1) };
    let mut edges = Vec::new();
    for r in start..=end {
        let friendly = MicroHexCoord::new(0, r);
        for opposing in [MicroHexCoord::new(1, r - 1), MicroHexCoord::new(1, r)] {
            let neighbours = friendly
                .checked_neighbours()
                .ok_or("encounter coordinate overflow")?;
            let direction = neighbours
                .iter()
                .position(|cell| *cell == opposing)
                .and_then(|index| HexDirection::ALL.get(index))
                .copied()
                .ok_or("encounter nonadjacent frontage")?;
            edges.push(FrontLineEdge::new(friendly, opposing, direction));
        }
    }
    edges.pop();
    let player_formation = FormationId::new(110);
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: player_formation,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        return Err(format!("encounter defence: {result:?}"));
    };

    let targets = if case == DefensiveEncounterCase::Overextended {
        vec![
            (2001, MicroHexCoord::new(0, -5)),
            (2002, MicroHexCoord::new(0, -2)),
        ]
    } else {
        vec![(2001, MicroHexCoord::new(0, -3))]
    };
    let opening_commands = targets
        .into_iter()
        .map(|(unit, destination)| GameCommand::IssueAdvanceTo {
            unit_id: UnitId::new(unit),
            destination,
            append: false,
        })
        .collect::<Vec<_>>();
    let mut opening_results = Vec::new();
    for command in &opening_commands {
        let result = state
            .apply_faction_command(FactionId::SideB, command)
            .map_err(|error| format!("encounter opponent authority: {error:?}"))?;
        if !matches!(result, CommandResult::DestinationIntentSet { .. }) {
            return Err(format!("encounter opening {command:?}: {result:?}"));
        }
        opening_results.push(result);
    }
    Ok(DefensiveEncounter {
        state,
        case,
        player_faction: FactionId::SideA,
        opponent_faction: FactionId::SideB,
        player_formation,
        source,
        focus: MicroHexCoord::new(0, -3),
        opening_commands,
        opening_results,
    })
}

#[allow(clippy::too_many_arguments)]
fn add_force(
    state: &mut GameState,
    records: &mut Vec<FormationRecord>,
    faction: FactionId,
    base: u32,
    owner: u32,
    division: bool,
    positions: &[(i32, i32)],
    hq: (i32, i32),
) -> Result<(), String> {
    let owner_id = FormationId::new(owner);
    let kind = if division {
        FormationKind::Division
    } else {
        FormationKind::Regiment
    };
    let label = if division {
        "Encounter Infantry Division"
    } else {
        "Encounter Regiment"
    };
    records.push(
        FormationRecord::new(
            owner_id,
            kind,
            faction,
            label,
            None,
            0,
            None,
            Some(UnitId::new(base + 90)),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    if division {
        for slot in 0..3u32 {
            records.push(FormationRecord::new(
                FormationId::new(owner + 1 + slot),
                FormationKind::Regiment,
                faction,
                format!("Encounter Regiment {}", slot + 1),
                Some(owner_id),
                slot as u16,
                None,
                None,
                true,
            ));
        }
    }
    for (slot, &(q, r)) in positions.iter().enumerate() {
        let slot_id = u32::try_from(slot).map_err(|_| "encounter roster too large")?;
        let id = UnitId::new(base + 1 + slot_id);
        let coordinate = MicroHexCoord::new(q, r);
        insert_encounter_unit(
            state,
            id,
            faction,
            format!("{} Infantry BN {}", faction, slot + 1),
            coordinate,
            UnitRole::Battalion,
        )?;
        records.push(FormationRecord::new(
            FormationId::new(base * 10 + 1 + slot_id),
            FormationKind::BattalionFormation,
            faction,
            format!("{} Infantry Battalion {}", faction, slot + 1),
            Some(if division {
                FormationId::new(owner + 1 + slot_id / 3)
            } else {
                owner_id
            }),
            if division {
                (slot_id % 3) as u16
            } else {
                slot_id as u16
            },
            Some(id),
            None,
            true,
        ));
    }
    insert_encounter_unit(
        state,
        UnitId::new(base + 90),
        faction,
        format!("{faction} Encounter HQ"),
        MicroHexCoord::new(hq.0, hq.1),
        UnitRole::Headquarters,
    )
}

fn insert_encounter_unit(
    state: &mut GameState,
    id: UnitId,
    faction: FactionId,
    label: String,
    coordinate: MicroHexCoord,
    role: UnitRole,
) -> Result<(), String> {
    if !state
        .map()
        .get(coordinate)
        .is_some_and(|tile| tile.is_traversable())
    {
        return Err(format!(
            "encounter requires traversable local cell ({},{})",
            coordinate.q(),
            coordinate.r()
        ));
    }
    state
        .insert_unit(Unit::new_with_role(
            id,
            faction,
            label,
            coordinate,
            MovementProfile::ProvisionalGround,
            role,
        ))
        .map_err(|error| format!("encounter unit {id}: {error}"))
}

/// Passive unit facts for target/replacement tracing, without pathfinding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EncounterUnitObservation {
    pub unit: UnitId,
    pub faction: FactionId,
    pub role: UnitRole,
    pub position: MicroHexCoord,
    pub strength: u16,
    pub organisation: u16,
    pub disposition: UnitDisposition,
    pub order_issued_at: Option<SimTick>,
    pub order: Option<(u64, OrderStatus, MovementPlanSource, Option<MicroHexCoord>)>,
}

/// Passive observations remain outside authoritative equality/hashes. Work is a
/// cumulative disposable snapshot; subtract snapshots to measure one real tick.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefensiveEncounterObservation {
    pub tick: SimTick,
    pub coverage: Option<FrontageCoverageObservation>,
    pub physical: Option<PhysicalFrontageObservation>,
    pub units: Vec<EncounterUnitObservation>,
    pub responses: Vec<DefensiveResponse>,
    pub threats: Vec<DefensiveThreat>,
    pub active_combats: Vec<CombatId>,
    pub work: SimulationWorkDiagnostics,
}

pub fn observe_defensive_encounter(
    state: &GameState,
    source: FrontLineOrderId,
) -> DefensiveEncounterObservation {
    DefensiveEncounterObservation {
        tick: state.clock().elapsed(),
        coverage: state.frontage_coverage_observation(source),
        physical: state.physical_frontage_observation(source),
        units: state
            .units()
            .map(|unit| EncounterUnitObservation {
                unit: unit.id(),
                faction: unit.faction(),
                role: unit.role(),
                position: unit.position(),
                strength: unit.strength().value(),
                organisation: unit.organisation().value(),
                disposition: unit.disposition(),
                order_issued_at: state.order(unit.id()).map(|order| order.issued_at()),
                order: state.order(unit.id()).map(|order| {
                    (
                        order.revision(),
                        order.status(),
                        order.source(),
                        order.destination(),
                    )
                }),
            })
            .collect(),
        responses: state
            .defensive_operation(source)
            .map(|operation| operation.responses.values().cloned().collect())
            .unwrap_or_default(),
        threats: state
            .defensive_operation(source)
            .map(|operation| operation.threats.values().cloned().collect())
            .unwrap_or_default(),
        active_combats: state
            .combats()
            .filter(|combat| combat.status() == CombatStatus::Active)
            .map(|combat| combat.id())
            .collect(),
        work: state.work_diagnostics(),
    }
}

#[cfg(test)]
mod tests;
