//! An optional Free Play order of battle. Both countries keep their original
//! manoeuvre formations, receive organic guns and start with one unassigned reserve.
use super::*;
use crate::{
    BattalionType, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    TerritorialControl, Unit, UnitId,
};
use ech_core::MicroHexCoord as Cell;

/// A fresh, manual Northern Italy V3 game. The ordinary Free Play and V17
/// mixed constructors retain their original rosters and content bindings.
pub fn build_artillery_northern_italy_free_play(
    map: MicroHexMap,
    crossings: RiverCrossings,
) -> Result<GameState, String> {
    build(map, crossings, false)
}

/// Mixed V3 Free Play with organic specialists and a separate unassigned
/// support Regiment on each side. The same rosters power all nine lessons.
pub fn build_support_northern_italy_free_play(
    map: MicroHexMap,
    crossings: RiverCrossings,
) -> Result<GameState, String> {
    build(map, crossings, true)
}

fn build(
    map: MicroHexMap,
    crossings: RiverCrossings,
    specialists: bool,
) -> Result<GameState, String> {
    if crossings.rules() != Some(RiverCrossingRules::v1()) {
        return Err("Artillery requires the Free Play V3 river environment".into());
    }
    let mut game = GameState::new(map);
    game.set_river_crossings(crossings)?;
    crate::scenario::deploy_italy_units(&mut game, true, specialists)?;
    let mut oob = game.oob().definition().clone();
    use BattalionType::{
        HeavyArtillery as Heavy, LightArtillery as Light, MediumArtillery as Medium,
        SuperHeavyArtillery as Siege,
    };
    for (side, tag, formation_base, unit_base, leaf_base) in [
        (FactionId::SideA, "A", 100, 1000, 10000),
        (FactionId::SideB, "B", 200, 2000, 20000),
    ] {
        let place = |game: &GameState, coord: Cell| -> Result<Cell, String> {
            // Reflect at the border between columns zero and one. Resolve
            // blocked sites once at scenario creation, in stable axial order.
            let origin = if side == FactionId::SideA {
                coord
            } else {
                Cell::new(1 - coord.q(), -coord.r())
            };
            if valid_site(game, origin, side) {
                return Ok(origin);
            }
            game.map()
                .iter()
                .map(|t| t.coordinate())
                .filter(|&p| valid_site(game, p, side))
                .min_by_key(|&p| (origin.distance_to(p), p))
                .ok_or_else(|| "No legal artillery site".into())
        };
        let field = [
            (Light, Cell::new(0, 1)),
            (Light, Cell::new(-1, 1)),
            (Light, Cell::new(0, -1)),
            (Medium, Cell::new(-1, 2)),
        ];
        let reserve = [(Heavy, Cell::new(-2, 3)), (Siege, Cell::new(-2, 1))];
        let divisional = [
            (BattalionType::LightAntiTank, Cell::new(-1, 4)),
            (BattalionType::LightAntiAir, Cell::new(-2, 4)),
            (BattalionType::CombatEngineer, Cell::new(-1, 3)),
        ];
        let independent = [
            (BattalionType::HeavyAntiTank, Cell::new(0, 0)),
            (BattalionType::HeavyAntiAir, Cell::new(-2, 5)),
        ];
        for (offset, slot, label, site, units) in [
            (
                70,
                60,
                "Divisional Artillery Regiment",
                Cell::new(-3, 3),
                field.as_slice(),
            ),
            (
                80,
                70,
                "Army Artillery Reserve",
                Cell::new(-4, 4),
                reserve.as_slice(),
            ),
            (
                85,
                80,
                "Divisional Support Regiment",
                Cell::new(-3, 4),
                divisional.as_slice(),
            ),
            (
                86,
                84,
                "Independent Support Regiment",
                Cell::new(-3, 5),
                independent.as_slice(),
            ),
        ] {
            if offset >= 85 && !specialists {
                continue;
            }
            let organic = matches!(offset, 70 | 85);
            let regiment = FormationId::new(formation_base + offset);
            let hq = UnitId::new(unit_base + slot);
            let name = format!("{tag} {label} HQ");
            let location = place(&game, site)?;
            game.insert_unit(if offset >= 85 {
                Unit::new_with_role(
                    hq,
                    side,
                    name,
                    location,
                    crate::MovementProfile::ProvisionalGround,
                    crate::UnitRole::Headquarters,
                )
            } else {
                Unit::new_artillery_headquarters(hq, side, name, location)
            })
            .map_err(|e| e.to_string())?;
            let record = FormationRecord::new(
                regiment,
                FormationKind::Regiment,
                side,
                format!("{tag} {label}"),
                organic.then_some(FormationId::new(formation_base + 10)),
                match offset {
                    70 => 3,
                    85 => 4,
                    80 => 5,
                    _ => 6,
                },
                None,
                Some(hq),
                true,
            );
            oob.formations.push(if organic {
                record
            } else {
                record.with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
            });
            for (index, &(kind, coordinate)) in units.iter().enumerate() {
                let number = slot + index as u32 + 1;
                let id = UnitId::new(unit_base + number);
                let name = format!("{tag} {} {}", kind.definition().label, index + 1);
                game.insert_unit(Unit::new_battalion(
                    id,
                    side,
                    &name,
                    place(&game, coordinate)?,
                    kind,
                ))
                .map_err(|e| e.to_string())?;
                oob.formations.push(FormationRecord::new(
                    FormationId::new(leaf_base + number),
                    FormationKind::BattalionFormation,
                    side,
                    name,
                    Some(regiment),
                    index as u16,
                    Some(id),
                    None,
                    true,
                ));
            }
        }
    }
    game.install_order_of_battle(oob)
        .map_err(|e| e.to_string())?;
    game.enable_supply(free_play_supply_config())?;
    crate::countries::install_sandbox_countries(&mut game, COUNTRY_SETUP)?;
    game.enable_named_commanders(0x4543_4820_4650)?;
    game.initialise_production(crate::FREE_PLAY_SUPPLY_RATE);
    Ok(game)
}

fn valid_site(state: &GameState, p: Cell, side: FactionId) -> bool {
    p != Cell::new(0, 2)
        && p != Cell::new(0, 3)
        && state.map().get(p).is_some_and(|t| t.is_traversable())
        && state.control_at(p) == Some(TerritorialControl::Controlled(side))
        && state.occupants_at(p).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fresh() -> GameState {
        let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
        let rivers =
            RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1())
                .unwrap();
        build_artillery_northern_italy_free_play(data.map, rivers).unwrap()
    }

    #[test]
    #[ignore = "requires installed Northern Italy V3 terrain"]
    fn artillery_roster() {
        let g = fresh();
        for base in [1000, 2000] {
            for i in [61, 62, 63, 64, 71, 72] {
                let id = UnitId::new(base + i);
                let status = g.artillery_status(id).unwrap();
                assert_eq!(
                    status.assignment,
                    (i < 70).then_some(FormationId::new(base / 10 + 10))
                );
                assert!(status.unavailable.is_none());
                assert_eq!(status.operational_guns, 12);
            }
            assert_eq!(
                (61..=64)
                    .map(|i| u32::from(
                        g.artillery_status(UnitId::new(base + i))
                            .unwrap()
                            .operational_guns
                    ))
                    .sum::<u32>(),
                48
            );
        }
    }
}
