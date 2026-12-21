//! Acceptance on ordinary fresh Free Play authority for both countries.
#[path = "../examples/support/command_ux_v11.rs"]
mod workload;

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn free_play_command_transitions_physically_deploy_and_replay() {
    let rows = workload::run(&workload::load(), 1);
    for row in rows {
        let case = row["case"].as_str().unwrap();
        let side = row["side"].as_str().unwrap();
        match case {
            "held-front" => {
                assert_eq!(row["assigned"], 18, "{side} assignment");
                assert_eq!(row["held"], 0, "{side} retained relocation lease");
                assert_eq!(
                    row["aligned"], row["frontage_cells"],
                    "{side} physical frontage covered"
                );
                assert!(row["physical_position_changes"].as_u64().unwrap() > 0);
            }
            "held-transfer" | "active-transfer" => {
                assert_eq!(row["parent_changed"], true, "{side} {case}");
                assert_eq!(row["pending"], 0);
                assert_eq!(row["retained_holds"], 9, "{side} {case}");
                assert_eq!(row["march_status"], "Completed");
            }
            "multi-root" => {
                assert_eq!(row["anchors"], 2);
                assert_eq!(row["members"], 20);
                assert_eq!(row["arrived"], 20, "{side} multi-root physical arrival");
            }
            "idle-army" => {
                assert_eq!(row["accepted"], true, "{side}: {}", row["reason"]);
                assert_eq!(
                    row["members"], row["arrived"],
                    "{side} Army physical arrival"
                );
                assert!(row["members"].as_u64().unwrap() >= 30);
            }
            "continuous" => {
                assert_eq!(row["completed"], true, "{side}: {}", row["first_receipt"]);
                assert!(row["initial_aligned"].as_u64().unwrap() > 0);
                assert_eq!(row["withdrawn"], true);
                assert!(row["rejoined_aligned"].as_u64().unwrap() > 0);
                assert!(row["physical_position_changes"].as_u64().unwrap() > 0);
            }
            _ => panic!("Unknown transition {case}"),
        }
    }
}

