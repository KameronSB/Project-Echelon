use std::{error::Error, fmt};

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    CommandResult, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    FrontLineCommandResult, FrontLineEdge, FrontLineOrderId, FrontLineRejection, GameCommand,
    GameState, HexDirection, MovementProfile, OobStructuralPolicy, OobValidationError,
    OrderOfBattleDefinition, TerritorialControl, Unit, UnitId, UnitPlacementError, UnitRole,
    validate_front_line_edges,
};

struct ProvisionalUnit {
    id: u32,
    faction: FactionId,
    label: &'static str,
    q: i32,
    r: i32,
    role: UnitRole,
}

const PROVISIONAL_UNITS: [ProvisionalUnit; 60] = [
    ProvisionalUnit {
        id: 1001,
        faction: FactionId::SideA,
        label: "A-01",
        q: -4,
        r: -2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1002,
        faction: FactionId::SideA,
        label: "A-02",
        q: -3,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1003,
        faction: FactionId::SideA,
        label: "A-03",
        q: -2,
        r: -3,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1004,
        faction: FactionId::SideA,
        label: "A-04",
        q: -1,
        r: -2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1005,
        faction: FactionId::SideA,
        label: "A-05",
        q: -5,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1006,
        faction: FactionId::SideA,
        label: "A-06",
        q: -4,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1007,
        faction: FactionId::SideA,
        label: "A-07",
        q: -3,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1008,
        faction: FactionId::SideA,
        label: "A-08",
        q: -2,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1009,
        faction: FactionId::SideA,
        label: "A-09",
        q: -1,
        r: -3,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1010,
        faction: FactionId::SideA,
        label: "A-I01",
        q: -5,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1011,
        faction: FactionId::SideA,
        label: "A-I02",
        q: -4,
        r: 2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1012,
        faction: FactionId::SideA,
        label: "A-I03",
        q: -3,
        r: 2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1090,
        faction: FactionId::SideA,
        label: "A-DIV-HQ",
        q: -5,
        r: -1,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 1190,
        faction: FactionId::SideA,
        label: "A-REG-HQ",
        q: -4,
        r: 0,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 1091,
        faction: FactionId::SideA,
        label: "A-CORPS-HQ",
        q: -6,
        r: -1,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 1013,
        faction: FactionId::SideA,
        label: "A-B01",
        q: -7,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1014,
        faction: FactionId::SideA,
        label: "A-B02",
        q: -7,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1015,
        faction: FactionId::SideA,
        label: "A-B03",
        q: -6,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1016,
        faction: FactionId::SideA,
        label: "A-B04",
        q: -6,
        r: 2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1290,
        faction: FactionId::SideA,
        label: "A-BDE-HQ",
        q: -7,
        r: 2,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 2001,
        faction: FactionId::SideB,
        label: "B-01",
        q: 4,
        r: 2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2002,
        faction: FactionId::SideB,
        label: "B-02",
        q: 3,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2003,
        faction: FactionId::SideB,
        label: "B-03",
        q: 2,
        r: 3,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2004,
        faction: FactionId::SideB,
        label: "B-04",
        q: 1,
        r: 2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2005,
        faction: FactionId::SideB,
        label: "B-05",
        q: 5,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2006,
        faction: FactionId::SideB,
        label: "B-06",
        q: 4,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2007,
        faction: FactionId::SideB,
        label: "B-07",
        q: 3,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2008,
        faction: FactionId::SideB,
        label: "B-08",
        q: 2,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2009,
        faction: FactionId::SideB,
        label: "B-09",
        q: 1,
        r: 3,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2010,
        faction: FactionId::SideB,
        label: "B-I01",
        q: 5,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2011,
        faction: FactionId::SideB,
        label: "B-I02",
        q: 4,
        r: -2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2012,
        faction: FactionId::SideB,
        label: "B-I03",
        q: 3,
        r: -2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2090,
        faction: FactionId::SideB,
        label: "B-DIV-HQ",
        q: 5,
        r: 1,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 2190,
        faction: FactionId::SideB,
        label: "B-REG-HQ",
        q: 4,
        r: 0,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 2091,
        faction: FactionId::SideB,
        label: "B-CORPS-HQ",
        q: 6,
        r: 1,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 2013,
        faction: FactionId::SideB,
        label: "B-B01",
        q: 7,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2014,
        faction: FactionId::SideB,
        label: "B-B02",
        q: 7,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2015,
        faction: FactionId::SideB,
        label: "B-B03",
        q: 6,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2016,
        faction: FactionId::SideB,
        label: "B-B04",
        q: 6,
        r: -2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2290,
        faction: FactionId::SideB,
        label: "B-BDE-HQ",
        q: 7,
        r: -2,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 1020,
        faction: FactionId::SideA,
        label: "A2-01",
        q: -8,
        r: -2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1021,
        faction: FactionId::SideA,
        label: "A2-02",
        q: -8,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1022,
        faction: FactionId::SideA,
        label: "A2-03",
        q: -8,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1023,
        faction: FactionId::SideA,
        label: "A2-04",
        q: -8,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1024,
        faction: FactionId::SideA,
        label: "A2-05",
        q: -8,
        r: 2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1025,
        faction: FactionId::SideA,
        label: "A2-06",
        q: -9,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1026,
        faction: FactionId::SideA,
        label: "A2-07",
        q: -9,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1027,
        faction: FactionId::SideA,
        label: "A2-08",
        q: -9,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1028,
        faction: FactionId::SideA,
        label: "A2-09",
        q: -10,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 1490,
        faction: FactionId::SideA,
        label: "A-2DIV-HQ",
        q: -7,
        r: -3,
        role: UnitRole::Headquarters,
    },
    ProvisionalUnit {
        id: 2020,
        faction: FactionId::SideB,
        label: "B2-01",
        q: 8,
        r: 2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2021,
        faction: FactionId::SideB,
        label: "B2-02",
        q: 8,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2022,
        faction: FactionId::SideB,
        label: "B2-03",
        q: 8,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2023,
        faction: FactionId::SideB,
        label: "B2-04",
        q: 8,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2024,
        faction: FactionId::SideB,
        label: "B2-05",
        q: 8,
        r: -2,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2025,
        faction: FactionId::SideB,
        label: "B2-06",
        q: 9,
        r: 1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2026,
        faction: FactionId::SideB,
        label: "B2-07",
        q: 9,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2027,
        faction: FactionId::SideB,
        label: "B2-08",
        q: 9,
        r: -1,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2028,
        faction: FactionId::SideB,
        label: "B2-09",
        q: 10,
        r: 0,
        role: UnitRole::Battalion,
    },
    ProvisionalUnit {
        id: 2490,
        faction: FactionId::SideB,
        label: "B-2DIV-HQ",
        q: 7,
        r: 3,
        role: UnitRole::Headquarters,
    },
];

