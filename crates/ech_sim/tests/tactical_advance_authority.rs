//! Reviewed local attack admission in the normal Northern Italy sandbox.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

fn issue(game: &mut GameState, faction: FactionId, command: GameCommand) -> CommandResult {
    game.apply_country_command(game.unique_country_for_faction(faction).unwrap(), &command)
        .unwrap()
}

fn free_play() -> GameState {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let imported = ImportedMap::load(&directory).unwrap();
    let rivers =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    build_northern_italy_free_play(imported.map, rivers).unwrap()
}

fn create_corps(game: &mut GameState, faction: FactionId, members: &[u32]) -> FormationId {
    let result = issue(
        game,
        faction,
        GameCommand::CreateCorps {
            issuing_faction: faction,
            subordinate_formations: members.iter().copied().map(FormationId::new).collect(),
        },
    );
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result else {
        panic!("{result:?}")
    };
    corps_id
}

#[test]
#[ignore = "requires installed Northern Italy V3 terrain"]
fn piacenza_subordinate_review_preserves_parent_and_sibling_duties() {
    let base = free_play();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let mut game = base.clone();
        let offset = if faction == FactionId::SideA { 0 } else { 100 };
        let first = create_corps(&mut game, faction, &[110 + offset, 130 + offset]);
        let corps = create_corps(
            &mut game,
            faction,
            &[112 + offset, 115 + offset, 140 + offset],
        );
        let result = issue(
            &mut game,
            faction,
            GameCommand::FormArmy {
                issuing_faction: faction,
                subordinate_formations: vec![first, corps],
            },
        );
        let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result else {
            panic!("{result:?}")
        };
        let edges = (-6..=5)
            .flat_map(|r| {
                let west = MicroHexCoord::new(0, r);
                let northeast = MicroHexCoord::new(1, r - 1);
                let east = MicroHexCoord::new(1, r);
                if faction == FactionId::SideA {
                    [
                        FrontLineEdge::new(west, northeast, HexDirection::NorthEast),
                        FrontLineEdge::new(west, east, HexDirection::East),
                    ]
                } else {
                    [
                        FrontLineEdge::new(northeast, west, HexDirection::SouthWest),
                        FrontLineEdge::new(east, west, HexDirection::West),
                    ]
                }
            })
            .collect();
        let result = issue(
            &mut game,
            faction,
            GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: faction,
                commanding_formation: army,
                edges,
            },
        );
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
            order_id: source, ..
        }) = result
        else {
            panic!("{result:?}")
        };
        game.advance_ticks(600);
        let division = FormationId::new(140 + offset);
        let execution = game.front_line_order_for_formation(corps).unwrap().id();
        let roster = game
            .effective_operational_manoeuvre_battalion_ids(division)
            .into_iter()
            .collect::<BTreeSet<_>>();
        assert_eq!(roster.len(), 9);
        let target = if faction == FactionId::SideA {
            MicroHexCoord::new(1, 1)
        } else {
            MicroHexCoord::new(0, -6)
        };
        let other_target = if faction == FactionId::SideA {
            MicroHexCoord::new(1, -4)
        } else {
            MicroHexCoord::new(0, 4)
        };
        // Exercise the same entrenched Corps roster through both distinct inputs.
        // A direct order must not depend on the review or inherit its sector veto.
        direct_at_active_front(game.clone(), faction, division, target);
        let before = game.clone();
        assert_ne!(
            game.control_at(target),
            Some(TerritorialControl::Controlled(faction))
        );
        let refusal = game
            .preview_formation_advance(division, faction, other_target, false)
            .unwrap_err();
        assert!(refusal.contains("responsible command"), "{refusal}");
        assert_eq!(game, before);
        let review = game
            .preview_formation_advance(division, faction, target, false)
            .unwrap();
        assert!(review.requires_review());
        assert!(review.summary().contains("Approve via"));
        assert_eq!(game, before);
        let actor = game.unique_country_for_faction(faction).unwrap();
        // Authoring a new generation of the parent frontage invalidates the
        // original subordinate review even if its selected command is unchanged.
        let mut edited = game.clone();
        let reference = edited.front_line_order(source).unwrap().reference_edges();
        let shorter = reference[1..reference.len() - 1].to_vec();
        let changed = issue(
            &mut edited,
            faction,
            GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: faction,
                order_id: source,
                edges: shorter,
            },
        );
        assert!(
            matches!(
                changed,
                CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
            ),
            "{changed:?}"
        );
        let after_edit = edited.clone();
        assert_eq!(
            edited
                .apply_country_command(actor, &review.command())
                .unwrap(),
            CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Rejected(
                FrontLineObjectiveRejection::StalePreview
            ))
        );
        assert_eq!(edited, after_edit);
        // A changed manual order invalidates the exact reviewed roster and
        // must survive any fresh, admissible proposal for the other members.
        let mut protected = game.clone();
        let manual = *roster.last().unwrap();
        let origin = protected.unit(manual).unwrap().position();
        let manual_target = origin
            .checked_neighbours()
            .into_iter()
            .flatten()
            .find(|&cell| {
                protected
                    .map()
                    .get(cell)
                    .is_some_and(|tile| tile.is_traversable())
                    && protected.control_at(cell) == Some(TerritorialControl::Controlled(faction))
                    && protected.occupants_at(cell).len() < MAX_UNITS_PER_HEX
            })
            .unwrap();
        let result = issue(
            &mut protected,
            faction,
            GameCommand::IssueAdvanceTo {
                unit_id: manual,
                destination: manual_target,
                append: false,
            },
        );
        assert!(
            matches!(result, CommandResult::DestinationIntentSet { unit_id, .. } if unit_id == manual),
            "{result:?}"
        );
        let manual_state = protected.clone();
        let result = protected
            .apply_country_command(actor, &review.command())
            .unwrap();
        assert_eq!(
            result,
            CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Rejected(
                FrontLineObjectiveRejection::StalePreview
            ))
        );
        assert_eq!(protected, manual_state);
        let next = protected
            .preview_formation_advance(division, faction, target, false)
            .unwrap();
        assert!(matches!(
            protected
                .apply_country_command(actor, &next.command())
                .unwrap(),
            CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated { .. })
        ));
        assert!(
            !protected
                .objective_for_source(source)
                .unwrap()
                .participants
                .contains(&manual)
        );
        assert_eq!(
            protected.destination_intent(manual),
            manual_state.destination_intent(manual)
        );
        assert!(
            game.apply_country_command(
                game.unique_country_for_faction(faction.opposite()).unwrap(),
                &review.command()
            )
            .is_err()
        );
        let result = game
            .apply_country_command(actor, &review.command())
            .unwrap();
        assert!(
            matches!(result, CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated { source: id, .. }) if id == source),
            "{result:?}"
        );
        let objective = game.objective_for_source(source).unwrap();
        assert_eq!(objective.owner, army);
        assert_eq!(objective.execution_owner, corps);
        assert_eq!(objective.execution_source, execution);
        assert!(!objective.participants.is_empty() && objective.participants.is_subset(&roster));
        let plan = game
            .offensive_plan(objective.offensive_plan.unwrap())
            .unwrap();
        assert_eq!(plan.owner, corps);
        println!(
            "{faction:?} admission: {}; plan {}; participants {:?}",
            review.summary(),
            plan.id,
            objective.participants
        );
        assert!(
            plan.execution
                .participants
                .iter()
                .all(|p| roster.contains(&p.unit_id))
        );
        for id in before
            .front_line_order(execution)
            .unwrap()
            .deployment()
            .unit_ids()
        {
            if !roster.contains(id) {
                assert_eq!(
                    game.order(*id),
                    before.order(*id),
                    "Other branch order changed for {id}"
                );
            }
        }
        assert_eq!(
            game.oob()
                .effective_parent(division, game.clock().elapsed())
                .unwrap()
                .id(),
            corps
        );
        assert_eq!(
            game.oob()
                .effective_parent(corps, game.clock().elapsed())
                .unwrap()
                .id(),
            army
        );
        assert!(
            game.preview_formation_advance(division, faction, target, false)
                .is_err()
        );
        let frozen = FrozenSimulation::capture(&game).unwrap();
        let metadata = SaveMetadata {
            name: "Piacenza local review".into(),
            scenario: "free-play".into(),
            map_fingerprint: frozen.map_fingerprint().into(),
            content_fingerprint: "a".repeat(64),
            player_faction: Some(faction),
            objective_demo: None,
        };
        let bytes = encode_save(&metadata, &frozen).unwrap();
        assert_eq!(
            &bytes[8..12],
            &TACTICAL_ADVANCE_SAVE_FORMAT_VERSION.to_le_bytes()
        );
        let (metadata, snapshot) = decode_save(&bytes).unwrap();
        assert_eq!(encode_save(&metadata, &snapshot).unwrap(), bytes);
        let mut restored = snapshot
            .restore_with_supply_environment(
                game.map().clone(),
                game.river_crossings().clone(),
                free_play_supply_config(),
            )
            .unwrap();
        assert_eq!(game, restored);
        let mut capture_tick = None;
        for tick in 0..600 {
            game.advance_one_tick();
            restored.advance_one_tick();
            assert_eq!(game, restored);
            game.validate_combat_indexes().unwrap();
            let occupied = game.control_at(target) == Some(TerritorialControl::Controlled(faction))
                && game
                    .occupants_at(target)
                    .iter()
                    .any(|id| roster.contains(id));
            let newly_captured = occupied && capture_tick.is_none();
            if newly_captured {
                capture_tick = Some(tick);
            }
            if tick % 120 == 119 || newly_captured {
                let objective = game.objective_for_source(source).unwrap();
                let units = objective
                    .participants
                    .iter()
                    .map(|id| (*id, game.unit(*id).unwrap().position()))
                    .collect::<Vec<_>>();
                println!(
                    "{faction:?} tick {} status {:?}, control {:?}, occupants {:?}, units {units:?}",
                    game.clock().elapsed().value(),
                    objective.status,
                    game.control_at(target),
                    game.occupants_at(target)
                );
            }
            if capture_tick.is_some_and(|start| tick >= start + 120) {
                break;
            }
        }
        assert!(
            capture_tick.is_some(),
            "{faction:?} admitted but never physically occupied {target:?}"
        );
        let objective = game.objective_for_source(source).unwrap();
        assert_eq!(objective.status, FrontLineObjectiveStatus::Secured);
        println!(
            "{faction:?} retained outcome at tick {}: {:?}, holders {:?}, control {:?}",
            game.clock().elapsed().value(),
            objective.status,
            objective.holders,
            game.control_at(target)
        );
        assert_eq!(
            game.control_at(target),
            Some(TerritorialControl::Controlled(faction))
        );
        assert!(
            game.occupants_at(target)
                .iter()
                .any(|id| roster.contains(id))
        );
        replay_in_child(&game, &bytes, faction);
    }
}