use ech_core::MicroHexCoord;
use ech_sim::*;

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn march_snapshot_respects_new_attachments_detachments_and_loans() {
    let mut game = workload::load();
    let side = FactionId::SideA;
    let actor = game.unique_country_for_faction(side).unwrap();
    let roots = [110, 130].map(FormationId::new);
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = game
        .apply_country_command(
            actor,
            &GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: roots.to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("Corps creation")
    };
    let target = MicroHexCoord::new(-5, 1);
    let request = RelocationRequest {
        formation: corps_id,
        issuing_faction: side,
        hq_destination: target,
        facing: game
            .automatic_march_facing(corps_id, side, target, false)
            .unwrap(),
    };
    let review = game.preview_player_march(request, false).unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = game
        .apply_country_command(actor, &review.command())
        .unwrap()
    else {
        panic!("Corps march")
    };
    let members = game.effective_operational_manoeuvre_battalion_ids(corps_id);
    assert_eq!(members.len(), 18);
    let detached_unit = members[0];
    let detached = game
        .oob()
        .battalion_formation_for_unit(detached_unit)
        .unwrap()
        .id();
    let independent = game
        .preview_handoff(actor, &[detached], HandoffAction::Independent)
        .unwrap();
    let result = game
        .apply_country_command(actor, &independent.command())
        .unwrap();
    assert!(
        matches!(result, CommandResult::Handoff(HandoffResult::Completed(_))),
        "{result:?}"
    );
    assert_eq!(game.relocation_owner(detached_unit), None);
    assert!(
        members[1..]
            .iter()
            .all(|id| game.relocation_owner(*id) == Some(plan_id))
    );

    let donor = FormationId::new(140);
    let incoming_unit = game.effective_operational_manoeuvre_battalion_ids(donor)[0];
    let incoming = game
        .oob()
        .battalion_formation_for_unit(incoming_unit)
        .unwrap()
        .id();
    let attach = game
        .preview_handoff(actor, &[incoming], HandoffAction::ReportTo(corps_id))
        .unwrap();
    let result = game
        .apply_country_command(actor, &attach.command())
        .unwrap();
    assert!(
        matches!(result, CommandResult::Handoff(HandoffResult::Completed(_))),
        "{result:?}"
    );
    assert_eq!(game.relocation_owner(incoming_unit), None);
    assert!(
        !game
            .relocation_plan(plan_id)
            .unwrap()
            .participants
            .iter()
            .any(|p| p.unit_id == incoming_unit)
    );
    assert!(
        members[1..]
            .iter()
            .all(|id| game.relocation_owner(*id) == Some(plan_id))
    );
    assert_eq!(
        game.effective_operational_manoeuvre_battalion_ids(corps_id)
            .len(),
        18
    );

    // An unrelated real loan remains under its host and cannot be silently
    // permanently transferred as part of this command change.
    let loan_unit = game.effective_operational_manoeuvre_battalion_ids(FormationId::new(115))[0];
    let loan_leaf = game
        .oob()
        .battalion_formation_for_unit(loan_unit)
        .unwrap()
        .id();
    let host = FormationId::new(112);
    let preview = game
        .preview_battle_group(&BattleGroupRequest {
            issuing_faction: side,
            action: BattleGroupAction::Create {
                host,
                name: "Independent V1.1 loan".into(),
                loan_units: vec![loan_unit],
                duration_ticks: Some(12),
            },
        })
        .unwrap();
    let approved_handoffs = preview.required_handoffs.clone();
    let result = game
        .apply_country_command(
            actor,
            &GameCommand::ApplyBattleGroup {
                preview: Box::new(preview),
                approved_handoffs,
            },
        )
        .unwrap();
    assert!(
        matches!(
            result,
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ),
        "{result:?}"
    );
    let before = game.clone();
    assert_eq!(
        game.preview_handoff(actor, &[loan_leaf], HandoffAction::ReportTo(corps_id)),
        Err(HandoffRejection::Temporary)
    );
    assert_eq!(game, before);
    game.advance_ticks(180);
    assert!(
        members[1..]
            .iter()
            .all(|id| game.relocation_owner(*id) == Some(plan_id))
    );
    assert_eq!(game.relocation_owner(detached_unit), None);
    assert_eq!(game.relocation_owner(incoming_unit), None);
    game.validate_movement_order_index().unwrap();
    game.validate_combat_indexes().unwrap();
    game.validate_destination_intent_index().unwrap();
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn active_combat_and_manual_order_remain_protected_during_transition() {
    let mut game = workload::load();
    let side = FactionId::SideA;
    let actor = game.unique_country_for_faction(side).unwrap();
    let divisions = [110, 130, 140].map(FormationId::new);
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = game
        .apply_country_command(
            actor,
            &GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: divisions[1..].to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("Corps creation")
    };
    let members = game.effective_operational_manoeuvre_battalion_ids(divisions[0]);
    let attacker = members[0];
    let target = game.unit(UnitId::new(2004)).unwrap().position();
    let approach = target
        .checked_neighbours()
        .unwrap()
        .into_iter()
        .find(|&cell| {
            game.control_at(cell) == Some(TerritorialControl::Controlled(side))
                && game
                    .map()
                    .get(cell)
                    .is_some_and(|tile| tile.is_traversable())
                && game.remaining_capacity(cell, side).is_some()
        })
        .expect("friendly approach to an actual opposing Battalion");
    let result = game
        .apply_country_command(
            actor,
            &GameCommand::ReplaceMovementPlan {
                unit_id: attacker,
                destination: approach,
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
    for _ in 0..400 {
        if game.unit(attacker).unwrap().position() == approach {
            break;
        }
        game.advance_one_tick();
    }
    assert_eq!(game.unit(attacker).unwrap().position(), approach);
    let attack = game
        .apply_country_command(
            actor,
            &GameCommand::IssueAttackOrder {
                attacker_ids: vec![attacker],
                target,
            },
        )
        .unwrap();
    let engagement = game
        .engagement_for_unit(attacker)
        .unwrap_or_else(|| panic!("attack did not engage: {attack:?}"));
    let manual = members.iter().copied().find(|&id| id != attacker).unwrap();
    let result = game
        .apply_country_command(
            actor,
            &GameCommand::ReplaceMovementPlan {
                unit_id: manual,
                destination: MicroHexCoord::new(-5, 1),
            },
        )
        .unwrap();
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
    let original_order = game.order(manual).cloned().unwrap();
    let before = game.clone();
    let review = game
        .preview_handoff(actor, &[divisions[0]], HandoffAction::ReportTo(corps_id))
        .unwrap();
    // These are local manual orders. Reporting does not remove a lease
    // or release anyone from another command's staffed operation.
    assert_eq!(review.waiting, None);
    assert_eq!(game, before);
    let result = game
        .apply_country_command(actor, &review.command())
        .unwrap();
    let CommandResult::Handoff(HandoffResult::Completed(_)) = result else {
        panic!("compatible reporting change failed: {result:?}")
    };
    assert_eq!(game.combat(engagement), before.combat(engagement));
    assert_eq!(game.engagement_for_unit(attacker), Some(engagement));
    assert_eq!(game.order(manual), Some(&original_order));
    assert_eq!(
        game.oob()
            .effective_parent(divisions[0], game.clock().elapsed())
            .map(FormationRecord::id),
        Some(corps_id)
    );
    let detach = game
        .preview_handoff(actor, &[divisions[0]], HandoffAction::Independent)
        .unwrap();
    assert_eq!(detach.waiting, None);
    assert!(matches!(
        game.apply_country_command(actor, &detach.command())
            .unwrap(),
        CommandResult::Handoff(HandoffResult::Completed(_))
    ));
    assert!(
        game.oob()
            .effective_parent(divisions[0], game.clock().elapsed())
            .is_none()
    );
    assert_eq!(game.combat(engagement), before.combat(engagement));
    assert!(game.units().eq(before.units()));
    assert!(game.orders().eq(before.orders()));
    assert!(game.pending_handoffs().next().is_none());
    assert_eq!(game.engagement_for_unit(attacker), Some(engagement));
    assert_eq!(game.order(manual), Some(&original_order));
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn stale_join_cannot_supersede_a_newer_same_roster_march() {
    let mut game = workload::load();
    let side = FactionId::SideA;
    let actor = game.unique_country_for_faction(side).unwrap();
    let division = FormationId::new(110);
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = game
        .apply_country_command(
            actor,
            &GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("Corps creation")
    };
    let edges = (-6..=1)
        .flat_map(|r| {
            let own = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(own, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(own, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = game
        .apply_country_command(
            actor,
            &GameCommand::CreateFrontLineOrder {
                issuing_faction: side,
                commanding_formation: corps_id,
                edges,
            },
        )
        .unwrap()
    else {
        panic!("Corps line")
    };
    let request = |state: &GameState, anchor| RelocationRequest {
        issuing_faction: side,
        formation: division,
        hq_destination: anchor,
        facing: state
            .automatic_march_facing(division, side, anchor, false)
            .unwrap(),
    };
    let first = game
        .preview_player_march(request(&game, MicroHexCoord::new(-5, 1)), false)
        .unwrap();
    let result = game.apply_country_command(actor, &first.command()).unwrap();
    assert!(
        matches!(
            result,
            CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
        ),
        "{result:?}"
    );
    let reporting = game
        .preview_handoff(actor, &[division], HandoffAction::ReportTo(corps_id))
        .unwrap();
    let result = game
        .apply_country_command(actor, &reporting.command())
        .unwrap();
    assert!(
        matches!(result, CommandResult::Handoff(HandoffResult::Completed(_))),
        "{result:?}"
    );
    let old = game
        .preview_handoff(actor, &[division], HandoffAction::Join(source))
        .unwrap();
    assert!(old.waiting.is_none());
    let second = game
        .preview_player_march(request(&game, MicroHexCoord::new(-6, 1)), false)
        .unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id: new_id }) =
        game.apply_country_command(actor, &second.command())
            .unwrap()
    else {
        panic!("newer march")
    };
    let newer = game
        .preview_handoff(actor, &[division], HandoffAction::Join(source))
        .unwrap();
    assert_eq!(old.duties.relocation, newer.duties.relocation);
    let before = game.clone();
    assert_eq!(
        game.apply_country_command(actor, &old.command()).unwrap(),
        CommandResult::Handoff(HandoffResult::Rejected(HandoffRejection::Stale))
    );
    assert_eq!(game, before);
    assert!(
        second
            .march
            .preview
            .participants
            .iter()
            .all(|p| game.relocation_owner(p.unit_id) == Some(new_id))
    );
}
