//! Exercise movement ownership changes through ordinary fresh Free Play commands.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;

fn free_play() -> GameState {
    let assets = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let imported = ImportedMap::load(&assets).unwrap();
    let rivers =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    build_northern_italy_free_play(imported.map, rivers).unwrap()
}

const SIDE: FactionId = FactionId::SideA;
fn issue(game: &mut GameState, command: GameCommand) -> CommandResult {
    let actor = game.unique_country_for_faction(SIDE).unwrap();
    game.apply_country_command(actor, &command).unwrap()
}

fn corps(game: &mut GameState, divisions: [u32; 2]) -> FormationId {
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = issue(
        game,
        GameCommand::CreateCorps {
            issuing_faction: SIDE,
            subordinate_formations: divisions.map(FormationId::new).to_vec(),
        },
    ) else {
        panic!("Corps creation")
    };
    corps_id
}

fn march(
    game: &mut GameState,
    formation: FormationId,
    anchor: MicroHexCoord,
) -> (RelocationPlanId, Vec<RelocationAssignment>) {
    let facing = game
        .automatic_march_facing(formation, SIDE, anchor, false)
        .unwrap();
    let review = game
        .preview_player_march(
            RelocationRequest {
                issuing_faction: SIDE,
                formation,
                hq_destination: anchor,
                facing,
            },
            false,
        )
        .unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        issue(game, review.command())
    else {
        panic!("march admission")
    };
    (plan_id, review.march.preview.participants)
}

