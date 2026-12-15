//! Sector logic runs on the same unpublished transaction as command transfer.
use super::*;
use crate::{
    ArmyFormationResult, ArmyFrontageStatus, OffensiveExecutionAction as Action, OffensivePlanId,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

const SIDE: FactionId = FactionId::SideA;

mod edit_tests;

#[test]
fn army_partition_contraction_keeps_only_proven_survivors() {
    let (game, source, _) = front(6, true);
    let d = game.army_delegation(source).unwrap();
    let &owner = d.scope_order.last().unwrap();
    let original = army_frontage_groups(&d.scopes[&owner]);
    let last = original.last().unwrap();
    let result = GameState::contracted_scopes(d, std::slice::from_ref(last)).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result.get(&owner), Some(last));
    let mut mixed = last.clone();
    mixed.push(*d.scopes[&d.scope_order[0]].first().unwrap());
    assert!(GameState::contracted_scopes(d, &[mixed]).is_none());
    let unassigned = geometry(30);
    assert!(GameState::contracted_scopes(d, &[unassigned]).is_none());
}

fn geometry(rows: i32) -> Vec<FrontLineEdge> {
    (1 - rows..=0)
        .flat_map(|r| {
            let f = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(f, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(f, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect()
}

fn issue(state: &mut GameState, command: GameCommand) -> CommandResult {
    let owner = state.unique_country_for_faction(SIDE).unwrap();
    state.apply_country_command(owner, &command).unwrap()
}

fn front(rows: i32, two_corps: bool) -> (GameState, FrontLineOrderId, FormationId) {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    let mut state = crate::build_northern_italy_free_play(map, rivers).unwrap();
    let create = |state: &mut GameState, ids: [u32; 2]| {
        let result = issue(
            state,
            GameCommand::CreateCorps {
                issuing_faction: SIDE,
                subordinate_formations: ids.map(FormationId::new).to_vec(),
            },
        );
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("{result:?}")
        };
        corps_id
    };
    let subordinate_formations = if two_corps {
        vec![create(&mut state, [110, 112]), FormationId::new(115)]
    } else {
        [110, 112, 115].map(FormationId::new).to_vec()
    };
    let result = issue(
        &mut state,
        GameCommand::FormArmy {
            issuing_faction: SIDE,
            subordinate_formations,
        },
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result else {
        panic!("{result:?}")
    };
    let arriving = create(&mut state, [130, 140]);
    let edges = geometry(rows);
    let result = issue(
        &mut state,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: army,
            edges,
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    let before = state.army_delegation(source).unwrap().clone();
    let owner = state.unique_country_for_faction(SIDE).unwrap();
    let transfer = state
        .preview_command_transfer(owner, &[arriving], Some(army))
        .unwrap();
    assert!(matches!(
        issue(&mut state, transfer),
        CommandResult::CommandAssignment(crate::CommandAssignmentResult::Transferred { .. })
    ));
    assert_eq!(state.army_delegation(source), Some(&before));
    assert!(state.front_line_order_for_formation(arriving).is_none());
    (state, source, arriving)
}

fn publish(
    state: &mut GameState,
    source: FrontLineOrderId,
    corps: FormationId,
    join: bool,
) -> Result<(), &'static str> {
    let mut candidate = state.clone();
    candidate.amend_army_sector(source, corps, join)?;
    candidate.publish_command_destinations();
    *state = candidate;
    Ok(())
}

fn check(state: &GameState, source: FrontLineOrderId) {
    let d = state.army_delegation(source).unwrap();
    let audit = state.army_frontage_audit(source).unwrap();
    assert_eq!(audit.status, ArmyFrontageStatus::Complete);
    assert_eq!(d.retained_scopes, d.scopes);
    assert_eq!(
        audit
            .sectors
            .iter()
            .flat_map(|s| s.edges.iter().copied())
            .collect::<Vec<_>>(),
        state
            .committed_frontage_topology(source)
            .unwrap()
            .primary_component()
            .unwrap()
            .edges
    );
    assert!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .is_empty()
    );
    let mut units = BTreeSet::new();
    for &line in d.children.values() {
        assert_eq!(state.command.army_by_child_source.get(&line), Some(&source));
        assert_eq!(
            state.defensive_operation(line).unwrap().intent,
            state.defensive_operation(source).unwrap().intent
        );
        for id in state
            .front_line_order(line)
            .unwrap()
            .deployment()
            .unit_ids()
        {
            assert!(units.insert(id));
            assert_eq!(state.front_line_assignment_by_unit.get(id), Some(&line));
        }
    }
}

fn continuation(mut game: GameState) {
    let map = game.map().clone();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    let mut restored = crate::FrozenSimulation::capture(&game)
        .unwrap()
        .restore_with_supply_environment(map, rivers, crate::free_play_supply_config())
        .unwrap();
    assert!(game == restored);
    game.advance_ticks(4);
    restored.advance_ticks(4);
    assert!(game == restored);
}

fn plan(state: &mut GameState, source: FrontLineOrderId, len: i32) -> OffensivePlanId {
    let result = issue(
        state,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SIDE,
            source,
            objective_cells: (1 - len..=0).map(|r| MicroHexCoord::new(2, r)).collect(),
        },
    );
    let CommandResult::OffensivePlan(OffensiveResult::Created(id)) = result else {
        panic!("{result:?}")
    };
    id
}

#[test]
fn army_sector_join_and_release_preserve_master_distant_responsibility_and_save() {
    let (mut state, source, arriving) = front(4, true);
    state.reset_work_diagnostics();
    let before = state.clone();
    let original = before.army_delegation(source).unwrap();
    assert_eq!(original.children.len(), 2);
    publish(&mut state, source, arriving, true).unwrap();
    // Only initial admission and projection of the two changed scopes.
    assert_eq!(state.work_diagnostics().front_line_reconciliations, 3);
    check(&state, source);
    assert_eq!(
        state.front_line_order(source),
        before.front_line_order(source)
    );
    let d = state.army_delegation(source).unwrap();
    assert_eq!(d.children.len(), 3);
    let added = d.children[&arriving];
    for (&id, &line) in &original.children {
        assert_eq!(d.children[&id], line);
    }
    let distant = original
        .scope_order
        .iter()
        .find(|id| original.scopes[id] == d.scopes[id])
        .unwrap();
    let stable = d.children[distant];
    assert_eq!(
        before.front_line_order(stable),
        state.front_line_order(stable)
    );
    assert_eq!(
        before.committed_frontage_topology(stable),
        state.committed_frontage_topology(stable)
    );
    continuation(state.clone());
    state.reset_work_diagnostics();
    publish(&mut state, source, arriving, false).unwrap();
    assert_eq!(state.work_diagnostics().front_line_reconciliations, 1);
    assert_eq!(
        state.front_line_order(source),
        before.front_line_order(source)
    );
    assert_eq!(
        state.army_delegation(source).unwrap().children,
        original.children
    );
    assert!(state.front_line_order(added).is_none());
    assert!(!state.command.army_by_child_source.contains_key(&added));
    assert!(
        !state
            .front_line_assignment_by_unit
            .values()
            .any(|id| *id == added)
    );
    assert!(state.defensive_operation(added).is_none());
    check(&state, source);
    continuation(state);
}

#[test]
fn army_sector_active_join_preserves_every_attack_lane_until_explicit_edit() {
    let (mut state, source, arriving) = front(4, false);
    let id = plan(&mut state, source, 4);
    let execute = |state: &mut GameState, action| {
        assert_eq!(
            issue(
                state,
                GameCommand::SetOffensiveExecution {
                    issuing_faction: SIDE,
                    plan_id: id,
                    action
                }
            ),
            CommandResult::OffensivePlan(OffensiveResult::ExecutionChanged(id))
        )
    };
    execute(&mut state, Action::Execute);
    let before = state.clone();
    let original = before.army_delegation(source).unwrap();
    let first = original.scope_order[0];
    publish(&mut state, source, arriving, true).unwrap();
    check(&state, source);
    let d = state.army_delegation(source).unwrap();
    assert_eq!(d.child_objectives, original.child_objectives);
    assert!(
        state
            .offensive_plan_for_source(d.children[&arriving])
            .is_none()
    );
    assert!(state.offensive_plans().eq(before.offensive_plans()));
    continuation(state.clone());
    let joined = state.clone();
    assert!(
        publish(&mut state, source, first, false)
            .unwrap_err()
            .contains("Cancel execution")
    );
    assert!(joined == state);
    execute(&mut state, Action::Cancel);
    assert_eq!(
        issue(
            &mut state,
            GameCommand::EditOffensivePlan {
                issuing_faction: SIDE,
                plan_id: id,
                objective_cells: (-3..=0).map(|r| MicroHexCoord::new(2, r)).collect()
            }
        ),
        CommandResult::OffensivePlan(OffensiveResult::Edited(id))
    );
    assert!(
        state
            .army_delegation(source)
            .unwrap()
            .child_objectives
            .contains_key(&arriving)
    );
    continuation(state);
}

#[test]
fn army_sector_planned_objective_keeps_surviving_ids_and_restores_width() {
    let (mut state, source, arriving) = front(4, false);
    let parent = plan(&mut state, source, 4);
    let before = state.clone();
    let original = before.army_delegation(source).unwrap();
    publish(&mut state, source, arriving, true).unwrap();
    let d = state.army_delegation(source).unwrap();
    assert_eq!(d.child_objectives.len(), 2);
    assert_eq!(state.offensive_plan(parent), before.offensive_plan(parent));
    let new = d.child_objectives[&arriving];
    assert_eq!(state.offensive_plan(new).unwrap().objective_cells.len(), 2);
    publish(&mut state, source, arriving, false).unwrap();
    assert!(state.offensive_plan(new).is_none());
    assert_eq!(
        state.army_delegation(source).unwrap().child_objectives,
        original.child_objectives
    );
    let remaining = original.child_objectives[&original.scope_order[0]];
    assert_eq!(
        state.offensive_plan(remaining).unwrap().objective_cells,
        state.offensive_plan(parent).unwrap().objective_cells
    );
    continuation(state);
}

#[test]
fn army_sector_rejects_last_child_insufficient_space_and_late_objective_failure_atomically() {
    let (mut state, source, arriving) = front(2, true);
    let before = state.clone();
    assert!(
        publish(&mut state, source, arriving, true)
            .unwrap_err()
            .contains("wide enough")
    );
    assert!(before == state);
    let (mut state, source, arriving) = front(4, false);
    let existing = state.army_delegation(source).unwrap().scope_order[0];
    let before = state.clone();
    assert!(
        publish(&mut state, source, existing, false)
            .unwrap_err()
            .contains("last sector")
    );
    assert!(before == state);
    plan(&mut state, source, 2);
    let before = state.clone();
    assert!(
        publish(&mut state, source, arriving, true)
            .unwrap_err()
            .contains("two cells")
    );
    assert!(before == state);
}

#[test]
fn army_sector_rejects_unresolved_geometry_and_insufficient_replacement_capacity() {
    let (mut state, source, arriving) = front(10, true);
    let largest = *state
        .army_delegation(source)
        .unwrap()
        .scope_order
        .iter()
        .max_by_key(|id| state.operational_summary(**id).unwrap().line_units)
        .unwrap();
    let before = state.clone();
    assert!(
        publish(&mut state, source, largest, false)
            .unwrap_err()
            .contains("cannot cover")
    );
    assert!(state == before);
    state.mark_front_line_pending(source, FrontLineReconcileRequest::full());
    let before = state.clone();
    assert!(
        publish(&mut state, source, arriving, true)
            .unwrap_err()
            .contains("resolved")
    );
    assert!(state == before);
}