/// Failure while assembling deterministic provisional scenario data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProvisionalScenarioError {
    Unit(UnitPlacementError),
    OrderOfBattle(OobValidationError),
}

impl fmt::Display for ProvisionalScenarioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unit(error) => error.fmt(formatter),
            Self::OrderOfBattle(error) => error.fmt(formatter),
        }
    }
}
impl Error for ProvisionalScenarioError {}
impl From<UnitPlacementError> for ProvisionalScenarioError {
    fn from(value: UnitPlacementError) -> Self {
        Self::Unit(value)
    }
}
impl From<OobValidationError> for ProvisionalScenarioError {
    fn from(value: OobValidationError) -> Self {
        Self::OrderOfBattle(value)
    }
}

/// Builds symmetric standard Divisions, independent Regiments and independent Brigades.
pub fn build_provisional_scenario(map: MicroHexMap) -> Result<GameState, ProvisionalScenarioError> {
    build_scenario_divisions(map, true)
}

#[cfg(test)]
pub(crate) fn build_two_division_fixture(
    map: MicroHexMap,
) -> Result<GameState, ProvisionalScenarioError> {
    build_scenario_divisions(map, false)
}

fn build_scenario_divisions(
    map: MicroHexMap,
    third_division: bool,
) -> Result<GameState, ProvisionalScenarioError> {
    let mut state = GameState::new(map);
    for provisional in PROVISIONAL_UNITS {
        if third_division && matches!(provisional.id, 1091 | 2091) {
            continue;
        }
        state.insert_unit(Unit::new_with_role(
            UnitId::new(provisional.id),
            provisional.faction,
            provisional.label,
            MicroHexCoord::new(provisional.q, provisional.r),
            MovementProfile::ProvisionalGround,
            provisional.role,
        ))?;
    }
    // The third Division uses symmetric free rear cells and preserves all existing placements.
    for offset in 0..if third_division { 10u32 } else { 0 } {
        let position = state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .filter(|cell| {
                let opposite = MicroHexCoord::new(-cell.q(), -cell.r());
                cell.q() <= -3
                    // Preserve existing third-Division placements when removing
                    // the old Force HQ seed from standard startup.
                    && *cell != MicroHexCoord::new(-6, -1)
                    && state.occupants_at(*cell).is_empty()
                    && state.occupants_at(opposite).is_empty()
                    && state.map().get(*cell).is_some_and(|t| t.is_traversable())
                    && state
                        .map()
                        .get(opposite)
                        .is_some_and(|t| t.is_traversable())
            })
            .min_by_key(|cell| (cell.distance_to(MicroHexCoord::new(-6, 3)), *cell))
            .ok_or(ProvisionalScenarioError::OrderOfBattle(
                OobValidationError::InvalidPolicy("third Division placement"),
            ))?;
        for (faction, base, cell) in [
            (FactionId::SideA, 0, position),
            (
                FactionId::SideB,
                1000,
                MicroHexCoord::new(-position.q(), -position.r()),
            ),
        ] {
            let (id, role) = if offset == 9 {
                (1590 + base, UnitRole::Headquarters)
            } else {
                (1040 + base + offset, UnitRole::Battalion)
            };
            state.insert_unit(Unit::new_with_role(
                UnitId::new(id),
                faction,
                format!("{} 3rd Division {}", faction.technical_label(), offset + 1),
                cell,
                MovementProfile::ProvisionalGround,
                role,
            ))?;
        }
    }
    let mut definition = provisional_oob_definition(!third_division);
    if !third_division {
        definition.formations.retain(
            |f| !matches!(f.id().value(), 140..=143 | 240..=243 | 10040..=10048 | 20040..=20048),
        );
    }
    state.install_order_of_battle(definition)?;
    state.install_provisional_control();
    Ok(state)
}

/// Fictional local battle on imported geography. Ownership and deployment are scenario data.
/// The full regional split is visible; only a seven-edge sector receives formation orders.
pub fn build_northern_italy_scenario(map: MicroHexMap) -> Result<GameState, String> {
    build_northern_italy_from_state(GameState::new(map), None)
}

/// Same multi-formation sandbox with an explicit immutable river rule binding.
pub fn build_northern_italy_river_scenario(
    map: MicroHexMap,
    crossings: crate::RiverCrossings,
) -> Result<GameState, String> {
    let mut state = GameState::new(map);
    state.set_river_crossings(crossings)?;
    build_northern_italy_from_state(state, None)
}

/// Same V3 sandbox, enabling authored supply before its opening orders.
pub fn build_northern_italy_supply_scenario(
    map: MicroHexMap,
    crossings: crate::RiverCrossings,
) -> Result<GameState, String> {
    let mut state = GameState::new(map);
    state.set_river_crossings(crossings)?;
    build_northern_italy_from_state(state, Some(crate::northern_italy_supply_config()))
}

fn build_northern_italy_from_state(
    mut state: GameState,
    supply: Option<crate::SupplyConfig>,
) -> Result<GameState, String> {
    deploy_northern_italy_roster(&mut state)?;
    if let Some(config) = supply {
        state.enable_supply(config)?;
    }
    install_northern_italy_sectors(&mut state)?;
    Ok(state)
}

/// Reuses the imported sandbox's placement and administrative roster without issuing orders.
pub(crate) fn deploy_northern_italy_roster(state: &mut GameState) -> Result<(), String> {
    deploy_italy_roster(state, false)
}

pub(crate) fn deploy_italy_roster(state: &mut GameState, mixed: bool) -> Result<(), String> {
    deploy_italy_units(state, mixed, false)
}

