//! Host admission and deterministic continuation in the shipped Free Play environment.
use CommanderAction as Action;
use IntelligenceResult as ResultCode;
use OffensiveExecutionPhase as Phase;
use ech_sim::*;
const SIDE: FactionId = FactionId::SideA;

fn load_free_play_v3(legacy: bool) -> (GameState, RiverCrossings) {
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let build = if legacy {
        build_legacy_free_play
    } else {
        build_northern_italy_free_play
    };
    (build(data.map, rivers.clone()).unwrap(), rivers)
}

fn demo() -> (GameState, RiverCrossings, IntelligenceDemo) {
    fixture(false)
}
fn fixture(legacy: bool) -> (GameState, RiverCrossings, IntelligenceDemo) {
    let (mut game, rivers) = load_free_play_v3(legacy);
    let ids = prepare_intelligence_demo(&mut game).unwrap();
    (game, rivers, ids)
}
fn delegated() -> CommanderPolicy {
    CommanderPolicy {
        mode: CommanderMode::Delegated,
        permissions: CommanderPermissions {
            manage_operations: true,
            suspend: true,
            resume: true,
            commit_reserves: true,
            request_support: true,
        },
    }
}
fn issue(game: &mut GameState, command: GameCommand) -> CommandResult {
    game.apply_country_command(game.unique_country_for_faction(SIDE).unwrap(), &command)
        .unwrap()
}
fn configure(game: &mut GameState, formation: FormationId, policy: CommanderPolicy) {
    assert_eq!(
        issue(
            game,
            GameCommand::SetCommanderPolicy {
                issuing_faction: SIDE,
                formation,
                policy
            }
        ),
        CommandResult::Intelligence(ResultCode::Configured)
    );
}
fn review(
    game: &mut GameState,
    formation: FormationId,
    decision: u64,
    approve: bool,
) -> ResultCode {
    let CommandResult::Intelligence(result) = issue(
        game,
        GameCommand::ReviewCommanderDecision {
            issuing_faction: SIDE,
            formation,
            decision,
            approve,
        },
    ) else {
        panic!("unexpected admission")
    };
    result
}
fn phase(game: &GameState, id: OffensivePlanId) -> Phase {
    game.offensive_plan(id).unwrap().execution.phase
}
fn round_trip(game: &GameState, rivers: &RiverCrossings, version: u32) -> GameState {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Command".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(SIDE),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    assert_eq!(&bytes[8..12], &version.to_le_bytes());
    let (decoded, snapshot) = decode_save(&bytes).unwrap();
    assert_eq!(metadata, decoded);
    assert_eq!(
        snapshot.canonical_digest().unwrap(),
        frozen.canonical_digest().unwrap()
    );
    let restored = snapshot
        .restore_with_supply_environment(
            game.map().clone(),
            rivers.clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert!(game == &restored, "restoration changed command authority");
    restored
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn intelligence_manual_matches_pre_feature_digest_and_legacy_envelope() {
    let (mut game, rivers, ids) = fixture(true);
    let base = game.clone();
    configure(&mut game, ids.assisted, CommanderPolicy::default());
    assert!(game == base);
    let mut game = round_trip(&game, &rivers, COUNTRY_SAVE_FORMAT_VERSION);
    game.advance_ticks(1200);
    assert_eq!(
        game.intelligence_diagnostics(),
        IntelligenceDiagnostics::default()
    );
    // Independently measured with these same national orders on 63b5fd6.
    assert_eq!(
        FrozenSimulation::capture(&game)
            .unwrap()
            .canonical_digest()
            .unwrap(),
        "a6cdc8144249d630126a1750b892cdc29a6d23b1ad31550df574a9290f9c39f4"
    );
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn intelligence_real_approval_delegation_reserve_and_continuation() {
    let (mut game, rivers, ids) = demo();
    let mut baseline = game.clone();
    for id in [ids.assisted, ids.delegated, ids.reporter, ids.corps] {
        configure(&mut game, id, CommanderPolicy::assisted());
    }
    for _ in 0..4 {
        game.advance_one_tick();
        baseline.advance_one_tick();
        assert!(game.units().eq(baseline.units()));
        assert_eq!(
            game.offensive_plan(ids.assisted_plan),
            baseline.offensive_plan(ids.assisted_plan)
        );
        assert_eq!(
            game.reserve_formation(ids.reserve),
            baseline.reserve_formation(ids.reserve)
        );
    }
    assert_eq!(game.intelligence_diagnostics().submissions, 0);
    let proposal = game.commander_decision(ids.assisted).unwrap();
    assert_eq!(proposal.action, Action::Suspend, "{proposal:?}");
    assert_eq!(phase(&game, ids.assisted_plan), Phase::Active);
    let id = proposal.id;
    // The local planner changed the actual execution revision at the
    // supply boundary. A four-tick-old button cannot bind to that revision.
    assert_eq!(
        review(&mut game, ids.assisted, id, true),
        ResultCode::Rejected(IntelligenceReason::Stale)
    );
    game.advance_one_tick();
    let next = game.commander_decision(ids.assisted).unwrap().id;
    assert_ne!(id, next);
    let id = next;
    assert_eq!(
        review(&mut game, ids.assisted, id, true),
        ResultCode::Approved
    );
    assert_eq!(
        review(&mut game, ids.assisted, id, true),
        ResultCode::Rejected(IntelligenceReason::Stale)
    );
    assert_eq!(phase(&game, ids.assisted_plan), Phase::Paused);
    configure(&mut game, ids.delegated, delegated());
    configure(&mut game, ids.reporter, delegated());
    game.advance_one_tick();
    assert_eq!(phase(&game, ids.delegated_plan), Phase::Paused);
    assert_eq!(
        game.commander_last_action(ids.delegated).unwrap().outcome,
        DecisionOutcome::Executed
    );
    assert_eq!(game.commander_requests(ids.corps).count(), 1);
    assert_eq!(
        game.commander_requests(ids.corps).next().unwrap().kind,
        RequestKind::Reserve
    );
    assert!(
        game.reserve_formation(ids.reserve)
            .unwrap()
            .committed
            .is_empty()
    );
    let mut game = round_trip(&game, &rivers, PRODUCTION_SAVE_FORMAT_VERSION);
    game.advance_ticks(4);
    let proposal = game.commander_decision(ids.corps).unwrap();
    assert_eq!(
        proposal.action,
        Action::CommitReserve(ids.reserve),
        "{proposal:?}"
    );
    let serial = proposal.id;
    assert_eq!(
        review(&mut game, ids.corps, serial, true),
        ResultCode::Approved
    );
    let r = game.reserve_formation(ids.reserve).unwrap();
    assert_eq!(r.committed.len(), 4);
    assert_eq!(r.owner, ids.corps);
    assert_eq!(
        game.commander_requests(ids.corps).next().unwrap().status,
        RequestStatus::Resolved
    );
    let mut restored = round_trip(&game, &rivers, PRODUCTION_SAVE_FORMAT_VERSION);
    for _ in 0..1200 {
        assert_eq!(
            game.advance_one_tick_detailed(),
            restored.advance_one_tick_detailed()
        );
        game.validate_combat_indexes().unwrap();
        if game.clock().elapsed().value().is_multiple_of(100) {
            assert!(game == restored);
            assert!(
                game.commander_requests(ids.corps)
                    .filter(|r| r.status.is_open())
                    .count()
                    <= 1
            );
        }
    }
    assert!(game == restored);
    round_trip(&game, &rivers, PRODUCTION_SAVE_FORMAT_VERSION);
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn intelligence_stale_approval_and_player_pause_do_not_change_execution() {
    let (mut game, _, ids) = demo();
    configure(&mut game, ids.assisted, CommanderPolicy::assisted());
    game.advance_one_tick();
    let serial = game.commander_decision(ids.assisted).unwrap().id;
    let plan_id = ids.assisted_plan;
    assert!(matches!(
        issue(
            &mut game,
            GameCommand::SetOffensiveExecution {
                issuing_faction: SIDE,
                plan_id,
                action: OffensiveExecutionAction::Pause
            }
        ),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(_))
    ));
    assert_eq!(
        review(&mut game, ids.assisted, serial, true),
        ResultCode::Rejected(IntelligenceReason::Stale)
    );
    configure(&mut game, ids.assisted, delegated());
    game.advance_ticks(96);
    assert_eq!(phase(&game, plan_id), Phase::Paused);
    assert!(game.commander_last_action(ids.assisted).is_none());
    configure(&mut game, ids.assisted, CommanderPolicy::default());
    assert_eq!(phase(&game, plan_id), Phase::Paused);
    assert_eq!(game.intelligence_diagnostics().controllers, 0);
}

#[path = "../examples/support/personnel_fixture.rs"]
mod scale;

#[test]
fn intelligence_scheduler_retains_a_bounded_queue_and_wakes_only_a_local_change() {
    let mut game = scale::fixture(400).unwrap();
    let commands = game
        .oob()
        .formations()
        .filter(|f| game.commander_eligible(f.id()))
        .map(|f| (f.id(), f.faction()))
        .collect::<Vec<_>>();
    assert_eq!(commands.len(), 40);
    for &(formation, issuing_faction) in commands.iter().rev() {
        game.apply_faction_command(
            issuing_faction,
            &GameCommand::SetCommanderPolicy {
                issuing_faction,
                formation,
                policy: CommanderPolicy::assisted(),
            },
        )
        .unwrap();
    }
    game.advance_one_tick();
    let work = game.intelligence_diagnostics();
    assert_eq!(
        (work.controllers, work.evaluations, work.backlog),
        (40, 16, 24)
    );
    let mut twin = FrozenSimulation::capture(&game)
        .unwrap()
        .restore(game.map().clone())
        .unwrap();
    twin.reset_intelligence_diagnostics();
    for _ in 0..4 {
        let before = game.intelligence_diagnostics();
        assert_eq!(
            game.advance_one_tick_detailed(),
            twin.advance_one_tick_detailed()
        );
        assert!(game == twin);
        assert!(game.intelligence_diagnostics().evaluations - before.evaluations <= 16);
    }
    let work = game.intelligence_diagnostics();
    assert_eq!((work.evaluations, work.backlog, work.due), (40, 0, 40));
    let first = FormationId::new(1);
    let untouched = FormationId::new(21);
    let before = game.commander_decision(untouched).unwrap().clone();
    let other = game.commander_next_review(untouched);
    let result = game
        .apply_faction_command(
            SIDE,
            &GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1),
                destination: ech_core::MicroHexCoord::new(-2, 0),
            },
        )
        .unwrap();
    assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
    assert!(game.commander_next_review(first).unwrap() <= 6);
    assert_eq!(game.commander_next_review(untouched), other);
    game.advance_one_tick();
    assert_eq!(game.intelligence_diagnostics().evaluations, 41);
    assert_eq!(game.commander_decision(untouched), Some(&before));
    assert_eq!(
        game.commander_decision(first)
            .unwrap()
            .assessment
            .manual_orders,
        1
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 0);
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn intelligence_country_authority_dismissal_and_manual_preserve_duties() {
    let (mut game, _, ids) = demo();
    let a = game.unique_country_for_faction(SIDE).unwrap();
    let b = game.unique_country_for_faction(SIDE.opposite()).unwrap();
    let theirs = game
        .independent_commands(b)
        .iter()
        .map(|r| r.formation)
        .find(|&id| game.commander_eligible(id))
        .unwrap();
    let policy = CommanderPolicy::assisted();
    let set = |formation, issuing_faction| GameCommand::SetCommanderPolicy {
        formation,
        issuing_faction,
        policy,
    };
    let before = game.clone();
    assert!(
        game.apply_country_command(b, &set(ids.assisted, SIDE))
            .is_err()
    );
    assert!(game.apply_country_command(a, &set(theirs, SIDE)).is_err());
    assert!(
        game.apply_faction_command(SIDE, &set(ids.assisted, SIDE))
            .is_err()
    );
    assert_eq!(
        game.apply_command(&set(ids.assisted, SIDE)),
        CommandResult::Intelligence(ResultCode::Rejected(IntelligenceReason::Authority))
    );
    assert!(before == game);
    configure(&mut game, ids.assisted, policy);
    game.apply_country_command(b, &set(theirs, SIDE.opposite()))
        .unwrap();
    game.advance_one_tick();
    assert_eq!(
        game.commander_decision(theirs).unwrap().assessment.faction,
        SIDE.opposite()
    );
    let serial = game.commander_decision(ids.assisted).unwrap().id;
    let wrong = GameCommand::ReviewCommanderDecision {
        issuing_faction: SIDE,
        formation: ids.assisted,
        decision: serial,
        approve: true,
    };
    assert!(game.apply_country_command(b, &wrong).is_err());
    assert_eq!(
        review(&mut game, ids.assisted, serial, false),
        ResultCode::Dismissed
    );
    assert_eq!(
        review(&mut game, ids.assisted, serial, true),
        ResultCode::Rejected(IntelligenceReason::Stale)
    );
    game.advance_ticks(8);
    assert!(!game.commander_decision(ids.assisted).unwrap().can_approve());
    configure(&mut game, ids.assisted, CommanderPolicy::default());
    assert_eq!(phase(&game, ids.assisted_plan), Phase::Active);
    assert_eq!(game.commander_policy(theirs), policy);
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn intelligence_delegated_support_is_not_repeated_for_a_persistent_gap() {
    let (mut game, _, ids) = demo();
    for id in [ids.reporter, ids.corps] {
        configure(&mut game, id, delegated());
    }
    game.advance_ticks(160);
    assert_eq!(game.commander_requests(ids.reporter).count(), 1);
    assert_eq!(
        game.commander_requests(ids.reporter).next().unwrap().status,
        RequestStatus::Resolved
    );
    assert_eq!(
        game.commander_last_action(ids.corps).unwrap().action,
        Action::CommitReserve(ids.reserve)
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 2);
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn intelligence_retains_observed_supply_depletion_without_spending_or_issuing_orders() {
    let (mut game, _, _) = demo();
    for side in [FactionId::SideA, FactionId::SideB] {
        let actor = game.unique_country_for_faction(side).unwrap();
        assert_eq!(
            game.apply_country_command(
                actor,
                &GameCommand::SetSupplyFactories {
                    issuing_faction: side,
                    assigned: 0
                }
            )
            .unwrap(),
            CommandResult::SupplyFactories(AllocationResult::Applied(0))
        );
    }
    let division = FormationId::new(130);
    configure(&mut game, division, CommanderPolicy::assisted());
    game.advance_ticks(8);
    let first = game.commander_decision(division).unwrap();
    assert_eq!(first.assessment.supply.unwrap().stock_bp, 10_000);
    assert!(
        !first
            .candidates
            .iter()
            .any(|c| c.reason == IntelligenceReason::Supply)
    );
    // The two depots remain connected. Wait for ordinary deliveries to
    // consume the finite national pool, then observe falling unit stocks.
    while game.clock().elapsed().value() < 2_400 {
        game.advance_one_tick();
        if game
            .commander_decision(division)
            .unwrap()
            .candidates
            .iter()
            .any(|c| c.reason == IntelligenceReason::Supply)
        {
            break;
        }
    }
    let last = game.commander_decision(division).unwrap();
    let supply = last.assessment.supply.unwrap();
    eprintln!(
        "Free Play supply review at tick {} with {} bp held",
        last.tick, supply.stock_bp
    );
    assert_eq!(supply.inaccessible, 0);
    assert_eq!(supply.last_refill, 0);
    assert!(
        last.candidates
            .iter()
            .any(|c| c.reason == IntelligenceReason::Supply),
        "{last:?}"
    );
    assert_eq!(game.intelligence_diagnostics().submissions, 0);
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn intelligence_legacy_v9_preserves_inactive_factories() {
    let (mut game, rivers, ids) = fixture(true);
    configure(&mut game, ids.assisted, CommanderPolicy::assisted());
    game.advance_ticks(8);
    let mut restored = round_trip(&game, &rivers, INTELLIGENCE_SAVE_FORMAT_VERSION);
    let owner = game.unique_country_for_faction(SIDE).unwrap();
    assert!(restored.production_report(owner).is_none());
    let start = restored.country(owner).unwrap().national_supply;
    restored.advance_ticks(96);
    game.advance_ticks(96);
    assert!(restored == game);
    assert!(restored.country(owner).unwrap().national_supply < start);
}

#[test]
#[ignore = "requires Northern Italy V3"]
fn legacy_v8_handoff_keeps_original_supply_rules() {
    let (mut game, rivers) = load_free_play_v3(true);
    let owner = game.unique_country_for_faction(SIDE).unwrap();
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { corps, .. }) = issue(
        &mut game,
        GameCommand::FormArmy {
            issuing_faction: SIDE,
            subordinate_formations: [130, 140].map(FormationId::new).to_vec(),
        },
    ) else {
        panic!("legacy Army")
    };
    let division = FormationId::new(110);
    let target = *corps.first().unwrap();
    let order = game
        .preview_handoff(owner, &[division], HandoffAction::ReportTo(target))
        .unwrap()
        .command();
    let CommandResult::Handoff(HandoffResult::Completed(ticket)) = issue(&mut game, order) else {
        panic!("legacy transfer")
    };
    let mut restored = round_trip(&game, &rivers, HANDOFF_SAVE_FORMAT_VERSION);
    assert!(restored.production_report(owner).is_none());
    assert_eq!(
        restored.handoff(ticket).unwrap().status,
        HandoffStatus::Completed
    );
    assert_eq!(restored.pending_handoffs().count(), 0);
    game.advance_ticks(96);
    restored.advance_ticks(96);
    assert!(game == restored);
    assert_eq!(
        restored.country(owner).unwrap().national_supply
            + restored.country(owner).unwrap().delivered_supply(),
        32_000
    );
}
