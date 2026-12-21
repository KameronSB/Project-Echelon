//! Independent installed-map verification through the ordinary country command API.
//! The live creation fixture is identical on V1 and V1.1. The former is expected
//! to reject it. A separate V1 policy-2 replay never creates new candidate state.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;
use std::{fs, path::PathBuf, process::Command, time::Instant};

fn base() -> GameState {
    let path = std::env::var_os("ECH_V3_ASSET_DIR").expect("set installed V3 asset directory");
    let data = ImportedMap::load(&PathBuf::from(path)).unwrap();
    assert_eq!(data.metadata["candidate"]["scenario_version"], 3);
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

fn issue(game: &mut GameState, side: FactionId, command: &GameCommand) -> CommandResult {
    let actor = game.unique_country_for_faction(side).unwrap();
    let command = bincode::deserialize(&bincode::serialize(command).unwrap()).unwrap();
    game.apply_country_command(actor, &command).unwrap()
}

fn digest(game: &GameState) -> String {
    FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap()
}

fn validate(game: &GameState) {
    game.validate_movement_order_index().unwrap();
    game.validate_destination_intent_index().unwrap();
    game.validate_combat_indexes().unwrap();
}

fn save(game: &GameState, side: FactionId, path: &std::path::Path) {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Tactical V1.1 independent checkpoint".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(side),
        objective_demo: None,
    };
    fs::write(path, encode_save(&metadata, &frozen).unwrap()).unwrap();
}

