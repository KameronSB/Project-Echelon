use super::{ProfileActivity, measure_until};
use crate::{
    CommandResult, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    GameCommand, GameState, MovementProfile, OobStructuralPolicy, OrderOfBattleDefinition,
    TerritorialControl, Unit, UnitId, UnitRole,
};
use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

#[test]
#[ignore = "release profile of larger legal OOBs with concurrent active fronts"]
fn free_play_frontage_synthetic_scale() {
    for (units, lanes) in [(1_000, 5), (5_000, 12)] {
        let mut state = fixture(units, lanes);
        let a = state.unique_country_for_faction(FactionId::SideA).unwrap();
        let b = state.unique_country_for_faction(FactionId::SideB).unwrap();
        for lane in 0..lanes {
            let row = lane as i32 * 9;
            crate::free_play::attack(
                &mut state,
                a,
                FormationId::new(units as u32 + lane as u32 * 2 + 1),
                row..=row + 2,
            )
            .unwrap();
            for offset in 0..3 {
                let result = state
                    .apply_country_command(
                        b,
                        &GameCommand::IssueAdvanceTo {
                            unit_id: UnitId::new(lane as u32 * 8 + 5 + offset),
                            destination: MicroHexCoord::new(0, row + offset as i32),
                            append: false,
                        },
                    )
                    .unwrap();
                assert!(matches!(result, CommandResult::DestinationIntentSet { .. }));
            }
        }
        assert_eq!(state.front_line_orders().len(), lanes);
        measure_until(
            &format!("Synthetic-{}-{lanes}", state.units().len()),
            state,
            ProfileActivity::ConcurrentCombat(lanes / 2),
            192,
        );
    }
}

/// Every Regiment has an HQ and three physical Battalions. Active and some
/// rear Regiments are hosted by separate Corps with their own HQs. Both sides
/// use standard combat values and the normal stack rules.
fn fixture(units: usize, lanes: usize) -> GameState {
    assert!(units.is_multiple_of(8) && units / 8 >= lanes);
    let rear_rows = (units / 2).div_ceil(22) as i32;
    let mut map = MicroHexMap::new();
    for q in -25..=25 {
        for r in -2..=rear_rows.max(lanes as i32 * 9 + 2) {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let coordinates = map.iter().map(|tile| tile.coordinate()).collect::<Vec<_>>();
    let mut state = GameState::new(map);
    for cell in coordinates {
        let faction = if cell.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(cell, TerritorialControl::Controlled(faction))
            .unwrap();
    }
    let mut formations = Vec::new();
    for group in 0..units / 4 {
        let faction = if group.is_multiple_of(2) {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        let sign = if faction == FactionId::SideA { -1 } else { 1 };
        let parent = FormationId::new(group as u32 * 4 + 1);
        let first = group as u32 * 4 + 1;
        let corps = (group < units / 40).then(|| FormationId::new(units as u32 + group as u32 + 1));
        if let Some(corps) = corps {
            let hq = UnitId::new(corps.value());
            let label = format!("Scale Corps {group}");
            formations.push(
                FormationRecord::new(
                    corps,
                    FormationKind::ArmyCorps,
                    faction,
                    label.clone(),
                    None,
                    group as u16,
                    None,
                    Some(hq),
                    true,
                )
                .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
            );
            state
                .insert_unit(Unit::new_with_role(
                    hq,
                    faction,
                    label,
                    MicroHexCoord::new(sign * 25, (group / 2) as i32),
                    MovementProfile::ProvisionalGround,
                    UnitRole::Headquarters,
                ))
                .unwrap();
        }
        formations.push(
            FormationRecord::new(
                parent,
                FormationKind::Regiment,
                faction,
                format!("Scale Regiment {group}"),
                corps,
                group as u16,
                None,
                Some(UnitId::new(first + 3)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for offset in 0..4 {
            let id = UnitId::new(first + offset);
            let role = if offset == 3 {
                UnitRole::Headquarters
            } else {
                UnitRole::Battalion
            };
            if role == UnitRole::Battalion {
                formations.push(FormationRecord::new(
                    FormationId::new(parent.value() + offset + 1),
                    FormationKind::BattalionFormation,
                    faction,
                    format!("Scale Battalion {id}"),
                    Some(parent),
                    offset as u16,
                    Some(id),
                    None,
                    true,
                ));
            }
            let pair = group / 2;
            let position = if pair < lanes {
                let q = if role == UnitRole::Headquarters {
                    2 * sign
                } else if sign < 0 {
                    -1
                } else {
                    2
                };
                MicroHexCoord::new(q, pair as i32 * 9 + offset as i32)
            } else {
                let rear = pair * 4 + offset as usize;
                MicroHexCoord::new(sign * (3 + (rear % 22) as i32), (rear / 22) as i32)
            };
            state
                .insert_unit(Unit::new_with_role(
                    id,
                    faction,
                    format!("Scale {id}"),
                    position,
                    MovementProfile::ProvisionalGround,
                    role,
                ))
                .unwrap();
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .unwrap();
    state
}
