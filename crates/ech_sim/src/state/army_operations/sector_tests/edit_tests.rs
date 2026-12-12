use super::*;

fn edit(state: &mut GameState, order_id: FrontLineOrderId, rows: i32) -> CommandResult {
    issue(
        state,
        GameCommand::ReplaceFrontLineGeometry {
            issuing_faction: SIDE,
            order_id,
            edges: geometry(rows),
        },
    )
}

#[test]
fn army_edit_extends_and_shortens_exact_scopes_preserving_lineage_and_participants() {
    let (mut state, source, arriving) = front(4, true);
    for rows in [5, 4] {
        let before = state.clone();
        let work = state.work_diagnostics();
        assert_eq!(
            state.check_front_line_edit(SIDE, source, &geometry(rows)),
            Ok(())
        );
        assert_eq!(work, state.work_diagnostics());
        assert!(state == before);
        let result = edit(&mut state, source, rows);
        assert!(
            matches!(result, CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { order_id, .. }) if order_id == source),
            "{result:?}"
        );
        check(&state, source);
        let d = state.army_delegation(source).unwrap();
        assert_eq!(d.children, before.army_delegation(source).unwrap().children);
        assert!(!d.children.contains_key(&arriving));
        assert_eq!(
            d.scopes.values().map(Vec::len).sum::<usize>(),
            geometry(rows).len()
        );
        for line in std::iter::once(source).chain(d.children.values().copied()) {
            assert_eq!(
                state.committed_frontage_topology(line).unwrap().primary,
                before.committed_frontage_topology(line).unwrap().primary
            );
            let current = state.front_line_order(line).unwrap();
            let old = before.front_line_order(line).unwrap();
            assert_eq!(
                current.participation_revision(),
                old.participation_revision()
            );
            assert_eq!(current.deployment().unit_ids(), old.deployment().unit_ids());
        }
    }
    continuation(state);
}

#[test]
fn army_edit_keeps_active_objectives_and_execution_history() {
    let (mut state, source, _) = front(4, true);
    let id = plan(&mut state, source, 4);
    assert_eq!(
        issue(
            &mut state,
            GameCommand::SetOffensiveExecution {
                issuing_faction: SIDE,
                plan_id: id,
                action: Action::Execute,
            }
        ),
        CommandResult::OffensivePlan(OffensiveResult::ExecutionChanged(id))
    );
    let before = state.clone();
    let result = edit(&mut state, source, 5);
    assert!(
        matches!(
            result,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
        ),
        "{result:?}"
    );
    check(&state, source);
    assert!(state.offensive_plans().eq(before.offensive_plans()));
    assert_eq!(
        state.army_delegation(source).unwrap().child_objectives,
        before.army_delegation(source).unwrap().child_objectives
    );
    continuation(state);
}

#[test]
fn army_edit_rejects_short_and_independent_child_edits_atomically() {
    let (mut state, source, _) = front(4, true);
    let child = *state
        .army_delegation(source)
        .unwrap()
        .children
        .values()
        .next()
        .unwrap();
    assert_eq!(state.delegating_army_source(child), Some(source));
    for (line, rows, reason) in [
        (source, 1, FrontLineRejection::InsufficientDelegatedScope),
        (child, 5, FrontLineRejection::EditArmyMaster),
    ] {
        let before = state.clone();
        assert_eq!(
            state.check_front_line_edit(SIDE, line, &geometry(rows)),
            Err(reason)
        );
        let result = edit(&mut state, line, rows);
        assert!(state == before);
        assert_eq!(
            result,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(reason))
        );
    }
}

#[test]
fn army_edit_bent_extension_keeps_corps_on_their_existing_contacts() {
    let (mut state, source, _) = front(4, true);
    let bend = MicroHexCoord::new(0, 1);
    state
        .set_control(bend, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.reconcile_pending_front_lines();
    let before = state.army_delegation(source).unwrap().clone();
    let mut edges = geometry(4);
    edges.extend([
        FrontLineEdge::new(MicroHexCoord::new(0, 0), bend, HexDirection::SouthEast),
        FrontLineEdge::new(MicroHexCoord::new(-1, 1), bend, HexDirection::East),
    ]);
    let result = issue(
        &mut state,
        GameCommand::ReplaceFrontLineGeometry {
            issuing_faction: SIDE,
            order_id: source,
            edges,
        },
    );
    assert!(
        matches!(
            result,
            CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
        ),
        "{result:?}"
    );
    check(&state, source);
    let d = state.army_delegation(source).unwrap();
    for (corps, prior) in &before.scopes {
        for edge in prior {
            assert!(
                d.scopes[corps].contains(edge),
                "Reversed canonical order moved {corps:?} off {edge:?}"
            );
        }
    }
    continuation(state);
}

#[test]
fn army_edit_discards_candidate_that_would_open_a_new_critical_gap() {
    let (mut state, source, _) = front(4, true);
    let d = state.army_delegation(source).unwrap();
    let line = d.children[&d.scope_order[0]];
    let roster = state
        .front_line_order(line)
        .unwrap()
        .deployment()
        .unit_ids()
        .to_vec();
    assert!(!roster.is_empty());
    for unit_id in roster {
        issue(
            &mut state,
            GameCommand::ReplaceMovementPlan {
                unit_id,
                destination: MicroHexCoord::new(-1, -1),
            },
        );
        assert!(state.defensive_manual(unit_id));
    }
    state
        .insert_unit(Unit::new(
            UnitId::new(8800),
            FactionId::SideB,
            "Gap pressure",
            MicroHexCoord::new(1, -5),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let before = state.clone();
    assert_eq!(
        state.check_front_line_edit(SIDE, source, &geometry(5)),
        Ok(())
    );
    assert_eq!(
        edit(&mut state, source, 5),
        CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
            FrontLineRejection::UnsafeFrontageChange
        ))
    );
    assert!(state == before);
}
