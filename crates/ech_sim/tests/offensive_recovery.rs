use ech_core::imported_map::ImportedMap;
use ech_sim::*;

fn free_play() -> GameState {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ImportedMap::load(&directory).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn stalled_milan_recovery_admits_local_activity() {
    let mut game = free_play();
    prepare_frontage_demo(&mut game, FrontageDemo::Milan).unwrap();
    game.advance_ticks(384 - game.clock().elapsed().value());
    let issuing_faction = FactionId::SideA;
    let actor = game.unique_country_for_faction(issuing_faction).unwrap();
    let army = OffensivePlanId::new(1);
    let baseline = game.operational_facts(army).unwrap();
    assert_eq!(
        (baseline.held, baseline.objectives, baseline.ready),
        (1, 4, 25)
    );
    assert_eq!(
        (baseline.moving, baseline.engaged, baseline.capacity_blocks),
        (0, 0, 2)
    );
    assert_eq!(baseline.failed_contacts, 1);
    assert_eq!(
        game.offensive_recovery_status(army),
        Some(OffensiveRecoveryStatus::Stalled)
    );
    let work = game.work_diagnostics();
    let preview = game.offensive_recovery_preview(army).unwrap();
    assert_eq!(game.work_diagnostics(), work);
    let selected = preview
        .recommended
        .expect("a lawful local recovery approach");
    assert_eq!(preview.alternatives.first(), Some(&selected));
    let country_b = game.unique_country_for_faction(FactionId::SideB).unwrap();
    let recovery = GameCommand::RecoverOffensivePlan {
        issuing_faction,
        stamp: selected,
    };
    assert!(game.apply_country_command(country_b, &recovery).is_err());
    let mut tampered = selected;
    tampered.action = OffensiveRecoveryAction::Reroute {
        unit: selected.action.unit(),
        blocked: ech_core::MicroHexCoord::new(100, -100),
    };
    let original = game.clone();
    assert_eq!(
        game.apply_country_command(
            actor,
            &GameCommand::RecoverOffensivePlan {
                issuing_faction,
                stamp: tampered,
            }
        )
        .unwrap(),
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Rejected(
            OffensiveRecoveryRejection::Stale
        ))
    );
    assert_eq!(game, original);
    let mut pending = game.clone();
    let child_source = pending.offensive_plan(selected.plan).unwrap().source;
    let changed = pending
        .committed_frontage_topology(child_source)
        .unwrap()
        .primary_component()
        .unwrap()
        .edges
        .first()
        .unwrap()
        .opposing();
    pending
        .set_control(changed, TerritorialControl::Controlled(issuing_faction))
        .unwrap();
    assert!(pending.committed_frontage_topology(child_source).is_none());
    assert_eq!(
        pending.apply_country_command(actor, &recovery).unwrap(),
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Rejected(
            OffensiveRecoveryRejection::Stale
        ))
    );
    let mut paused = game.clone();
    assert_eq!(
        paused
            .apply_country_command(
                actor,
                &GameCommand::SetOffensiveExecution {
                    issuing_faction,
                    plan_id: army,
                    action: OffensiveExecutionAction::Pause,
                }
            )
            .unwrap(),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(army))
    );
    assert_eq!(
        paused.apply_country_command(actor, &recovery).unwrap(),
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Rejected(
            OffensiveRecoveryRejection::Stale
        ))
    );
    let owner = game.offensive_plan(selected.plan).unwrap().owner;
    commander_modes(&game, owner, actor);
    let result = game.apply_country_command(actor, &recovery).unwrap();
    assert_eq!(
        result,
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Applied(selected.plan))
    );
    assert_eq!(
        game.apply_country_command(actor, &recovery).unwrap(),
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Rejected(
            OffensiveRecoveryRejection::Stale
        ))
    );
    let saved = FrozenSimulation::capture(&game).unwrap();
    let metadata = SaveMetadata {
        name: "Milan recovery".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: saved.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &saved).unwrap();
    let (_, loaded) = decode_save(&bytes).unwrap();
    let mut restored = loaded
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(restored.offensive_recovery_recent(army));
    let position = game.unit(selected.action.unit()).unwrap().position();
    let preserved = game
        .offensive_plan(selected.plan)
        .unwrap()
        .objective_cells
        .clone();
    game.advance_ticks(24);
    restored.advance_ticks(24);
    assert_eq!(
        FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_digest()
            .unwrap(),
        FrozenSimulation::capture(&restored)
            .unwrap()
            .canonical_digest()
            .unwrap()
    );
    let unit = game.unit(selected.action.unit()).unwrap();
    assert!(unit.position() != position || game.engagement_for_unit(unit.id()).is_some());
    println!(
        "Milan t384–408 {:?} travelled from {position:?} to {:?}",
        selected.action,
        unit.position()
    );
    assert_eq!(
        game.offensive_plan(selected.plan).unwrap().objective_cells,
        preserved
    );
    assert!(
        game.offensive_plan(selected.plan)
            .unwrap()
            .execution
            .failed_contacts
            .contains(&ech_core::MicroHexCoord::new(7, -5))
    );
    assert_eq!(game.validate_combat_indexes(), Ok(()));
}

fn commander_modes(game: &GameState, formation: FormationId, actor: CountryId) {
    let issuing_faction = FactionId::SideA;
    let configure = |game: &mut GameState, policy| {
        let result = game
            .apply_country_command(
                actor,
                &GameCommand::SetCommanderPolicy {
                    issuing_faction,
                    formation,
                    policy,
                },
            )
            .unwrap();
        assert_eq!(
            result,
            CommandResult::Intelligence(IntelligenceResult::Configured)
        );
    };
    let mut assisted = game.clone();
    configure(&mut assisted, CommanderPolicy::assisted());
    assisted.advance_ticks(1);
    let recommendation = assisted
        .commander_decision(formation)
        .expect("Assisted recovery review");
    assert!(recommendation.can_approve(), "{recommendation:?}");
    let CommanderAction::Recover(stamp) = recommendation.action else {
        panic!("{recommendation:?}");
    };
    assert!(!assisted.offensive_recovery_recent(stamp.plan));
    let approval = assisted
        .apply_country_command(
            actor,
            &GameCommand::ReviewCommanderDecision {
                issuing_faction,
                formation,
                decision: recommendation.id,
                approve: true,
            },
        )
        .unwrap();
    assert_eq!(
        approval,
        CommandResult::Intelligence(IntelligenceResult::Approved)
    );
    assert!(assisted.offensive_recovery_recent(stamp.plan));

    for permitted in [false, true] {
        let mut delegated = game.clone();
        configure(
            &mut delegated,
            CommanderPolicy {
                mode: CommanderMode::Delegated,
                permissions: CommanderPermissions {
                    manage_operations: permitted,
                    resume: permitted,
                    ..Default::default()
                },
            },
        );
        delegated.advance_ticks(1);
        assert_eq!(delegated.offensive_recovery_recent(stamp.plan), permitted);
    }
}
