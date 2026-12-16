fn boundary_army_with_pocket() -> (GameState, FrontLineOrderId, UnitId, crate::FrontComponentId) {
    // Fresh reduced-width synthetic map, using the original starting control
    // and Country A roster. Once installed all movement is by game commands.
    let template = command_v13_scenario();
    let mut map = MicroHexMap::new();
    for tile in template
        .map()
        .iter()
        .filter(|tile| tile.coordinate().q() <= 3)
    {
        map.insert(*tile).unwrap();
    }
    let mut game = GameState::new(map);
    for (cell, owner) in template.control().filter(|(cell, _)| cell.q() <= 3) {
        game.set_control(cell, owner).unwrap();
    }
    for unit in template.units().filter(|u| u.faction() == FactionId::SideA) {
        game.insert_unit(unit.clone()).unwrap();
    }
    let mut definition = template.oob().definition().clone();
    definition
        .formations
        .retain(|f| f.faction() == FactionId::SideA);
    game.install_order_of_battle(definition).unwrap();
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = game
        .apply_command(&GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [110, 130, 112, 115].map(FormationId::new).to_vec(),
        })
    else {
        panic!("Army")
    };
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = game.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges: straight_front(0),
    })
    else {
        panic!("front")
    };
    let walker = *game
        .effective_operational_manoeuvre_battalion_ids(FormationId::new(140))
        .first()
        .unwrap();
    game.advance_ticks(120);

    let primary = game.committed_frontage_topology(source).unwrap().primary;
    // A Battalion outside both Corps moves round the two empty hostile
    // hexes (1,0) and (1,1). All changes of control follow normal entry.
    for (q, r) in [(0, -1), (1, -1), (2, -1), (2, 0), (2, 1), (1, 2), (2, 1)] {
        boundary_move(&mut game, source, walker, q, r);
    }
    assert_army_partition_complete(&game, source);
    let topology = game.committed_frontage_topology(source).unwrap();
    assert_eq!(topology.primary, primary);
    assert_eq!(topology.components.len(), 2);
    let pocket = game
        .frontage_responsibilities(source)
        .into_iter()
        .find(|r| r.kind == crate::FrontageRole::HostilePocket)
        .unwrap();
    assert_eq!((pocket.edges, pocket.assigned), (10, 0));
    assert_eq!(
        topology.component(pocket.component).unwrap().kind,
        crate::FrontComponentKind::Closed
    );
    for &child in game.army_delegation(source).unwrap().children.values() {
        assert_eq!(
            game.secondary_frontage_contact_cells(child),
            BTreeSet::from([MicroHexCoord::new(1, 0), MicroHexCoord::new(1, 1)])
        );
    }
    (game, source, walker, pocket.component)
}

fn boundary_move(game: &mut GameState, source: FrontLineOrderId, unit_id: UnitId, q: i32, r: i32) {
    let destination = MicroHexCoord::new(q, r);
    let result = game.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id,
        destination,
    });
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?} to {q},{r}"
    );
    for _ in 0..120 {
        game.advance_one_tick();
        if game.unit(unit_id).unwrap().position() == destination {
            break;
        }
    }
    assert_eq!(game.unit(unit_id).unwrap().position(), destination);
    game.advance_one_tick();

    assert_eq!(
        game.control_at(destination),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    game.validate_movement_order_index().unwrap();
    game.validate_frontage_topology(source).unwrap();
    game.validate_combat_indexes().unwrap();
}

#[test]
fn army_boundary_unanchored_open_split_suspends_corps_without_promoting_the_pocket() {
    let (mut game, source, walker, pocket) = boundary_army_with_pocket();
    let topology = game.committed_frontage_topology(source).unwrap().clone();
    let objective_cells = (-3..=3)
        .map(|r| MicroHexCoord::new(3, r))
        .collect::<Vec<_>>();
    let result = game.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: objective_cells.clone(),
    });
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(plan)) = result
    else {
        panic!("{result:?}")
    };
    execution_command(&mut game, plan, ExecutionAction::Execute);
    let active = game.operational_progress(plan).unwrap();
    assert_eq!((active.active_lanes, active.participants), (2, 25));
    let delegated = game.army_delegation(source).unwrap().clone();
    let owners = |game: &GameState| {
        active
            .lanes
            .iter()
            .map(|lane| {
                let child = game.offensive_plan(lane.plan).unwrap();
                let units = child
                    .execution
                    .participants
                    .iter()
                    .map(|p| (p.unit_id, p.responsibility))
                    .collect::<Vec<_>>();
                (child.source, child.source_component, units)
            })
            .collect::<Vec<_>>()
    };
    let roster = owners(&game);
    assert!(
        !roster
            .iter()
            .any(|(_, _, units)| units.iter().any(|(id, _)| *id == walker))
    );

    // Extending the salient to the edge of the map cuts the open contact
    // in two, independently of the already supported pocket.
    assert_eq!(
        game.control_at(MicroHexCoord::new(3, 1)),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    boundary_move(&mut game, source, walker, 3, 1);
    for ticks in [0, 20] {
        game.advance_ticks(ticks);
        let split = game.committed_frontage_topology(source).unwrap();
        assert_eq!(split.generation, topology.generation + 1);
        assert_eq!(split.primary, topology.primary);
        assert_eq!(split.component(pocket), topology.component(pocket));
        assert_eq!(split.components.len(), 3);
        assert!(split.components.iter().any(|c| Some(c.id) != split.primary
            && c.kind == crate::FrontComponentKind::Open
            && c.boundary_anchors.iter().any(Option::is_none)));
        assert_eq!(
            game.army_frontage_audit(source).unwrap().status,
            crate::ArmyFrontageStatus::MultiComponent
        );
        let suspended = game.army_delegation(source).unwrap();
        assert_eq!(suspended.children, delegated.children);
        assert!(suspended.scopes.is_empty());
        assert_eq!(suspended.retained_scopes, delegated.retained_scopes);
        assert_eq!(
            game.offensive_plan(plan).unwrap().objective_cells,
            objective_cells
        );
        assert_eq!(owners(&game), roster);
        let progress = game.operational_progress(plan).unwrap();
        assert_eq!(progress.reason, crate::ProgressReason::SplitFront);
        assert_eq!(
            (progress.active_lanes, progress.routes, progress.engaged),
            (0, 0, 0)
        );
        assert_eq!(progress.lanes.len(), 2);
        for lane in progress.lanes {
            assert_eq!(lane.phase, crate::OffensiveExecutionPhase::Paused);
            assert_eq!(
                lane.block,
                Some(crate::OffensivePlanBlockReason::SourceUnresolved(
                    crate::EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath
                ))
            );
        }
    }
}