/// Only the specialist exercises use the armoured border detachment.
pub(crate) fn deploy_italy_units(
    state: &mut GameState,
    mixed: bool,
    armoured_border: bool,
) -> Result<(), String> {
    use crate::BattalionType::*;
    let template = build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let coordinates = state
        .map()
        .iter()
        .map(|t| t.coordinate())
        .collect::<Vec<_>>();
    for coord in coordinates {
        let faction = if coord.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(coord, TerritorialControl::Controlled(faction))
            .map_err(|e| format!("control: {e:?}"))?;
    }
    for unit in template.units() {
        let position = state
            .map()
            .iter()
            .filter(|t| t.is_traversable())
            .map(|t| t.coordinate())
            .filter(|&c| {
                state.control_at(c) == Some(TerritorialControl::Controlled(unit.faction()))
                    && state.occupants_at(c).is_empty()
            })
            .min_by_key(|c| (c.distance_to(unit.position()), *c))
            .ok_or("no legal Italy deployment")?;
        // Preserve the physical slots and reporting hierarchy. Each side
        // gets mixed organic and independent formations. B's fourth
        // Battalion holds the comparative infantry defence.
        let deployed = if mixed && unit.role() == UnitRole::Battalion {
            let kind = match unit.id().value() {
                2004 if armoured_border => LightArmour,
                1004 | 1015 | 2015 => LightArmour,
                1002 | 2002 | 1011 | 2011 | 1022 | 2022 => MotorisedInfantry,
                1003 | 2003 | 1012 | 2012 | 1040 | 2040 => CavalryRecon,
                1005 | 2005 | 1014 | 2014 => ArmouredCarRecon,
                1006 | 2006 | 1020 | 2020 => MotorisedRecon,
                _ => Infantry,
            };
            Unit::new_battalion(
                unit.id(),
                unit.faction(),
                unit.technical_label(),
                position,
                kind,
            )
        } else {
            Unit::new_with_role(
                unit.id(),
                unit.faction(),
                unit.technical_label(),
                position,
                unit.movement_profile(),
                unit.role(),
            )
        };
        state.insert_unit(deployed).map_err(|e| e.to_string())?;
    }
    state
        .install_order_of_battle(provisional_oob_definition(false))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn install_northern_italy_sectors(state: &mut GameState) -> Result<(), String> {
    let mut edges = Vec::new();
    for r in -3..=0 {
        let friendly = MicroHexCoord::new(0, r);
        for opposing in [MicroHexCoord::new(1, r - 1), MicroHexCoord::new(1, r)] {
            let index = friendly
                .checked_neighbours()
                .ok_or("coordinate overflow")?
                .iter()
                .position(|c| *c == opposing)
                .ok_or("nonadjacent Italy contact")?;
            edges.push(FrontLineEdge::new(
                friendly,
                opposing,
                HexDirection::ALL[index],
            ));
        }
    }
    edges.pop();
    validate_front_line_edges(state, FactionId::SideA, &edges)
        .map_err(|e| format!("Italy sector: {e:?}"))?;
    for (faction, formation, line) in [
        (FactionId::SideA, 110, edges.clone()),
        (FactionId::SideB, 210, reverse_front_line_chain(&edges)),
    ] {
        match state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: faction,
            commanding_formation: FormationId::new(formation),
            edges: line,
        }) {
            CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. }) => {}
            other => return Err(format!("Italy deployment: {other:?}")),
        }
    }
    Ok(())
}

/// Installs two optional deterministic Division-owned demonstration frontlines.
///
/// This is separate from map/control construction so headless rule tests can
/// opt into scenario-owned orders. Standard application startup does not call this.
pub fn install_provisional_front_lines(
    state: &mut GameState,
) -> Result<[FrontLineOrderId; 2], FrontLineRejection> {
    let a_edges = provisional_front_line_chain(state, FactionId::SideA)
        .ok_or(FrontLineRejection::EmptyGeometry)?;
    let mut ids = [FrontLineOrderId::new(0); 2];
    for (slot, faction, formation, edges) in [
        (0, FactionId::SideA, FormationId::new(110), a_edges.clone()),
        (
            1,
            FactionId::SideB,
            FormationId::new(210),
            reverse_front_line_chain(&a_edges),
        ),
    ] {
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: faction,
            commanding_formation: formation,
            edges,
        });
        match result {
            CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => {
                ids[slot] = order_id;
            }
            CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(reason)) => {
                return Err(reason);
            }
            _ => return Err(FrontLineRejection::EmptyGeometry),
        }
    }
    Ok(ids)
}