fn line(game: &mut GameState, owner: FormationId) -> FrontLineOrderId {
    let edges = (-4..=3)
        .flat_map(|r| {
            let own = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(own, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(own, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = issue(
        game,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: owner,
            edges,
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}")
    };
    order_id
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn completed_corps_assembly_can_physically_deploy_to_authored_front() {
    let mut game = free_play();
    let owner = corps(&mut game, [110, 130]);
    let (plan, roster) = march(&mut game, owner, MicroHexCoord::new(-7, 6));
    game.advance_ticks(600);
    assert_eq!(
        game.relocation_plan(plan).unwrap().status,
        RelocationStatus::Completed
    );
    assert_eq!(
        roster
            .iter()
            .filter(|p| p.role == UnitRole::Battalion)
            .count(),
        18
    );
    for member in &roster {
        assert_eq!(
            game.unit(member.unit_id).unwrap().position(),
            member.destination
        );
    }
    assert_eq!(game.frontline_march_release(owner), (roster.len(), 0));
    let before = game.clone();
    assert!(matches!(
        issue(
            &mut game,
            GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: SIDE,
                commanding_formation: owner,
                edges: Vec::new()
            }
        ),
        CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
            FrontLineRejection::EmptyGeometry
        ))
    ));
    assert!(game == before, "rejected frontage changed an assembly hold");
    let source = line(&mut game, owner);
    game.advance_ticks(600);
    let held = game.physical_frontage_observation(source).unwrap();
    let moved = roster
        .iter()
        .filter(|p| {
            p.role == UnitRole::Battalion
                && game.unit(p.unit_id).unwrap().position() != p.destination
        })
        .count();
    let retained = roster
        .iter()
        .filter(|p| game.relocation_owner(p.unit_id) == Some(plan))
        .count();
    println!(
        "tick {} · Corps {} · {} assigned, {} physically held, {} moved off assembly, {} retained leases; assembly coordinates and final positions {:?}",
        game.clock().elapsed().value(),
        owner.value(),
        game.front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .len(),
        held.occupied(),
        moved,
        retained,
        roster
            .iter()
            .map(|p| (
                p.unit_id,
                p.destination,
                game.unit(p.unit_id).unwrap().position()
            ))
            .collect::<Vec<_>>()
    );
    assert!(held.resolved && held.occupied() > 0 && moved > 0);
    assert_eq!(retained, 0);
    assert_eq!(
        game.relocation_plan(plan).unwrap().status,
        RelocationStatus::Cancelled
    );
    for slot in &held.positions {
        if let Some(unit) = slot.primary {
            assert_eq!(game.unit(unit).unwrap().position(), slot.coordinate);
        }
    }
    let actor = game.unique_country_for_faction(SIDE).unwrap();
    let withdrawal = game
        .preview_handoff(actor, &[owner], HandoffAction::LeaveOwned(source))
        .unwrap();
    assert!(matches!(
        issue(&mut game, withdrawal.command()),
        CommandResult::Handoff(HandoffResult::Completed(_))
    ));
    assert!(game.front_line_order(source).is_none());
    let (next, new_roster) = march(&mut game, owner, MicroHexCoord::new(-7, 6));
    assert_ne!(next, plan);
    game.advance_ticks(600);
    for member in new_roster {
        assert_eq!(game.relocation_owner(member.unit_id), Some(next));
        assert_eq!(
            game.unit(member.unit_id).unwrap().position(),
            member.destination
        );
    }
    assert_eq!(
        game.relocation_plan(next).unwrap().status,
        RelocationStatus::Completed
    );
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn active_and_held_independent_marches_allow_reporting_changes() {
    let mut failures = Vec::new();
    for initial_ticks in [1, 600] {
        let mut game = free_play();
        let target = corps(&mut game, [130, 140]);
        let incoming = FormationId::new(110);
        let (plan, roster) = march(&mut game, incoming, MicroHexCoord::new(-7, 6));
        game.advance_ticks(initial_ticks);
        let status = game.relocation_plan(plan).unwrap().status;
        let actor = game.unique_country_for_faction(SIDE).unwrap();
        let review = game
            .preview_handoff(actor, &[incoming], HandoffAction::ReportTo(target))
            .unwrap();
        let result = issue(&mut game, review.command());
        let tick = game.clock().elapsed().value();
        game.advance_ticks(96);
        let outcome = game.handoff_for(incoming).map(|r| &r.status);
        let reporting = game
            .oob()
            .effective_parent(incoming, game.clock().elapsed())
            .map(FormationRecord::id);
        let retained = roster
            .iter()
            .filter(|p| game.relocation_owner(p.unit_id) == Some(plan))
            .count();
        println!(
            "tick {tick} transfer while {status:?}: {result:?}, after 96 ticks {outcome:?}, reports to {reporting:?}; {retained} retained leases; HQ location {:?}",
            game.unit(game.oob().formation(incoming).unwrap().hq_unit().unwrap())
                .unwrap()
                .position()
        );
        if reporting != Some(target)
            || retained != roster.len()
            || !matches!(result, CommandResult::Handoff(HandoffResult::Completed(_)))
        {
            failures.push(initial_ticks);
        }
    }
    assert!(
        failures.is_empty(),
        "routine transfer failed at ticks {failures:?}"
    );
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn active_join_releases_reviewed_march_but_preserves_later_manual_order() {
    let mut game = free_play();
    let target = corps(&mut game, [130, 140]);
    let source = line(&mut game, target);
    let incoming = FormationId::new(110);
    let (plan, _) = march(&mut game, incoming, MicroHexCoord::new(-7, 6));
    let actor = game.unique_country_for_faction(SIDE).unwrap();
    let action = HandoffAction::ReportAndJoin {
        superior: target,
        source,
    };
    let stale = game.preview_handoff(actor, &[incoming], action).unwrap();
    let (replacement, roster) = march(&mut game, incoming, MicroHexCoord::new(-6, 4));
    assert_ne!(plan, replacement);
    let before = game.clone();
    assert!(matches!(
        issue(&mut game, stale.command()),
        CommandResult::Handoff(HandoffResult::Rejected(HandoffRejection::Stale))
    ));
    assert!(game == before);
    let member = roster
        .iter()
        .find(|p| p.role == UnitRole::Battalion && p.origin != p.destination)
        .unwrap();
    assert!(matches!(
        issue(
            &mut game,
            GameCommand::ReplaceMovementPlan {
                unit_id: member.unit_id,
                destination: member.destination
            }
        ),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let manual = game.order(member.unit_id).unwrap().clone();
    assert_eq!(game.relocation_owner(member.unit_id), None);
    let review = game.preview_handoff(actor, &[incoming], action).unwrap();
    assert_eq!(review.waiting, None);
    let before = game.clone();
    assert!(matches!(
        issue(&mut game, review.command()),
        CommandResult::Handoff(HandoffResult::Completed(_))
    ));
    assert_eq!(game.order(member.unit_id), Some(&manual));
    assert_eq!(game.operation_participation(incoming).frontage, 9);
    for p in &roster {
        assert_eq!(game.relocation_owner(p.unit_id), None);
        assert_eq!(
            game.unit(p.unit_id).unwrap().position(),
            before.unit(p.unit_id).unwrap().position()
        );
    }
    let frozen = FrozenSimulation::capture(&game).unwrap();
    let metadata = SaveMetadata {
        name: "Command transitions".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(SIDE),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    let mut replay = decode_save(&bytes)
        .unwrap()
        .1
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(game == replay);
    game.advance_ticks(400);
    replay.advance_ticks(400);
    assert!(game == replay);
    assert!(
        game.physical_frontage_observation(source)
            .unwrap()
            .occupied()
            > 0
    );
    assert!(roster.iter().any(|p| p.role == UnitRole::Battalion
        && p.unit_id != member.unit_id
        && game.unit(p.unit_id).unwrap().position() != before.unit(p.unit_id).unwrap().position()));
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn shared_corps_march_transfers_only_departing_branch_leases() {
    let mut game = free_play();
    let original = corps(&mut game, [110, 112]);
    let target = corps(&mut game, [130, 140]);
    let incoming = FormationId::new(110);
    let (plan, roster) = march(&mut game, original, MicroHexCoord::new(-7, 6));
    let leaves = game.effective_operational_manoeuvre_battalion_ids(incoming);
    let hq = game.oob().formation(incoming).unwrap().hq_unit().unwrap();
    let departed = |unit| unit == hq || leaves.contains(&unit);
    let before = game.clone();
    let actor = game.unique_country_for_faction(SIDE).unwrap();
    let review = game
        .preview_handoff(actor, &[incoming], HandoffAction::ReportTo(target))
        .unwrap();
    assert_eq!(review.waiting, None);
    assert!(matches!(
        issue(&mut game, review.command()),
        CommandResult::Handoff(HandoffResult::Completed(_))
    ));
    for p in roster {
        if departed(p.unit_id) {
            assert_eq!(game.relocation_owner(p.unit_id), None);
        } else {
            assert_eq!(game.relocation_owner(p.unit_id), Some(plan));
            assert_eq!(game.order(p.unit_id), before.order(p.unit_id));
        }
        assert_eq!(
            game.unit(p.unit_id).unwrap().position(),
            before.unit(p.unit_id).unwrap().position()
        );
    }
    game.validate_movement_order_index().unwrap();
    FrozenSimulation::capture(&game).unwrap();
}
