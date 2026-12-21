//! Ordinary Free Play commands through the persisted country actor boundary.
use std::path::PathBuf;

use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;

fn free_play() -> GameState {
    let assets = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let imported = ImportedMap::load(&assets).unwrap();
    let rivers =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    build_northern_italy_free_play(imported.map, rivers).unwrap()
}

fn issue(game: &mut GameState, actor: CountryId, command: &GameCommand) -> CommandResult {
    // Use the exact serialized command boundary, including its review.
    let wire = bincode::serialize(command).unwrap();
    game.apply_country_command(actor, &bincode::deserialize(&wire).unwrap())
        .unwrap()
}

fn march(
    game: &GameState,
    faction: FactionId,
    formation: FormationId,
    target: MicroHexCoord,
) -> Result<PlayerMarchReview, RelocationRejection> {
    game.preview_player_march(
        RelocationRequest {
            issuing_faction: faction,
            formation,
            hq_destination: target,
            facing: game.automatic_march_facing(formation, faction, target, false)?,
        },
        false,
    )
}

fn accepted(
    game: &mut GameState,
    actor: CountryId,
    review: &PlayerMarchReview,
) -> RelocationPlanId {
    let receipt = issue(game, actor, &review.command());
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = receipt
    else {
        panic!("March admission failed: {receipt:?}");
    };
    plan_id
}