fn direct_at_active_front(
    mut game: GameState,
    faction: FactionId,
    division: FormationId,
    target: MicroHexCoord,
) {
    let roster = game.player_order_units(division);
    let fronts = game
        .front_line_orders()
        .map(|line| line.id())
        .collect::<Vec<_>>();
    let manual = GameCommand::PlayerOrder {
        unit_ids: roster.clone(),
        target,
        append: false,
    };
    let before = game.clone();
    let CommandResult::GroupAreaAdvance(group) = issue(&mut game, faction, manual.clone()) else {
        panic!("expected a manual advance");
    };
    assert!(group.assigned.iter().any(|a| a.destination == target));
    let actors: Vec<_> = group.assigned.iter().map(|a| a.unit_id).collect();
    assert!(actors.iter().all(|&u| game.has_player_order(u)));
    assert!(
        actors
            .iter()
            .all(|&u| game.unit(u).unwrap().position() == before.unit(u).unwrap().position())
    );
    let mut repeat = before;
    assert_eq!(
        issue(&mut repeat, faction, manual),
        CommandResult::GroupAreaAdvance(group)
    );
    assert!(game == repeat);
    let frozen = FrozenSimulation::capture(&game).unwrap();
    let bytes = encode_save(
        &SaveMetadata {
            name: "Direct order under Corps".into(),
            scenario: "free-play".into(),
            map_fingerprint: frozen.map_fingerprint().into(),
            content_fingerprint: "a".repeat(64),
            player_faction: Some(faction),
            objective_demo: None,
        },
        &frozen,
    )
    .unwrap();
    assert_eq!(
        &bytes[8..12],
        &PLAYER_ORDER_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    let mut captured = None;
    for tick in 0..450 {
        game.advance_one_tick();
        game.validate_combat_indexes().unwrap();
        let occupied = game.control_at(target) == Some(TerritorialControl::Controlled(faction))
            && game.occupants_at(target).iter().any(|u| actors.contains(u));
        if occupied && captured.is_none() {
            captured = Some(tick);
        }
        if captured.is_some_and(|start| tick >= start + 120) {
            assert!(occupied);
            break;
        }
    }
    assert!(
        captured.is_some(),
        "no manual capture at {target:?} by {actors:?}"
    );
    assert!(game.front_line_orders().map(|line| line.id()).eq(fronts));
    assert_eq!(game.offensive_plans().count(), 0);
    assert!(actors.iter().all(|&u| game.has_player_order(u)));
    println!(
        "{faction:?} manual holder at {target:?} after tick {:?}, retained through {:?}",
        captured.map(|t| t + 601),
        game.clock().elapsed()
    );
    replay_in_child(&game, &bytes, faction);
    assert_eq!(
        issue(
            &mut game,
            faction,
            GameCommand::ResumePlan { unit_ids: roster }
        ),
        CommandResult::PlanResumed { unit_ids: actors }
    );
}

// Do not share derived frontage caches, RNG state, or the parent's in-memory snapshot.
fn replay_in_child(game: &GameState, bytes: &[u8], faction: FactionId) {
    let digest = FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap();
    let mut worker = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "delegated_replay_worker",
            "--ignored",
            "--nocapture",
        ])
        .env(
            "ECH_DELEGATED_END_TICK",
            game.clock().elapsed().value().to_string(),
        )
        .env("ECH_DELEGATED_DIGEST", &digest)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    worker.stdin.take().unwrap().write_all(bytes).unwrap();
    assert!(worker.wait().unwrap().success());
    println!("{faction:?} fresh-process replay matched {digest}");
}

#[test]
#[ignore = "child of piacenza_subordinate_review_preserves_parent_and_sibling_duties"]
fn delegated_replay_worker() {
    let Ok(end) = std::env::var("ECH_DELEGATED_END_TICK") else {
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
    let ticks = end
        .parse::<u64>()
        .unwrap()
        .checked_sub(game.clock().elapsed().value())
        .unwrap();
    game.advance_ticks(ticks);
    assert_eq!(
        FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_digest()
            .unwrap(),
        std::env::var("ECH_DELEGATED_DIGEST").unwrap()
    );
}
