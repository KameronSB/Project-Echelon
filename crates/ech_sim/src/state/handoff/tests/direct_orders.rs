//! Direct player authority over the ordinary Free Play roster.
use super::*;

fn exercise_division(mut s: GameState, faction: FactionId, assigned: bool, defended: bool) {
    let west = faction == SIDE;
    let division = FormationId::new(if west { 110 } else { 210 });
    let country = s.unique_country_for_faction(faction).unwrap();
    let target = if defended {
        if west {
            MicroHexCoord::new(1, 2)
        } else {
            MicroHexCoord::new(-1, -2)
        }
    } else {
        MicroHexCoord::new(if west { 1 } else { 0 }, 0)
    };
    assert_eq!(!s.occupants_at(target).is_empty(), defended);
    if assigned {
        let owner = if defended {
            let result = s
                .apply_country_command(
                    country,
                    &GameCommand::CreateCorps {
                        issuing_faction: faction,
                        subordinate_formations: vec![
                            division,
                            FormationId::new(if west { 130 } else { 230 }),
                        ],
                    },
                )
                .unwrap();
            let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
                corps_id, ..
            }) = result
            else {
                panic!("{result:?}")
            };
            corps_id
        } else {
            division
        };
        let edges = (-4..=3)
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
                    commanding_formation: owner,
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
        if !defended {
            s.advance_ticks(40);
        }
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
        "{faction:?} assigned={assigned} defended={defended} accepted={} rejected={:?}",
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
    let mut contact = false;
    for _ in 0..1000 {
        if ids.iter().any(|id| {
            s.engagement_for_unit(*id)
                .is_some_and(|combat| s.combat(combat).unwrap().target() == target)
        }) {
            contact = true;
        }
        s.advance_one_tick();
        replay.advance_one_tick();
        if s.control_at(target) == Some(TerritorialControl::Controlled(faction)) {
            break;
        }
    }
    eprintln!(
        "tick={:?} contact={contact} target={target:?} occupiers={:?}",
        s.clock.elapsed(),
        s.occupants_at(target)
    );
    if defended {
        assert!(contact);
    }
    if s.control_at(target) != Some(TerritorialControl::Controlled(faction)) {
        for a in &group.assigned {
            eprintln!(
                "id={:?} goal={:?} pos={:?} intent={:?} movement={:?}",
                a.unit_id,
                a.destination,
                s.unit(a.unit_id).unwrap().position(),
                s.destination_intent(a.unit_id).map(|i| i.status()),
                s.order(a.unit_id).map(|o| (o.status(), o.block_reason()))
            );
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
            exercise_division(fixture(), faction, assigned, false);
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
            exercise_division(s.clone(), faction, assigned, true);
        }
    }
}

fn order(unit_ids: Vec<UnitId>, q: i32, r: i32, append: bool) -> GameCommand {
    GameCommand::PlayerOrder {
        unit_ids,
        target: MicroHexCoord::new(q, r),
        append,
    }
}

#[test]
fn player_order_tools_require_country_and_group_move_holds_survive_reload() {
    let mut s = fixture();
    let country = actor(&s);
    let other = s.unique_country_for_faction(SIDE.opposite()).unwrap();
    let ids = s.player_order_units(FormationId::new(110));
    let target = MicroHexCoord::new(-3, 4);
    let movement = GameCommand::PlayerMove {
        unit_ids: ids.clone(),
        target,
        append: false,
    };
    let attack = GameCommand::PlayerAttack {
        attacker_ids: ids.clone(),
        target,
    };
    let mut legacy = s.clone();
    for command in [&movement, &attack] {
        assert!(command.requires_country_authority());
        assert!(s.command_belongs_to_country(country, command));
        assert!(s.apply_country_command(other, command).is_err());
        assert!(s.apply_opponent_command(country, command).is_err());
    }
    assert!(s == legacy);
    let result = issue(&mut s, movement);
    assert_eq!(
        result,
        issue(
            &mut legacy,
            GameCommand::IssueGroupAreaMove {
                unit_ids: ids.clone(),
                target,
                append: false,
            }
        )
    );
    let CommandResult::GroupAreaMove(group) = result else {
        panic!("move receipt expected")
    };
    assert!(!group.assigned.is_empty());
    assert!(ids.iter().all(|id| !legacy.has_player_order(*id)));
    let mut s = reload(&s);
    s.advance_ticks(100);
    for id in ids {
        assert_eq!(
            s.has_player_order(id),
            group.assigned.iter().any(|a| a.unit_id == id)
        );
    }
    assert_eq!(s.front_line_orders().count(), 0);
    assert_eq!(s.offensive_plans().count(), 0);
    reload(&s);
}