fn army(
    game: &mut GameState,
    actor: CountryId,
    faction: FactionId,
    sources: Vec<FormationId>,
) -> (FormationId, Vec<FormationId>) {
    let result = issue(
        game,
        actor,
        &GameCommand::FormArmy {
            issuing_faction: faction,
            subordinate_formations: sources,
        },
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = result
    else {
        panic!("Form Army failed: {result:?}");
    };
    (army, corps)
}

fn restore(game: &GameState, faction: FactionId) -> GameState {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "V1.1 command UX movement".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(faction),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    let (_, decoded) = decode_save(&bytes).unwrap();
    decoded
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap()
}

fn assert_arrival(game: &GameState, plan_id: RelocationPlanId) {
    let plan = game.relocation_plan(plan_id).unwrap();
    assert_eq!(plan.status, RelocationStatus::Completed);
    for member in &plan.preview.participants {
        assert_eq!(game.relocation_owner(member.unit_id), Some(plan_id));
        assert_eq!(
            game.unit(member.unit_id).unwrap().position(),
            member.destination
        );
    }
    game.validate_movement_order_index().unwrap();
    game.validate_combat_indexes().unwrap();
}

fn sides() -> [(FactionId, [FormationId; 3], MicroHexCoord, MicroHexCoord); 2] {
    [
        (
            FactionId::SideA,
            [110, 130, 112].map(FormationId::new),
            MicroHexCoord::new(-7, 6),
            MicroHexCoord::new(-5, 1),
        ),
        (
            FactionId::SideB,
            [210, 230, 212].map(FormationId::new),
            MicroHexCoord::new(7, -6),
            MicroHexCoord::new(9, -3),
        ),
    ]
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn transfer_review_keeps_the_original_march_through_physical_arrival() {
    let mut game = free_play();
    let first = game.prepare_march_review(MarchReview::V12Transfer).unwrap();
    let actor = game.unique_country_for_faction(FactionId::SideA).unwrap();
    let destination = game
        .oob()
        .effective_parent(FormationId::new(130), game.clock().elapsed())
        .unwrap()
        .id();
    let march = game.formation_relocation(first).unwrap().clone();
    let roster = game.effective_operational_manoeuvre_battalion_ids(first);
    assert_eq!(roster.len(), 9);
    let review = game
        .preview_rapid_assignment(actor, &[first], Some(destination))
        .unwrap();
    let receipt = issue(&mut game, actor, &review.command);
    assert_eq!(
        game.oob()
            .effective_parent(first, game.clock().elapsed())
            .unwrap()
            .id(),
        destination,
        "{receipt:?}"
    );
    assert_eq!(game.formation_relocation(first), Some(&march));
    let headquarters = game
        .oob()
        .formation(destination)
        .unwrap()
        .hq_unit()
        .unwrap();
    println!(
        "Receiving Corps {destination} HQ {headquarters} at {:?}, {receipt:?}",
        game.unit(headquarters).unwrap().position()
    );
    for _ in 0..600 {
        if game.relocation_plan(march.id).unwrap().status == RelocationStatus::Completed {
            break;
        }
        game.advance_one_tick();
    }
    assert_arrival(&game, march.id);
    assert_eq!(
        game.effective_operational_manoeuvre_battalion_ids(first),
        roster
    );
    println!(
        "All {} physical participants arrived by tick {}",
        march.preview.participants.len(),
        game.clock().elapsed().value()
    );
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn ordinary_idle_army_and_corps_march_at_fixed_friendly_anchors() {
    let original = free_play();
    for (faction, [first, second, _], target, _) in sides() {
        let mut base = original.clone();
        let actor = base.unique_country_for_faction(faction).unwrap();
        let (owner, corps) = army(&mut base, actor, faction, vec![first, second]);
        for formation in [owner, corps[0]] {
            let mut game = base.clone();
            assert_eq!(game.front_line_orders().len(), 0);
            let before = game.clone();
            let review = march(&game, faction, formation, target).unwrap_or_else(|reason| {
                panic!("Idle command {formation} could not march to {target:?}: {reason:?}")
            });
            println!(
                "{faction:?} idle {formation}: {} participants, {} excluded",
                review.march.preview.participants.len(),
                review.march.excluded.len()
            );
            assert!(game == before);
            assert!(review.march.excluded.is_empty());
            let plan = accepted(&mut game, actor, &review);
            game.advance_ticks(440);
            assert_arrival(&game, plan);
        }
    }
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn higher_command_can_review_and_replace_descendant_marches() {
    let original = free_play();
    for (faction, [first, second, _], anchor, target) in sides() {
        let mut game = original.clone();
        let actor = game.unique_country_for_faction(faction).unwrap();
        let (owner, corps) = army(&mut game, actor, faction, vec![first, second]);
        let child = march(&game, faction, corps[0], anchor).unwrap();
        let child_plan = accepted(&mut game, actor, &child);
        game.advance_ticks(12);
        let active = game.clone();
        assert_eq!(
            active.relocation_plan(child_plan).unwrap().status,
            RelocationStatus::Moving
        );
        game.advance_ticks(428);
        assert_arrival(&game, child_plan);
        let held = game;
        for mut candidate in [active, held] {
            let before = candidate.clone();
            let review = march(&candidate, faction, owner, target).unwrap_or_else(|reason| {
                panic!("Parent command could not review descendant relocation: {reason:?}")
            });
            assert!(review.requires_review());
            assert!(review.march.excluded.is_empty());
            assert_eq!(
                review.released_duties.len(),
                child.march.preview.participants.len()
            );
            assert!(
                review
                    .released_duties
                    .iter()
                    .all(|d| d.reason == RelocationExclusionReason::ExistingRelocation)
            );
            assert!(candidate == before);

            let mut forged = review.clone();
            forged.released_duties.clear();
            assert!(matches!(
                issue(&mut candidate, actor, &forged.command()),
                CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
                    RelocationRejection::PreviewChanged
                ))
            ));
            assert!(candidate == before);

            let append = candidate.preview_player_march(review.march.preview.request, true);
            assert_eq!(append.unwrap_err(), RelocationRejection::UnsafeAppend);
            assert!(candidate == before);
            let new_plan = accepted(&mut candidate, actor, &review);
            assert!(matches!(
                march(&candidate, faction, corps[0], anchor),
                Err(RelocationRejection::ProtectedHeadquarters {
                    reason: RelocationExclusionReason::ExistingRelocation,
                    ..
                })
            ));
            assert!(
                child
                    .march
                    .preview
                    .participants
                    .iter()
                    .all(|p| candidate.relocation_owner(p.unit_id) == Some(new_plan))
            );
            let mut replay = restore(&candidate, faction);
            assert!(candidate == replay);
            candidate.advance_ticks(440);
            replay.advance_ticks(440);
            assert!(candidate == replay);
            assert_arrival(&candidate, new_plan);
        }
    }
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn multi_root_march_canonicalises_overlap_and_keeps_separate_areas() {
    let original = free_play();
    for (faction, [child, independent, regiment], target, _) in sides() {
        let mut game = original.clone();
        let actor = game.unique_country_for_faction(faction).unwrap();
        let result = issue(
            &mut game,
            actor,
            &GameCommand::CreateCorps {
                issuing_faction: faction,
                subordinate_formations: vec![child, regiment],
            },
        );
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("Create Corps failed: {result:?}");
        };
        let clean = game
            .preview_player_marches(&[corps_id, independent], faction, target, false, None)
            .unwrap();
        let before = game.clone();
        for invalid in [
            FormationId::new(u32::MAX),
            FormationId::new(if faction == FactionId::SideA {
                210
            } else {
                110
            }),
        ] {
            assert!(
                game.preview_player_marches(
                    &[corps_id, independent, invalid],
                    faction,
                    target,
                    false,
                    None
                )
                .is_err()
            );
            assert!(game == before);
        }
        let overlap = game
            .preview_player_marches(
                &[child, independent, corps_id, independent],
                faction,
                target,
                false,
                None,
            )
            .unwrap();
        assert_eq!(clean, overlap);
        let participants: std::collections::BTreeSet<_> = overlap
            .reviews
            .iter()
            .flat_map(|r| r.march.preview.participants.iter().map(|p| p.unit_id))
            .collect();
        assert_eq!(
            participants.len(),
            overlap
                .reviews
                .iter()
                .map(|r| r.march.preview.participants.len())
                .sum::<usize>()
        );
        assert_ne!(
            overlap.reviews[0].march.preview.request.hq_destination,
            overlap.reviews[1].march.preview.request.hq_destination
        );
        assert!(matches!(
            issue(&mut game, actor, &overlap.command()),
            CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
        ));
        let ids = [corps_id, independent].map(|id| game.formation_relocation(id).unwrap().id);
        game.advance_ticks(440);
        for id in ids {
            assert_arrival(&game, id);
        }
    }
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn higher_command_replacement_keeps_individual_orders_and_other_independent_marches() {
    let mut game = free_play();
    let faction = FactionId::SideA;
    let actor = game.unique_country_for_faction(faction).unwrap();
    let (owner, corps) = army(
        &mut game,
        actor,
        faction,
        [110, 130].map(FormationId::new).to_vec(),
    );
    let independent = FormationId::new(112);
    let anchor = MicroHexCoord::new(-7, 6);
    let child = march(&game, faction, corps[0], anchor).unwrap();
    let child_plan = accepted(&mut game, actor, &child);
    let independent_march = march(&game, faction, independent, MicroHexCoord::new(-7, 0)).unwrap();
    let independent_plan = accepted(&mut game, actor, &independent_march);
    game.advance_ticks(12);
    let protected = UnitId::new(1001);
    assert_eq!(game.relocation_owner(protected), Some(child_plan));
    let direct = issue(
        &mut game,
        actor,
        &GameCommand::ReplaceMovementPlan {
            unit_id: protected,
            destination: MicroHexCoord::new(-2, 4),
        },
    );
    assert!(matches!(direct, CommandResult::MovementPlanReplaced { .. }));
    let manual_order = game.order(protected).unwrap().clone();
    assert_eq!(game.relocation_owner(protected), None);
    let review = march(&game, faction, owner, MicroHexCoord::new(-5, 1)).unwrap();
    assert!(review.requires_review());
    assert!(
        review
            .march
            .excluded
            .iter()
            .any(|p| p.unit_id == protected && p.reason == RelocationExclusionReason::ManualOrder)
    );
    let plan = accepted(&mut game, actor, &review);
    assert_eq!(game.order(protected), Some(&manual_order));
    assert_eq!(game.relocation_owner(protected), None);
    assert!(
        independent_march
            .march
            .preview
            .participants
            .iter()
            .all(|p| game.relocation_owner(p.unit_id) == Some(independent_plan))
    );
    assert!(
        review
            .march
            .preview
            .participants
            .iter()
            .all(|p| game.relocation_owner(p.unit_id) == Some(plan))
    );
    game.validate_movement_order_index().unwrap();
    game.validate_combat_indexes().unwrap();
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn legacy_march_keeps_subordinate_leases_and_reviewed_replacement_discards_only_their_queue() {
    let mut game = free_play();
    let faction = FactionId::SideA;
    let actor = game.unique_country_for_faction(faction).unwrap();
    let division = FormationId::new(110);
    let regiment = FormationId::new(111);
    let anchor = MicroHexCoord::new(-7, 6);
    let initial = march(&game, faction, regiment, anchor).unwrap();
    accepted(&mut game, actor, &initial);
    let next = MicroHexCoord::new(-7, -3);
    let request = RelocationRequest {
        issuing_faction: faction,
        formation: regiment,
        hq_destination: next,
        facing: game
            .automatic_march_facing(regiment, faction, next, true)
            .unwrap(),
    };
    let queued = game.preview_player_march(request, true).unwrap();
    let child_plan = accepted(&mut game, actor, &queued);
    assert!(
        queued.march.preview.participants.iter().any(|p| game
            .order(p.unit_id)
            .unwrap()
            .waypoint_count()
            > 1)
    );
    let target = MicroHexCoord::new(-5, 1);
    let request = RelocationRequest {
        issuing_faction: faction,
        formation: division,
        hq_destination: target,
        facing: game
            .automatic_march_facing(division, faction, target, false)
            .unwrap(),
    };
    let before = game.clone();
    let legacy = game.preview_formation_march(request).unwrap();
    for child in &queued.march.preview.participants {
        assert!(legacy.excluded.iter().any(|p| p.unit_id == child.unit_id
            && p.reason == RelocationExclusionReason::ExistingRelocation));
    }
    assert!(game == before);
    let reviewed = game.preview_player_march(request, false).unwrap();
    assert!(reviewed.requires_review());
    assert_eq!(
        reviewed.released_duties.len(),
        queued.march.preview.participants.len()
    );
    let replacement = accepted(&mut game, actor, &reviewed);
    for child in &queued.march.preview.participants {
        assert_eq!(game.relocation_owner(child.unit_id), Some(replacement));
        assert_ne!(game.relocation_owner(child.unit_id), Some(child_plan));
        assert!(game.order(child.unit_id).unwrap().waypoint_count() <= 1);
    }
    game.advance_ticks(440);
    assert_arrival(&game, replacement);
}

#[test]
#[ignore = "installed Northern Italy V3"]
fn pending_mixed_handoff_protects_parent_and_subordinate_leases() {
    let mut game = free_play();
    let faction = FactionId::SideA;
    let actor = game.unique_country_for_faction(faction).unwrap();
    let first = FormationId::new(110);
    let regiment = FormationId::new(112);
    let (owner, corps) = army(
        &mut game,
        actor,
        faction,
        vec![first, FormationId::new(130)],
    );
    let CommandResult::CorpsCreation(CorpsCreationResult::Created {
        corps_id: target_corps,
        ..
    }) = issue(
        &mut game,
        actor,
        &GameCommand::CreateCorps {
            issuing_faction: faction,
            subordinate_formations: [115, 140].map(FormationId::new).to_vec(),
        },
    )
    else {
        panic!("Destination Corps creation failed");
    };
    let child = march(&game, faction, corps[0], MicroHexCoord::new(-7, 6)).unwrap();
    let child_plan = accepted(&mut game, actor, &child);
    let battalion = UnitId::new(1001);
    let enemy = game.unit(UnitId::new(2004)).unwrap().position();
    let approach = MicroHexCoord::new(0, 2);
    assert_eq!(approach.distance_to(enemy), 1);
    assert!(matches!(
        issue(
            &mut game,
            actor,
            &GameCommand::ReplaceMovementPlan {
                unit_id: battalion,
                destination: approach,
            }
        ),
        CommandResult::MovementPlanReplaced { .. }
    ));
    game.advance_ticks(160);
    assert_eq!(game.unit(battalion).unwrap().position(), approach);
    issue(
        &mut game,
        actor,
        &GameCommand::IssueAttackOrder {
            attacker_ids: vec![battalion],
            target: enemy,
        },
    );
    let combat = game.engagement_for_unit(battalion).expect("active combat");
    let original_combat = game.combat(combat).unwrap().clone();
    let handoff = game
        .preview_handoff(
            actor,
            &[first, regiment],
            HandoffAction::ReportTo(target_corps),
        )
        .unwrap();
    assert_eq!(handoff.waiting, Some(HandoffWait::Combat));
    let CommandResult::Handoff(HandoffResult::Pending(ticket, HandoffWait::Combat)) =
        issue(&mut game, actor, &handoff.command())
    else {
        panic!("Combat-blocked mixed handoff should wait");
    };
    let prior = game.clone();
    for formation in [owner, corps[0], first, regiment] {
        assert!(matches!(
            march(&game, faction, formation, MicroHexCoord::new(-5, 1)),
            Err(RelocationRejection::ProtectedHeadquarters {
                reason: RelocationExclusionReason::CommandHandoff,
                ..
            })
        ));
    }
    assert!(game == prior);
    assert_eq!(
        game.handoff(ticket).unwrap().status,
        HandoffStatus::Waiting(HandoffWait::Combat)
    );
    assert!(
        child
            .march
            .preview
            .participants
            .iter()
            .filter(|p| p.unit_id != battalion)
            .all(|p| game.relocation_owner(p.unit_id) == Some(child_plan))
    );
    assert_eq!(game.combat(combat), Some(&original_combat));
    game.validate_combat_indexes().unwrap();
    // Once combat clears, the reviewed parent change runs on its next
    // scheduled tick and releases precisely the departing shared leases.
    issue(
        &mut game,
        actor,
        &GameCommand::CancelCombat { combat_id: combat },
    );
    game.advance_ticks(4);
    assert_eq!(
        game.handoff(ticket).unwrap().status,
        HandoffStatus::Completed
    );
    for formation in [first, regiment] {
        assert_eq!(
            game.oob()
                .effective_parent(formation, game.clock().elapsed())
                .unwrap()
                .id(),
            target_corps
        );
    }
    for participant in &child.march.preview.participants {
        if participant.unit_id == battalion {
            continue;
        }
        let record = game
            .oob()
            .battalion_formation_for_unit(participant.unit_id)
            .or_else(|| game.oob().hq_formation_for_unit(participant.unit_id))
            .unwrap();
        let departed = record.id() == first
            || game
                .oob()
                .is_effective_ancestor_of(first, record.id(), game.clock().elapsed());
        assert_eq!(
            game.relocation_owner(participant.unit_id),
            (!departed).then_some(child_plan),
            "shared march membership for {:?}",
            participant.unit_id
        );
    }
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
}

/// A full opening roster reports through two existing Corps. Only explicit
/// Army orders may supersede their independent movement and routine defence.
#[test]
#[ignore = "installed Northern Italy V3"]
fn full_army_march_arrives_with_existing_corps_defence_and_holds() {
    let original = free_play();
    for (faction, _, anchor, target) in sides() {
        let mut base = original.clone();
        let actor = base.unique_country_for_faction(faction).unwrap();
        let offset: u32 = if faction == FactionId::SideA { 0 } else { 100 };
        let mut corps = Vec::new();
        for group in [vec![110, 130], vec![112, 115, 140]] {
            let receipt = issue(
                &mut base,
                actor,
                &GameCommand::CreateCorps {
                    issuing_faction: faction,
                    subordinate_formations: group
                        .into_iter()
                        .map(|id| FormationId::new(id + offset))
                        .collect(),
                },
            );
            let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) =
                receipt
            else {
                panic!("Create Corps failed: {receipt:?}");
            };
            corps.push(corps_id);
        }

        for active_duties in [false, true] {
            let mut game = base.clone();
            let mut source = None;
            let mut held = None;
            if active_duties {
                let edges = (-4..=3)
                    .flat_map(|r| {
                        let west = MicroHexCoord::new(0, r);
                        [
                            (
                                west,
                                MicroHexCoord::new(1, r - 1),
                                HexDirection::NorthEast,
                                HexDirection::SouthWest,
                            ),
                            (
                                west,
                                MicroHexCoord::new(1, r),
                                HexDirection::East,
                                HexDirection::West,
                            ),
                        ]
                    })
                    .map(|(west, east, eastward, westward)| {
                        if faction == FactionId::SideA {
                            FrontLineEdge::new(west, east, eastward)
                        } else {
                            FrontLineEdge::new(east, west, westward)
                        }
                    })
                    .collect();
                let result = issue(
                    &mut game,
                    actor,
                    &GameCommand::CreateDefensiveFrontLineOrder {
                        issuing_faction: faction,
                        commanding_formation: corps[0],
                        edges,
                    },
                );
                let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
                    order_id, ..
                }) = result
                else {
                    panic!("Defensive Corps line was rejected: {result:?}");
                };
                source = Some(order_id);
                let review = march(&game, faction, corps[1], anchor).unwrap();
                let plan = accepted(&mut game, actor, &review);
                game.advance_ticks(600);
                assert_arrival(&game, plan);
                assert!(
                    game.physical_frontage_observation(order_id)
                        .unwrap()
                        .occupied()
                        > 0
                );
                held = Some(plan);
            }

            let before_form = game.clone();
            let (owner, retained_corps) = army(&mut game, actor, faction, corps.clone());
            assert_eq!(retained_corps, corps);
            assert_eq!(
                game.effective_operational_manoeuvre_battalion_ids(owner)
                    .len(),
                34
            );
            for old_unit in before_form.units() {
                let id = old_unit.id();
                assert_eq!(game.unit(id).unwrap().position(), old_unit.position());
                assert_eq!(game.order(id), before_form.order(id));
                assert_eq!(game.relocation_owner(id), before_form.relocation_owner(id));
            }

            let before = game.clone();
            let review = march(&game, faction, owner, target).unwrap_or_else(|reason| {
                panic!("{faction:?} full Army active_duties={active_duties}: {reason:?}")
            });
            assert!(game == before);
            assert_eq!(
                review
                    .march
                    .preview
                    .participants
                    .iter()
                    .filter(|p| p.role == UnitRole::Battalion)
                    .count(),
                34,
                "{faction:?} active duties {active_duties}: {:?}",
                review.march.excluded
            );
            assert_eq!(
                review
                    .march
                    .preview
                    .participants
                    .iter()
                    .filter(|p| p.role == UnitRole::Headquarters)
                    .count(),
                8,
            );
            assert!(review.march.excluded.is_empty());
            if let Some(prior) = held {
                assert!(review.requires_review());
                assert!(
                    review
                        .released_duties
                        .iter()
                        .any(|d| d.reason == RelocationExclusionReason::FrontlineDuty
                            || d.reason == RelocationExclusionReason::DefensiveDuty)
                );
                for participant in &game.relocation_plan(prior).unwrap().preview.participants {
                    assert!(
                        review
                            .released_duties
                            .iter()
                            .any(|d| d.unit_id == participant.unit_id
                                && d.reason == RelocationExclusionReason::ExistingRelocation)
                    );
                }
                let mut stale = review.clone();
                stale.released_duties.clear();
                assert!(matches!(
                    issue(&mut game, actor, &stale.command()),
                    CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
                        RelocationRejection::PreviewChanged
                    ))
                ));
                assert!(game == before);
            }
            let plan = accepted(&mut game, actor, &review);
            game.advance_ticks(750);
            assert_arrival(&game, plan);
            if let Some(line) = source {
                assert_eq!(
                    game.front_line_order(line).unwrap().commanding_formation(),
                    corps[0]
                );
            }
            println!(
                "{faction:?} full Army active_duties={active_duties}: {} physical arrivals",
                review.march.preview.participants.len()
            );
        }
    }
}
