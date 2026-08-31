use std::{error::Error, fmt};

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    CommandResult, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    FrontLineCommandResult, FrontLineEdge, FrontLineOrderId, FrontLineRejection, GameCommand,
    GameState, HexDirection, MovementProfile, OobStructuralPolicy, OobValidationError,
    OperationalAssignment, OrderOfBattleDefinition, SimTick, TerritorialControl, Unit, UnitId,
    UnitPlacementError, UnitRole, validate_front_line_edges,
};

struct ProvisionalUnit {
    id: u32,
    faction: FactionId,
    label: &'static str,
    q: i32,
    r: i32,
    role: UnitRole,
}

const PROVISIONAL_UNITS: [ProvisionalUnit; 12] = [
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

/// Builds two deterministic four-battalion divisions and their command HQ units.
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
    let mut formations = Vec::with_capacity(20);
    let mut operational_assignments = Vec::with_capacity(2);
    add_side_oob(
        &mut formations,
        &mut operational_assignments,
        FactionId::SideA,
        100,
        101,
        102,
        110,
        [111, 112],
        [10001, 10002, 10003, 10004],
        [1001, 1002, 1003, 1004],
        1090,
        1190,
        1,
        "A",
    );
    add_side_oob(
        &mut formations,
        &mut operational_assignments,
        FactionId::SideB,
        200,
        201,
        202,
        210,
        [211, 212],
        [20001, 20002, 20003, 20004],
        [2001, 2002, 2003, 2004],
        2090,
        2190,
        2,
        "B",
    );
    OrderOfBattleDefinition {
        policy: OobStructuralPolicy::provisional(),
        formations,
        operational_assignments,
    }
}

#[allow(clippy::too_many_arguments)]
fn add_side_oob(
    records: &mut Vec<FormationRecord>,
    assignments: &mut Vec<OperationalAssignment>,
    faction: FactionId,
    force: u32,
    army: u32,
    corps: u32,
    division: u32,
    regiments: [u32; 2],
    leaves: [u32; 4],
    battalions: [u32; 4],
    hq: u32,
    independent_regiment_hq: u32,
    assignment_id: u32,
    side: &str,
) {
    let force_id = FormationId::new(force);
    let army_id = FormationId::new(army);
    let corps_id = FormationId::new(corps);
    let division_id = FormationId::new(division);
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
        .with_command_host(division_id),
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
        .with_command_host(division_id),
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
            None,
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
        .with_command_host(division_id),
    );
    records.push(
        FormationRecord::new(
            division_id,
            FormationKind::Division,
            faction,
            format!("{side} Division"),
            Some(corps_id),
            0,
            None,
            Some(UnitId::new(hq)),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    for (regiment_offset, regiment) in regiments.into_iter().enumerate() {
        let regiment_id = FormationId::new(regiment);
        let mut regiment_record = FormationRecord::new(
            regiment_id,
            FormationKind::Regiment,
            faction,
            format!("{side} Regiment {}", regiment_offset + 1),
            Some(division_id),
            regiment_offset as u16,
            None,
            (regiment_offset == 1).then_some(UnitId::new(independent_regiment_hq)),
            true,
        );
        if regiment_offset == 1 {
            regiment_record =
                regiment_record.with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        }
        records.push(regiment_record);
        for leaf_offset in 0..2 {
            let index = regiment_offset * 2 + leaf_offset;
            records.push(FormationRecord::new(
                FormationId::new(leaves[index]),
                FormationKind::BattalionFormation,
                faction,
                format!("{side} Battalion {}", index + 1),
                Some(regiment_id),
                leaf_offset as u16,
                Some(UnitId::new(battalions[index])),
                None,
                true,
            ));
        }
    }
    assignments.push(OperationalAssignment {
        assignment_id,
        assignee: FormationId::new(regiments[1]),
        operational_parent: corps_id,
        effective_tick: SimTick::ZERO,
        expiry_tick: None,
        sequence: u64::from(assignment_id),
    });
}

#[cfg(test)]
mod tests {
    use super::{build_provisional_scenario, install_provisional_front_lines};
    use crate::{
        DEFAULT_PLANNING_HORIZON, FactionId, FormationId, FormationKind, SimTick, TravelTicks,
        UnitId, UnitRole, reachable_area,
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
        assert_eq!(state.units().len(), 12);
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
            12
        );
        assert_eq!(
            state
                .units()
                .map(|unit| unit.position())
                .collect::<BTreeSet<_>>()
                .len(),
            12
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
            8
        );
    }

    #[test]
    fn every_division_has_its_distinct_on_map_hq() {
        let state = scenario();
        for (division, hq) in [
            (FormationId::new(110), UnitId::new(1090)),
            (FormationId::new(210), UnitId::new(2090)),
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
    fn provisional_command_hierarchy_and_assignments_are_deterministic() {
        let state = scenario();
        for (force, army, corps, division, independent_regiment) in
            [(100, 101, 102, 110, 112), (200, 201, 202, 210, 212)]
        {
            for command_formation in [force, army, corps, division] {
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
                vec![FormationId::new(division)]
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
                Some(FormationId::new(division))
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
        assert_eq!(state.units().len(), 12);
        assert_eq!(state.oob().formations().count(), 20);
        let regiments = state
            .oob()
            .formations()
            .filter(|record| record.kind() == FormationKind::Regiment)
            .collect::<Vec<_>>();
        assert_eq!(regiments.len(), 4);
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
