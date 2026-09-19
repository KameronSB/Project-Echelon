// Selection is exercised only through normal hierarchy/frontline commands.
fn formation_reserve_fixture(
    side: FactionId,
    independent: bool,
) -> (GameState, FormationId, FrontLineOrderId) {
    formation_reserve_on_state(command_v13_scenario(), side, independent)
}

fn formation_reserve_on_state(
    mut state: GameState,
    side: FactionId,
    independent: bool,
) -> (GameState, FormationId, FrontLineOrderId) {
    let base = if side == FactionId::SideA { 0 } else { 100 };
    let mut children = vec![FormationId::new(110 + base), FormationId::new(130 + base)];
    if independent {
        children.push(FormationId::new(112 + base));
    }
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) = state
        .apply_command(&GameCommand::CreateCorps {
            issuing_faction: side,
            subordinate_formations: children,
        })
    else {
        panic!("create Corps");
    };
    let edges = if side == FactionId::SideA {
        straight_front(0)
    } else {
        let mut edges = Vec::new();
        for r in -3..=3 {
            edges.push(FrontLineEdge::new(
                MicroHexCoord::new(1, r),
                MicroHexCoord::new(0, r),
                HexDirection::West,
            ));
            edges.push(FrontLineEdge::new(
                MicroHexCoord::new(1, r),
                MicroHexCoord::new(0, r + 1),
                HexDirection::SouthWest,
            ));
        }
        edges
    };
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: side,
        commanding_formation: corps_id,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    (state, corps_id, order_id)
}

#[test]
fn formation_reserve_exact_three_power_target_and_unequal_strength_metric() {
    let mut state = command_v13_scenario();
    // Fifteen equally strong eligible battalions: a target of 30 defence power.
    // Six other divisional battalions are genuinely recovering at admission.
    for id in 1001..=1006 {
        state
            .units
            .get_mut(&UnitId::new(id))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(0),
                crate::Strength::new(100),
                crate::UnitDisposition::Routed,
            );
    }
    let (state, owner, source) = formation_reserve_on_state(state, FactionId::SideA, true);
    assert_eq!(
        state
            .defensive_operation(source)
            .unwrap()
            .reserve_target_power,
        30
    );
    let r = state.reserve_formation(FormationId::new(112)).unwrap();
    assert_eq!(r.owner, owner);
    assert_eq!(r.participants, [1010, 1011, 1012].map(UnitId::new).into());

    let mut unequal = command_v13_scenario();
    for id in 1010..=1012 {
        unequal
            .units
            .get_mut(&UnitId::new(id))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(50),
                crate::UnitDisposition::Active,
            );
    }
    let (mut unequal, _, source) = formation_reserve_on_state(unequal, FactionId::SideA, true);
    unequal.advance_ticks(450);
    let record = unequal.defensive_operation(source).unwrap();
    assert_eq!(
        record.reserve_target_power, 39,
        "195 actual defence power at 20 percent"
    );
    let group = unequal.reserve_formation(FormationId::new(112)).unwrap();
    assert_eq!(group.participants.len(), 3);
    let power: u64 = group
        .participants
        .iter()
        .chain(record.reserves.keys())
        .map(|id| u64::from(super::aggregate_combat_value(&unequal.units, &[*id], false)))
        .sum();
    assert!(power <= record.reserve_target_power);
}

#[test]
fn formation_reserve_selects_independent_regiment_and_deploys_both_sides() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let (mut state, owner, source) = formation_reserve_fixture(side, true);
        let group = FormationId::new(if side == FactionId::SideA { 112 } else { 212 });
        state.advance_ticks(450);
        let record = state.defensive_operation(source).unwrap();
        eprintln!(
            "FORMATION-AUDIT {side:?} owner={owner:?} target={} local={:?}",
            record.reserve_target_power,
            record.reserves.keys()
        );
        let reserve = state
            .reserve_formation(group)
            .unwrap_or_else(|| panic!("independent Regiment not selected: {side:?}"));
        assert_eq!(reserve.owner, owner);
        assert_eq!(reserve.participants.len(), 3);
        let anchor = reserve.staging.unwrap();
        let headquarters = state.oob.formation(group).unwrap().hq_unit().unwrap();
        assert!(
            state
                .unit(headquarters)
                .unwrap()
                .position()
                .distance_to(anchor)
                <= 2,
            "HQ did not support reserve staging"
        );
        for id in &reserve.participants {
            let unit = state.unit(*id).unwrap();
            let duty = state.unit_duty(*id).unwrap();
            assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
            assert_eq!(duty.reserve_owner, Some(owner));
            assert_eq!(duty.destination, Some(unit.position()), "{id:?}: {duty:?}");
            assert!(unit.position().distance_to(anchor) <= 2);
            assert!(state.order(*id).is_none_or(|o| !o.status().is_active()));
        }
        let retained = reserve.clone();
        state.advance_ticks(100);
        assert_eq!(state.reserve_formation(group).unwrap(), &retained);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

