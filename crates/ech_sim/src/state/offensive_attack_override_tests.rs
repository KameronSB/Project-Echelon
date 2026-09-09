// Explicit attack rejection must preserve the existing owner's combat cleanup
// and any rejected unit's complete manual queue.
#[test]
fn v2_rejected_explicit_attack_preserves_owned_contact_for_pause_and_cancel() {
    let (mut baseline, id) = v2_fixture(1);
    v2_activate(&mut baseline, id);
    let target = MicroHexCoord::new(1, 0);
    let combat_id = baseline.active_combat_at(target).unwrap();
    let supporter = baseline
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|participant| participant.decision.role == LocalRole::Support)
        .unwrap()
        .unit_id;
    for action in [ExecutionAction::Pause, ExecutionAction::Cancel] {
        let mut state = baseline.clone();
        let intent = state.destination_intent(supporter).unwrap().clone();
        let CommandResult::AttackOrder(result) =
            state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: vec![supporter],
                target,
            })
        else {
            panic!("explicit attack must return an attack result");
        };
        assert_eq!(result.status, crate::AttackOrderStatus::Rejected);
        assert_eq!(result.rejected_attackers.len(), 1);
        assert_eq!(
            result.rejected_attackers[0].reason,
            crate::AttackUnitFailureReason::AlreadyEngaged { combat_id }
        );
        assert_eq!(state.destination_intent(supporter), Some(&intent));
        assert_eq!(state.engagement_for_unit(supporter), Some(combat_id));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        execution_command(&mut state, id, action);
        assert_eq!(state.engagement_for_unit(supporter), None);
        assert_eq!(state.active_combat_at(target), None);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        advance_execution_ticks(&mut state, 24);
    }
}

#[test]
fn v2_mixed_explicit_attack_replaces_only_accepted_orders_and_preserves_shared_ownership() {
    let (mut state, id) = v2_fixture(1);
    v2_activate(&mut state, id);
    let target = MicroHexCoord::new(1, 0);
    let combat_id = state.active_combat_at(target).unwrap();
    let supporter = state
        .offensive_plan(id)
        .unwrap()
        .execution
        .participants
        .iter()
        .find(|participant| participant.decision.role == LocalRole::Support)
        .unwrap()
        .unit_id;
    let accepted = UnitId::new(120);
    let distant = UnitId::new(121);
    for (unit_id, origin, destinations) in [
        (
            accepted,
            MicroHexCoord::new(0, 1),
            [MicroHexCoord::new(-1, 1), MicroHexCoord::new(-2, 1)],
        ),
        (
            distant,
            MicroHexCoord::new(-3, -1),
            [MicroHexCoord::new(-4, -1), MicroHexCoord::new(-5, -1)],
        ),
    ] {
        state
            .insert_unit(Unit::new(
                unit_id,
                FactionId::SideA,
                "Manual attack selection",
                origin,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        for (index, destination) in destinations.into_iter().enumerate() {
            assert!(matches!(
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id,
                    destination,
                    append: index != 0,
                }),
                CommandResult::DestinationIntentSet { .. }
                    | CommandResult::DestinationIntentAppended { .. }
            ));
        }
    }
    let supporter_intent = state.destination_intent(supporter).unwrap().clone();
    let distant_intent = state.destination_intent(distant).unwrap().clone();
    let distant_order = state.orders.get(&distant).unwrap().clone();
    let CommandResult::AttackOrder(result) = state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![distant, supporter, accepted],
        target,
    }) else {
        panic!("explicit attack must return an attack result");
    };
    assert_eq!(result.status, crate::AttackOrderStatus::PartiallyJoined);
    assert_eq!(
        result.accepted_attackers().collect::<Vec<_>>(),
        vec![accepted]
    );
    assert_eq!(result.rejected_attackers.len(), 2);
    assert_eq!(state.destination_intent(supporter), Some(&supporter_intent));
    assert_eq!(state.destination_intent(distant), Some(&distant_intent));
    assert_eq!(state.orders.get(&distant), Some(&distant_order));
    assert_eq!(
        state.destination_intent(accepted).unwrap().status(),
        crate::DestinationIntentStatus::Cancelled {
            reason: crate::DestinationIntentCancellationReason::ReplacedByAttack,
        }
    );
    assert!(!state.active_movement_order_ids.contains(&accepted));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    execution_command(&mut state, id, ExecutionAction::Pause);
    assert_eq!(state.engagement_for_unit(supporter), None);
    assert_eq!(state.engagement_for_unit(accepted), Some(combat_id));
    assert_eq!(
        state.combat(combat_id).unwrap().status(),
        crate::CombatStatus::Active
    );
    assert_eq!(state.destination_intent(distant), Some(&distant_intent));
    assert_eq!(state.orders.get(&distant), Some(&distant_order));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    advance_execution_ticks(&mut state, 24);
}
