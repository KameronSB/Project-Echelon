use super::*;
use crate::{ForcePosture, FrozenSimulation, SaveMetadata, decode_save, encode_save};

fn posture(game: &mut GameState, formation: FormationId, posture: ForcePosture) {
    assert_eq!(
        issue(
            game,
            GameCommand::SetForcePosture {
                issuing_faction: SIDE,
                formation,
                posture
            }
        ),
        CommandResult::Intelligence(IntelligenceResult::Configured)
    );
}

#[test]
fn posture_is_local_country_owned_and_serialized_without_changing_permissions() {
    let mut game = fixture();
    let (army, corps) = form_army(&mut game);
    let wrong = game.unique_country_for_faction(SIDE.opposite()).unwrap();
    let configure = GameCommand::SetForcePosture {
        issuing_faction: SIDE,
        formation: army,
        posture: ForcePosture::Preservation,
    };
    assert!(game.apply_country_command(wrong, &configure).is_err());
    assert!(!game.force_posture_configured(army));
    assert_eq!(
        issue(
            &mut game,
            GameCommand::SetForcePosture {
                issuing_faction: SIDE,
                formation: DIV,
                posture: ForcePosture::Defensive,
            }
        ),
        CommandResult::Intelligence(IntelligenceResult::Rejected(R::Authority))
    );
    let old = FrozenSimulation::capture(&game).unwrap();
    let metadata = SaveMetadata {
        name: "Local doctrine".into(),
        scenario: crate::FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: old.map_fingerprint().into(),
        content_fingerprint: crate::free_play_content_fingerprint(),
        player_faction: Some(SIDE),
        objective_demo: None,
    };
    assert_eq!(
        encode_save(&metadata, &old).unwrap()[8..12],
        crate::PRODUCTION_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    posture(&mut game, army, ForcePosture::Preservation);
    assert!(!game.force_posture_configured(corps));
    assert_eq!(game.commander_policy(army), CommanderPolicy::default());
    let snapshot = FrozenSimulation::capture(&game).unwrap();
    assert_ne!(
        old.canonical_bytes().unwrap(),
        snapshot.canonical_bytes().unwrap()
    );
    let data = encode_save(&metadata, &snapshot).unwrap();
    assert_eq!(
        data[8..12],
        crate::FORCE_POLICY_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    let (_, snapshot) = decode_save(&data).unwrap();
    let restored = snapshot
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            crate::free_play_supply_config(),
        )
        .unwrap();
    assert_eq!(restored.force_posture(army), ForcePosture::Preservation);
    assert_eq!(restored, game);
    let mut invalid = FrozenSimulation::capture(&game).unwrap();
    invalid.state.force_policy.national = Some(ForcePosture::Offensive);
    assert!(invalid.validate().is_err());
    invalid.state.force_policy.national = None;
    invalid
        .state
        .force_policy
        .local
        .insert(DIV, ForcePosture::Balanced);
    assert!(invalid.validate().is_err());
}

#[test]
fn local_preservation_never_blocks_the_player_and_respects_approval_and_grants() {
    let mut game = fixture();
    // Review the opening before the opposing Divisions reach contact.
    // Once a shared battle starts the combat barrier correctly wins.
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = issue(
        &mut game,
        GameCommand::FormArmy {
            issuing_faction: SIDE,
            subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
        },
    ) else {
        panic!("expected Army")
    };
    let source = front(&mut game, army, -4, 3);
    posture(&mut game, army, ForcePosture::Preservation);
    assert!(
        !crate::assess_doctrine(
            &game.assess_strength(army).unwrap(),
            ForcePosture::Preservation
        )
        .admit
    );
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = issue(
        &mut game,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SIDE,
            source,
            objective_cells: (-3..=0).map(|r| MicroHexCoord::new(3, r)).collect(),
        },
    ) else {
        panic!("expected player plan")
    };
    let execute = GameCommand::SetOffensiveExecution {
        issuing_faction: SIDE,
        plan_id,
        action: OffensiveExecutionAction::Execute,
    };
    assert_eq!(
        issue(&mut game, execute),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(plan_id))
    );
    assert_eq!(game.commander_policy(army).mode, CommanderMode::Manual);
    assert!(game.commander_decision(army).is_none());
    let mut delegated = game.clone();
    enable(&mut game, army, CommanderMode::Assisted);
    game.advance_one_tick();
    let decision = game.commander_decision(army).unwrap();
    assert_eq!(decision.action, A::Suspend, "{decision:?}");
    assert!(decision.can_approve());
    let review = GameCommand::ReviewCommanderDecision {
        issuing_faction: SIDE,
        formation: army,
        decision: decision.id,
        approve: true,
    };
    assert_eq!(
        game.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Active
    );
    let mut stale = game.clone();
    posture(&mut stale, army, ForcePosture::Defensive);
    assert_eq!(
        issue(&mut stale, review.clone()),
        CommandResult::Intelligence(IntelligenceResult::Rejected(R::Stale))
    );
    assert_eq!(
        issue(&mut game, review),
        CommandResult::Intelligence(IntelligenceResult::Approved)
    );
    assert_eq!(
        game.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Paused
    );
    issue(
        &mut delegated,
        GameCommand::SetCommanderPolicy {
            issuing_faction: SIDE,
            formation: army,
            policy: CommanderPolicy {
                mode: CommanderMode::Delegated,
                ..Default::default()
            },
        },
    );
    delegated.advance_one_tick();
    assert_eq!(delegated.intelligence_diagnostics().submissions, 0);
    assert_eq!(
        delegated.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Active
    );
    enable(&mut delegated, army, CommanderMode::Delegated);
    delegated.advance_one_tick();
    assert_eq!(
        delegated.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Paused
    );
}
