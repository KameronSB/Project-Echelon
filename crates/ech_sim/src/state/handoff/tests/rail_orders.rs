//! Rail transport through the real country, personnel and command hierarchy.
use super::*;
use crate::{ArmyGroupFormationResult, RailPhase, RailReceipt};
use ech_core::imported_map::ImportedMap;

#[test]
#[ignore = "installed Northern Italy V3"]
fn rail_attachments_and_loans_do_not_rewrite_a_dispatched_roster() {
    let mut s = italy();
    let host = FormationId::new(112);
    let home = FormationId::new(110);
    let id = UnitId::new(1001);
    let preview = s
        .preview_battle_group(&crate::BattleGroupRequest {
            issuing_faction: SIDE,
            action: crate::BattleGroupAction::Create {
                host,
                name: "Rail detachment".into(),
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
    let ids = s.rail_order_units(host);
    assert!(ids.contains(&id) && !s.rail_order_units(home).contains(&id));
    assert_eq!(dispatch(&mut s, SIDE, &ids).accepted, ids);
    s.advance_ticks(9);
    assert!(s.rail_order_units(home).contains(&id) && !s.rail_order_units(host).contains(&id));
    assert!(s.rail_transport(id).is_some() && s.has_player_order(id));
    let mut replay = reload(&s);
    replay.advance_ticks(240);
    assert!(
        ids.iter()
            .all(|&id| replay.has_player_order(id) && replay.rail_transport(id).is_none())
    );
    let mut s = italy();
    let (_, corps) = army(&mut s, &[130, 140]);
    let leaf = s.oob.battalion_formation_for_unit(id).unwrap().id();
    complete(&mut s, leaf, Action::ReportTo(corps));
    let ids = s.rail_order_units(corps);
    assert!(ids.contains(&id));
    assert_eq!(dispatch(&mut s, SIDE, &ids).accepted, ids);
    s.defeat_unit(id);
    assert!(!s.has_player_order(id) && s.rail_transport(id).is_none());
    assert!(!s.rail_order_units(corps).contains(&id));
    assert!(
        ids.iter()
            .all(|&member| member == id || s.rail_transport(member).is_some())
    );
    reload(&s);
}

fn italy() -> GameState {
    let path = std::env::var_os("ECH_V3_ASSET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        });
    let data = ImportedMap::load(&path).unwrap();
    let rivers = crate::RiverCrossings::from_imported(
        &data.rivers,
        &data.map,
        crate::RiverCrossingRules::v1(),
    )
    .unwrap();
    crate::build_free_play_with_railway(data.map, rivers).unwrap()
}

fn dispatch(s: &mut GameState, side: FactionId, ids: &[UnitId]) -> RailReceipt {
    let target = if side == SIDE {
        MicroHexCoord::new(-4, 8)
    } else {
        MicroHexCoord::new(4, -8)
    };
    let command = GameCommand::RailRedeploy {
        unit_ids: ids.to_vec(),
        target,
    };
    let before = s.clone();
    assert!(
        s.apply_country_command(
            s.unique_country_for_faction(side.opposite()).unwrap(),
            &command
        )
        .is_err()
    );
    assert!(s.apply_faction_command(side, &command).is_err());
    assert!(before == *s);
    let CommandResult::RailRedeployment(receipt) = s
        .apply_country_command(s.unique_country_for_faction(side).unwrap(), &command)
        .unwrap()
    else {
        panic!("expected rail receipt")
    };
    receipt
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn rail_both_sides_from_independent_units_to_army_group() {
    let base = italy();
    for side in [SIDE, SIDE.opposite()] {
        let mut s = base.clone();
        let owner = s.unique_country_for_faction(side).unwrap();
        let offset = if side == SIDE { 0 } else { 100 };
        let division = FormationId::new(110 + offset);
        let brigade = FormationId::new(115 + offset);
        let regiment = FormationId::new(112 + offset);
        let leaf = s
            .oob
            .battalion_formation_for_unit(UnitId::new(1001 + offset * 10))
            .unwrap()
            .id();
        let mut independent = s.clone();
        let cmd = independent
            .preview_handoff(owner, &[leaf], Action::Independent)
            .unwrap()
            .command();
        independent.apply_country_command(owner, &cmd).unwrap();
        assert_eq!(parent(&independent, leaf), None);
        let ids = independent.rail_order_units(leaf);
        assert_eq!(ids.len(), 1);
        assert_eq!(dispatch(&mut independent, side, &ids).accepted, ids);
        let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = s
            .apply_country_command(
                owner,
                &GameCommand::FormArmy {
                    issuing_faction: side,
                    subordinate_formations: vec![division, FormationId::new(130 + offset)],
                },
            )
            .unwrap()
        else {
            panic!("army")
        };
        let corps = s.oob.effective_children(army, s.clock.elapsed())[0].id();
        let CommandResult::ArmyGroupFormation(ArmyGroupFormationResult::Created {
            army_group, ..
        }) = s
            .apply_country_command(
                owner,
                &GameCommand::FormArmyGroup {
                    issuing_faction: side,
                    subordinate_formations: vec![army],
                },
            )
            .unwrap()
        else {
            panic!("army group")
        };
        for formation in [leaf, regiment, brigade, division, corps, army, army_group] {
            let mut game = s.clone();
            let ids = game.rail_order_units(formation);
            assert!(!ids.is_empty());
            let receipt = dispatch(&mut game, side, &ids);
            assert_eq!(
                receipt.accepted, ids,
                "{formation:?} {:?}",
                receipt.excluded
            );
            let mut passengers = BTreeSet::new();
            for _ in 0..800 {
                game.advance_ticks(1);
                passengers.extend(
                    game.rail_transports()
                        .filter(|t| t.phase == RailPhase::Transit)
                        .map(|t| t.unit_id),
                );
                if !game.rail_transport_active() {
                    break;
                }
            }
            assert!(
                !game.rail_transport_active(),
                "{formation:?} {:?}",
                game.rail_transports().take(2).collect::<Vec<_>>()
            );
            assert_eq!(passengers.into_iter().collect::<Vec<_>>(), ids);
            assert!(
                ids.iter()
                    .all(|&id| game.has_player_order(id) && game.unit(id).unwrap().is_on_map())
            );
            assert_eq!(game.oob.definition(), s.oob.definition());
            assert_eq!(game.front_line_orders().count(), 0);
            assert_eq!(game.offensive_plans().count(), 0);
            eprintln!(
                "{side:?} {formation:?} {} arrived by tick {}",
                ids.len(),
                game.clock.elapsed().value()
            );
        }
    }
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn rail_assigned_division_holds_duties_and_conserves_passengers_through_reload() {
    let mut s = italy();
    let formation = FormationId::new(110);
    let edges = (-4..=3)
        .flat_map(|r| {
            let w = MicroHexCoord::new(0, r);
            [
                crate::FrontLineEdge::new(
                    w,
                    MicroHexCoord::new(1, r - 1),
                    crate::HexDirection::NorthEast,
                ),
                crate::FrontLineEdge::new(w, MicroHexCoord::new(1, r), crate::HexDirection::East),
            ]
        })
        .collect();
    let created = issue(
        &mut s,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: formation,
            edges,
        },
    );
    assert!(matches!(
        created,
        CommandResult::FrontLineOrder(crate::FrontLineCommandResult::Created { .. })
    ));
    s.advance_ticks(2);
    let ids = s.rail_order_units(formation);
    let members = s.effective_operational_manoeuvre_battalion_ids(formation);
    let administrative = s.oob.definition().clone();
    let receipt = dispatch(&mut s, SIDE, &ids);
    assert_eq!(receipt.accepted, ids);
    let mut checked = false;
    for _ in 0..500 {
        s.advance_ticks(1);
        assert_eq!(
            s.effective_operational_manoeuvre_battalion_ids(formation),
            members
        );
        if !checked
            && let Some(&id) = ids
                .iter()
                .find(|&&id| s.unit(id).unwrap().is_in_rail_transit())
        {
            let passenger = s.unit(id).unwrap().clone();
            assert_eq!(
                s.unit_personnel_status(id).unwrap().reason,
                crate::ReplacementReason::RailTransit
            );
            assert_eq!(
                s.unit_supply_status(id).unwrap().reason,
                crate::SupplyAccessReason::OffMap
            );
            let stock = s.unit_supply_status(id).unwrap().stock;
            let personnel = s.unit_personnel_status(id).unwrap().actual;
            assert!(!s.occupants_at(passenger.position()).contains(&id));
            assert!(!passenger.can_capture_territory() && !passenger.may_manoeuvre());
            assert!(s.attack_readiness(id).is_err());
            let mut restored = reload(&s);
            for command in [
                GameCommand::PlayerMove {
                    unit_ids: vec![id],
                    target: MicroHexCoord::new(-3, 0),
                    append: false,
                },
                GameCommand::PlayerOrder {
                    unit_ids: vec![id],
                    target: MicroHexCoord::new(-3, 0),
                    append: true,
                },
                GameCommand::PlayerAttack {
                    attacker_ids: vec![id],
                    target: MicroHexCoord::new(1, 0),
                },
                GameCommand::ResumePlan { unit_ids: vec![id] },
                GameCommand::RailRedeploy {
                    unit_ids: vec![id],
                    target: MicroHexCoord::new(3, 0),
                },
            ] {
                issue(&mut restored, command);
                assert_eq!(s.rail_transport(id), restored.rail_transport(id));
                assert!(restored.has_player_order(id));
                assert!(!restored.order(id).is_some_and(|o| o.status().is_active()));
            }
            let mut replay = reload(&s);
            s.advance_ticks(1);
            replay.advance_ticks(1);
            assert!(s == replay);
            assert_eq!(s.unit(id).unwrap(), &passenger);
            assert_eq!(s.unit_supply_status(id).unwrap().stock, stock);
            assert_eq!(s.unit_personnel_status(id).unwrap().actual, personnel);
            checked = true;
        }
        if !s.rail_transport_active() {
            break;
        }
    }
    assert!(checked && !s.rail_transport_active());
    assert_eq!(s.front_line_orders().count(), 1);
    assert_eq!(*s.oob.definition(), administrative);
    assert!(members.iter().all(|&id| s.has_player_order(id)));
    let mut resumed = reload(&s);
    issue(&mut resumed, GameCommand::ResumePlan { unit_ids: ids });
    resumed.advance_ticks(8);
    assert!(
        members.iter().all(|&id| !resumed.has_player_order(id)
            && resumed.unit_frontline_participation(id).is_some())
    );
    reload(&resumed);
}