fn restore(base: &GameState, side: FactionId, path: &std::path::Path) -> GameState {
    let (metadata, snapshot) = decode_save(&fs::read(path).unwrap()).unwrap();
    assert_eq!(metadata.player_faction, Some(side));
    snapshot
        .restore_with_supply_environment(
            base.map().clone(),
            base.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap()
}

fn roots(side: FactionId) -> [FormationId; 2] {
    match side {
        FactionId::SideA => [110, 130],
        FactionId::SideB => [210, 230],
    }
    .map(FormationId::new)
}

fn marching(mut game: GameState, side: FactionId) -> GameState {
    let target = match side {
        FactionId::SideA => MicroHexCoord::new(-5, 1),
        FactionId::SideB => MicroHexCoord::new(6, -2),
    };
    let batch = game
        .preview_player_marches(&roots(side), side, target, false, None)
        .unwrap();
    assert_eq!(batch.reviews.len(), 2);
    assert!(matches!(
        issue(&mut game, side, &batch.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    game.advance_one_tick();
    for root in roots(side) {
        let march = game.formation_relocation(root).unwrap();
        assert_eq!(march.status, RelocationStatus::Moving);
    }
    game
}

fn creation_trace(
    mut game: GameState,
    side: FactionId,
    post_checkpoint: &std::path::Path,
    writing: bool,
) -> (Vec<String>, Vec<u128>) {
    let original = game.clone();
    let roots = roots(side);
    let plans = roots.map(|root| original.formation_relocation(root).unwrap().id);
    let actor = game.unique_country_for_faction(side).unwrap();
    let command = GameCommand::CreateCorps {
        issuing_faction: side,
        subordinate_formations: roots.to_vec(),
    };
    let started = Instant::now();
    let preview = game.preview_command_creation(Some(actor), &command);
    let preview_ns = started.elapsed().as_nanos();
    assert_eq!(game, original);
    let started = Instant::now();
    let result = issue(&mut game, side, &command);
    let admission_ns = started.elapsed().as_nanos();
    if std::env::var("ECH_TACTICAL_V11_BASELINE").as_deref() == Ok("1") {
        assert!(
            preview.is_err(),
            "reference unexpectedly accepted {preview:?}"
        );
        assert!(matches!(
            result,
            CommandResult::CorpsCreation(CorpsCreationResult::Rejected(_))
        ));
        assert_eq!(game, original);
    } else {
        let preview = preview.expect("moving independent Divisions may form a superior");
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = &result
        else {
            panic!("live creation rejected: {result:?}");
        };
        assert_eq!(*corps_id, preview.root);
        for root in roots {
            assert_eq!(
                game.oob()
                    .effective_parent(root, game.clock().elapsed())
                    .unwrap()
                    .id(),
                *corps_id
            );
        }
        assert_eq!(game.units().len(), original.units().len() + 1);
        let hq = game.oob().formation(*corps_id).unwrap().hq_unit().unwrap();
        assert_eq!(game.unit_personnel_status(hq).unwrap().actual.total(), 0);
        assert_eq!(
            game.country_personnel_pools(actor),
            original.country_personnel_pools(actor)
        );
        for formation in original.oob().formations() {
            assert_eq!(game.oob().formation(formation.id()), Some(formation));
        }
    }
    for unit in original.units() {
        let id = unit.id();
        assert_eq!(game.unit(id), Some(unit));
        assert_eq!(game.order(id), original.order(id));
        assert_eq!(game.destination_intent(id), original.destination_intent(id));
        assert_eq!(game.relocation_owner(id), original.relocation_owner(id));
        assert_eq!(
            game.engagement_for_unit(id),
            original.engagement_for_unit(id)
        );
    }
    for plan in plans {
        assert_eq!(game.relocation_plan(plan), original.relocation_plan(plan));
    }
    println!("{side:?} creation {result:?}; preview {preview_ns} ns, admission {admission_ns} ns");
    let mut checkpoints = vec![digest(&original), digest(&game)];
    if writing {
        save(&game, side, post_checkpoint);
    } else {
        let restored = restore(&game, side, post_checkpoint);
        assert_eq!(
            restored, game,
            "post-creation save differs from replayed admission"
        );
        game = restored;
    }
    let work_before = game.work_diagnostics();
    let mut tick_ns = Vec::new();
    for tick in 1..=400 {
        let started = Instant::now();
        game.advance_one_tick();
        tick_ns.push(started.elapsed().as_nanos());
        validate(&game);
        if tick % 24 == 0 || tick == 400 {
            checkpoints.push(digest(&game));
        }
    }
    let mut arrived = 0;
    let mut moved = 0;
    for id in plans {
        let plan = game.relocation_plan(id).unwrap();
        assert_eq!(plan.status, RelocationStatus::Completed);
        for member in &plan.participants {
            let unit = game.unit(member.unit_id).unwrap();
            assert_eq!(unit.position(), member.destination);
            assert_eq!(game.relocation_owner(member.unit_id), Some(id));
            arrived += 1;
            moved += usize::from(unit.position() != original.unit(unit.id()).unwrap().position());
        }
    }
    assert_eq!(arrived, 20);
    assert!(moved > 0);
    let work = game.work_diagnostics().since(work_before);
    println!("{side:?} {arrived} arrived, {moved} physical positions changed, work: {work:?}");
    (checkpoints, tick_ns)
}

#[test]
#[ignore = "installed V3 assets and independent process workers"]
fn tactical_v11_live_creation_process_replay() {
    let root = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(std::env::temp_dir, PathBuf::from);
    let directory = root.join(format!(
        "tactical-v11-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&directory).unwrap();
    for side in ["A", "B"] {
        for (index, phase) in ["write", "read", "read"].into_iter().enumerate() {
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tactical_v11_live_creation_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ECH_TACTICAL_V11_PHASE", phase)
                .env("ECH_TACTICAL_V11_SIDE", side)
                .env("ECH_TACTICAL_V11_DIR", &directory)
                .env("ECH_TACTICAL_V11_RUN", index.to_string())
                .output()
                .unwrap();
            fs::write(
                directory.join(format!("{side}-{index}.log")),
                &output.stdout,
            )
            .unwrap();
            fs::write(
                directory.join(format!("{side}-{index}.err")),
                &output.stderr,
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{side}/{phase}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
    println!(
        "Live creation independent process evidence: {}",
        directory.display()
    );
}

#[test]
#[ignore = "child worker for tactical_v11_live_creation_process_replay"]
fn tactical_v11_live_creation_worker() {
    let Ok(phase) = std::env::var("ECH_TACTICAL_V11_PHASE") else {
        return;
    };
    let side = match std::env::var("ECH_TACTICAL_V11_SIDE").unwrap().as_str() {
        "A" => FactionId::SideA,
        "B" => FactionId::SideB,
        _ => panic!("unknown faction"),
    };
    let directory = PathBuf::from(std::env::var_os("ECH_TACTICAL_V11_DIR").unwrap());
    let checkpoint = directory.join(format!("{side:?}.echsave"));
    let trace_file = checkpoint.with_extension("digests.json");
    let game = base();
    let game = match phase.as_str() {
        "write" => {
            let game = marching(game, side);
            save(&game, side, &checkpoint);
            game
        }
        "read" => restore(&game, side, &checkpoint),
        _ => panic!("unknown replay phase"),
    };
    let (trace, timings) = creation_trace(
        game,
        side,
        &checkpoint.with_extension("post.echsave"),
        phase == "write",
    );
    if phase == "write" {
        fs::write(trace_file, serde_json::to_vec_pretty(&trace).unwrap()).unwrap();
    } else {
        let expected: Vec<String> = serde_json::from_slice(&fs::read(trace_file).unwrap()).unwrap();
        assert_eq!(trace, expected);
    }
    let run = std::env::var("ECH_TACTICAL_V11_RUN").unwrap();
    fs::write(
        directory.join(format!("{side:?}-{run}-timings.json")),
        serde_json::to_vec(&timings).unwrap(),
    )
    .unwrap();
}

/// Write this checkpoint on V1 only. Read V1's retained tactical policy-2
/// decisions on V1.1, comparing every eight fixed ticks through actual contact.
#[test]
#[ignore = "installed V3 assets and V1 reference checkpoint directory"]
fn tactical_v11_legacy_policy_two() {
    legacy_point(2, "ECH_TACTICAL_V11_LEGACY", "ECH_TACTICAL_V11_CAPTURE");
}

/// The same replay on V1.1 saves must retain the single point and old lanes.
#[test]
#[ignore = "installed V3 assets and V1.1 reference checkpoint directory"]
fn tactical_v12_legacy_policy_three() {
    legacy_point(3, "ECH_TACTICAL_V12_LEGACY", "ECH_TACTICAL_V12_CAPTURE");
}

fn legacy_point(policy: u16, fixtures: &str, writer: &str) {
    let directory =
        PathBuf::from(std::env::var_os(fixtures).expect("set legacy checkpoint directory"));
    let capture = std::env::var(writer).as_deref() == Ok("1");
    if capture {
        fs::create_dir_all(&directory).unwrap();
    }
    let initial = base();
    for (side, defender) in [(FactionId::SideA, 2004), (FactionId::SideB, 1004)] {
        let mut game = initial.clone();
        let owner = roots(side)[0];
        let target = game.unit(UnitId::new(defender)).unwrap().position();
        let path = directory.join(format!("{side:?}-policy{policy}.echsave"));
        let expected = path.with_extension("digests.json");
        if capture {
            let review = game
                .preview_formation_advance(owner, side, target, false)
                .unwrap();
            assert!(matches!(
                issue(&mut game, side, &review.command()),
                CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated { .. })
            ));
            game.advance_ticks(24);
            save(&game, side, &path);
        } else {
            game = restore(&initial, side, &path);
        }
        let source = game.front_line_order_for_formation(owner).unwrap().id();
        let objective = game.objective_for_source(source).unwrap();
        assert_eq!(objective.policy_version, policy);
        assert_eq!(objective.objective.target, target);
        let mut checkpoints = Vec::new();
        let mut contact = false;
        let mut held = false;
        for tick in 0..=192 {
            if tick > 0 {
                game.advance_one_tick();
            }
            validate(&game);
            contact |= game
                .combats()
                .any(|combat| combat.target() == target && combat.attacking_faction() == side);
            held |= game.control_at(target) == Some(TerritorialControl::Controlled(side))
                && game.occupants_at(target).iter().any(|&id| {
                    game.unit(id).is_some_and(|unit| {
                        unit.faction() == side && unit.role() != UnitRole::Headquarters
                    })
                });
            assert_eq!(
                game.objective_for_source(source).unwrap().objective.target,
                target
            );
            if tick % 8 == 0 {
                checkpoints.push(digest(&game));
            }
        }
        assert!(
            contact && held,
            "reference policy did not physically fight and capture"
        );
        assert_eq!(
            game.objective_for_source(source).unwrap().status,
            FrontLineObjectiveStatus::Secured
        );
        if capture {
            fs::write(expected, serde_json::to_vec_pretty(&checkpoints).unwrap()).unwrap();
        } else {
            let trace: Vec<String> = serde_json::from_slice(&fs::read(expected).unwrap()).unwrap();
            assert_eq!(
                trace, checkpoints,
                "{side:?} retained policy-{policy} authority diverged"
            );
        }
        println!(
            "{side:?} retained policy {policy}, {} authoritative checkpoints and physical target capture",
            checkpoints.len()
        );
    }
}
