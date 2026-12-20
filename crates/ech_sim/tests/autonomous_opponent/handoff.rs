//! Human temporary duties and the opposing country share the same tick stream.
use super::*;

const PLAYER: FactionId = FactionId::SideA;
const DIVISION: FormationId = FormationId::new(110);
const HOST: FormationId = FormationId::new(112);
const DONOR: FormationId = FormationId::new(115);

fn issue(game: &mut GameState, command: GameCommand) -> CommandResult {
    let actor = game.unique_country_for_faction(PLAYER).unwrap();
    game.apply_country_command(actor, &command).unwrap()
}

fn parent(game: &GameState, id: FormationId) -> Option<FormationId> {
    game.oob()
        .effective_parent(id, game.clock().elapsed())
        .map(FormationRecord::id)
}

fn loan(game: &mut GameState) -> (FormationId, FormationId) {
    let unit = game
        .effective_operational_manoeuvre_battalion_ids(DONOR)
        .into_iter()
        .next()
        .unwrap();
    let leaf = game.oob().battalion_formation_for_unit(unit).unwrap().id();
    let regiment = parent(game, leaf).unwrap();
    assert_eq!(parent(game, regiment), Some(DONOR));
    let preview = game
        .preview_battle_group(&BattleGroupRequest {
            issuing_faction: PLAYER,
            action: BattleGroupAction::Create {
                host: HOST,
                name: "Regimental detachment".into(),
                loan_units: vec![unit],
                duration_ticks: Some(12),
            },
        })
        .unwrap();
    let command = GameCommand::ApplyBattleGroup {
        approved_handoffs: preview.required_handoffs.clone(),
        preview: Box::new(preview),
    };
    let enemy = game.opponent().unwrap().country;
    assert!(game.apply_country_command(enemy, &command).is_err());
    assert!(matches!(
        issue(game, command),
        CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
    ));
    assert_eq!(parent(game, leaf), Some(HOST));
    let actor = game.unique_country_for_faction(PLAYER).unwrap();
    assert_eq!(
        game.preview_handoff(actor, &[leaf], HandoffAction::Independent),
        Err(HandoffRejection::Temporary)
    );
    (leaf, regiment)
}

fn relocate(game: &mut GameState, formation: FormationId) -> RelocationPlanId {
    let hq = game.oob().formation(formation).unwrap().hq_unit().unwrap();
    let at = game.unit(hq).unwrap().position();
    let preview = (0..=2)
        .flat_map(|r| at.checked_ring(r).unwrap())
        .find_map(|hq_destination| {
            game.preview_player_march(
                RelocationRequest {
                    issuing_faction: PLAYER,
                    formation,
                    hq_destination,
                    facing: HexDirection::East,
                },
                false,
            )
            .ok()
            .filter(|p| {
                p.march
                    .preview
                    .participants
                    .iter()
                    .any(|u| u.origin != u.destination)
            })
        })
        .expect("a legal local relocation");
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        issue(game, preview.command())
    else {
        panic!("relocation admission")
    };
    plan_id
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover() {
    let mut game = versus_ai(PLAYER);
    game.advance_ticks(24);
    let ai = game.opponent().unwrap();
    let reviews = ai.reviews;
    let enemy = ai.country;
    let objective = ai.plan.unwrap();
    assert!(game.operational_progress(objective).unwrap().active_lanes > 0);
    let actor = game.unique_country_for_faction(PLAYER).unwrap();
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = issue(
        &mut game,
        GameCommand::CreateCorps {
            issuing_faction: PLAYER,
            subordinate_formations: [130, 140].map(FormationId::new).to_vec(),
        },
    ) else {
        panic!("player Corps")
    };
    let CommandResult::CorpsCreation(CorpsCreationResult::Created {
        corps_id: old_parent,
        ..
    }) = issue(
        &mut game,
        GameCommand::CreateCorps {
            issuing_faction: PLAYER,
            subordinate_formations: [DIVISION, DONOR].to_vec(),
        },
    )
    else {
        panic!("original Corps")
    };
    let edges = (11..=14)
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
    }) = issue(
        &mut game,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: PLAYER,
            commanding_formation: corps_id,
            edges,
        },
    )
    else {
        panic!("target frontline")
    };
    let (leaf, regiment) = loan(&mut game);
    let plan_id = relocate(&mut game, old_parent);
    let transfer = game
        .preview_handoff(
            actor,
            &[DIVISION],
            HandoffAction::ReportAndJoin {
                superior: corps_id,
                source,
            },
        )
        .unwrap();
    let CommandResult::Handoff(HandoffResult::Pending(ticket, HandoffWait::Relocation)) =
        issue(&mut game, transfer.command())
    else {
        panic!("relocation should defer transfer")
    };
    let mut loaded = continuation::checkpoint(&game, PLAYER);
    assert!(game.advance_one_tick_detailed() == loaded.advance_one_tick_detailed());
    assert!(game == loaded);

    // Takeover retires the AI only. Country B cannot cancel A's pending transfer.
    let mut manual = loaded.clone();
    manual.take_over_opponent(actor, PLAYER.opposite()).unwrap();
    let cancel = GameCommand::CancelHandoff {
        issuing_faction: PLAYER,
        id: ticket,
    };
    assert!(manual.apply_country_command(enemy, &cancel).is_err());
    assert!(manual.opponent().is_none());
    assert_eq!(manual.handoff(ticket), game.handoff(ticket));
    assert_eq!(
        manual.offensive_plan(objective),
        game.offensive_plan(objective)
    );
    assert_eq!(parent(&manual, leaf), Some(HOST));
    let mut reloaded = continuation::checkpoint(&manual, PLAYER.opposite());
    manual.advance_ticks(12);
    reloaded.advance_ticks(12);
    assert!(manual == reloaded && manual.opponent().is_none());
    assert_eq!(parent(&manual, leaf), Some(regiment));

    // In the original and restored AI games only A releases its own relocation.
    // The scheduled handoff must retain its original deadline and retry tick.
    for state in [&mut game, &mut loaded] {
        let due = state.handoff(ticket).unwrap().next_check.value();
        assert_eq!(
            issue(
                state,
                GameCommand::CancelFormationRelocation {
                    issuing_faction: PLAYER,
                    plan_id
                }
            ),
            CommandResult::FormationRelocation(RelocationCommandResult::Cancelled { plan_id })
        );
        state.advance_ticks(due - state.clock().elapsed().value() - 1);
        assert_eq!(parent(state, DIVISION), Some(old_parent));
        assert_eq!(state.pending_handoffs().count(), 1);
        state.advance_one_tick();
        assert_eq!(
            state.handoff(ticket).unwrap().status,
            HandoffStatus::Completed
        );
        assert_eq!(parent(state, DIVISION), Some(corps_id));
        assert_eq!(parent(state, leaf), Some(HOST));
        state.advance_ticks(12);
        assert_eq!(parent(state, leaf), Some(regiment));
        assert_eq!(state.battle_groups().count(), 0);
        assert_eq!(state.command_formation_country(leaf), Some(actor));
        assert!(state.opponent().unwrap().reviews > reviews);
        assert_eq!(state.opponent().unwrap().country, enemy);
        state.validate_combat_indexes().unwrap();
    }
    assert!(game == loaded);
}
