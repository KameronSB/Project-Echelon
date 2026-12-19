//! Independent public-command acceptance on the installed, unchanged V3 sandbox.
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

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn assembled_division_can_reach_real_contact_from_its_retained_hold() {
    let mut game = free_play();
    let faction = FactionId::SideA;
    let actor = game.unique_country_for_faction(faction).unwrap();
    let formation = FormationId::new(130);
    let anchor = MicroHexCoord::new(-5, 1);
    let target = MicroHexCoord::new(1, 2);
    let march = game
        .preview_player_march(
            RelocationRequest {
                formation,
                issuing_faction: faction,
                hq_destination: anchor,
                facing: game
                    .automatic_march_facing(formation, faction, anchor, false)
                    .unwrap(),
            },
            false,
        )
        .unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        game.apply_country_command(actor, &march.command()).unwrap()
    else {
        panic!("assembly failed")
    };
    game.advance_ticks(155);
    assert!(
        march
            .march
            .preview
            .participants
            .iter()
            .all(|p| game.relocation_owner(p.unit_id) == Some(plan_id)
                && game.unit(p.unit_id).unwrap().position() == p.destination)
    );
    let held = game.clone();
    let advance = game
        .preview_formation_advance(formation, faction, target, false)
        .unwrap();
    assert!(advance.requires_review());
    assert!(game == held);
    let CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
        source, ..
    }) = game
        .apply_country_command(actor, &advance.command())
        .unwrap()
    else {
        panic!("advance failed")
    };
    assert_eq!(
        game.relocation_plan(plan_id).unwrap().status,
        RelocationStatus::Cancelled
    );
    let mut restored = restore(&game, faction);
    let mut contact = false;
    for _ in 0..600 {
        game.advance_one_tick();
        restored.advance_one_tick();
        assert!(game == restored);
        contact |= game.combats().len() > 0;
        game.validate_movement_order_index().unwrap();
        game.validate_combat_indexes().unwrap();
    }
    assert!(contact);
    assert_eq!(
        game.objective_for_source(source).unwrap().status,
        FrontLineObjectiveStatus::Secured
    );
    assert_eq!(
        game.control_at(target),
        Some(TerritorialControl::Controlled(faction))
    );
}

fn draw_line(
    game: &mut GameState,
    faction: FactionId,
    formation: FormationId,
    actor: CountryId,
) -> FrontLineOrderId {
    let rows = if faction == FactionId::SideA {
        11..=14
    } else {
        -14..=-11
    };
    let edges = rows
        .flat_map(|r| {
            if faction == FactionId::SideA {
                let own = MicroHexCoord::new(0, r);
                [
                    FrontLineEdge::new(own, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                    FrontLineEdge::new(own, MicroHexCoord::new(1, r), HexDirection::East),
                ]
            } else {
                let own = MicroHexCoord::new(1, r);
                [
                    FrontLineEdge::new(own, MicroHexCoord::new(0, r), HexDirection::West),
                    FrontLineEdge::new(own, MicroHexCoord::new(0, r + 1), HexDirection::SouthWest),
                ]
            }
        })
        .collect();
    let result = game
        .apply_country_command(
            actor,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: faction,
                commanding_formation: formation,
                edges,
            },
        )
        .unwrap();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("Could not author ordinary Free Play frontline: {result:?}");
    };
    order_id
}

fn player_request(
    game: &GameState,
    faction: FactionId,
    formation: FormationId,
    destination: MicroHexCoord,
) -> RelocationRequest {
    let facing = game
        .automatic_march_facing(formation, faction, destination, false)
        .unwrap();
    RelocationRequest {
        issuing_faction: faction,
        formation,
        hq_destination: destination,
        facing,
    }
}

fn accepted(
    game: &mut GameState,
    actor: CountryId,
    review: &PlayerMarchReview,
) -> RelocationPlanId {
    // External command round trip. Admission still repeats the reviewed planning.
    let bytes = bincode::serialize(&review.command()).unwrap();
    let command: GameCommand = bincode::deserialize(&bytes).unwrap();
    let result = game.apply_country_command(actor, &command).unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = result
    else {
        panic!("Player march was not admitted: {result:?}");
    };
    plan_id
}