#[test]
fn player_order_reserve_redirect_and_shift_do_not_inherit_automation() {
    let mut s = fixture();
    let (_, corps) = army(&mut s, &[110, 130]);
    let division = FormationId::new(110);
    let result = issue(
        &mut s,
        GameCommand::SetReserveFormation {
            issuing_faction: SIDE,
            owner: corps,
            formation: division,
            designated: true,
        },
    );
    assert!(s.reserve_formation(division).is_some(), "{result:?}");
    s.advance_ticks(3);
    let ids = s.player_order_units(division);
    let CommandResult::GroupAreaMove(first) = issue(&mut s, order(ids.clone(), -3, 4, false))
    else {
        panic!("march")
    };
    assert_eq!(first.assigned.len(), ids.len(), "{:?}", first.unassigned);
    let CommandResult::GroupAreaMove(second) = issue(&mut s, order(ids.clone(), -2, 3, false))
    else {
        panic!("redirect")
    };
    assert_eq!(second.assigned.len(), ids.len());
    let mut old = s.clone();
    let CommandResult::GroupAreaAdvance(bad) = issue(&mut s, order(ids.clone(), 500, 500, false))
    else {
        panic!("bad target")
    };
    assert!(bad.assigned.is_empty());
    assert!(s == old);
    let mut reverse = ids.clone();
    reverse.reverse();
    reverse.push(ids[0]);
    let result = issue(&mut s, order(reverse, 1, 2, true));
    assert_eq!(result, issue(&mut old, order(ids.clone(), 1, 2, true)));
    assert!(s == old);
    let CommandResult::GroupAreaAdvance(group) = result else {
        panic!("advance")
    };
    assert_eq!(group.assigned.len(), ids.len(), "{:?}", group.unassigned);
    for assignment in &second.assigned {
        let id = assignment.unit_id;
        if s.unit(id).unwrap().role() == UnitRole::Headquarters {
            assert!(s.destination_intent(id).is_none());
            assert_eq!(s.order(id).unwrap().waypoint_count(), 2);
        } else {
            assert_eq!(
                s.destination_intent(id).unwrap().current_destination(),
                Some(assignment.destination)
            );
        }
    }
    let mut s = reload(&s);
    s.advance_ticks(180);
    assert!(ids.iter().all(|id| s.has_player_order(*id)));
    assert_eq!(
        s.control_at(MicroHexCoord::new(1, 2)),
        Some(TerritorialControl::Controlled(SIDE))
    );
    assert!(s.reserve_formation(division).is_some());
    let mut s = reload(&s);
    issue(
        &mut s,
        GameCommand::ResumePlan {
            unit_ids: ids.clone(),
        },
    );
    s.advance_ticks(25);
    assert!(ids.iter().all(|id| !s.has_player_order(*id)));
}