#[test]
fn formation_reserve_matching_division_is_selected_whole() {
    let mut state = command_v13_scenario();
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) = state
        .apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [110, 130, 140, 112].map(FormationId::new).to_vec(),
        })
    else {
        panic!("Corps");
    };
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = state
        .apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps_id,
            edges: straight_front(0),
        })
    else {
        panic!("line");
    };
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source: order_id,
        intent: Some(crate::DefensiveIntent {
            reserve_policy: crate::OffensiveReservePolicy::Percent30,
            ..Default::default()
        }),
    });
    state.advance_ticks(450);
    let record = state.defensive_operation(order_id).unwrap();
    assert_eq!(record.reserve_target_power, 90);
    let groups = state
        .command
        .reserves
        .values()
        .filter(|r| r.owner == corps_id)
        .collect::<Vec<_>>();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].participants.len(), 9);
    assert!(record.reserves.is_empty());
}

#[test]
fn formation_reserve_replacement_precedes_occupied_front_withdrawal() {
    let (mut state, owner, source) = formation_reserve_fixture(FactionId::SideA, true);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: None,
    });
    state.advance_ticks(200);
    let occupied = state
        .front_line_order(source)
        .unwrap()
        .deployment()
        .assignments()
        .iter()
        .map(|a| a.target())
        .collect::<BTreeSet<_>>();
    assert!(occupied.iter().all(|c| !state.occupants_at(*c).is_empty()));
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    for _ in 0..450 {
        state.advance_one_tick();
        assert!(
            occupied
                .iter()
                .all(|c| state
                    .occupants_at(*c)
                    .iter()
                    .any(|id| state.unit(*id).is_some_and(
                        |u| u.faction() == FactionId::SideA && u.is_organised_combat_unit()
                    ))),
            "opened physical gap"
        );
    }
    assert_eq!(
        state
            .reserve_formation(FormationId::new(112))
            .unwrap()
            .owner,
        owner
    );
}

#[test]
fn formation_reserve_manual_member_prevents_whole_group_theft() {
    let (mut state, _, source) = formation_reserve_fixture(FactionId::SideA, true);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: None,
    });
    let id = UnitId::new(1010);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: id,
        destination: MicroHexCoord::new(-9, -9),
    });
    let original = state.order(id).unwrap().clone();
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    assert!(state.reserve_formation(FormationId::new(112)).is_none());
    assert_eq!(state.order(id), Some(&original));
}

#[test]
fn formation_reserve_selects_nested_regiment_without_reparenting() {
    let (mut state, owner, _) = formation_reserve_fixture(FactionId::SideA, false);
    let oob = state.oob.definition().clone();
    state.advance_ticks(450);
    let groups = state
        .command
        .reserves
        .values()
        .filter(|r| r.owner == owner)
        .collect::<Vec<_>>();
    assert!(
        groups.iter().any(|r| r.participants.len() == 3),
        "no whole nested Regiment: {groups:?}"
    );
    assert_eq!(state.oob.definition(), &oob);
}

#[test]
fn formation_reserve_eligible_surplus_has_a_destination() {
    let (mut state, _, source) = formation_reserve_fixture(FactionId::SideA, true);
    state.advance_ticks(450);
    let record = state.defensive_operation(source).unwrap();
    for id in &record.participants {
        if state.defensive_available(record, *id) {
            let duty = state.unit_duty(*id).unwrap();
            assert!(
                duty.destination.is_some(),
                "eligible participant fell through: {id:?} {duty:?}"
            );
        }
    }
}

#[test]
fn formation_reserve_small_target_keeps_fragments_in_one_regiment() {
    let mut state = command_v13_scenario();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = state
        .apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: straight_front(0).into_iter().take(6).collect(),
        })
    else {
        panic!("front");
    };
    let mut twin = state.clone();
    for _ in 0..450 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
    }
    let record = state.defensive_operation(order_id).unwrap();
    assert_eq!(record.reserve_target_power, 18);
    assert_eq!(record.reserves.len(), 2);
    let parents = record
        .reserves
        .keys()
        .map(|id| {
            let leaf = state.oob.battalion_formation_for_unit(*id).unwrap();
            state
                .oob
                .effective_parent(leaf.id(), state.clock.elapsed())
                .unwrap()
                .id()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(parents.len(), 1);
}
