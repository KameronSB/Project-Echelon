//! Shared passive physical/control evidence for point objectives.
//! Incoming orders, HQ counters and aggregate formations never count as holders.

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{CombatId, FactionId, GameState, TerritorialControl, UnitId};

/// Exact indexed occupancy at one cell, without route search or planning.
/// Callers may restrict `eligible_holders` to an admitted participant snapshot.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ObjectiveCellObservation {
    pub coordinate: MicroHexCoord,
    pub faction: FactionId,
    pub control: Option<TerritorialControl>,
    pub controlled: bool,
    pub eligible_holders: Vec<UnitId>,
    pub opposing_occupants: Vec<UnitId>,
    pub active_combat: Option<CombatId>,
}

impl ObjectiveCellObservation {
    /// An active battle or any on-map opposing occupant contests the cell.
    #[must_use]
    pub fn is_contested(&self) -> bool {
        self.active_combat.is_some() || !self.opposing_occupants.is_empty()
    }

    /// Existing encounter rule: friendly control and at least one physically
    /// present capture-eligible Battalion, with no opposing occupant or battle.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.controlled && !self.eligible_holders.is_empty() && !self.is_contested()
    }
}

impl GameState {
    /// Reads current control, indexed physical occupants and local active combat.
    /// The shared holder capability is the same one ordinary capture uses.
    #[must_use]
    pub fn observe_objective_cell(
        &self,
        faction: FactionId,
        coordinate: MicroHexCoord,
    ) -> ObjectiveCellObservation {
        let control = self.control_at(coordinate);
        let mut observation = ObjectiveCellObservation {
            coordinate,
            faction,
            control,
            controlled: control == Some(TerritorialControl::Controlled(faction)),
            eligible_holders: Vec::new(),
            opposing_occupants: Vec::new(),
            active_combat: self.active_combat_at(coordinate),
        };
        for id in self.occupants_at(coordinate) {
            let Some(unit) = self.unit(*id) else {
                continue;
            };
            if unit.faction() == faction && unit.can_capture_territory() {
                observation.eligible_holders.push(*id);
            } else if unit.faction() != faction && unit.is_on_map() {
                observation.opposing_occupants.push(*id);
            }
        }
        observation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CommandResult, GameCommand, MovementProfile, Organisation, Strength, Unit, UnitDisposition,
        UnitRole,
    };
    use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};

    const OBJECTIVE: MicroHexCoord = MicroHexCoord::new(-1, -3);

    fn fixture() -> GameState {
        let mut map = MicroHexMap::new();
        for q in -3..=2 {
            for r in -5..=0 {
                map.insert(MicroHexTile::new(
                    MicroHexCoord::new(q, r),
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        let mut state = GameState::new(map);
        for coordinate in state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>()
        {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
    }

    fn unit(id: u32, role: UnitRole, position: MicroHexCoord) -> Unit {
        Unit::new_with_role(
            UnitId::new(id),
            FactionId::SideA,
            "Objective observation fixture",
            position,
            MovementProfile::ProvisionalGround,
            role,
        )
    }

    #[test]
    fn objective_observation_hq_and_incoming_orders_are_not_physical_holders() {
        let mut state = fixture();
        state
            .insert_unit(unit(1, UnitRole::Headquarters, OBJECTIVE))
            .unwrap();
        state
            .insert_unit(unit(2, UnitRole::Battalion, MicroHexCoord::new(-2, -3)))
            .unwrap();
        assert!(matches!(
            state.apply_faction_command(
                FactionId::SideA,
                &GameCommand::ReplaceMovementPlan {
                    unit_id: UnitId::new(2),
                    destination: OBJECTIVE,
                },
            ),
            Ok(CommandResult::MovementPlanReplaced { .. })
        ));
        let initial = state.observe_objective_cell(FactionId::SideA, OBJECTIVE);
        assert!(initial.controlled);
        assert!(initial.eligible_holders.is_empty());
        assert!(!initial.is_held());
        for _ in 0..40 {
            state.advance_one_tick();
            if state.unit(UnitId::new(2)).unwrap().position() == OBJECTIVE {
                break;
            }
        }
        let arrived = state.observe_objective_cell(FactionId::SideA, OBJECTIVE);
        assert_eq!(arrived.eligible_holders, vec![UnitId::new(2)]);
        assert!(arrived.is_held());
        let before = state.clone();
        let work = state.work_diagnostics();
        assert_eq!(
            state.observe_objective_cell(FactionId::SideA, OBJECTIVE),
            arrived
        );
        assert_eq!(state, before);
        assert_eq!(state.work_diagnostics(), work);
    }

    #[test]
    fn objective_observation_zero_organisation_and_routed_units_do_not_hold() {
        for (organisation, disposition) in
            [(0, UnitDisposition::Active), (10, UnitDisposition::Routed)]
        {
            let mut state = fixture();
            let mut holder = unit(1, UnitRole::Battalion, OBJECTIVE);
            holder.set_combat_state_for_test(
                Organisation::new(organisation),
                Strength::new(1000),
                disposition,
            );
            state.insert_unit(holder).unwrap();
            let observation = state.observe_objective_cell(FactionId::SideA, OBJECTIVE);
            assert!(observation.eligible_holders.is_empty());
            assert!(!observation.is_held());
        }
    }

    #[test]
    fn objective_observation_control_loss_and_absence_do_not_hold() {
        let mut state = fixture();
        state
            .insert_unit(unit(1, UnitRole::Battalion, OBJECTIVE))
            .unwrap();
        assert!(
            state
                .observe_objective_cell(FactionId::SideA, OBJECTIVE)
                .is_held()
        );
        for control in [
            TerritorialControl::Neutral,
            TerritorialControl::Controlled(FactionId::SideB),
        ] {
            state.set_control(OBJECTIVE, control).unwrap();
            let observation = state.observe_objective_cell(FactionId::SideA, OBJECTIVE);
            assert_eq!(observation.eligible_holders, vec![UnitId::new(1)]);
            assert!(!observation.controlled);
            assert!(!observation.is_held());
        }
        let absent = state.observe_objective_cell(FactionId::SideA, MicroHexCoord::new(100, -100));
        assert_eq!(absent.control, None);
        assert!(!absent.is_held());
    }

    #[test]
    fn objective_observation_ordinary_combat_contests_an_existing_holder() {
        let mut state = fixture();
        state
            .insert_unit(unit(1, UnitRole::Battalion, OBJECTIVE))
            .unwrap();
        state
            .insert_unit(Unit::new(
                UnitId::new(2),
                FactionId::SideB,
                "Counterattack",
                MicroHexCoord::new(0, -3),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        assert!(matches!(
            state.apply_faction_command(
                FactionId::SideB,
                &GameCommand::IssueAttackOrder {
                    attacker_ids: vec![UnitId::new(2)],
                    target: OBJECTIVE,
                }
            ),
            Ok(CommandResult::AttackOrder(_))
        ));
        let observation = state.observe_objective_cell(FactionId::SideA, OBJECTIVE);
        assert_eq!(observation.eligible_holders, vec![UnitId::new(1)]);
        assert!(observation.active_combat.is_some());
        assert!(observation.is_contested());
        assert!(!observation.is_held());
    }

    #[test]
    fn objective_observation_on_map_opposition_includes_a_physical_hq() {
        let mut state = fixture();
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(9),
                FactionId::SideB,
                "Opposing physical HQ",
                OBJECTIVE,
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let observation = state.observe_objective_cell(FactionId::SideA, OBJECTIVE);
        assert_eq!(observation.opposing_occupants, vec![UnitId::new(9)]);
        assert!(observation.is_contested());
        assert!(!observation.is_held());
    }
}