fn rejects_wrong_country_and_faction_only(
    game: &GameState,
    faction: FactionId,
    command: &GameCommand,
) {
    let foreign = game.unique_country_for_faction(faction.opposite()).unwrap();
    let mut denied = game.clone();
    assert!(denied.apply_country_command(foreign, command).is_err());
    assert!(denied.apply_faction_command(faction, command).is_err());
    assert!(denied == *game, "Authority denial changed state");
}

fn restore(game: &GameState, faction: FactionId) -> GameState {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "V1.2 Free Play movement acceptance".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(faction),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    let (_, decoded) = decode_save(&bytes).unwrap();
    let replay = decoded
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert_eq!(replay, *game);
    replay
}

#[test]
#[ignore = "Northern Italy V3"]
fn authored_front_player_march_releases_routine_duties_and_replays_for_both_factions() {
    let base = free_play();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let mut game = base.clone();
        let division = FormationId::new(if faction == FactionId::SideA {
            110
        } else {
            210
        });
        let actor = game.unique_country_for_faction(faction).unwrap();
        let hq = game.oob().formation(division).unwrap().hq_unit().unwrap();
        let rear = game.unit(hq).unwrap().position();
        let administration = game.oob().definition().formations.clone();
        let source = draw_line(&mut game, faction, division, actor);
        game.advance_ticks(48);
        let request = player_request(&game, faction, division, rear);
        match game.preview_formation_march(request) {
            Ok(legacy) => {
                println!(
                    "{faction:?} V1.1 protected {} members",
                    legacy.excluded.len()
                );
                assert!(!legacy.excluded.is_empty());
            }
            Err(reason) => println!("{faction:?} V1.1 blocked player movement: {reason}"),
        }
        let before = game.clone();
        let review = game.preview_player_march(request, false).unwrap();
        assert!(game == before, "Preview changed authority");
        assert!(review.requires_review());
        assert!(!review.released_duties.is_empty());
        assert_eq!(review.march.preview.participants.len(), 10, "{review:?}");
        assert!(review.march.excluded.is_empty());
        assert!(
            game.preview_player_march(
                RelocationRequest {
                    hq_destination: MicroHexCoord::new(i32::MIN, 0),
                    ..request
                },
                false
            )
            .is_err()
        );
        assert!(game == before);
        rejects_wrong_country_and_faction_only(&game, faction, &review.command());
        let mut forged = review.clone();
        forged.released_duties.clear();
        assert!(matches!(
            game.apply_country_command(actor, &forged.command())
                .unwrap(),
            CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
                RelocationRejection::PreviewChanged
            ))
        ));
        assert!(game == before, "Forged release changed state");
        let moving = review
            .march
            .preview
            .participants
            .iter()
            .find(|member| {
                member.origin != member.destination && member.role == UnitRole::Battalion
            })
            .unwrap();
        let mut stale = game.clone();
        assert!(matches!(
            stale
                .apply_country_command(
                    actor,
                    &GameCommand::ReplaceMovementPlan {
                        unit_id: moving.unit_id,
                        destination: moving.destination
                    }
                )
                .unwrap(),
            CommandResult::MovementPlanReplaced { .. }
        ));
        let post_manual = stale.clone();
        assert!(matches!(
            stale
                .apply_country_command(actor, &review.command())
                .unwrap(),
            CommandResult::FormationRelocation(RelocationCommandResult::Rejected(_))
        ));
        assert!(
            stale == post_manual,
            "Stale march changed later manual work"
        );
        let plan = accepted(&mut game, actor, &review);
        assert_eq!(game.oob().definition().formations, administration);
        assert!(game.front_line_order(source).is_some());
        for participant in &review.march.preview.participants {
            assert_eq!(game.relocation_owner(participant.unit_id), Some(plan));
            assert_eq!(
                game.unit(participant.unit_id).unwrap().position(),
                participant.origin
            );
        }
        game.advance_ticks(12);
        let mut replay = restore(&game, faction);
        for _ in 0..600 {
            let previous = review
                .march
                .preview
                .participants
                .iter()
                .map(|participant| {
                    (
                        participant.unit_id,
                        game.unit(participant.unit_id).unwrap().position(),
                    )
                })
                .collect::<Vec<_>>();
            game.advance_one_tick();
            replay.advance_one_tick();
            assert!(game == replay);
            for (id, origin) in previous {
                let position = game.unit(id).unwrap().position();
                assert!(origin.distance_to(position) <= 1);
                assert_eq!(
                    game.control_at(position),
                    Some(TerritorialControl::Controlled(faction))
                );
                assert!(game.stack_load(position).value() <= game.stack_capacity(position).value());
                assert_eq!(game.relocation_owner(id), Some(plan));
            }
            if game.relocation_plan(plan).unwrap().status == RelocationStatus::Completed {
                break;
            }
        }
        assert_eq!(
            game.relocation_plan(plan).unwrap().status,
            RelocationStatus::Completed
        );
        let arrived = review
            .march
            .preview
            .participants
            .iter()
            .map(|member| (member.unit_id, member.destination))
            .collect::<Vec<_>>();
        game.advance_ticks(32);
        for (id, destination) in arrived {
            assert_eq!(game.unit(id).unwrap().position(), destination);
            assert_eq!(game.relocation_owner(id), Some(plan));
        }
        let repeat = game
            .preview_player_march(player_request(&game, faction, division, rear), false)
            .unwrap();
        assert_eq!(repeat.march.preview.participants.len(), 10);
        assert!(
            !repeat.requires_review(),
            "Repeat after intact arrival needs no new release: {repeat:?}"
        );
        let next = accepted(&mut game, actor, &repeat);
        assert_ne!(next, plan);
        for member in &repeat.march.preview.participants {
            assert_eq!(game.relocation_owner(member.unit_id), Some(next));
        }
        assert_eq!(game.oob().definition().formations, administration);
        game.validate_movement_order_index().unwrap();
        game.validate_destination_intent_index().unwrap();
        game.validate_combat_indexes().unwrap();
        println!(
            "{faction:?} released {} routine duties and completed a 10-member march before repeat; authority digest {}",
            review.released_duties.len(),
            FrozenSimulation::capture(&game)
                .unwrap()
                .canonical_digest()
                .unwrap()
        );
    }
}

