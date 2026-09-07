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
    let mut state = GameState::new(map);
    for provisional in PROVISIONAL_UNITS {
        state.insert_unit(Unit::new_with_role(
            UnitId::new(provisional.id),
            provisional.faction,
            provisional.label,
            MicroHexCoord::new(provisional.q, provisional.r),
            MovementProfile::ProvisionalGround,
            provisional.role,
        ))?;
    }
    state.install_order_of_battle(provisional_oob_definition())?;
    state.install_provisional_control();
    Ok(state)
}

/// Installs two optional deterministic Division-owned demonstration frontlines.
///
/// This is separate from map/control construction so headless rule tests can
/// choose whether their fixture begins with scenario-owned orders. Corps remain
/// unassigned so the demonstration data does not consume their one-order slot.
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

fn provisional_oob_definition() -> OrderOfBattleDefinition {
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
    );
    OrderOfBattleDefinition {
        policy: OobStructuralPolicy::provisional(),
        formations,
        operational_assignments: Vec::new(),
    }
}

#[derive(Clone, Copy)]
struct StandardDivisionSpec {
    division: u32,
    regiments: [u32; 3],
    leaves: [u32; 9],
    battalions: [u32; 9],
    hq: u32,
    designation: &'static str,
    display_order: u16,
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
) {
    let force_id = FormationId::new(force);
    let army_id = FormationId::new(army);
    let corps_id = FormationId::new(corps);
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
    for division in divisions {
        add_standard_division(records, faction, corps_id, side, division);
    }

    let independent_regiment_id = FormationId::new(independent_regiment);
    records.push(
        FormationRecord::new(
            independent_regiment_id,
            FormationKind::Regiment,
            faction,
            format!("{side} Independent Regiment"),
            Some(corps_id),
            2,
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
            Some(corps_id),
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

fn add_standard_division(
    records: &mut Vec<FormationRecord>,
    faction: FactionId,
    corps_id: FormationId,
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
            Some(corps_id),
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
        FrontLineSubordinateStrength, GameCommand, MovementProfile, Organisation, SimTick,
        Strength, TerritorialControl, TravelTicks, Unit, UnitDisposition, UnitId, UnitRole,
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
    fn all_provisional_units_occupy_existing_traversable_tiles() {
        let state = scenario();
        assert_eq!(state.units().len(), 60);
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
            60
        );
        assert_eq!(
            state
                .units()
                .map(|unit| unit.position())
                .collect::<BTreeSet<_>>()
                .len(),
            60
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
            50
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
    fn direct_to_corps_regiments_have_stable_own_headquarters() {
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
    fn corps_and_independent_brigades_have_symmetric_physical_structure() {
        let state = scenario();
        for (corps, corps_hq, brigade, brigade_hq, battalions) in [
            (102, 1091, 115, 1290, 1013..=1016),
            (202, 2091, 215, 2290, 2013..=2016),
        ] {
            let corps = state.oob().formation(FormationId::new(corps)).unwrap();
            assert_eq!(corps.hq_unit(), Some(UnitId::new(corps_hq)));
            assert_eq!(corps.command_host(), None);
            assert_eq!(
                state.unit(UnitId::new(corps_hq)).unwrap().role(),
                UnitRole::Headquarters
            );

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
            (102, 1091),
            (212, 2190),
            (215, 2290),
            (210, 2090),
            (202, 2091),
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
                    | FormationKind::ArmyCorps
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
        for (faction, division, companion, administrative_parent) in [
            (FactionId::SideA, 130, 112, 102),
            (FactionId::SideB, 230, 212, 202),
        ] {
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
                Some(FormationId::new(administrative_parent))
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
    fn prototype_corps_frontage_integrates_two_divisions_brigade_and_regiment_as_twenty_five() {
        let mut side_a_roster = None;
        for (faction, corps, second_division) in
            [(FactionId::SideA, 102, 130), (FactionId::SideB, 202, 230)]
        {
            let mut state = scenario();
            let edge = state.territorial_boundary(faction).edges()[0];
            let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
                issuing_faction: faction,
                commanding_formation: FormationId::new(corps),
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
                25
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
            .take(25)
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
        assert_eq!(headquarters_unit, UnitId::new(2491));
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
            Some(FormationId::new(101))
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
            Some(FormationId::new(102))
        );
        assert_eq!(
            first
                .oob()
                .administrative_parent(FormationId::new(112))
                .map(|parent| parent.id()),
            Some(FormationId::new(102))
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
        for (
            force,
            army,
            corps,
            first_division,
            second_division,
            independent_regiment,
            independent_brigade,
        ) in [
            (100, 101, 102, 110, 130, 112, 115),
            (200, 201, 202, 210, 230, 212, 215),
        ] {
            for command_formation in [force, army, corps, first_division, second_division] {
                let record = state
                    .oob()
                    .formation(FormationId::new(command_formation))
                    .unwrap();
                assert!(record.capabilities().is_independently_commandable());
                assert!(record.hq_unit().is_some() || record.command_host().is_some());
            }
            assert_eq!(
                state
                    .oob()
                    .children(FormationId::new(force))
                    .map(|record| record.id())
                    .collect::<Vec<_>>(),
                vec![FormationId::new(army)]
            );
            assert_eq!(
                state
                    .oob()
                    .children(FormationId::new(army))
                    .map(|record| record.id())
                    .collect::<Vec<_>>(),
                vec![FormationId::new(corps)]
            );
            assert_eq!(
                state
                    .oob()
                    .children(FormationId::new(corps))
                    .map(|record| record.id())
                    .collect::<Vec<_>>(),
                vec![
                    FormationId::new(first_division),
                    FormationId::new(second_division),
                    FormationId::new(independent_regiment),
                    FormationId::new(independent_brigade),
                ]
            );
            let regiment = state
                .oob()
                .formation(FormationId::new(independent_regiment))
                .unwrap();
            assert!(regiment.capabilities().is_independently_commandable());
            assert_eq!(
                state
                    .oob()
                    .administrative_parent(regiment.id())
                    .map(|parent| parent.id()),
                Some(FormationId::new(corps))
            );
            assert_eq!(
                state
                    .oob()
                    .effective_parent(regiment.id(), SimTick::ZERO)
                    .map(|parent| parent.id()),
                Some(FormationId::new(corps))
            );
        }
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
        assert_eq!(state.units().len(), 60);
        assert_eq!(state.oob().formations().count(), 80);
        let regiments = state
            .oob()
            .formations()
            .filter(|record| record.kind() == FormationKind::Regiment)
            .collect::<Vec<_>>();
        assert_eq!(regiments.len(), 18);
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