#[test]
fn player_order_active_offensive_yields_through_completion_until_resume() {
    let mut s = fixture();
    let division = FormationId::new(110);
    let source = player_orders::front(&mut s, division);
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(plan_id)) = issue(
        &mut s,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SIDE,
            source,
            objective_cells: (-3..=3).map(|r| MicroHexCoord::new(2, r)).collect(),
        },
    ) else {
        panic!("offensive")
    };
    issue(
        &mut s,
        GameCommand::SetOffensiveExecution {
            issuing_faction: SIDE,
            plan_id,
            action: crate::OffensiveExecutionAction::Execute,
        },
    );
    s.advance_ticks(1);
    let ids = s.player_order_units(division);
    let CommandResult::GroupAreaMove(group) = issue(&mut s, order(ids.clone(), -5, 2, false))
    else {
        panic!("march")
    };
    assert_eq!(group.assigned.len(), ids.len(), "{:?}", group.unassigned);
    let mut s = reload(&s);
    s.advance_ticks(100);
    let manual = |s: &GameState| {
        s.offensive_plan(plan_id)
            .unwrap()
            .execution
            .participants
            .iter()
            .filter(|p| p.status == crate::OffensiveParticipantStatus::ManualOverride)
            .count()
    };
    assert_eq!(manual(&s), 9);
    assert!(ids.iter().all(|id| {
        s.unit(*id)
            .unwrap()
            .position()
            .distance_to(MicroHexCoord::new(-5, 2))
            <= 1
    }));
    let mut s = reload(&s);
    issue(&mut s, GameCommand::ResumePlan { unit_ids: ids });
    s.advance_ticks(1);
    assert_eq!(manual(&s), 0);
}

#[test]
fn player_order_stable_snapshot_respects_battle_group_return_and_loss() {
    let mut s = fixture();
    let host = FormationId::new(112);
    let home = FormationId::new(110);
    let id = UnitId::new(1001);
    let preview = s
        .preview_battle_group(&crate::BattleGroupRequest {
            issuing_faction: SIDE,
            action: crate::BattleGroupAction::Create {
                host,
                name: "Loan".into(),
                loan_units: vec![id],
                duration_ticks: Some(8),
            },
        })
        .unwrap();
    issue(
        &mut s,
        GameCommand::ApplyBattleGroup {
            approved_handoffs: preview.required_handoffs.clone(),
            preview: Box::new(preview),
        },
    );
    let snapshot = s.player_order_units(host);
    assert!(snapshot.contains(&id));
    assert!(!s.player_order_units(home).contains(&id));
    issue(&mut s, order(snapshot, 1, 1, false));
    s.advance_ticks(9);
    assert!(!s.player_order_units(host).contains(&id));
    assert!(s.player_order_units(home).contains(&id));
    assert!(s.has_player_order(id));
    s.defeat_unit(id);
    assert!(!s.has_player_order(id));
    assert!(!s.player_order_units(home).contains(&id));
    reload(&s);
}

#[test]
fn player_order_supports_effective_battalion_through_army_group() {
    let mut s = fixture();
    let (a, c) = army(&mut s, &[110, 130]);
    let CommandResult::ArmyGroupFormation(crate::ArmyGroupFormationResult::Created {
        army_group,
        ..
    }) = issue(
        &mut s,
        GameCommand::FormArmyGroup {
            issuing_faction: SIDE,
            subordinate_formations: vec![a],
        },
    )
    else {
        panic!("group")
    };
    let battalion = s
        .oob
        .battalion_formation_for_unit(UnitId::new(1001))
        .unwrap()
        .id();
    for formation in [
        battalion,
        FormationId::new(111),
        FormationId::new(110),
        c,
        a,
        army_group,
    ] {
        let ids = s.player_order_units(formation);
        assert!(ids.contains(&UnitId::new(1001)));
        let mut branch = s.clone();
        let CommandResult::GroupAreaAdvance(result) =
            issue(&mut branch, order(ids.clone(), 1, 1, false))
        else {
            panic!("advance")
        };
        assert_eq!(
            result.assigned.len(),
            ids.len(),
            "{formation:?} {:?}",
            result.unassigned
        );
        assert!(
            result
                .assigned
                .iter()
                .any(|a| a.destination == MicroHexCoord::new(1, 1))
        );
        assert_eq!(branch.front_line_orders().count(), 0);
        assert_eq!(branch.offensive_plans().count(), 0);
        assert_eq!(branch.oob.definition(), s.oob.definition());
    }
}
