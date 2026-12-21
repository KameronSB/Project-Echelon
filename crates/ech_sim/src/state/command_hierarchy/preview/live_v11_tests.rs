#[test]
fn live_army_transfer_to_group_retains_fighting_delegated_defence_for_both_factions() {
    use crate::{HandoffAction, HandoffResult};
    for (side, ids, attacker, defender, target) in [
        (
            FactionId::SideA,
            [110, 130, 140],
            UnitId::new(1001),
            UnitId::new(2001),
            MicroHexCoord::new(1, 0),
        ),
        (
            FactionId::SideB,
            [210, 230, 240],
            UnitId::new(2001),
            UnitId::new(1001),
            MicroHexCoord::new(0, 0),
        ),
    ] {
        let (mut state, _) = free_play();
        let actor = state.unique_country_for_faction(side).unwrap();
        let roots = ids.map(FormationId::new);
        let army = preview_and_commit(
            &mut state,
            actor,
            GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: roots[..2].to_vec(),
            },
        )
        .root;
        let other = preview_and_commit(
            &mut state,
            actor,
            GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: vec![roots[2]],
            },
        )
        .root;
        let group = preview_and_commit(
            &mut state,
            actor,
            GameCommand::FormArmyGroup {
                issuing_faction: side,
                subordinate_formations: vec![other],
            },
        )
        .root;
        let edges = (-3..=0)
            .flat_map(|r| {
                if side == FactionId::SideA {
                    let cell = MicroHexCoord::new(0, r);
                    [
                        FrontLineEdge::new(
                            cell,
                            MicroHexCoord::new(1, r - 1),
                            HexDirection::NorthEast,
                        ),
                        FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
                    ]
                } else {
                    let cell = MicroHexCoord::new(1, r);
                    [
                        FrontLineEdge::new(cell, MicroHexCoord::new(0, r), HexDirection::West),
                        FrontLineEdge::new(
                            cell,
                            MicroHexCoord::new(0, r + 1),
                            HexDirection::SouthWest,
                        ),
                    ]
                }
            })
            .collect();
        let result = state
            .apply_country_command(
                actor,
                &GameCommand::CreateDefensiveFrontLineOrder {
                    issuing_faction: side,
                    commanding_formation: army,
                    edges,
                },
            )
            .unwrap();
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("{side:?}: {result:?}");
        };
        let origin = if side == FactionId::SideA {
            MicroHexCoord::new(0, 0)
        } else {
            MicroHexCoord::new(1, 0)
        };
        for (id, cell) in [(attacker, origin), (defender, target)] {
            let from = state.unit(id).unwrap().position();
            for next in from.line_to(cell).skip(1) {
                state
                    .enter_unit_coordinate(
                        id,
                        state.unit(id).unwrap().position(),
                        next,
                        UnitEntryCause::FrontlineDeployment,
                    )
                    .unwrap();
            }
        }
        let attack = state
            .apply_country_command(
                actor,
                &GameCommand::IssueAttackOrder {
                    attacker_ids: vec![attacker],
                    target,
                },
            )
            .unwrap();
        let combat = state
            .engagement_for_unit(attacker)
            .unwrap_or_else(|| panic!("{attack:?}"));
        let before = state.clone();
        let command = state
            .preview_rapid_assignment(actor, &[army], Some(group))
            .unwrap();
        assert!(command.requires_review);
        let GameCommand::Reorganise { preview, .. } = &command.command else {
            panic!("reviewed handoff")
        };
        assert_eq!(preview.waiting, None);
        assert!(matches!(
            state
                .apply_country_command(actor, &command.command)
                .unwrap(),
            CommandResult::Handoff(HandoffResult::Completed(_))
        ));
        assert_eq!(
            state
                .oob()
                .effective_parent(army, state.clock.elapsed())
                .unwrap()
                .id(),
            group
        );
        assert!(state.units().eq(before.units()));
        assert!(state.orders().eq(before.orders()));
        assert!(state.combats().eq(before.combats()));
        assert_eq!(
            state.army_delegation(order_id),
            before.army_delegation(order_id)
        );
        assert_eq!(state.defensive.records, before.defensive.records);
        assert_eq!(state.command.reserves, before.command.reserves);
        assert_eq!(state.engagement_for_unit(attacker), Some(combat));
        let transfer_tick = state.clock.elapsed();
        let mut control = before;
        for _ in 0..4 {
            state.advance_one_tick();
            control.advance_one_tick();
            assert!(state.units().eq(control.units()));
            assert_eq!(state.orders.len(), control.orders.len());
            for (&id, order) in &state.orders {
                let expected = &control.orders[&id];
                if order == expected {
                    continue;
                }
                // New automatic HQ orders retain the current membership
                // revision in their responsibility stamp. The parent report
                // changes this stamp without changing the physical duty.
                let (
                    MovementPlanSource::HeadquartersPositioning {
                        formation_id: actual_owner,
                        ..
                    },
                    MovementPlanSource::HeadquartersPositioning {
                        formation_id: expected_owner,
                        ..
                    },
                ) = (order.source(), expected.source())
                else {
                    panic!("changed non-HQ order {id:?}: {order:?} != {expected:?}");
                };
                assert!(order.issued_at() > transfer_tick);
                assert_eq!(actual_owner, expected_owner);
                assert_eq!(order.unit_id(), expected.unit_id());
                assert_eq!(order.issued_at(), expected.issued_at());
                assert_eq!(order.revision(), expected.revision());
                assert_eq!(order.status(), expected.status());
                assert_eq!(order.block_reason(), expected.block_reason());
                assert_eq!(order.active_route(), expected.active_route());
                assert!(order.waypoints().eq(expected.waypoints()));
            }
            assert!(state.combats().eq(control.combats()));
            assert_eq!(
                state.front_line_order(order_id),
                control.front_line_order(order_id)
            );
            state.validate_combat_indexes().unwrap();
            state.validate_movement_order_index().unwrap();
        }
        // Existing internal duty remains when making the Army independent.
        let preview = state
            .preview_handoff(actor, &[army], HandoffAction::Independent)
            .unwrap();
        assert_eq!(preview.waiting, None);
        let before = state.clone();
        assert!(matches!(
            state
                .apply_country_command(actor, &preview.command())
                .unwrap(),
            CommandResult::Handoff(HandoffResult::Completed(_))
        ));
        assert_eq!(
            state.army_delegation(order_id),
            before.army_delegation(order_id)
        );
        assert!(state.orders().eq(before.orders()));
    }
}

