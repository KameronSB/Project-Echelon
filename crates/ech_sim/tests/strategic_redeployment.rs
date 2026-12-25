//! Public country-command acceptance. No access to simulation internals.
use FactionId::{SideA, SideB};
use RedeploymentPhase::*;
use ech_core::{
    Elevation, MicroHexCoord as Hex, MicroHexMap, MicroHexTile, TerrainClass,
    imported_map::ImportedMap,
};
use ech_sim::*;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

const UNIT: UnitId = UnitId::new(1);

fn cell(q: i32) -> Hex {
    Hex::new(q, 0)
}

fn corridor() -> GameState {
    let mut map = MicroHexMap::new();
    for q in -32..=0 {
        map.insert(MicroHexTile::new(
            cell(q),
            if q == -16 {
                TerrainClass::Hills
            } else {
                TerrainClass::Plains
            },
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut game = GameState::new(map);
    for q in -32..=0 {
        game.set_control(cell(q), TerritorialControl::Controlled(SideA))
            .unwrap();
    }
    add(&mut game, UNIT, SideA, -32);
    game
}

fn add(game: &mut GameState, id: UnitId, side: FactionId, q: i32) {
    game.insert_unit(Unit::new(
        id,
        side,
        "Battalion",
        cell(q),
        MovementProfile::ProvisionalGround,
    ))
    .unwrap();
}

fn issue(game: &mut GameState, side: FactionId, command: GameCommand) -> CommandResult {
    let actor = game.unique_country_for_faction(side).unwrap();
    let bytes = bincode::serialize(&command).unwrap();
    let decoded: GameCommand = bincode::deserialize(&bytes).unwrap();
    assert_eq!(decoded, command);
    game.apply_country_command(actor, &decoded).unwrap()
}

fn transport(ids: &[UnitId], target: Hex) -> GameCommand {
    GameCommand::Redeploy {
        unit_ids: ids.to_vec(),
        target,
        append: false,
    }
}

fn send(game: &mut GameState, side: FactionId, ids: &[UnitId], target: Hex) -> GroupAreaMoveResult {
    let result = issue(game, side, transport(ids, target));
    let CommandResult::GroupAreaMove(group) = result else {
        panic!("unexpected result {result:?}");
    };
    group
}

fn send_one(game: &mut GameState, q: i32) {
    let group = send(game, SideA, &[UNIT], cell(q));
    assert!(group.unassigned.is_empty(), "{group:?}");
    assert_eq!(group.assigned.len(), 1);
    assert_eq!(group.assigned[0].destination, cell(q));
}

fn checkpoint(game: &GameState, side: FactionId) -> Vec<u8> {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Transport acceptance".into(),
        scenario: if game.supply_config().is_some() {
            FREE_PLAY_SCENARIO_ID
        } else {
            "strategic-corridor"
        }
        .into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: if game.supply_config().is_some() {
            free_play_content_fingerprint()
        } else {
            frozen.map_fingerprint().into()
        },
        player_faction: Some(side),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    let (saved, decoded) = decode_save(&bytes).unwrap();
    assert_eq!(metadata, saved);
    assert_eq!(bytes, encode_save(&saved, &decoded).unwrap());
    assert_eq!(
        decoded.canonical_digest().unwrap(),
        frozen.canonical_digest().unwrap()
    );
    bytes
}

fn restart(game: &GameState, side: FactionId) -> GameState {
    let (_, frozen) = decode_save(&checkpoint(game, side)).unwrap();
    let copy = match game.supply_config() {
        Some(config) => frozen.restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            config.clone(),
        ),
        None => frozen.restore(game.map().clone()),
    }
    .unwrap();
    assert!(*game == copy, "reloading changed authority");
    copy
}

fn positions(game: &GameState, ids: &[UnitId]) -> Vec<Hex> {
    ids.iter()
        .map(|&id| game.unit(id).unwrap().position())
        .collect()
}

fn step(game: &mut GameState, ids: &[UnitId]) {
    let from = positions(game, ids);
    let control = game.control_revision();
    game.advance_one_tick();
    for (&id, previous) in ids.iter().zip(from) {
        let unit = game.unit(id).unwrap();
        let at = unit.position();
        assert!(unit.is_on_map() && game.occupants_at(at).contains(&id));
        assert!(previous.distance_to(at) <= 1);
        assert_eq!(
            game.control_at(at),
            Some(TerritorialControl::Controlled(unit.faction()))
        );
        assert!(game.stack_load(at).value() <= game.stack_capacity(at).value());
        assert!(game.has_player_order(id), "lost manual command for {id:?}");
    }
    assert_eq!(game.control_revision(), control);
    game.validate_movement_order_index().unwrap();
    game.validate_destination_intent_index().unwrap();
    game.validate_combat_indexes().unwrap();
}

#[test]
fn faster_than_marching_even_with_staging_and_reassembly_and_recovers_under_hold() {
    let mut game = corridor();
    let mut march = game.clone();
    let target = cell(-2);
    let CommandResult::GroupAreaMove(group) = issue(
        &mut march,
        SideA,
        GameCommand::PlayerOrder {
            unit_ids: vec![UNIT],
            target,
            append: false,
        },
    ) else {
        panic!("ordinary march")
    };
    assert_eq!(group.assigned[0].destination, target);
    send_one(&mut game, -2);
    assert_eq!(game.unit(UNIT).unwrap().position(), cell(-32));
    assert_eq!(
        &checkpoint(&march, SideA)[8..12],
        &PLAYER_ORDER_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    assert_eq!(
        &checkpoint(&game, SideA)[8..12],
        &REDEPLOYMENT_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    let scheduled = game.redeployment(UNIT).unwrap().eta.value();
    let mut replay = restart(&game, SideA);
    assert_eq!(game.redeployment(UNIT).unwrap().phase, Preparing);
    let mut phases = vec![Preparing];
    let mut progress = 0;
    for _ in 0..400 {
        let status = game.redeployment(UNIT).unwrap();
        assert_eq!(status.destination, target);
        assert_eq!(
            game.clock().elapsed().value() + status.eta.value(),
            scheduled
        );
        assert!(status.completed_edges >= progress && status.completed_edges <= status.total_edges);
        progress = status.completed_edges;
        if phases.last() != Some(&status.phase) {
            phases.push(status.phase);
            replay = restart(&game, SideA);
        }
        if status.phase == Arrived {
            break;
        }
        let unit = game.unit(UNIT).unwrap();
        if status.phase == Preparing {
            assert_eq!(unit.position(), cell(-32));
        }
        if status.phase == Reassembling {
            assert_eq!(unit.position(), target);
        }
        assert!(status.eta.value() > 0);
        step(&mut game, &[UNIT]);
        replay.advance_one_tick();
        march.advance_one_tick();
        assert!(replay == game);
    }
    assert_eq!(phases, [Preparing, Travelling, Reassembling, Arrived]);
    assert_eq!(progress, 30);
    assert_eq!(game.unit(UNIT).unwrap().position(), target);
    assert_ne!(march.unit(UNIT).unwrap().position(), target);
    let org = game.unit(UNIT).unwrap().organisation();
    assert!(org.value() * 10 <= game.unit(UNIT).unwrap().maximum_organisation().value() * 3 + 20);
    for _ in 0..400 {
        if march.unit(UNIT).unwrap().position() == target {
            break;
        }
        march.advance_one_tick();
    }
    assert_eq!(march.unit(UNIT).unwrap().position(), target);
    println!(
        "30 edges including a hill, transport {} ticks, march {} ticks",
        game.clock().elapsed().value(),
        march.clock().elapsed().value()
    );
    game.advance_ticks(40);
    assert!(game.unit(UNIT).unwrap().organisation() > org);
    assert!(game.has_player_order(UNIT));
    assert_eq!(game.unit(UNIT).unwrap().position(), target);
}

#[test]
fn interrupted_route_rejects_replacement_stops_before_lost_control_and_replays() {
    for control in [
        TerritorialControl::Neutral,
        TerritorialControl::Controlled(SideB),
    ] {
        let mut game = corridor();
        send_one(&mut game, -2);
        game.advance_ticks(15);
        let at = game.unit(UNIT).unwrap().position();
        assert!(at.q() > -32 && at.q() < -16);
        game.set_control(cell(-16), control).unwrap();
        for q in [-16, -1, 1] {
            let before = game.clone();
            let rejected = send(&mut game, SideA, &[UNIT], cell(q));
            assert_eq!(rejected.unassigned.len(), 1);
            assert!(rejected.assigned.is_empty() && before == game);
        }
        let mut copy = restart(&game, SideA);
        for _ in 0..160 {
            step(&mut game, &[UNIT]);
            copy.advance_one_tick();
            assert!(copy == game);
            assert!(game.unit(UNIT).unwrap().position().q() < -16);
        }
        assert_eq!(game.redeployment(UNIT).unwrap().phase, Interrupted);
        assert_eq!(game.control_at(cell(-16)), Some(control));
        assert!(game.combats().next().is_none());
        let mut game = restart(&game, SideA);
        let stopped = game.unit(UNIT).unwrap().position();
        game.set_control(cell(-16), TerritorialControl::Controlled(SideA))
            .unwrap();
        game.advance_ticks(40);
        assert_eq!(game.unit(UNIT).unwrap().position(), stopped);
        send_one(&mut game, -2);
        game.advance_ticks(200);
        assert_eq!(game.unit(UNIT).unwrap().position(), cell(-2));
    }
}

#[test]
fn redirect_cancel_and_queue_an_ordinary_onward_leg_without_teleporting() {
    let mut game = corridor();
    send_one(&mut game, -1);
    game.advance_ticks(18);
    let at = game.unit(UNIT).unwrap().position();
    assert_ne!(at, cell(-32));
    let mut stop = game.clone();
    assert!(matches!(
        issue(
            &mut stop,
            SideA,
            GameCommand::ClearMovementPlan { unit_id: UNIT }
        ),
        CommandResult::MovementPlanCleared { .. }
    ));
    let mut stop = restart(&stop, SideA);
    stop.advance_ticks(200);
    assert_eq!(stop.unit(UNIT).unwrap().position(), at);
    assert!(stop.has_player_order(UNIT));
    send_one(&mut game, -17);
    let before = game.redeployment(UNIT).unwrap();
    assert_eq!(game.unit(UNIT).unwrap().position(), at);
    let CommandResult::GroupAreaMove(group) = issue(
        &mut game,
        SideA,
        GameCommand::PlayerOrder {
            unit_ids: vec![UNIT],
            target: cell(-3),
            append: true,
        },
    ) else {
        panic!("onward march")
    };
    assert_eq!(group.assigned[0].destination, cell(-3));
    assert_eq!(game.redeployment(UNIT).unwrap(), before);
    let mut copy = restart(&game, SideA);
    let mut through = None;
    for tick in 1..=300 {
        step(&mut game, &[UNIT]);
        copy.advance_one_tick();
        assert!(copy == game);
        let position = game.unit(UNIT).unwrap().position();
        if position == cell(-17) {
            through.get_or_insert(tick);
        }
        if position == cell(-3) {
            assert!(
                tick - through.unwrap() > 14 * 3,
                "ordinary leg retained acceleration"
            );
            return;
        }
    }
    panic!("onward movement never arrived");
}

#[test]
fn mixed_selection_rejects_a_foreign_recipient_and_keeps_engaged_units_in_combat() {
    let mut game = corridor();
    let engaged = UnitId::new(2);
    let defender = UnitId::new(3);
    game.set_control(cell(0), TerritorialControl::Controlled(SideB))
        .unwrap();
    add(&mut game, engaged, SideA, -1);
    add(&mut game, defender, SideB, 0);
    let actor = game.unique_country_for_faction(SideA).unwrap();
    let other = game.unique_country_for_faction(SideB).unwrap();
    let before = game.clone();
    assert!(
        game.apply_country_command(actor, &transport(&[UNIT, defender], cell(-18)))
            .is_err()
    );
    assert!(
        game.apply_country_command(other, &transport(&[UNIT], cell(-18)))
            .is_err()
    );
    assert!(before == game);
    issue(
        &mut game,
        SideA,
        GameCommand::PlayerAttack {
            attacker_ids: vec![engaged],
            target: cell(0),
        },
    );
    let combat = game.engagement_for_unit(engaged).unwrap();
    let mut repeat = game.clone();
    let receipt = send(&mut game, SideA, &[engaged, UNIT, UNIT], cell(-18));
    assert_eq!(
        receipt,
        send(&mut repeat, SideA, &[UNIT, engaged], cell(-18))
    );
    assert!(game == repeat);
    assert_eq!(receipt.assigned.len(), 1);
    assert_eq!(receipt.assigned[0].unit_id, UNIT);
    assert_eq!(receipt.unassigned.len(), 1);
    assert_eq!(receipt.unassigned[0].unit_id, engaged);
    assert_eq!(game.engagement_for_unit(engaged), Some(combat));
    assert_eq!(game.engagement_for_unit(defender), Some(combat));
    assert!(game.redeployment(engaged).is_none());
    game.validate_combat_indexes().unwrap();
    let mut replay = restart(&game, SideA);
    for _ in 0..100 {
        game.advance_one_tick();
        replay.advance_one_tick();
        game.validate_combat_indexes().unwrap();
        assert!(game == replay);
    }
}

#[test]
fn lower_readiness_survives_a_second_transport_with_a_higher_cap() {
    let mut game = corridor();
    let mut rules = game.redeployment_rules();
    rules.organisation_cap_percent = 12;
    rules.preparation_ticks = 7;
    assert!(game.set_redeployment_rules(rules));
    send_one(&mut game, -2);
    game.advance_ticks(6);
    assert_eq!(game.redeployment(UNIT).unwrap().phase, Preparing);
    let before = game.unit(UNIT).unwrap().organisation();
    assert!(before.value() <= game.unit(UNIT).unwrap().maximum_organisation().value() * 12 / 100);
    assert!(!game.set_redeployment_rules(RedeploymentRules::default()));
    issue(
        &mut game,
        SideA,
        GameCommand::ClearMovementPlan { unit_id: UNIT },
    );
    let mut game = restart(&game, SideA);
    assert_eq!(game.redeployment_rules(), rules);
    assert!(game.set_redeployment_rules(RedeploymentRules::default()));
    send_one(&mut game, -2);
    game.advance_ticks(30);
    assert_eq!(game.redeployment(UNIT).unwrap().phase, Travelling);
    assert_eq!(game.unit(UNIT).unwrap().organisation(), before);
}

#[test]
fn occupied_step_waits_for_capacity_and_preserves_queued_transport_on_reload() {
    let mut game = corridor();
    send_one(&mut game, -17);
    game.advance_ticks(8);
    let active = game.redeployment(UNIT);
    let result = issue(
        &mut game,
        SideA,
        GameCommand::Redeploy {
            unit_ids: vec![UNIT],
            target: cell(-2),
            append: true,
        },
    );
    assert!(
        matches!(result,CommandResult::GroupAreaMove(ref g) if g.assigned.len()==1),
        "{result:?}"
    );
    assert_eq!(active, game.redeployment(UNIT));
    let passage = cell(-23);
    for i in 0..MAX_UNITS_PER_HEX {
        add(&mut game, UnitId::new(i as u32 + 2), SideA, passage.q());
    }
    let mut game = restart(&game, SideA);
    for _ in 0..70 {
        step(&mut game, &[UNIT]);
    }
    assert_eq!(game.unit(UNIT).unwrap().position(), cell(-24));
    assert_eq!(game.redeployment(UNIT).unwrap().blocked_at, Some(passage));
    let mut game = restart(&game, SideA);
    issue(
        &mut game,
        SideA,
        GameCommand::PlayerMove {
            unit_ids: vec![UnitId::new(2)],
            target: cell(-22),
            append: false,
        },
    );
    let mut reassembled = false;
    for _ in 0..200 {
        step(&mut game, &[UNIT]);
        if game.unit(UNIT).unwrap().position() == cell(-17)
            && game.redeployment(UNIT).unwrap().phase == Reassembling
        {
            reassembled = true;
        }
        if game.redeployment(UNIT).unwrap().phase == Arrived {
            break;
        }
    }
    assert!(reassembled);
    assert_eq!(game.unit(UNIT).unwrap().position(), cell(-2));
    assert_eq!(game.redeployment(UNIT).unwrap().phase, Arrived);
}

fn free_play() -> GameState {
    italy(false)
}

fn italy(mixed: bool) -> GameState {
    let assets = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let layer = ImportedMap::load(&assets).unwrap();
    let rivers =
        RiverCrossings::from_imported(&layer.rivers, &layer.map, RiverCrossingRules::v1()).unwrap();
    if mixed {
        build_mixed_northern_italy_free_play(layer.map, rivers).unwrap()
    } else {
        build_northern_italy_free_play(layer.map, rivers).unwrap()
    }
}

/// Independent physical count, including attached Battalions and excluding
/// all HQs. Check both the command and each direct donor after a return.
fn check_composition(game: &GameState, root: FormationId) {
    let ids = game.player_order_units(root);
    let counts = BattalionType::ALL.map(|kind| {
        ids.iter()
            .filter(|&&id| game.unit(id).unwrap().battalion_type() == Some(kind))
            .count() as u32
    });
    assert_eq!(game.battalion_composition(root), counts, "{root:?}");
}

fn army(game: &mut GameState, side: FactionId) -> (FormationId, FormationId) {
    let divisions = if side == SideA {
        [110, 130]
    } else {
        [210, 230]
    };
    form_army(game, side, divisions)
}

fn form_army(
    game: &mut GameState,
    side: FactionId,
    divisions: [u32; 2],
) -> (FormationId, FormationId) {
    let result = issue(
        game,
        side,
        GameCommand::FormArmy {
            issuing_faction: side,
            subordinate_formations: divisions.map(FormationId::new).to_vec(),
        },
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = result
    else {
        panic!("Army setup: {result:?}")
    };
    (army, corps[0])
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn mixed_roles_side_b_returns_hq_resources_once_and_rejects_stale_orders() {
    let mut opening = italy(true);
    let owner = opening.unique_country_for_faction(SideB).unwrap();
    let foreign = opening.unique_country_for_faction(SideA).unwrap();
    let (home, corps) = form_army(&mut opening, SideB, [210, 212]);
    let (receiver, _) = form_army(&mut opening, SideB, [230, 240]);
    let hq = opening.oob().formation(home).unwrap().hq_unit().unwrap();
    // Newly formed HQs draw both staff and stock through normal delivery.
    opening.advance_ticks(128);
    let location = opening.unit(hq).unwrap().position();
    let officer = opening.commander_for_formation(home).unwrap().id;
    let staff = opening.unit_personnel_status(hq).unwrap().actual;
    let stock = opening.unit_supply_status(hq).unwrap().stock;
    assert!(stock > 0 && staff.total() > 0);
    let mut expected = opening.country_personnel_pools(owner).unwrap();
    expected.regular += u64::from(staff.regular);
    expected.ncos += u64::from(staff.ncos);
    expected.officers += u64::from(staff.officers);
    let expected_supply = opening.country(owner).unwrap().national_supply + u64::from(stock);
    let losses = opening.country_personnel_losses(owner);
    let members = opening.player_order_units(corps);
    let retain = |retain| GameCommand::SetCommandRetention {
        formation: home,
        retain,
    };
    let disband = GameCommand::DisbandEmptyCommand { formation: home };
    let mut automatic = None;
    for manual in [false, true] {
        let mut game = opening.clone();
        assert!(game.apply_country_command(foreign, &retain(true)).is_err());
        assert!(game.apply_country_command(foreign, &disband).is_err());
        assert!(game == opening);
        assert!(matches!(
            issue(&mut game, SideB, disband.clone()),
            CommandResult::CommandLifecycleRejected(_)
        ));
        if manual {
            issue(&mut game, SideB, retain(true));
        }
        let preview = game
            .preview_handoff(owner, &[corps], HandoffAction::ReportTo(receiver))
            .unwrap();
        assert!(matches!(
            issue(&mut game, SideB, preview.command()),
            CommandResult::Handoff(HandoffResult::Completed(_))
        ));
        if manual {
            game = restart(&game, SideB);
            assert!(game.command_retained(home));
            assert!(game.occupants_at(location).contains(&hq));
            assert!(matches!(
                issue(&mut game, SideB, disband.clone()),
                CommandResult::CommandLifecycleRejected(_)
            ));
            issue(&mut game, SideB, retain(false));
            assert_eq!(
                issue(&mut game, SideB, disband.clone()),
                CommandResult::EmptyCommandDisbanded { formation: home }
            );
        }
        assert!(!game.oob().formation(home).unwrap().is_active());
        assert!(game.player_order_units(home).is_empty());
        assert!(game.commander_for_formation(home).is_none());
        assert_eq!(
            game.command_personnel_state()
                .officer(officer)
                .unwrap()
                .status,
            OfficerStatus::Reserve
        );
        assert_eq!(
            game.unit(hq).unwrap().disposition(),
            UnitDisposition::Disbanded
        );
        assert!(!game.occupants_at(location).contains(&hq));
        assert_eq!(game.player_order_units(corps), members);
        assert_eq!(
            game.oob()
                .effective_parent(corps, game.clock().elapsed())
                .unwrap()
                .id(),
            receiver
        );
        check_composition(&game, receiver);
        let mut restored = restart(&game, SideB);
        let target = rear(&restored, SideB);
        let command = GameCommand::PlayerOrder {
            unit_ids: vec![hq],
            target,
            append: false,
        };
        for order in [command, transport(&[hq], target)] {
            if let Ok(receipt) = restored.apply_country_command(owner, &order) {
                let CommandResult::GroupAreaMove(group) = receipt else {
                    panic!("unexpected receipt for retired HQ: {receipt:?}")
                };
                assert!(group.assigned.is_empty());
                assert_eq!(group.unassigned.len(), 1);
                assert_eq!(group.unassigned[0].unit_id, hq);
            }
        }
        assert!(!matches!(
            restored.apply_country_command(owner, &disband),
            Ok(CommandResult::EmptyCommandDisbanded { .. })
        ));
        assert!(!restored.has_player_order(hq));
        assert!(restored.redeployment(hq).is_none());
        assert!(restored == game);
        assert_eq!(restored.country_personnel_pools(owner).unwrap(), expected);
        assert_eq!(
            restored.country(owner).unwrap().national_supply,
            expected_supply
        );
        assert_eq!(restored.country_personnel_losses(owner), losses);
        if let Some(prior) = &automatic {
            assert_eq!(prior, &restored.player_order_units(receiver));
        } else {
            automatic = Some(restored.player_order_units(receiver));
        }
    }
}

fn rear(game: &GameState, side: FactionId) -> Hex {
    let preferred = if side == SideA {
        Hex::new(-13, 7)
    } else {
        Hex::new(13, -7)
    };
    game.map()
        .iter()
        .filter(|t| t.is_traversable())
        .map(|t| t.coordinate())
        .filter(|&p| {
            game.control_at(p) == Some(TerritorialControl::Controlled(side))
                && game.occupants_at(p).is_empty()
        })
        .min_by_key(|&p| (p.distance_to(preferred), p))
        .unwrap()
}

fn deploy(game: &mut GameState, side: FactionId, root: FormationId) -> Vec<UnitId> {
    check_composition(game, root);
    let target = rear(game, side);
    let ids = game.player_order_units(root);
    let before = positions(game, &ids);
    let structure = game.oob().definition().clone();
    let existing = game.front_line_orders().map(|l| l.id()).collect::<Vec<_>>();
    let result = send(game, side, &ids, target);
    assert!(
        result.unassigned.is_empty(),
        "{side:?} {root:?}: {:?}",
        result.unassigned
    );
    assert_eq!(
        result
            .assigned
            .iter()
            .map(|a| a.unit_id)
            .collect::<BTreeSet<_>>(),
        ids.iter().copied().collect()
    );
    assert_eq!(positions(game, &ids), before);
    assert!(ids.iter().all(|&id| game.has_player_order(id)));
    let destinations = result
        .assigned
        .iter()
        .map(|a| a.destination)
        .collect::<BTreeSet<_>>();
    assert!(destinations.contains(&target));
    assert_eq!(destinations.len(), ids.len());
    // Connected assembly areas include empty hexes between Regiments.
    // Check each assigned cell is locally reachable on friendly terrain.
    let mut reached = BTreeSet::from([target]);
    let range = if ids.len() <= 10 { 4 } else { 7 };
    for _ in 0..range {
        let adjacent: Vec<_> = reached
            .iter()
            .flat_map(|p| p.checked_neighbours().unwrap())
            .filter(|&p| {
                game.map().get(p).is_some_and(|t| t.is_traversable())
                    && game.control_at(p) == Some(TerritorialControl::Controlled(side))
            })
            .collect();
        reached.extend(adjacent);
    }
    assert!(
        destinations.is_subset(&reached),
        "scattered assembly {destinations:?}"
    );
    let mut replay = restart(game, side);
    check_composition(&replay, root);
    for _ in 0..450 {
        step(game, &ids);
        replay.advance_one_tick();
        assert!(*game == replay);
        if ids
            .iter()
            .all(|&id| game.redeployment(id).is_some_and(|s| s.phase == Arrived))
        {
            break;
        }
    }
    assert!(
        ids.iter()
            .all(|&id| game.redeployment(id).is_some_and(|s| s.phase == Arrived)),
        "{side:?} {root:?} stalled"
    );
    for a in result.assigned {
        assert_eq!(game.unit(a.unit_id).unwrap().position(), a.destination);
    }
    let held = positions(game, &ids);
    game.advance_ticks(40);
    assert_eq!(positions(game, &ids), held);
    assert!(ids.iter().all(|&id| game.has_player_order(id)));
    assert_eq!(*game.oob().definition(), structure);
    check_composition(game, root);
    assert!(game.front_line_orders().map(|l| l.id()).eq(existing));
    println!(
        "{side:?} {root:?} physical arrivals {} at {target:?}, held through tick {}",
        ids.len(),
        game.clock().elapsed().value()
    );
    ids
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn both_countries_redeploy_every_supported_echelon_from_ordinary_free_play() {
    deploy_all_echelons(free_play());
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn mixed_roles_redeploy_every_supported_echelon_for_both_countries() {
    let game = italy(true);
    for side in [SideA, SideB] {
        for kind in BattalionType::MANOEUVRE {
            assert!(
                game.units()
                    .any(|unit| unit.faction() == side && unit.battalion_type() == Some(kind))
            );
        }
    }
    deploy_all_echelons(game);
}

fn deploy_all_echelons(base: GameState) {
    for side in [SideA, SideB] {
        let mut game = base.clone();
        let offset = if side == SideA { 0 } else { 100 };
        let division = FormationId::new(110 + offset);
        let command = transport(&game.player_order_units(division), rear(&game, side));
        assert!(game.apply_faction_command(side, &command).is_err());
        assert!(base == game);
        deploy(&mut game.clone(), side, division);
        let (army, corps) = army(&mut game, side);
        let result = issue(
            &mut game,
            side,
            GameCommand::FormArmyGroup {
                issuing_faction: side,
                subordinate_formations: vec![army],
            },
        );
        let CommandResult::ArmyGroupFormation(ArmyGroupFormationResult::Created {
            army_group, ..
        }) = result
        else {
            panic!("Army Group setup: {result:?}")
        };
        let battalion = game
            .oob()
            .battalion_formation_for_unit(UnitId::new(if side == SideA { 1001 } else { 2001 }))
            .unwrap()
            .id();
        for root in [
            battalion,
            FormationId::new(111 + offset),
            FormationId::new(112 + offset),
            FormationId::new(115 + offset),
            division,
            corps,
            army,
            army_group,
        ] {
            let mut branch = game.clone();
            let ids = deploy(&mut branch, side, root);
            assert_eq!(branch.offensive_plans().count(), 0);
            assert_eq!(
                issue(
                    &mut branch,
                    side,
                    GameCommand::ResumePlan {
                        unit_ids: ids.clone()
                    }
                ),
                CommandResult::PlanResumed {
                    unit_ids: ids.clone()
                }
            );
            assert!(
                ids.iter()
                    .all(|&id| !branch.has_player_order(id) && branch.redeployment(id).is_none())
            );
        }
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn free_play_front_and_designated_reserve_do_not_reclaim_a_manual_assembly() {
    deploy_with_duties(free_play());
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn mixed_roles_keep_manual_assembly_over_front_and_designated_reserve() {
    deploy_with_duties(italy(true));
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn mixed_roles_national_reviews_replay_without_overriding_player_transport() {
    let opening = italy(true);
    for player in [SideA, SideB] {
        let mut game = opening.clone();
        game.enable_free_play_opponent_v31(player, ForcePosture::Balanced)
            .unwrap();
        let id = UnitId::new(if player == SideA { 1002 } else { 2002 });
        let target = rear(&game, player);
        assert_eq!(send(&mut game, player, &[id], target).assigned.len(), 1);
        game.advance_ticks(5);
        let mut replay = restart(&game, player);
        let mut screened = false;
        for _ in 0..192 {
            assert_eq!(
                game.advance_one_tick_detailed(),
                replay.advance_one_tick_detailed()
            );
            assert!(game == replay);
            assert!(game.has_player_order(id));
            let ai = game.opponent().unwrap();
            assert_eq!(ai.faction, player.opposite());
            let before = game.strength_work();
            if let Some(report) = ai.army.and_then(|army| game.strength_report(army)) {
                assert!(report.enemy.reserve.is_none());
                assert!(report.enemy.recon_cells <= report.enemy.sampled_cells);
                assert!(report.enemy.recon_cells <= report.sectors.len() * 8 * 61);
                screened |= report.enemy.confidence() == StrengthConfidence::Reconnaissance;
            }
            assert_eq!(game.strength_work(), before);
        }
        assert!(screened, "no screened report for {:?}", player.opposite());
        assert_eq!(game.unit(id).unwrap().position(), target);
        assert_eq!(game.redeployment(id).unwrap().phase, Arrived);
        assert_eq!(checkpoint(&game, player), checkpoint(&replay, player));
    }
}

fn deploy_with_duties(base: GameState) {
    let division = FormationId::new(110);
    let mut reserve = base.clone();
    let (_, corps) = army(&mut reserve, SideA);
    issue(
        &mut reserve,
        SideA,
        GameCommand::SetReserveFormation {
            issuing_faction: SideA,
            owner: corps,
            formation: division,
            designated: true,
        },
    );
    reserve.advance_ticks(3);
    assert!(reserve.reserve_formation(division).is_some());
    deploy(&mut reserve, SideA, division);
    assert!(reserve.reserve_formation(division).is_some());

    let mut front = base;
    let edges = (-3..=3)
        .flat_map(|r| {
            [
                FrontLineEdge::new(Hex::new(0, r), Hex::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(Hex::new(0, r), Hex::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = issue(
        &mut front,
        SideA,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SideA,
            commanding_formation: division,
            edges,
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("front: {result:?}")
    };
    let result = issue(
        &mut front,
        SideA,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SideA,
            source: order_id,
            objective_cells: (-3..=3).map(|r| Hex::new(2, r)).collect(),
        },
    );
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        panic!("offensive: {result:?}")
    };
    issue(
        &mut front,
        SideA,
        GameCommand::SetOffensiveExecution {
            issuing_faction: SideA,
            plan_id,
            action: OffensiveExecutionAction::Execute,
        },
    );
    front.advance_one_tick();
    let ids = deploy(&mut front, SideA, division);
    let overridden = |game: &GameState| {
        game.offensive_plan(plan_id)
            .unwrap()
            .execution
            .participants
            .iter()
            .filter(|p| p.status == OffensiveParticipantStatus::ManualOverride)
            .count()
    };
    assert_eq!(overridden(&front), 9);
    let mut front = restart(&front, SideA);
    issue(&mut front, SideA, GameCommand::ResumePlan { unit_ids: ids });
    front.advance_one_tick();
    assert_eq!(overridden(&front), 0);
}

fn loan(game: &mut GameState, action: BattleGroupAction) -> BattleGroupId {
    let preview = game
        .preview_battle_group(&BattleGroupRequest {
            issuing_faction: SideA,
            action,
        })
        .unwrap();
    let result = issue(
        game,
        SideA,
        GameCommand::ApplyBattleGroup {
            approved_handoffs: preview.required_handoffs.clone(),
            preview: Box::new(preview),
        },
    );
    match result {
        CommandResult::BattleGroup(
            BattleGroupCommandResult::Created { group_id }
            | BattleGroupCommandResult::Updated { group_id },
        ) => group_id,
        _ => panic!("battle group transaction {result:?}"),
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn battle_group_expiry_returns_loans_without_rewriting_the_admitted_snapshot() {
    deploy_with_battle_group(free_play());
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn mixed_roles_expiry_and_manual_assembly_replay_in_fresh_process() {
    deploy_with_battle_group(italy(true));
}

fn deploy_with_battle_group(mut game: GameState) {
    let host = FormationId::new(112);
    let [removed, expiring, late] = [1001, 1020, 1040].map(UnitId::new);
    let administration = game.oob().definition().formations.clone();
    let group_id = loan(
        &mut game,
        BattleGroupAction::Create {
            host,
            name: "Transport test".into(),
            loan_units: vec![removed, expiring],
            duration_ticks: Some(12),
        },
    );
    let ids = game.player_order_units(host);
    check_composition(&game, host);
    assert!(ids.contains(&removed) && ids.contains(&expiring) && !ids.contains(&late));
    let target = rear(&game, SideA);
    let result = send(&mut game, SideA, &ids, target);
    assert_eq!(result.assigned.len(), ids.len(), "{:?}", result.unassigned);
    game.advance_ticks(5);
    let before = positions(&game, &ids);
    loan(
        &mut game,
        BattleGroupAction::Update {
            group_id,
            name: None,
            add_units: vec![late],
            remove_units: vec![removed],
        },
    );
    assert_eq!(positions(&game, &ids), before);
    let now = game.player_order_units(host);
    check_composition(&game, host);
    assert!(now.contains(&late) && now.contains(&expiring) && !now.contains(&removed));
    assert!(game.redeployment(late).is_none() && !game.has_player_order(late));
    let bytes = checkpoint(&game, SideA);
    let mut replay = restart(&game, SideA);
    for _ in 0..200 {
        step(&mut game, &ids);
        replay.advance_one_tick();
        assert!(game == replay);
    }
    assert!(game.battle_group(group_id).is_none());
    check_composition(&game, host);
    check_composition(&replay, host);
    for (formation, id) in [(110, removed), (130, expiring), (140, late)] {
        check_composition(&game, FormationId::new(formation));
        assert!(
            game.player_order_units(FormationId::new(formation))
                .contains(&id)
        );
    }
    assert_eq!(administration, game.oob().definition().formations);
    assert!(game.redeployment(late).is_none() && !game.has_player_order(late));
    for a in result.assigned {
        assert_eq!(game.unit(a.unit_id).unwrap().position(), a.destination);
        assert!(game.has_player_order(a.unit_id));
    }
    let digest = FrozenSimulation::capture(&game)
        .unwrap()
        .canonical_digest()
        .unwrap();
    let mut worker = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "transport_replay_worker",
            "--ignored",
            "--nocapture",
        ])
        .env("ECH_TRANSPORT_EXPECTED", &digest)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    worker.stdin.take().unwrap().write_all(&bytes).unwrap();
    assert!(worker.wait().unwrap().success());
    println!(
        "Free Play loan return and manual arrival matched in a second process at tick {} ({digest})",
        game.clock().elapsed().value()
    );
}

#[test]
#[ignore = "child of battle_group_expiry_returns_loans_without_rewriting_the_admitted_snapshot"]
fn transport_replay_worker() {
    let Ok(expected) = std::env::var("ECH_TRANSPORT_EXPECTED") else {
        return;
    };
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).unwrap();
    let (_, frozen) = decode_save(&bytes).unwrap();
    let base = free_play();
    let mut game = frozen
        .restore_with_supply_environment(
            base.map().clone(),
            base.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    game.advance_ticks(200);
    assert_eq!(
        FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_digest()
            .unwrap(),
        expected
    );
}
