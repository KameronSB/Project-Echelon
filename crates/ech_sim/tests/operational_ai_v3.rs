//! Independent acceptance through the installed V3 map and country command boundary.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;
use std::{collections::BTreeSet, fs, path::PathBuf, process::Command};

const A: FactionId = FactionId::SideA;
const B: FactionId = FactionId::SideB;
const INDEPENDENT_DIVISION: FormationId = FormationId::new(140);
const REPLAY_CHECKPOINT: &str = "ECH_V3_MISSION_REPLAY_CHECKPOINT";
const REPLAY_OUTPUT: &str = "ECH_V3_MISSION_REPLAY_OUTPUT";

fn free_play() -> GameState {
    let root = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&root).unwrap();
    assert_eq!(data.metadata["candidate"]["scenario_version"], 3);
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

fn country(game: &GameState, side: FactionId) -> CountryId {
    game.unique_country_for_faction(side).unwrap()
}

fn army_plan(game: &GameState) -> &OffensivePlan {
    game.offensive_plans()
        .find(|plan| game.army_delegation(plan.source).is_some())
        .unwrap()
}

fn army_roster(game: &GameState) -> BTreeSet<UnitId> {
    game.execution_plans(army_plan(game))
        .iter()
        .flat_map(|lane| lane.execution.participants.iter().map(|p| p.unit_id))
        .collect()
}

fn validate_indexes(game: &GameState) {
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    game.validate_destination_intent_index().unwrap();
    game.validate_frontage_topology(army_plan(game).source)
        .unwrap();
}

fn has_active_mission_route(game: &GameState, mission: &FrontageMission) -> bool {
    let source = MovementPlanSource::FrontageMission {
        mission: mission.id,
    };
    mission.participants.iter().any(|&unit| {
        game.order(unit)
            .is_some_and(|order| order.source() == source && order.status().is_active())
    })
}

fn milan(tick: u64) -> GameState {
    let mut game = free_play();
    prepare_frontage_demo(&mut game, FrontageDemo::Milan).unwrap();
    game.advance_ticks(tick - game.clock().elapsed().value());
    assert_eq!(game.clock().elapsed().value(), tick);
    game
}

fn pocket_request(game: &GameState, kind: FrontageMissionKind) -> FrontageMissionRequest {
    let source = army_plan(game).source;
    let component = game
        .frontage_responsibilities(source)
        .into_iter()
        .find(|component| component.kind == FrontageRole::HostilePocket)
        .unwrap()
        .component;
    FrontageMissionRequest {
        source,
        component,
        generation: game.committed_frontage_topology(source).unwrap().generation,
        owner: INDEPENDENT_DIVISION,
        kind,
    }
}

