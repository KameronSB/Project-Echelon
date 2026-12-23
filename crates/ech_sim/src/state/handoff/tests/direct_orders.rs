//! Direct player authority over the ordinary Free Play roster.
use super::*;

fn exercise_division(mut s: GameState, faction: FactionId, assigned: bool) {
    let west = faction == SIDE;
    let division = FormationId::new(if west { 110 } else { 210 });
    let country = s.unique_country_for_faction(faction).unwrap();
    let target = MicroHexCoord::new(if west { 1 } else { 0 }, 0);
    if assigned {
        let edges = (-3..=2)
            .flat_map(|r| {
                let w = MicroHexCoord::new(0, r);
                let ne = MicroHexCoord::new(1, r - 1);
                let e = MicroHexCoord::new(1, r);
                if west {
                    [
                        FrontLineEdge::new(w, ne, HexDirection::NorthEast),
                        FrontLineEdge::new(w, e, HexDirection::East),
                    ]
                } else {
                    [
                        FrontLineEdge::new(ne, w, HexDirection::SouthWest),
                        FrontLineEdge::new(e, w, HexDirection::West),
                    ]
                }
            })
            .collect();
        let result = s
            .apply_country_command(
                country,
                &GameCommand::CreateDefensiveFrontLineOrder {
                    issuing_faction: faction,
                    commanding_formation: division,
                    edges,
                },
            )
            .unwrap();
        assert!(
            matches!(
                result,
                CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
            ),
            "{result:?}"
        );
        s.advance_ticks(40);
    }
    let ids = s.player_order_units(division);
    assert_eq!(ids.len(), 10);
    let before = s.clone();
    let cmd = GameCommand::PlayerOrder {
        unit_ids: ids.clone(),
        target,
        append: false,
    };
    assert!(
        s.apply_country_command(
            s.unique_country_for_faction(faction.opposite()).unwrap(),
            &cmd
        )
        .is_err()
    );
    assert!(s == before);
    assert_eq!(
        s.control_at(target),
        Some(TerritorialControl::Controlled(faction.opposite()))
    );
    let result = s.apply_country_command(country, &cmd).unwrap();
    let CommandResult::GroupAreaAdvance(group) = result else {
        panic!("{result:?}")
    };
    eprintln!(
        "{faction:?} assigned={assigned} accepted={} rejected={:?}",
        group.assigned.len(),
        group.unassigned
    );
    assert!(group.assigned.iter().any(|a| a.destination == target));
    assert_eq!(s.front_line_orders().count(), usize::from(assigned));
    assert_eq!(s.offensive_plans().count(), 0);
    assert!(
        ids.iter()
            .all(|id| s.unit(*id).unwrap().position() == before.unit(*id).unwrap().position())
    );
    let mut replay = reload(&s);
    for _ in 0..128 {
        s.advance_one_tick();
        replay.advance_one_tick();
        if s.control_at(target) == Some(TerritorialControl::Controlled(faction)) {
            break;
        }
    }
    assert!(s == replay);
    assert_eq!(
        s.control_at(target),
        Some(TerritorialControl::Controlled(faction))
    );
    assert!(s.occupants_at(target).iter().any(|unit| ids.contains(unit)));
    s.advance_ticks(64);
    let held: Vec<_> = group.assigned.iter().map(|a| a.unit_id).collect();
    let positions = |s: &GameState| {
        held.iter()
            .map(|id| s.unit(*id).unwrap().position())
            .collect::<Vec<_>>()
    };
    let after = positions(&s);
    let mut s = reload(&s);
    s.advance_ticks(50);
    assert_eq!(positions(&s), after);
    assert!(held.iter().all(|id| s.has_player_order(*id)));
    let resumed = s
        .apply_country_command(country, &GameCommand::ResumePlan { unit_ids: ids })
        .unwrap();
    assert_eq!(
        resumed,
        CommandResult::PlanResumed {
            unit_ids: held.clone()
        }
    );
    assert!(held.iter().all(|id| !s.has_player_order(*id)));
    s.validate_combat_indexes().unwrap();
}

#[test]
fn player_order_division_captures_with_or_without_assignment() {
    for faction in [SIDE, SIDE.opposite()] {
        for assigned in [false, true] {
            exercise_division(fixture(), faction, assigned);
        }
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 terrain"]
fn player_order_division_free_play_v3() {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    let rivers = crate::RiverCrossings::from_imported(
        &imported.rivers,
        &imported.map,
        crate::RiverCrossingRules::v1(),
    )
    .unwrap();
    let s = crate::build_northern_italy_free_play(imported.map, rivers).unwrap();
    for faction in [SIDE, SIDE.opposite()] {
        for assigned in [false, true] {
            exercise_division(s.clone(), faction, assigned);
        }
    }
}