#[test]
fn independent_secondary_duty_restores_only_the_proven_primary_until_release() {
    use crate::{FrontageMissionKind, FrontageMissionRequest, FrontageMissionResult};

    let (mut game, source, walker, pocket) = boundary_army_with_pocket();
    let children = game.army_delegation(source).unwrap().children.clone();
    boundary_move(&mut game, source, walker, 3, 1);
    let split = game.committed_frontage_topology(source).unwrap();
    let primary = split.primary;
    let secondary = split
        .components
        .iter()
        .find(|c| Some(c.id) != primary && c.id != pocket)
        .unwrap();
    assert_eq!(
        game.army_frontage_audit(source).unwrap().status,
        crate::ArmyFrontageStatus::MultiComponent
    );
    let request = FrontageMissionRequest {
        source,
        generation: split.generation,
        component: secondary.id,
        owner: FormationId::new(140),
        kind: FrontageMissionKind::HoldSecondary,
    };
    assert!(
        game.preview_frontage_mission(FrontageMissionRequest {
            kind: FrontageMissionKind::Reduce,
            ..request
        })
        .is_err()
    );
    let preview = game.preview_frontage_mission(request).unwrap();
    assert_eq!(preview.edges, secondary.edges);
    let assigned = game.apply_command(&GameCommand::AssignFrontageMission {
        issuing_faction: FactionId::SideA,
        preview: Box::new(preview),
    });
    let CommandResult::FrontageMission(FrontageMissionResult::Assigned(mission)) = assigned else {
        panic!("{assigned:?}");
    };
    game.advance_ticks(10);
    assert_army_partition_complete(&game, source);
    assert_eq!(game.army_delegation(source).unwrap().children, children);
    assert_eq!(
        game.committed_frontage_topology(source).unwrap().primary,
        primary
    );
    let release = game.apply_command(&GameCommand::ReleaseFrontageMission {
        issuing_faction: FactionId::SideA,
        mission,
        expected_revision: game.frontage_mission(mission).unwrap().revision,
    });
    assert_eq!(
        release,
        CommandResult::FrontageMission(FrontageMissionResult::Released(mission))
    );
    assert_eq!(
        game.army_frontage_audit(source).unwrap().status,
        crate::ArmyFrontageStatus::MultiComponent
    );
    assert!(game.army_delegation(source).unwrap().scopes.is_empty());
    assert_eq!(game.army_delegation(source).unwrap().children, children);
}

#[test]
fn army_boundary_ordinary_entry_reduces_and_removes_only_the_hostile_pocket() {
    let (mut game, source, walker, pocket) = boundary_army_with_pocket();
    let primary = game.committed_frontage_topology(source).unwrap().primary;
    let delegated = game.army_delegation(source).unwrap().clone();
    for r in [1, 0] {
        assert_eq!(
            game.control_at(MicroHexCoord::new(1, r)),
            Some(TerritorialControl::Controlled(FactionId::SideB))
        );
        boundary_move(&mut game, source, walker, 1, r);
        let topology = game.committed_frontage_topology(source).unwrap();
        assert_eq!(topology.primary, primary);
        assert_army_partition_complete(&game, source);
        let current = game.army_delegation(source).unwrap();
        assert_eq!(current.children, delegated.children);
        assert_eq!(current.scopes, delegated.scopes);
        let remaining = if r == 1 {
            let smaller = topology.component(pocket).unwrap();
            assert_eq!(smaller.kind, crate::FrontComponentKind::Closed);
            assert_eq!(smaller.edges.len(), 6);
            BTreeSet::from([MicroHexCoord::new(1, 0)])
        } else {
            assert_eq!(topology.components.len(), 1);
            assert!(topology.component(pocket).is_none());
            assert!(
                topology
                    .changes
                    .contains(&crate::FrontTopologyChange::Disappeared(pocket))
            );
            BTreeSet::new()
        };
        for &child in current.children.values() {
            assert_eq!(game.secondary_frontage_contact_cells(child), remaining);
        }
    }
}