fn assign(game: &mut GameState, preview: &FrontageMissionPreview) -> FrontageMissionId {
    let command = GameCommand::AssignFrontageMission {
        issuing_faction: A,
        preview: Box::new(preview.clone()),
    };
    match game
        .apply_country_command(country(game, A), &command)
        .unwrap()
    {
        CommandResult::FrontageMission(FrontageMissionResult::Assigned(mission)) => mission,
        result => panic!("assignment rejected: {result:?}"),
    }
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn containment_admission_is_independent_and_transactional() {
    let mut game = milan(102);
    let request = pocket_request(&game, FrontageMissionKind::Contain);
    let roster = army_roster(&game);
    assert_eq!(roster.len(), 25);
    let existing_scopes = game
        .army_delegation(request.source)
        .unwrap()
        .children
        .clone();
    let parent = game
        .oob()
        .administrative_parent(request.owner)
        .map(|f| f.id());
    let membership = game.operational_membership_revision();
    let before = game.clone();
    let diagnostics = game.work_diagnostics();
    let preview = game.preview_frontage_mission(request).unwrap();
    assert_eq!(preview.edges.len(), 10);
    assert!(!preview.participants.is_empty());
    assert!(
        preview
            .participants
            .iter()
            .all(|unit| !roster.contains(unit))
    );

    let mut stale_request = request;
    stale_request.generation -= 1;
    assert!(game.preview_frontage_mission(stale_request).is_err());
    let mut mismatched_kind = request;
    mismatched_kind.kind = FrontageMissionKind::HoldSecondary;
    assert!(game.preview_frontage_mission(mismatched_kind).is_err());
    let mut army_claim = request;
    army_claim.owner = army_plan(&game).owner;
    assert!(game.preview_frontage_mission(army_claim).is_err());
    assert!(game == before);
    assert_eq!(game.work_diagnostics(), diagnostics);

    let assign_other_country = GameCommand::AssignFrontageMission {
        issuing_faction: A,
        preview: Box::new(preview.clone()),
    };
    assert!(
        game.apply_country_command(country(&game, B), &assign_other_country)
            .is_err()
    );
    let mut tampered = preview.clone();
    tampered.edges.pop().unwrap();
    let tampered_command = GameCommand::AssignFrontageMission {
        issuing_faction: A,
        preview: Box::new(tampered),
    };
    assert!(matches!(
        game.apply_country_command(country(&game, A), &tampered_command)
            .unwrap(),
        CommandResult::FrontageMission(FrontageMissionResult::Rejected(_))
    ));
    assert!(game == before);

    let mission_id = assign(&mut game, &preview);
    let mission = game.frontage_mission(mission_id).unwrap();
    assert_eq!(mission.status, FrontageMissionStatus::Active);
    assert_eq!(mission.participants, preview.participants);
    assert_eq!(mission.edges, preview.edges);
    assert_eq!(
        game.preview_frontage_mission(request),
        Err(FrontageMissionRejection::ExistingDuty)
    );
    assert_eq!(
        game.army_delegation(request.source).unwrap().children,
        existing_scopes
    );
    assert_eq!(game.operational_membership_revision(), membership);
    assert_eq!(
        game.oob()
            .administrative_parent(request.owner)
            .map(|f| f.id()),
        parent
    );
    assert_eq!(army_roster(&game), roster);

    let (unit_id, destination) = preview
        .participants
        .iter()
        .find_map(|&unit_id| {
            game.unit(unit_id)?
                .position()
                .checked_neighbours()?
                .into_iter()
                .find(|&coordinate| {
                    game.control_at(coordinate) == Some(TerritorialControl::Controlled(A))
                        && game
                            .map()
                            .get(coordinate)
                            .is_some_and(|tile| tile.is_traversable())
                        && game.blocking_occupant_for(unit_id, coordinate).is_none()
                })
                .map(|destination| (unit_id, destination))
        })
        .unwrap();
    let manual = GameCommand::IssueAdvanceTo {
        unit_id,
        destination,
        append: false,
    };
    assert!(matches!(
        game.apply_country_command(country(&game, A), &manual)
            .unwrap(),
        CommandResult::DestinationIntentSet { .. }
    ));
    let queue = game.destination_intent(unit_id).unwrap().clone();
    assert!(queue.status().is_active());
    assert_eq!(queue.source(), DestinationIntentSource::Direct);
    let revision = game.frontage_mission(mission_id).unwrap().revision;
    let before_stale = digest(&game);
    let stale_release = GameCommand::ReleaseFrontageMission {
        issuing_faction: A,
        mission: mission_id,
        expected_revision: revision + 1,
    };
    assert_eq!(
        game.apply_country_command(country(&game, A), &stale_release)
            .unwrap(),
        CommandResult::FrontageMission(FrontageMissionResult::Rejected(
            FrontageMissionRejection::StaleMission
        ))
    );
    assert_eq!(digest(&game), before_stale);

    let release = GameCommand::ReleaseFrontageMission {
        issuing_faction: A,
        mission: mission_id,
        expected_revision: revision,
    };
    assert_eq!(
        game.apply_country_command(country(&game, A), &release)
            .unwrap(),
        CommandResult::FrontageMission(FrontageMissionResult::Released(mission_id))
    );
    assert_eq!(
        game.frontage_mission(mission_id).unwrap().status,
        FrontageMissionStatus::Released
    );
    assert_eq!(army_roster(&game), roster);
    assert_eq!(game.destination_intent(unit_id), Some(&queue));
    assert_eq!(
        game.army_delegation(request.source).unwrap().children,
        existing_scopes
    );
    validate_indexes(&game);
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn manual_milan_recovery_reports_the_stall_without_issuing_commands() {
    let game = milan(384);
    let plan = army_plan(&game).id;
    let progress = game.operational_progress(plan).unwrap();
    assert_eq!(progress.reason, ProgressReason::Stalled);
    assert_eq!(
        (progress.held, progress.objectives, progress.ready),
        (1, 4, 25)
    );
    assert_eq!(
        (progress.moving, progress.engaged, progress.capacity_blocks),
        (0, 0, 2)
    );
    assert!(progress.failed_contacts > 0);

    let before = digest(&game);
    let work = game.work_diagnostics();
    let preview = game.offensive_recovery_preview(plan).unwrap();
    assert_eq!(preview.plan, plan);
    assert!(preview.blockers.iter().any(|b| {
        b.kind == OffensiveRecoveryBlockerKind::FailedContact
            && b.coordinate == Some(MicroHexCoord::new(7, -5))
    }));
    assert!(preview.blockers.iter().any(|b| {
        b.kind == OffensiveRecoveryBlockerKind::Capacity
            && b.coordinate == Some(MicroHexCoord::new(6, -5))
    }));
    assert!(
        preview
            .blockers
            .iter()
            .any(|b| b.kind == OffensiveRecoveryBlockerKind::FrontageGap)
    );
    assert_eq!(game.offensive_recovery_preview(plan), Some(preview));
    assert_eq!(digest(&game), before);
    assert_eq!(game.work_diagnostics(), work);
    validate_indexes(&game);
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn milan_recovery_admits_a_local_approach_with_fixed_objectives() {
    let mut game = milan(384);
    let plan = army_plan(&game).id;
    let preview = game.offensive_recovery_preview(plan).unwrap();
    let stamp = preview
        .recommended
        .expect("expected a local recovery option");
    let (unit, avoided) = match stamp.action {
        OffensiveRecoveryAction::Reroute { unit, blocked } => (unit, blocked),
        OffensiveRecoveryAction::BypassContact { unit, target } => (unit, target),
        action => panic!("expected a route reconsideration at Milan, got {action:?}"),
    };
    let accepted_plan = game.offensive_plan(stamp.plan).unwrap();
    let objectives = accepted_plan.objective_cells.clone();
    let failed = accepted_plan.execution.failed_contacts.clone();
    let source = accepted_plan.source;
    let position = game.unit(unit).unwrap().position();
    let command = GameCommand::RecoverOffensivePlan {
        issuing_faction: A,
        stamp,
    };
    let before = digest(&game);
    assert!(
        game.apply_country_command(country(&game, B), &command)
            .is_err()
    );
    assert_eq!(digest(&game), before);
    let result = game
        .apply_country_command(country(&game, A), &command)
        .unwrap();
    assert_eq!(
        result,
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Applied(stamp.plan))
    );
    let after = digest(&game);
    assert_ne!(after, before);
    assert!(game.offensive_recovery_recent(stamp.plan));
    assert!(matches!(
        game.apply_country_command(country(&game, A), &command)
            .unwrap(),
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Rejected(_))
    ));
    assert_eq!(digest(&game), after);
    assert_eq!(
        game.offensive_plan(stamp.plan)
            .unwrap()
            .execution
            .failed_contacts,
        failed
    );
    let mut advanced_to = None;
    for _ in 0..32 {
        game.advance_one_tick();
        let current = game.unit(unit).unwrap().position();
        if current != position {
            advanced_to = Some(current);
            break;
        }
        if let Some(combat) = game
            .engagement_for_unit(unit)
            .and_then(|id| game.combat(id))
        {
            advanced_to = Some(combat.target());
            break;
        }
    }
    let advanced_to = advanced_to.expect("the recovered unit neither moved nor engaged");
    assert_ne!(advanced_to, avoided);
    let recovered = game.offensive_plan(stamp.plan).unwrap();
    assert_eq!(recovered.source, source);
    assert_eq!(recovered.objective_cells, objectives);
    assert!(failed.is_subset(&recovered.execution.failed_contacts));
    validate_indexes(&game);
    println!(
        "Milan recovery at t384 gave {unit:?} a local approach towards {advanced_to:?}, bypassing {avoided:?}"
    );
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn disconnected_review_assigns_only_the_proven_secondary() {
    let mut game = free_play();
    prepare_frontage_demo(&mut game, FrontageDemo::Disconnected).unwrap();
    let mission = game.frontage_missions().next().unwrap();
    assert_eq!(mission.status, FrontageMissionStatus::Active);
    assert_eq!(mission.request.kind, FrontageMissionKind::HoldSecondary);
    assert_eq!(mission.request.owner, INDEPENDENT_DIVISION);
    let source = mission.request.source;
    let topology = game.committed_frontage_topology(source).unwrap();
    let primary = topology.primary_component().unwrap();
    let secondary = topology.component(mission.request.component).unwrap();
    assert_ne!(primary.id, secondary.id);
    assert_eq!((primary.edges.len(), secondary.edges.len()), (23, 12));
    assert_eq!(mission.edges, secondary.edges);
    assert_eq!(secondary.kind, FrontComponentKind::Open);
    assert!(secondary.boundary_anchors.iter().all(Option::is_some));
    assert!(
        primary
            .edges
            .iter()
            .all(|edge| !mission.edges.contains(edge))
    );
    let audit = game.army_frontage_audit(source).unwrap();
    assert!(audit.overlaps.is_empty());
    for sector in &audit.sectors {
        assert!(sector.edges.iter().all(|edge| primary.edges.contains(edge)));
        assert!(
            game.effective_operational_manoeuvre_battalion_ids(sector.corps)
                .iter()
                .all(|unit| !mission.participants.contains(unit))
        );
    }
    game.validate_frontage_topology(source).unwrap();
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn explicit_milan_reduction_clears_pocket_and_preserves_primary_scope() {
    let mut game = milan(102);
    let request = pocket_request(&game, FrontageMissionKind::Reduce);
    let scopes = game
        .army_delegation(request.source)
        .unwrap()
        .children
        .clone();
    let objectives = army_plan(&game).objective_cells.clone();
    let preview = game.preview_frontage_mission(request).unwrap();
    let targets = preview
        .edges
        .iter()
        .map(|edge| edge.opposing())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        targets,
        [MicroHexCoord::new(1, -3), MicroHexCoord::new(2, -3)].into()
    );
    assert!(
        targets
            .iter()
            .all(|&target| game.control_at(target) == Some(TerritorialControl::Controlled(B)))
    );
    assert!(
        targets
            .iter()
            .all(|&target| game.occupants_at(target).is_empty())
    );
    let mission = assign(&mut game, &preview);
    let mission_source = MovementPlanSource::FrontageMission { mission };
    let mut captured = BTreeSet::new();
    for _ in 0..288 {
        game.advance_one_tick();
        for &target in &targets {
            if game.control_at(target) == Some(TerritorialControl::Controlled(A))
                && captured.insert(target)
            {
                assert!(game.occupants_at(target).iter().any(|id| {
                    preview.participants.contains(id)
                        && game
                            .order(*id)
                            .is_some_and(|order| order.source() == mission_source)
                }));
            }
        }
        if game.frontage_mission(mission).unwrap().status == FrontageMissionStatus::Completed {
            break;
        }
    }
    let observed = game.frontage_mission(mission).unwrap();
    assert_eq!(
        observed.status,
        FrontageMissionStatus::Completed,
        "{observed:?}"
    );
    assert_eq!(observed.reason, FrontageMissionReason::PocketCleared);
    assert_eq!(captured, targets);
    assert!(!has_active_mission_route(&game, observed));
    assert_eq!(
        game.army_delegation(request.source).unwrap().children,
        scopes
    );
    assert_eq!(army_plan(&game).objective_cells, objectives);
    validate_indexes(&game);
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn contested_milan_reconnection_retires_only_the_pocket_mission() {
    let mut game = free_play();
    prepare_frontage_demo(&mut game, FrontageDemo::ContestLink).unwrap();
    let mission = game.frontage_missions().next().unwrap();
    assert_eq!(mission.status, FrontageMissionStatus::Active);
    assert_eq!(mission.request.kind, FrontageMissionKind::Contain);
    let (id, request) = (mission.id, mission.request);
    let scopes = game
        .army_delegation(request.source)
        .unwrap()
        .children
        .clone();
    let primary = game
        .committed_frontage_topology(request.source)
        .unwrap()
        .primary
        .unwrap();
    let bridge = MicroHexCoord::new(3, -3);
    assert_eq!(
        game.control_at(bridge),
        Some(TerritorialControl::Controlled(A))
    );
    let b_approach = game.effective_operational_manoeuvre_battalion_ids(FormationId::new(240));
    assert!(b_approach.iter().any(|&unit| {
        game.destination_intent(unit).is_some_and(|intent| {
            intent.source() == DestinationIntentSource::Direct
                && intent.current_destination() == Some(bridge)
                && intent.status().is_active()
        })
    }));
    let mut bridge_taker = None;

    for _ in 0..288 {
        game.advance_one_tick();
        if bridge_taker.is_none()
            && game.control_at(bridge) == Some(TerritorialControl::Controlled(B))
        {
            bridge_taker = game.occupants_at(bridge).iter().copied().find(|id| {
                b_approach.contains(id)
                    && game
                        .destination_intent(*id)
                        .is_some_and(|intent| intent.source() == DestinationIntentSource::Direct)
            });
        }
        if game.frontage_mission(id).unwrap().status == FrontageMissionStatus::Completed {
            break;
        }
    }
    let observed = game.frontage_mission(id).unwrap();
    assert_eq!(
        observed.status,
        FrontageMissionStatus::Completed,
        "{observed:?}"
    );
    assert_eq!(observed.reason, FrontageMissionReason::Reconnected);
    assert_eq!(
        game.control_at(bridge),
        Some(TerritorialControl::Controlled(B))
    );
    assert!(!has_active_mission_route(&game, observed));
    let topology = game.committed_frontage_topology(request.source).unwrap();
    assert_eq!(topology.primary, Some(primary));
    assert!(topology.component(request.component).is_none());
    assert_eq!(
        game.army_delegation(request.source).unwrap().children,
        scopes
    );
    let bridge_taker =
        bridge_taker.expect("a B battalion with an admitted approach must enter the bridge");
    let approach_battles = game
        .combats()
        .filter(|battle| {
            battle.target().distance_to(bridge) <= 4
                && battle.attacking_faction() == B
                && battle
                    .attackers()
                    .any(|p| b_approach.contains(&p.unit_id()))
        })
        .count();
    println!(
        "Milan reconnection: {bridge_taker:?} crossed at or before t{}, with {approach_battles} battles along the B approach",
        game.clock().elapsed().value()
    );
    validate_indexes(&game);
}

fn digest(game: &GameState) -> String {
    FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap()
}

fn free_play_save(game: &GameState, player: FactionId, name: &str) -> Vec<u8> {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: name.into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(player),
        objective_demo: None,
    };
    encode_save(&metadata, &frozen).unwrap()
}

fn restore_free_play(data: &[u8]) -> (SaveMetadata, GameState) {
    let (metadata, frozen) = decode_save(data).unwrap();
    let template = free_play();
    let state = frozen
        .restore_with_supply_environment(
            template.map().clone(),
            template.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    (metadata, state)
}

fn replay(mut game: GameState) -> String {
    let mut checkpoints = Vec::new();
    for _ in 0..120 {
        checkpoints.push(digest(&game));
        game.advance_one_tick();
    }
    checkpoints.push(digest(&game));
    validate_indexes(&game);
    checkpoints.join("\n")
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package and fresh worker processes"]
fn active_pocket_mission_replays_in_two_new_processes() {
    let mut game = milan(102);
    let preview = game
        .preview_frontage_mission(pocket_request(&game, FrontageMissionKind::Contain))
        .unwrap();
    let mission = assign(&mut game, &preview);
    assert_eq!(
        game.frontage_mission(mission).unwrap().status,
        FrontageMissionStatus::Active
    );
    assert!((0..16).any(|_| {
        game.advance_one_tick();
        has_active_mission_route(&game, game.frontage_mission(mission).unwrap())
    }));
    let saved_tick = game.clock().elapsed().value();
    let dir = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("ech-v3-mission-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let checkpoint = dir.join("mission.echsave");
    fs::write(
        &checkpoint,
        free_play_save(&game, A, "Active V3 pocket mission"),
    )
    .unwrap();
    let expected = replay(game);
    for worker in 1..=2 {
        let output = dir.join(format!("worker-{worker}.digests"));
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "active_pocket_mission_replay_worker",
                "--nocapture",
            ])
            .env(REPLAY_CHECKPOINT, &checkpoint)
            .env(REPLAY_OUTPUT, &output)
            .status()
            .unwrap();
        assert!(status.success());
        let observed = fs::read_to_string(output).unwrap();
        for (i, (expected, observed)) in expected.lines().zip(observed.lines()).enumerate() {
            assert_eq!(
                expected,
                observed,
                "worker {worker} diverged at tick {}",
                saved_tick + i as u64
            );
        }
        assert_eq!(expected.lines().count(), observed.lines().count());
    }
    println!(
        "V3 mission restart t{saved_tick}–{}: 121 equal authority digests in each of two workers",
        saved_tick + 120
    );
}

#[test]
#[ignore = "subprocess worker for the active V3 mission checkpoint"]
fn active_pocket_mission_replay_worker() {
    let data = fs::read(PathBuf::from(std::env::var_os(REPLAY_CHECKPOINT).unwrap())).unwrap();
    let (metadata, state) = restore_free_play(&data);
    assert!(
        state
            .frontage_missions()
            .any(|m| m.status == FrontageMissionStatus::Active
                && has_active_mission_route(&state, m))
    );
    assert!(encode_save(&metadata, &FrozenSimulation::capture(&state).unwrap()).unwrap() == data);
    fs::write(
        PathBuf::from(std::env::var_os(REPLAY_OUTPUT).unwrap()),
        replay(state),
    )
    .unwrap();
}