#[test]
#[ignore = "Northern Italy V3"]
fn hostile_formation_order_uses_bounded_objective_and_replays_through_contact() {
    // Select a real opposing Battalion near the original Free Play boundary.
    // Its actual imported-map position (which can differ from the nominal
    // template cell) is the objective. No unit or territory is reassigned.
    let original = free_play();
    let faction = FactionId::SideA;
    let division = FormationId::new(110);
    let actor = original.unique_country_for_faction(faction).unwrap();
    let target = original.unit(UnitId::new(2004)).unwrap().position();
    assert_eq!(
        original.control_at(target),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    assert!(!original.occupants_at(target).is_empty());
    let review = original
        .preview_formation_advance(division, faction, target, false)
        .unwrap();
    assert!(
        !review.requires_review(),
        "A fresh independent hostile objective should be direct"
    );
    rejects_wrong_country_and_faction_only(&original, faction, &review.command());
    let mut stale = original.clone();
    let rear = original.unit(UnitId::new(1090)).unwrap().position();
    assert!(matches!(
        stale
            .apply_country_command(
                actor,
                &GameCommand::ReplaceMovementPlan {
                    unit_id: UnitId::new(1001),
                    destination: rear
                }
            )
            .unwrap(),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let post_manual = stale.clone();
    assert_eq!(
        stale
            .apply_country_command(actor, &review.command())
            .unwrap(),
        CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Rejected(
            FrontLineObjectiveRejection::StalePreview
        ))
    );
    assert!(
        stale == post_manual,
        "Stale hostile objective changed later manual work"
    );
    let mut preview_ns = Vec::new();
    let mut admission_ns = Vec::new();
    let mut expected = None;
    let mut source = None;
    for _ in 0..3 {
        let started = std::time::Instant::now();
        let repeated = original
            .preview_formation_advance(division, faction, target, false)
            .unwrap();
        preview_ns.push(started.elapsed().as_nanos());
        assert_eq!(repeated, review);
        let bytes = bincode::serialize(&review.command()).unwrap();
        let command: GameCommand = bincode::deserialize(&bytes).unwrap();
        let mut game = original.clone();
        let started = std::time::Instant::now();
        let result = game.apply_country_command(actor, &command).unwrap();
        admission_ns.push(started.elapsed().as_nanos());
        let CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
            source: line,
            ..
        }) = result
        else {
            panic!("Hostile destination did not establish an existing point objective: {result:?}");
        };
        if let Some(expected) = &expected {
            assert!(game == *expected);
            assert_eq!(source, Some(line));
        }
        assert!(original.units().eq(game.units()));
        assert_eq!(game.control_at(target), original.control_at(target));
        assert_eq!(
            game.oob().definition().formations,
            original.oob().definition().formations
        );
        source = Some(line);
        expected = Some(game);
    }
    let mut game = expected.unwrap();
    let source = source.unwrap();
    let objective = game.objective_for_source(source).unwrap();
    assert_eq!(objective.owner, division);
    assert_eq!(objective.objective.target, target);
    assert_eq!(
        objective.objective.mode,
        FrontLineObjectiveMode::CaptureAndHold
    );
    assert!(!objective.participants.is_empty());
    let plan = objective.offensive_plan.unwrap();
    assert_eq!(
        game.offensive_plan(plan)
            .unwrap()
            .execution
            .exploitation_policy,
        OffensiveExploitationPolicy::Limited
    );
    let mut replay = restore(&game, faction);
    let mut saw_combat = false;
    let mut tick_ns = Vec::new();
    for step in 0..600 {
        let started = std::time::Instant::now();
        game.advance_one_tick();
        tick_ns.push(started.elapsed().as_nanos());
        replay.advance_one_tick();
        assert!(game == replay);
        let objective = game.objective_for_source(source).unwrap();
        assert_eq!(objective.objective.target, target);
        let contact_started = !saw_combat && game.combats().len() > 0;
        if step == 48 || contact_started {
            replay = restore(&game, faction);
        }
        saw_combat |= contact_started;
        game.validate_combat_indexes().unwrap();
        game.validate_movement_order_index().unwrap();
    }
    if !saw_combat {
        println!(
            "No combat: objective {:#?}",
            game.objective_for_source(source).unwrap()
        );
        if let Some(plan) = game.offensive_plan(plan) {
            println!(
                "Offensive plan phase {:?}, lifecycle {:?}, suspended {:?}",
                plan.execution.phase,
                plan.execution.reorganisation.lifecycle,
                plan.execution.suspended
            );
            for participant in &plan.execution.participants {
                println!(
                    "{:?} {:?} at {:?} source {:?} target {:?}",
                    participant.unit_id,
                    participant.status,
                    game.unit(participant.unit_id).map(Unit::position),
                    participant.source_anchor,
                    game.destination_intent(participant.unit_id)
                );
            }
        }
    }
    assert!(
        saw_combat,
        "An occupied hostile objective should pass through existing combat"
    );
    assert!(
        game.units()
            .any(|unit| original.unit(unit.id()).unwrap().position() != unit.position())
    );
    let summary = |mut times: Vec<u128>| {
        times.sort_unstable();
        [50, 95, 99, 100].map(|percent| times[(times.len() * percent).div_ceil(100) - 1])
    };
    println!(
        "Hostile Free Play objective at {target:?}: final {:?}, terrain control {:?}, authority digest {}, preview/admission/tick median-p95-p99-max ns {:?}/{:?}/{:?}",
        game.objective_for_source(source).unwrap().status,
        game.control_at(target),
        FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_digest()
            .unwrap(),
        summary(preview_ns),
        summary(admission_ns),
        summary(tick_ns)
    );
}