#[test]
fn live_creation_preserves_temporary_roster_and_expiry_without_duplicate_manpower() {
    use crate::{
        BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, HandoffAction,
        HandoffRejection,
    };
    let (mut state, actor) = free_play();
    let side = FactionId::SideA;
    let host = FormationId::new(110);
    let donor = FormationId::new(130);
    let loan = state.effective_operational_manoeuvre_battalion_ids(donor)[0];
    let leaf = state.oob().battalion_formation_for_unit(loan).unwrap().id();
    let parent = state.oob().administrative_parent(leaf).unwrap().id();
    let request = BattleGroupRequest {
        issuing_faction: side,
        action: BattleGroupAction::Create {
            host,
            name: "Retained loan".into(),
            loan_units: vec![loan],
            duration_ticks: Some(8),
        },
    };
    let preview = state.preview_battle_group(&request).unwrap();
    let handoffs = preview.required_handoffs.clone();
    let result = state
        .apply_country_command(
            actor,
            &GameCommand::ApplyBattleGroup {
                preview: Box::new(preview),
                approved_handoffs: handoffs,
            },
        )
        .unwrap();
    let CommandResult::BattleGroup(BattleGroupCommandResult::Created { group_id }) = result else {
        panic!("{result:?}");
    };
    assert_eq!(
        state.preview_handoff(actor, &[leaf], HandoffAction::Independent),
        Err(HandoffRejection::Temporary)
    );
    let group_before = state.battle_group(group_id).unwrap().clone();
    let before = state.clone();
    let corps = preview_and_commit(
        &mut state,
        actor,
        GameCommand::CreateCorps {
            issuing_faction: side,
            subordinate_formations: vec![host, donor],
        },
    )
    .root;
    let army = preview_and_commit(
        &mut state,
        actor,
        GameCommand::FormArmy {
            issuing_faction: side,
            subordinate_formations: vec![corps],
        },
    )
    .root;
    let group = preview_and_commit(
        &mut state,
        actor,
        GameCommand::FormArmyGroup {
            issuing_faction: side,
            subordinate_formations: vec![army],
        },
    )
    .root;
    // Each endpoint alone would split the temporary roster. Moving the
    // entire Army changes no host, donor or loan authority.
    for root in [host, donor] {
        assert_eq!(
            state.preview_handoff(actor, &[root], HandoffAction::Independent),
            Err(HandoffRejection::Temporary)
        );
    }
    for action in [HandoffAction::Independent, HandoffAction::ReportTo(group)] {
        let review = state.preview_handoff(actor, &[army], action).unwrap();
        assert_eq!(review.waiting, None);
        assert!(matches!(
            state
                .apply_country_command(actor, &review.command())
                .unwrap(),
            CommandResult::Handoff(crate::HandoffResult::Completed(_))
        ));
        assert_eq!(state.battle_group(group_id), Some(&group_before));
        assert_eq!(
            state
                .oob()
                .effective_parent(leaf, state.clock.elapsed())
                .unwrap()
                .id(),
            host
        );
    }
    let units = state.effective_operational_manoeuvre_battalion_ids(group);
    assert_eq!(units.len(), 18);
    assert_eq!(units.iter().filter(|&&u| u == loan).count(), 1);
    assert_eq!(state.battle_group(group_id), Some(&group_before));
    assert_eq!(state.unit(loan), before.unit(loan));
    assert_eq!(
        state
            .oob()
            .effective_parent(leaf, state.clock.elapsed())
            .unwrap()
            .id(),
        host
    );
    state.advance_ticks(8);
    assert!(state.battle_group(group_id).is_none());
    assert_eq!(
        state
            .oob()
            .effective_parent(leaf, state.clock.elapsed())
            .unwrap()
            .id(),
        parent
    );
    assert_eq!(
        state.effective_operational_manoeuvre_battalion_ids(group),
        units
    );
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
    crate::FrozenSimulation::capture(&state).unwrap();
}
