use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::{
    FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord, GameState,
    MovementProfile, OobStructuralPolicy, OrderOfBattleDefinition, TerritorialControl, Unit,
    UnitId, UnitRole,
};

/// A legal flat OOB: nine infantry leaves in three logical Regiments, one own HQ
/// per Division. Both factions have unique friendly positions and no plans.
pub fn fixture(count: usize) -> Result<GameState, String> {
    fixture_with_profiles(count, |_, _| MovementProfile::ProvisionalGround)
}

/// Set each Battalion's profile at construction. Arguments are the zero-based
/// Division and member ordinals. Physical HQs always use the original profile.
pub fn fixture_with_profiles(
    count: usize,
    profile: impl Fn(usize, u32) -> MovementProfile,
) -> Result<GameState, String> {
    if count == 0 || !count.is_multiple_of(10) || count > 20_000 {
        return Err("fixture needs 10..20000 physical units in groups of ten".into());
    }
    let rows = count.div_ceil(200) + 3;
    let mut map = MicroHexMap::new();
    for q in -102..=102 {
        for r in 0..rows as i32 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .map_err(|error| error.to_string())?;
        }
    }
    let mut state = GameState::new(map);
    let coordinates: Vec<_> = state.map().iter().map(|tile| tile.coordinate()).collect();
    for coordinate in coordinates {
        let faction = if coordinate.q() <= 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        state
            .set_control(coordinate, TerritorialControl::Controlled(faction))
            .map_err(|error| format!("fixture control: {error:?}"))?;
    }
    let mut formations = Vec::new();
    for group in 0..count / 10 {
        let faction = if group % 2 == 0 {
            FactionId::SideA
        } else {
            FactionId::SideB
        };
        let division = FormationId::new(group as u32 * 20 + 1);
        let first_unit = group as u32 * 10 + 1;
        let hq = UnitId::new(first_unit + 9);
        formations.push(
            FormationRecord::new(
                division,
                FormationKind::Division,
                faction,
                format!("Scale Division {group}"),
                None,
                group as u16,
                None,
                Some(hq),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for regiment in 0..3u32 {
            let id = FormationId::new(division.value() + 1 + regiment * 4);
            formations.push(FormationRecord::new(
                id,
                FormationKind::Regiment,
                faction,
                format!("Scale Regiment {group}-{regiment}"),
                Some(division),
                regiment as u16,
                None,
                None,
                true,
            ));
            for leaf in 0..3u32 {
                let unit = UnitId::new(first_unit + regiment * 3 + leaf);
                formations.push(FormationRecord::new(
                    FormationId::new(id.value() + 1 + leaf),
                    FormationKind::BattalionFormation,
                    faction,
                    format!("Scale Battalion {unit}"),
                    Some(id),
                    leaf as u16,
                    Some(unit),
                    None,
                    true,
                ));
            }
        }
        for offset in 0..10u32 {
            let id = UnitId::new(first_unit + offset);
            let own_ordinal = group / 2 * 10 + offset as usize;
            let column = 1 + (own_ordinal % 100) as i32;
            let q = if faction == FactionId::SideA {
                -column
            } else {
                column
            };
            let position = MicroHexCoord::new(q, (own_ordinal / 100) as i32);
            let (movement, role) = if offset == 9 {
                (MovementProfile::ProvisionalGround, UnitRole::Headquarters)
            } else {
                (profile(group, offset), UnitRole::Battalion)
            };
            state
                .insert_unit(Unit::new_with_role(
                    id,
                    faction,
                    format!("Scale {id}"),
                    position,
                    movement,
                    role,
                ))
                .map_err(|error| error.to_string())?;
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(|error| error.to_string())?;
    Ok(state)
}