fn provisional_front_line_chain(
    state: &GameState,
    faction: FactionId,
) -> Option<Vec<FrontLineEdge>> {
    let mut candidates = state
        .control()
        .filter_map(|(friendly, control)| {
            (control == TerritorialControl::Controlled(faction)).then_some(friendly)
        })
        .flat_map(|friendly| {
            friendly
                .checked_neighbours()
                .into_iter()
                .flatten()
                .enumerate()
                .filter(move |(_, opposing)| {
                    state.control_at(*opposing).is_some()
                        && state.control_at(*opposing)
                            != Some(TerritorialControl::Controlled(faction))
                })
                .map(move |(index, opposing)| {
                    FrontLineEdge::new(friendly, opposing, HexDirection::ALL[index])
                })
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    for first in &candidates {
        for second in &candidates {
            let prefix = [*first, *second];
            if validate_front_line_edges(state, faction, &prefix).is_err() {
                continue;
            }
            for third in &candidates {
                if let Ok(chain) =
                    validate_front_line_edges(state, faction, &[*first, *second, *third])
                {
                    return Some(chain);
                }
            }
        }
    }
    None
}

fn reverse_front_line_chain(edges: &[FrontLineEdge]) -> Vec<FrontLineEdge> {
    edges
        .iter()
        .rev()
        .map(|edge| {
            FrontLineEdge::new(
                edge.opposing(),
                edge.friendly(),
                HexDirection::ALL[(edge.direction() as usize + 3) % HexDirection::ALL.len()],
            )
        })
        .collect()
}

pub(crate) fn provisional_oob_definition(legacy_hierarchy: bool) -> OrderOfBattleDefinition {
    let mut formations = Vec::with_capacity(80);
    add_side_oob(
        &mut formations,
        FactionId::SideA,
        100,
        101,
        102,
        [
            StandardDivisionSpec {
                division: 110,
                regiments: [111, 113, 114],
                leaves: [
                    10001, 10002, 10003, 10004, 10005, 10006, 10007, 10008, 10009,
                ],
                battalions: [1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1009],
                hq: 1090,
                designation: "1st",
                display_order: 0,
            },
            StandardDivisionSpec {
                division: 130,
                regiments: [131, 132, 133],
                leaves: [
                    10020, 10021, 10022, 10023, 10024, 10025, 10026, 10027, 10028,
                ],
                battalions: [1020, 1021, 1022, 1023, 1024, 1025, 1026, 1027, 1028],
                hq: 1490,
                designation: "2nd",
                display_order: 1,
            },
        ],
        112,
        [10010, 10011, 10012],
        [1010, 1011, 1012],
        1190,
        1091,
        115,
        [116, 117],
        [10013, 10014, 10015, 10016],
        [1013, 1014, 1015, 1016],
        1290,
        "A",
        legacy_hierarchy,
    );
    add_side_oob(
        &mut formations,
        FactionId::SideB,
        200,
        201,
        202,
        [
            StandardDivisionSpec {
                division: 210,
                regiments: [211, 213, 214],
                leaves: [
                    20001, 20002, 20003, 20004, 20005, 20006, 20007, 20008, 20009,
                ],
                battalions: [2001, 2002, 2003, 2004, 2005, 2006, 2007, 2008, 2009],
                hq: 2090,
                designation: "1st",
                display_order: 0,
            },
            StandardDivisionSpec {
                division: 230,
                regiments: [231, 232, 233],
                leaves: [
                    20020, 20021, 20022, 20023, 20024, 20025, 20026, 20027, 20028,
                ],
                battalions: [2020, 2021, 2022, 2023, 2024, 2025, 2026, 2027, 2028],
                hq: 2490,
                designation: "2nd",
                display_order: 1,
            },
        ],
        212,
        [20010, 20011, 20012],
        [2010, 2011, 2012],
        2190,
        2091,
        215,
        [216, 217],
        [20013, 20014, 20015, 20016],
        [2013, 2014, 2015, 2016],
        2290,
        "B",
        legacy_hierarchy,
    );
    for (faction, side, base, unit_base, leaf_base) in [
        (FactionId::SideA, "A", 0, 0, 0),
        (FactionId::SideB, "B", 100, 1000, 10000),
    ] {
        add_standard_division(
            &mut formations,
            faction,
            legacy_hierarchy.then_some(FormationId::new(102 + base)),
            side,
            StandardDivisionSpec {
                division: 140 + base,
                regiments: [141 + base, 142 + base, 143 + base],
                leaves: std::array::from_fn(|i| 10040 + leaf_base + i as u32),
                battalions: std::array::from_fn(|i| 1040 + unit_base + i as u32),
                hq: 1590 + unit_base,
                designation: "3rd",
                display_order: if legacy_hierarchy { 4 } else { 2 },
            },
        );
    }
    OrderOfBattleDefinition {
        policy: OobStructuralPolicy::provisional(),
        formations,
        operational_assignments: Vec::new(),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct StandardDivisionSpec {
    pub(crate) division: u32,
    pub(crate) regiments: [u32; 3],
    pub(crate) leaves: [u32; 9],
    pub(crate) battalions: [u32; 9],
    pub(crate) hq: u32,
    pub(crate) designation: &'static str,
    pub(crate) display_order: u16,
}

#[allow(clippy::too_many_arguments)]
fn add_side_oob(
    records: &mut Vec<FormationRecord>,
    faction: FactionId,
    force: u32,
    army: u32,
    corps: u32,
    divisions: [StandardDivisionSpec; 2],
    independent_regiment: u32,
    independent_leaves: [u32; 3],
    independent_battalions: [u32; 3],
    independent_regiment_hq: u32,
    corps_hq: u32,
    independent_brigade: u32,
    brigade_regiments: [u32; 2],
    brigade_leaves: [u32; 4],
    brigade_battalions: [u32; 4],
    brigade_hq: u32,
    side: &str,
    legacy_hierarchy: bool,
) {
    let force_id = FormationId::new(force);
    let army_id = FormationId::new(army);
    let corps_id = FormationId::new(corps);
    if legacy_hierarchy {
        records.push(
            FormationRecord::new(
                force_id,
                FormationKind::Force,
                faction,
                format!("{side} Force"),
                None,
                0,
                None,
                None,
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
            .with_command_host(corps_id),
        );
        records.push(
            FormationRecord::new(
                army_id,
                FormationKind::Army,
                faction,
                format!("{side} Army"),
                Some(force_id),
                0,
                None,
                None,
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
            .with_command_host(corps_id),
        );
        records.push(
            FormationRecord::new(
                corps_id,
                FormationKind::ArmyCorps,
                faction,
                format!("{side} Corps"),
                Some(army_id),
                0,
                None,
                Some(UnitId::new(corps_hq)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
    }
    let parent_id = legacy_hierarchy.then_some(corps_id);
    for division in divisions {
        add_standard_division(records, faction, parent_id, side, division);
    }

    let independent_regiment_id = FormationId::new(independent_regiment);
    records.push(
        FormationRecord::new(
            independent_regiment_id,
            FormationKind::Regiment,
            faction,
            format!("{side} Independent Regiment"),
            parent_id,
            if legacy_hierarchy { 2 } else { 4 },
            None,
            Some(UnitId::new(independent_regiment_hq)),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    for leaf_offset in 0..3 {
        records.push(FormationRecord::new(
            FormationId::new(independent_leaves[leaf_offset]),
            FormationKind::BattalionFormation,
            faction,
            format!("{side} Independent Battalion {}", leaf_offset + 1),
            Some(independent_regiment_id),
            leaf_offset as u16,
            Some(UnitId::new(independent_battalions[leaf_offset])),
            None,
            true,
        ));
    }

    let independent_brigade_id = FormationId::new(independent_brigade);
    records.push(
        FormationRecord::new(
            independent_brigade_id,
            FormationKind::Brigade,
            faction,
            format!("{side} Independent Brigade"),
            parent_id,
            3,
            None,
            Some(UnitId::new(brigade_hq)),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    for (regiment_offset, regiment) in brigade_regiments.into_iter().enumerate() {
        let regiment_id = FormationId::new(regiment);
        records.push(FormationRecord::new(
            regiment_id,
            FormationKind::Regiment,
            faction,
            format!("{side} Brigade Regiment {}", regiment_offset + 1),
            Some(independent_brigade_id),
            regiment_offset as u16,
            None,
            None,
            true,
        ));
        for leaf_offset in 0..2 {
            let index = regiment_offset * 2 + leaf_offset;
            records.push(FormationRecord::new(
                FormationId::new(brigade_leaves[index]),
                FormationKind::BattalionFormation,
                faction,
                format!("{side} Brigade Battalion {}", index + 1),
                Some(regiment_id),
                leaf_offset as u16,
                Some(UnitId::new(brigade_battalions[index])),
                None,
                true,
            ));
        }
    }
}

pub(crate) fn add_standard_division(
    records: &mut Vec<FormationRecord>,
    faction: FactionId,
    parent: Option<FormationId>,
    side: &str,
    division: StandardDivisionSpec,
) {
    let division_id = FormationId::new(division.division);
    records.push(
        FormationRecord::new(
            division_id,
            FormationKind::Division,
            faction,
            format!("{side} {} Infantry Division", division.designation),
            parent,
            division.display_order,
            None,
            Some(UnitId::new(division.hq)),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    for (regiment_offset, regiment) in division.regiments.into_iter().enumerate() {
        let regiment_id = FormationId::new(regiment);
        records.push(FormationRecord::new(
            regiment_id,
            FormationKind::Regiment,
            faction,
            format!(
                "{side} {} Division Regiment {}",
                division.designation,
                regiment_offset + 1
            ),
            Some(division_id),
            regiment_offset as u16,
            None,
            None,
            true,
        ));
        for leaf_offset in 0..3 {
            let index = regiment_offset * 3 + leaf_offset;
            records.push(FormationRecord::new(
                FormationId::new(division.leaves[index]),
                FormationKind::BattalionFormation,
                faction,
                format!(
                    "{side} {} Division Battalion {}",
                    division.designation,
                    index + 1
                ),
                Some(regiment_id),
                leaf_offset as u16,
                Some(UnitId::new(division.battalions[index])),
                None,
                true,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{build_provisional_scenario, install_provisional_front_lines};
    use crate::{
        AttackUnitFailureReason, CommandResult, CorpsCreationRejection, CorpsCreationResult,
        DEFAULT_PLANNING_HORIZON, FactionId, FormationId, FormationKind, FormationProvenance,
        FormationRecord, FrontLineCommandResult, FrontLineSectorPartitionPolicy,
        FrontLineSubordinateStrength, GameCommand, MovementProfile, Organisation, Strength,
        TerritorialControl, TravelTicks, Unit, UnitDisposition, UnitId, UnitRole,
        partition_front_line_frontage, reachable_area,
    };
    use ech_core::{MicroHexCoord, SyntheticMapConfig, generate_synthetic_map};
    use std::collections::BTreeSet;

    fn scenario() -> crate::GameState {
        build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn startup_has_no_operations_or_dangling_higher_command_owners() {
        let mut state = scenario();
        let control = state.control().collect::<Vec<_>>();
        for _ in 0..20 {
            assert_eq!(state.front_line_orders().count(), 0);
            assert_eq!(state.offensive_plans().count(), 0);
            assert_eq!(state.fallback_plans().count(), 0);
            assert!(
                state
                    .oob()
                    .formations()
                    .all(|f| state.reserve_formation(f.id()).is_none())
            );
            assert!(state.units().all(
                |u| state.order(u.id()).is_none() && state.destination_intent(u.id()).is_none()
            ));
            for removed in [100, 101, 102, 200, 201, 202] {
                assert!(state.oob().formation(FormationId::new(removed)).is_none());
            }
            state.advance_one_tick();
        }
        assert_eq!(state.control().collect::<Vec<_>>(), control);
        assert!(
            !state
                .territorial_boundary(FactionId::SideA)
                .edges()
                .is_empty()
        );
    }

    #[test]
    fn removed_force_cannot_take_operational_execution() {
        let mut state = scenario();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let before = state.clone();
        assert_eq!(
            state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: FormationId::new(100),
                edges: vec![edge]
            }),
            CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
                crate::FrontLineRejection::UnknownFormation
            ))
        );
        assert!(matches!(
            state.apply_command(&GameCommand::SetReserveFormation {
                issuing_faction: FactionId::SideA,
                owner: FormationId::new(100),
                formation: FormationId::new(115),
                designated: true
            }),
            CommandResult::ReserveFormation(crate::ReserveFormationResult::Rejected(_))
        ));
        assert_eq!(state, before);
    }

    #[test]
    fn all_provisional_units_occupy_existing_traversable_tiles() {
        let state = scenario();
        assert_eq!(state.units().len(), 78);
        for unit in state.units() {
            assert!(state.map().get(unit.position()).unwrap().is_traversable());
            assert_eq!(state.occupant_at(unit.position()), Some(unit.id()));
        }
    }

    #[test]
    fn provisional_scenario_construction_is_deterministic() {
        assert_eq!(scenario(), scenario());
    }

    #[test]
    fn provisional_ids_coordinates_and_factions_are_valid() {
        let state = scenario();
        assert_eq!(
            state
                .units()
                .map(|unit| unit.id())
                .collect::<BTreeSet<_>>()
                .len(),
            78
        );
        assert_eq!(
            state
                .units()
                .map(|unit| unit.position())
                .collect::<BTreeSet<_>>()
                .len(),
            78
        );
        assert_eq!(
            state
                .units()
                .map(|unit| unit.faction())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([FactionId::SideA, FactionId::SideB])
        );
    }

    #[test]
    fn every_battalion_has_exactly_one_administrative_leaf() {
        let state = scenario();
        for unit in state
            .units()
            .filter(|unit| unit.role() == UnitRole::Battalion)
        {
            let leaf = state.oob().battalion_formation_for_unit(unit.id()).unwrap();
            assert_eq!(leaf.kind(), FormationKind::BattalionFormation);
            assert_eq!(leaf.unit(), Some(unit.id()));
        }
        assert_eq!(
            state
                .oob()
                .formations()
                .filter(|record| record.kind() == FormationKind::BattalionFormation)
                .count(),
            68
        );
    }

    #[test]
    fn every_division_has_its_distinct_on_map_hq() {
        let state = scenario();
        for (division, hq) in [
            (FormationId::new(110), UnitId::new(1090)),
            (FormationId::new(130), UnitId::new(1490)),
            (FormationId::new(210), UnitId::new(2090)),
            (FormationId::new(230), UnitId::new(2490)),
        ] {
            let record = state.oob().formation(division).unwrap();
            assert_eq!(record.hq_unit(), Some(hq));
            assert_eq!(state.unit(hq).unwrap().role(), UnitRole::Headquarters);
            assert_ne!(u64::from(division.value()), u64::from(hq.value()));
        }
    }

    #[test]
    fn independent_regiments_have_stable_own_headquarters() {
        let state = scenario();
        for (regiment, hq, coordinate) in [
            (
                FormationId::new(112),
                UnitId::new(1190),
                MicroHexCoord::new(-4, 0),
            ),
            (
                FormationId::new(212),
                UnitId::new(2190),
                MicroHexCoord::new(4, 0),
            ),
        ] {
            let record = state.oob().formation(regiment).unwrap();
            assert_eq!(record.hq_unit(), Some(hq));
            assert_eq!(state.oob().hq_formation_for_unit(hq), Some(record));
            let unit = state.unit(hq).unwrap();
            assert_eq!(unit.role(), UnitRole::Headquarters);
            assert_eq!(unit.position(), coordinate);
            assert_eq!(state.occupant_at(coordinate), Some(hq));
        }
    }

    #[test]
    fn independent_brigades_have_symmetric_structure_without_force_hqs() {
        let state = scenario();
        for (corps, corps_hq, brigade, brigade_hq, battalions) in [
            (100, 1091, 115, 1290, 1013..=1016),
            (200, 2091, 215, 2290, 2013..=2016),
        ] {
            assert!(state.oob().formation(FormationId::new(corps)).is_none());
            assert!(state.unit(UnitId::new(corps_hq)).is_none());

            let brigade = state.oob().formation(FormationId::new(brigade)).unwrap();
            assert_eq!(brigade.kind(), FormationKind::Brigade);
            assert_eq!(brigade.hq_unit(), Some(UnitId::new(brigade_hq)));
            let regiments = state.oob().children(brigade.id()).collect::<Vec<_>>();
            assert_eq!(regiments.len(), 2);
            assert!(
                regiments
                    .iter()
                    .all(|regiment| state.oob().children(regiment.id()).count() == 2)
            );
            assert_eq!(
                state.effective_operational_manoeuvre_battalion_ids(brigade.id()),
                battalions.map(UnitId::new).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn every_owned_scenario_headquarters_can_replace_and_append_move_but_cannot_attack() {
        let baseline = scenario();
        for (formation_id, headquarters_unit) in [
            (112, 1190),
            (115, 1290),
            (110, 1090),
            (130, 1490),
            (140, 1590),
            (212, 2190),
            (215, 2290),
            (210, 2090),
            (230, 2490),
            (240, 2590),
        ] {
            let formation_id = FormationId::new(formation_id);
            let headquarters_unit = UnitId::new(headquarters_unit);
            let record = baseline.oob().formation(formation_id).unwrap();
            assert_eq!(record.hq_unit(), Some(headquarters_unit));
            assert!(matches!(
                record.kind(),
                FormationKind::Regiment
                    | FormationKind::Brigade
                    | FormationKind::Division
                    | FormationKind::Force
            ));
            let unit = baseline.unit(headquarters_unit).unwrap();
            assert_eq!(unit.role(), UnitRole::Headquarters);
            assert!(unit.may_manoeuvre());
            assert!(!unit.may_initiate_combat());
            assert_eq!(
                baseline.attack_readiness(headquarters_unit),
                Err(AttackUnitFailureReason::NonCombatUnit)
            );

            let first = crate::movement::reachable_friendly_area(
                &baseline,
                headquarters_unit,
                crate::UNBOUNDED_ROUTE_HORIZON,
            )
            .unwrap()
            .iter()
            .map(|(coordinate, _)| coordinate)
            .find(|coordinate| {
                *coordinate != unit.position()
                    && baseline.occupants_at(*coordinate).is_empty()
                    && baseline.control_at(*coordinate)
                        == Some(TerritorialControl::Controlled(unit.faction()))
            })
            .expect("each physical scenario HQ has a friendly reachable destination");
            let second = crate::movement::reachable_friendly_area_from(
                &baseline,
                headquarters_unit,
                first,
                crate::UNBOUNDED_ROUTE_HORIZON,
            )
            .unwrap()
            .iter()
            .map(|(coordinate, _)| coordinate)
            .find(|coordinate| {
                *coordinate != unit.position()
                    && *coordinate != first
                    && baseline.occupants_at(*coordinate).is_empty()
                    && baseline.control_at(*coordinate)
                        == Some(TerritorialControl::Controlled(unit.faction()))
            })
            .expect("each physical scenario HQ has a second friendly reachable destination");
            let mut candidate = baseline.clone();
            assert!(matches!(
                candidate.apply_command(&GameCommand::ReplaceMovementPlan {
                    unit_id: headquarters_unit,
                    destination: first,
                }),
                CommandResult::MovementPlanReplaced { .. }
            ));
            assert!(matches!(
                candidate.apply_command(&GameCommand::AppendMovementWaypoint {
                    unit_id: headquarters_unit,
                    destination: second,
                }),
                CommandResult::MovementWaypointAppended {
                    waypoint_count: 2,
                    ..
                }
            ));
            assert_eq!(
                candidate
                    .order(headquarters_unit)
                    .unwrap()
                    .waypoints()
                    .map(crate::MovementWaypoint::coordinate)
                    .collect::<Vec<_>>(),
                [first, second],
                "{:?} HQ",
                record.kind()
            );
            assert!(candidate.destination_intents().next().is_none());
            assert!(candidate.combats().next().is_none());
        }
    }

    #[test]
    fn standard_infantry_divisions_have_three_by_three_manoeuvre_structure() {
        let state = scenario();
        for (division, expected_units) in [
            (
                FormationId::new(110),
                (1001..=1009).map(UnitId::new).collect::<Vec<_>>(),
            ),
            (
                FormationId::new(210),
                (2001..=2009).map(UnitId::new).collect::<Vec<_>>(),
            ),
            (
                FormationId::new(130),
                (1020..=1028).map(UnitId::new).collect::<Vec<_>>(),
            ),
            (
                FormationId::new(230),
                (2020..=2028).map(UnitId::new).collect::<Vec<_>>(),
            ),
        ] {
            let regiments = state.oob().children(division).collect::<Vec<_>>();
            assert_eq!(regiments.len(), 3);
            assert!(
                regiments
                    .iter()
                    .all(|regiment| regiment.kind() == FormationKind::Regiment)
            );
            assert!(
                regiments
                    .iter()
                    .all(|regiment| state.oob().children(regiment.id()).count() == 3)
            );
            assert_eq!(
                state.effective_operational_manoeuvre_battalion_ids(division),
                expected_units
            );
            assert!(
                !state
                    .effective_operational_manoeuvre_battalion_ids(division)
                    .contains(&state.oob().formation(division).unwrap().hq_unit().unwrap())
            );
        }
        assert_eq!(
            state.effective_operational_manoeuvre_battalion_ids(FormationId::new(112)),
            vec![UnitId::new(1010), UnitId::new(1011), UnitId::new(1012)]
        );
        assert!(
            !state
                .effective_operational_manoeuvre_battalion_ids(FormationId::new(112))
                .contains(&UnitId::new(1190)),
            "the independently commanded Regiment HQ is not manoeuvre strength"
        );
    }

    #[test]
    fn each_second_division_can_join_a_runtime_corps_without_changing_administration() {
        for (faction, division, companion) in
            [(FactionId::SideA, 130, 112), (FactionId::SideB, 230, 212)]
        {
            let mut state = scenario();
            let result = state.apply_command(&GameCommand::CreateCorps {
                issuing_faction: faction,
                subordinate_formations: vec![
                    FormationId::new(division),
                    FormationId::new(companion),
                ],
            });
            let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) =
                result
            else {
                panic!("the second standard Division must be a valid Corps member");
            };
            assert_eq!(
                state
                    .oob()
                    .administrative_parent(FormationId::new(division))
                    .map(FormationRecord::id),
                None
            );
            assert_eq!(
                state
                    .oob()
                    .effective_parent(FormationId::new(division), state.clock().elapsed())
                    .map(FormationRecord::id),
                Some(corps_id)
            );
        }
    }

    #[test]
    fn prototype_corps_frontage_integrates_three_divisions_brigade_and_regiment_as_thirty_four() {
        let mut side_a_roster = None;
        for (faction, base, second_division) in
            [(FactionId::SideA, 0, 130), (FactionId::SideB, 100, 230)]
        {
            let mut state = scenario();
            let CommandResult::CorpsCreation(CorpsCreationResult::Created {
                corps_id: corps, ..
            }) = state.apply_command(&GameCommand::CreateCorps {
                issuing_faction: faction,
                subordinate_formations: [110, 130, 140, 115, 112]
                    .map(|id| FormationId::new(id + base))
                    .to_vec(),
            })
            else {
                panic!("explicit Corps creation");
            };
            let edge = state.territorial_boundary(faction).edges()[0];
            let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
                issuing_faction: faction,
                commanding_formation: corps,
                edges: vec![edge],
            });
            let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
                result
            else {
                panic!("the prototype Corps must own a valid frontline");
            };
            let roster = state
                .front_line_subordinate_roster_signature(order_id)
                .unwrap();
            assert_eq!(
                roster.iter().map(|(_, units)| units.len()).sum::<usize>(),
                34
            );
            assert_eq!(
                roster
                    .iter()
                    .find(|(formation, _)| *formation == FormationId::new(second_division))
                    .map(|(_, units)| units.len()),
                Some(9)
            );
            if faction == FactionId::SideA {
                side_a_roster = Some(roster);
            }
        }

        let roster = side_a_roster.unwrap();
        let strengths = roster
            .iter()
            .enumerate()
            .map(|(order, (formation, units))| {
                FrontLineSubordinateStrength::new(*formation, order, units.len())
            })
            .collect::<Vec<_>>();
        let frontage = scenario()
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .take(34)
            .collect::<Vec<_>>();
        let first = partition_front_line_frontage(
            &frontage,
            &strengths,
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();
        let second = partition_front_line_frontage(
            &frontage,
            &strengths,
            FrontLineSectorPartitionPolicy::PROVISIONAL,
        )
        .unwrap();
        assert_eq!(first, second);
        assert_eq!(
            first
                .sectors()
                .iter()
                .map(|sector| (sector.direct_subordinate(), sector.frontage_len()))
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([
                (FormationId::new(110), 9),
                (FormationId::new(130), 9),
                (FormationId::new(140), 9),
                (FormationId::new(112), 3),
                (FormationId::new(115), 4),
            ])
        );
    }

    #[test]
    fn manoeuvre_strength_ignores_organisation_but_excludes_noncombat_and_losses() {
        let mut state = scenario();
        state
            .unit_mut_for_test(UnitId::new(1001))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(0),
                Strength::new(500),
                UnitDisposition::Routed,
            );
        state
            .unit_mut_for_test(UnitId::new(1002))
            .unwrap()
            .set_combat_state_for_test(
                Organisation::new(50),
                Strength::new(0),
                UnitDisposition::Active,
            );
        state
            .unit_mut_for_test(UnitId::new(1003))
            .unwrap()
            .mark_defeated();

        let manoeuvre = state.effective_operational_manoeuvre_battalion_ids(FormationId::new(110));
        assert!(manoeuvre.contains(&UnitId::new(1001)));
        assert!(!manoeuvre.contains(&UnitId::new(1002)));
        assert!(!manoeuvre.contains(&UnitId::new(1003)));
        assert!(!manoeuvre.contains(&UnitId::new(1090)));
        assert!(manoeuvre.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn runtime_corps_creation_is_deterministic_and_preserves_administration() {
        let command = GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(112), FormationId::new(110)],
        };
        let mut first = scenario();
        let mut second = scenario();
        let unit_count = first.units().len();
        let hq_ids = first
            .oob()
            .formations()
            .filter_map(|formation| formation.hq_unit())
            .collect::<Vec<_>>();
        let structure_revision = first.oob_structure_revision();
        let operational_revision = first.operational_membership_revision();

        let first_result = first.apply_command(&command);
        let second_result = second.apply_command(&command);
        assert_eq!(first_result, second_result);
        assert_eq!(first, second);
        let CommandResult::CorpsCreation(CorpsCreationResult::Created {
            corps_id,
            headquarters_unit,
            command_host,
            direct_subordinates,
            structure_revision: result_structure_revision,
            operational_revision: result_operational_revision,
        }) = first_result
        else {
            panic!("valid stable formation selection must create one Corps");
        };

        assert_eq!(command_host, corps_id);
        assert_eq!(headquarters_unit, UnitId::new(2591));
        assert_eq!(
            direct_subordinates,
            vec![FormationId::new(110), FormationId::new(112)]
        );
        let corps = first.oob().formation(corps_id).unwrap();
        assert_eq!(corps.kind(), FormationKind::ArmyCorps);
        assert_eq!(corps.provenance(), FormationProvenance::RuntimeCreated);
        assert_eq!(corps.command_host(), None);
        assert_eq!(corps.hq_unit(), Some(headquarters_unit));
        assert_eq!(
            first.unit(headquarters_unit).unwrap().role(),
            UnitRole::Headquarters
        );
        let headquarters_position = first.unit(headquarters_unit).unwrap().position();
        let boundary = first.territorial_boundary(FactionId::SideA);
        let friendly_distance = boundary
            .edges()
            .iter()
            .map(|edge| headquarters_position.distance_to(edge.friendly()))
            .min()
            .unwrap();
        let opposing_distance = boundary
            .edges()
            .iter()
            .map(|edge| headquarters_position.distance_to(edge.opposing()))
            .min()
            .unwrap();
        assert!((4..=8).contains(&friendly_distance));
        assert!(friendly_distance < opposing_distance);
        assert!(corps.capabilities().is_independently_commandable());
        assert_eq!(
            first
                .oob()
                .administrative_parent(corps_id)
                .map(|parent| parent.id()),
            None
        );
        assert_eq!(
            first
                .oob()
                .effective_children(corps_id, first.clock().elapsed())
                .into_iter()
                .map(|child| child.id())
                .collect::<Vec<_>>(),
            direct_subordinates
        );
        assert_eq!(
            first
                .oob()
                .administrative_parent(FormationId::new(110))
                .map(|parent| parent.id()),
            None
        );
        assert_eq!(
            first
                .oob()
                .administrative_parent(FormationId::new(112))
                .map(|parent| parent.id()),
            None
        );
        assert_eq!(first.units().len(), unit_count + 1);
        let mut expected_hq_ids = hq_ids.into_iter().collect::<BTreeSet<_>>();
        expected_hq_ids.insert(headquarters_unit);
        assert_eq!(
            first
                .oob()
                .formations()
                .filter_map(|formation| formation.hq_unit())
                .collect::<BTreeSet<_>>(),
            expected_hq_ids
        );
        assert_eq!(result_structure_revision, structure_revision + 1);
        assert_eq!(result_operational_revision, operational_revision + 1);
    }

    #[test]
    fn runtime_corps_creation_uses_central_fallback_without_a_boundary() {
        let command = GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(112), FormationId::new(110)],
        };
        let mut first = scenario();
        let coordinates = first
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<MicroHexCoord>>();
        for coordinate in &coordinates {
            first
                .set_control(
                    *coordinate,
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
        assert!(first.territorial_boundary(FactionId::SideA).is_empty());
        let mut second = first.clone();
        let unit_count = first.units().len();

        let first_result = first.apply_command(&command);
        let second_result = second.apply_command(&command);
        assert_eq!(first_result, second_result);
        assert_eq!(first, second);
        let CommandResult::CorpsCreation(CorpsCreationResult::Created {
            corps_id,
            command_host,
            headquarters_unit,
            ..
        }) = first_result
        else {
            panic!("a boundary-free friendly map must use the stable central fallback");
        };
        assert_eq!(command_host, corps_id);
        assert_eq!(first.units().len(), unit_count + 1);
        assert_eq!(
            first.oob().formation(corps_id).unwrap().hq_unit(),
            Some(headquarters_unit)
        );
        let headquarters = first.unit(headquarters_unit).unwrap();
        assert_eq!(headquarters.role(), UnitRole::Headquarters);
        assert_eq!(
            first.control_at(headquarters.position()),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        assert!(
            first
                .map()
                .get(headquarters.position())
                .is_some_and(|tile| tile.is_traversable())
        );
        assert!(
            first.stack_load(headquarters.position()).value()
                <= first.stack_capacity(headquarters.position()).value()
        );
    }

    #[test]
    fn runtime_corps_creation_rejects_invalid_command_rosters_without_mutation() {
        let state = scenario();
        for (subordinate_formations, expected) in [
            (
                vec![FormationId::new(110)],
                CorpsCreationRejection::TooFewFormations {
                    minimum: 2,
                    actual: 1,
                },
            ),
            (
                vec![FormationId::new(110), FormationId::new(111)],
                CorpsCreationRejection::FormationNotIndependentlyCommandable(FormationId::new(111)),
            ),
            (
                vec![FormationId::new(110), FormationId::new(210)],
                CorpsCreationRejection::WrongFaction {
                    formation: FormationId::new(210),
                    issuing_faction: FactionId::SideA,
                },
            ),
        ] {
            let mut candidate = state.clone();
            assert_eq!(
                candidate.apply_command(&GameCommand::CreateCorps {
                    issuing_faction: FactionId::SideA,
                    subordinate_formations,
                }),
                CommandResult::CorpsCreation(CorpsCreationResult::Rejected(expected))
            );
            assert_eq!(candidate, state);
        }
    }

    #[test]
    fn runtime_corps_creation_reports_checked_unit_id_exhaustion_without_leaks() {
        let mut state = scenario();
        let coordinate = state
            .control()
            .find_map(|(coordinate, control)| {
                (control == TerritorialControl::Controlled(FactionId::SideA)
                    && state.occupants_at(coordinate).is_empty())
                .then_some(coordinate)
            })
            .unwrap();
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(u32::MAX),
                FactionId::SideA,
                "Allocator sentinel HQ",
                coordinate,
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let before = state.clone();
        assert_eq!(
            state.apply_command(&GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
            }),
            CommandResult::CorpsCreation(CorpsCreationResult::Rejected(
                CorpsCreationRejection::UnitIdExhausted
            ))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn runtime_corps_creation_rejects_direct_children_of_an_existing_runtime_corps() {
        let mut state = scenario();
        let command = GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(112), FormationId::new(110)],
        };
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) =
            state.apply_command(&command)
        else {
            panic!("the first valid command must create one runtime Corps");
        };
        let state_after_creation = state.clone();

        assert_eq!(
            state.apply_command(&command),
            CommandResult::CorpsCreation(CorpsCreationResult::Rejected(
                CorpsCreationRejection::AlreadyDirectlyCommandedByRuntimeCorps {
                    formation: FormationId::new(110),
                    corps: corps_id,
                }
            ))
        );
        assert_eq!(state, state_after_creation);
        assert_eq!(
            state
                .oob()
                .formations()
                .filter(|formation| formation.is_runtime_created())
                .map(|formation| formation.id())
                .collect::<Vec<_>>(),
            vec![corps_id]
        );
        assert_eq!(
            state
                .oob()
                .effective_children(corps_id, state.clock().elapsed())
                .into_iter()
                .map(|formation| formation.id())
                .collect::<Vec<_>>(),
            vec![FormationId::new(110), FormationId::new(112)]
        );
    }

    #[test]
    fn provisional_command_hierarchy_and_assignments_are_deterministic() {
        let state = scenario();
        assert_eq!(state.oob(), scenario().oob());
        assert!(state.oob().definition().operational_assignments.is_empty());
        assert!(state.oob().formations().all(|r| !matches!(
            r.kind(),
            FormationKind::Force | FormationKind::Army | FormationKind::ArmyCorps
        )));
        for (base, hq) in [(100, 1091), (200, 2091)] {
            assert!(state.oob().formation(FormationId::new(base)).is_none());
            assert!(state.unit(UnitId::new(hq)).is_none());
            let faction = if base == 100 {
                FactionId::SideA
            } else {
                FactionId::SideB
            };
            assert_eq!(
                state
                    .oob()
                    .roots()
                    .filter(|f| f.faction() == faction)
                    .map(FormationRecord::id)
                    .collect::<Vec<_>>(),
                [10, 30, 40, 15, 12].map(|offset| FormationId::new(base + offset))
            );
            assert_eq!(
                state
                    .oob()
                    .formations()
                    .filter(|f| f.faction() == faction
                        && f.kind() == FormationKind::Force
                        && f.hq_unit().is_some())
                    .count(),
                0
            );
            assert_eq!(
                state
                    .oob()
                    .formations()
                    .filter(|f| f.faction() == faction && f.kind() == FormationKind::Division)
                    .count(),
                3
            );
        }
        assert_eq!(
            state
                .units()
                .filter(|u| u.role() == UnitRole::Headquarters)
                .count(),
            10
        );
    }

    #[test]
    fn demonstration_front_lines_use_divisions_and_leave_corps_available() {
        let mut state = scenario();
        install_provisional_front_lines(&mut state).unwrap();
        assert_eq!(
            state
                .front_line_orders()
                .map(|order| order.commanding_formation())
                .collect::<Vec<_>>(),
            vec![FormationId::new(110), FormationId::new(210)]
        );
        for division in [FormationId::new(110), FormationId::new(210)] {
            assert_eq!(
                state
                    .front_line_order_for_formation(division)
                    .map(|order| order.commanding_formation()),
                Some(division)
            );
        }
        for corps in [FormationId::new(102), FormationId::new(202)] {
            assert!(
                state
                    .front_line_orders()
                    .all(|order| order.commanding_formation() != corps)
            );
            assert!(state.front_line_order_for_formation(corps).is_none());
        }
    }

    #[test]
    fn non_spatial_formations_add_no_map_occupancy() {
        let state = scenario();
        assert_eq!(state.units().len(), 78);
        assert_eq!(state.oob().formations().count(), 100);
        let regiments = state
            .oob()
            .formations()
            .filter(|record| record.kind() == FormationKind::Regiment)
            .collect::<Vec<_>>();
        assert_eq!(regiments.len(), 24);
        assert!(regiments.iter().all(|record| record.unit().is_none()));
        assert!(
            regiments
                .iter()
                .filter(|record| !record.capabilities().is_independently_commandable())
                .all(|record| record.hq_unit().is_none())
        );
        assert!(
            regiments
                .iter()
                .filter(|record| record.capabilities().is_independently_commandable())
                .all(|record| record.hq_unit().is_some())
        );
    }

    #[test]
    fn default_horizon_is_a_real_boundary_on_the_demonstration_map() {
        let state = scenario();
        assert!(state.units().all(|unit| {
            let default_count = reachable_area(&state, unit.id(), DEFAULT_PLANNING_HORIZON)
                .unwrap()
                .iter()
                .count();
            let unbounded_count = reachable_area(&state, unit.id(), TravelTicks::new(u64::MAX))
                .unwrap()
                .iter()
                .count();
            default_count > 1 && default_count < unbounded_count
        }));
    }
}
