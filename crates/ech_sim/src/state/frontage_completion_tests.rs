// Completion scenarios use ordinary accepted movement commands and control entry.

#[test]
fn topology_completion_boundary_split_keeps_existing_offensive_primary() {
    let (mut state, id) = v2_fixture(0);
    let source = state.offensive_plan(id).unwrap().source;
    let primary = state.offensive_plan(id).unwrap().source_component;
    v2_posture(&mut state, id, Posture::Cautious);
    execution_command(&mut state, id, ExecutionAction::Execute);
    for unit in [BATTALION_B, UnitId::new(4), UnitId::new(5)] {
        state.defeat_unit(unit);
    }
    state
        .enter_unit_coordinate(
            BATTALION_A,
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
    advance_execution_ticks(&mut state, 3);
    for coordinate in [MicroHexCoord::new(2, 1), MicroHexCoord::new(2, -1)] {
        state
            .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        advance_execution_ticks(&mut state, 1);
    }
    let topology = state.committed_frontage_topology(source).unwrap();
    assert_eq!(topology.primary, primary);
    assert_eq!(state.offensive_plan(id).unwrap().source_component, primary);
    // Both children retain one former endpoint. The shorter rear-facing child
    // must not steal the plan from its still-valid forward primary projection.
    assert_eq!(topology.components.len(), 2);
    assert!(
        topology
            .primary_component()
            .unwrap()
            .edges
            .iter()
            .any(|edge| edge.opposing() == MicroHexCoord::new(2, 0))
    );
    assert!(
        topology
            .components
            .iter()
            .filter(|component| Some(component.id) != primary)
            .flat_map(|component| &component.edges)
            .all(|edge| edge.opposing() != MicroHexCoord::new(2, 0))
    );
    assert_eq!(
        state
            .destination_intent(BATTALION_A)
            .unwrap()
            .current_destination(),
        Some(MicroHexCoord::new(2, 0))
    );
    completion_assert_current(&state, &[source]);
}
fn completion_move(state: &mut GameState, unit: UnitId, target: MicroHexCoord) {
    let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: target,
    });
    for _ in 0..180 {
        state.advance_one_tick();
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        if state.unit(unit).unwrap().position() == target {
            state.advance_one_tick();
            return;
        }
    }
    panic!("movement to {target:?} did not finish: {result:?}");
}

fn completion_move_equal(
    state: &mut GameState,
    equivalent: &mut GameState,
    unit: UnitId,
    target: MicroHexCoord,
) {
    let command = GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: target,
    };
    assert_eq!(
        state.apply_command(&command),
        equivalent.apply_command(&command)
    );
    equivalent.front_line_contact_audits.clear();
    for _ in 0..180 {
        state.advance_one_tick();
        equivalent.advance_one_tick();
        assert_eq!(state, equivalent);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        if state.unit(unit).unwrap().position() == target {
            state.advance_one_tick();
            equivalent.advance_one_tick();
            assert_eq!(state, equivalent);
            return;
        }
    }
    panic!("movement to {target:?} did not finish");
}

fn completion_assert_current(state: &GameState, sources: &[FrontLineOrderId]) {
    for &source in sources {
        assert_eq!(state.validate_frontage_topology(source), Ok(()));
        let topology = state.committed_frontage_topology(source).unwrap();
        assert!(
            topology.unresolved.is_none(),
            "{source}: {:?}",
            topology.unresolved
        );
        assert!(topology.primary_component().is_some());
        assert_contact_audit_complete(state, source);
    }
}

fn completion_assert_settled(state: &mut GameState, sources: &[FrontLineOrderId]) {
    state.advance_ticks(200);
    let before = state.work_diagnostics();
    let assignments = sources
        .iter()
        .map(|&source| {
            state
                .front_line_order(source)
                .unwrap()
                .deployment()
                .assignments()
                .to_vec()
        })
        .collect::<Vec<_>>();
    for _ in 0..200 {
        for &source in sources {
            let _ = state.front_line_contact_audit(source);
            let _ = state.last_committed_frontage_presentation(source);
        }
        state.advance_one_tick();
    }
    assert_eq!(
        state.work_diagnostics().since(before),
        crate::SimulationWorkDiagnostics::default()
    );
    for (&source, expected) in sources.iter().zip(assignments) {
        assert_eq!(
            state
                .front_line_order(source)
                .unwrap()
                .deployment()
                .assignments(),
            expected
        );
    }
    completion_assert_current(state, sources);
}

#[test]
fn topology_completion_large_encirclement_exceeds_authored_length_without_front_loss() {
    let (mut state, source) = topology_fixture();
    let mover = DIVISION_BATTALIONS[0];
    let primary = state.committed_frontage_topology(source).unwrap().primary;
    let plan = match state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: vec![MicroHexCoord::new(11, -1), MicroHexCoord::new(11, 0)],
    }) {
        CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) => id,
        other => panic!("planned offensive rejected: {other:?}"),
    };
    let mut maximum_length = 0;
    let mut equivalent = state.clone();
    let mut destinations = Vec::new();
    destinations.extend((1..=10).map(|q| MicroHexCoord::new(q, -3)));
    destinations.extend((-2..=3).map(|r| MicroHexCoord::new(10, r)));
    destinations.extend((1..=9).rev().map(|q| MicroHexCoord::new(q, 3)));
    for (step, coordinate) in destinations.into_iter().enumerate() {
        completion_move_equal(&mut state, &mut equivalent, mover, coordinate);
        completion_assert_current(&state, &[source]);
        let topology = state.committed_frontage_topology(source).unwrap();
        assert_eq!(topology.primary, primary);
        assert_eq!(
            state.offensive_plan(plan).unwrap().source_component,
            primary
        );
        maximum_length = maximum_length.max(topology.primary_component().unwrap().edges.len());
        let omitted = state
            .front_line_contact_audit(source)
            .map(|a| a.edges.iter().filter(|e| e.omission.is_some()).count());
        println!(
            "B step={step} at={coordinate:?} primary={:?} components={} edges={:?} unresolved={:?} omissions={omitted:?}",
            topology.primary,
            topology.components.len(),
            topology
                .components
                .iter()
                .map(|c| c.edges.len())
                .collect::<Vec<_>>(),
            topology.unresolved
        );
    }
    assert!(maximum_length > straight_front(0).len() * 6);
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components
            .len(),
        2
    );
    println!("B work {:?}", state.work_diagnostics());
    completion_assert_settled(&mut state, &[source]);
}

fn completion_boundary_fixture() -> (GameState, FrontLineOrderId) {
    let mut state = corps_line_state();
    let mut map = MicroHexMap::new();
    for tile in state.map().iter().filter(|tile| tile.coordinate().r() <= 3) {
        map.insert(*tile).unwrap();
    }
    // Scenario construction only: runtime transitions below use ordinary moves.
    state.map = map;
    state.control.retain(|coordinate, _| coordinate.r() <= 3);
    let source = create_corps_front_line(&mut state);
    state.advance_ticks(120);
    (state, source)
}

#[test]
fn topology_completion_boundary_cutoff_has_complete_open_anchored_containment() {
    let (mut state, source) = completion_boundary_fixture();
    let mover = BRIGADE_BATTALIONS[3];
    let primary = state.committed_frontage_topology(source).unwrap().primary;
    let hq = state.unit(CORPS_HEADQUARTERS).unwrap().position();
    let mut equivalent = state.clone();
    for (q, r) in [(1, 1), (2, 1), (2, 2), (2, 3)] {
        completion_move_equal(&mut state, &mut equivalent, mover, MicroHexCoord::new(q, r));
        completion_assert_current(&state, &[source]);
        let topology = state.committed_frontage_topology(source).unwrap();
        let audit = state.front_line_contact_audit(source).unwrap();
        println!(
            "A {q},{r}: primary={:?} components={:?} unresolved={:?}",
            topology.primary,
            topology
                .components
                .iter()
                .map(|c| (c.kind, c.edges.len()))
                .collect::<Vec<_>>(),
            topology.unresolved
        );
        println!(
            "A cutoff omitted {:?}",
            audit
                .edges
                .iter()
                .filter(|e| e.omission.is_some()
                    && e.edge.opposing().q() == 1
                    && e.edge.opposing().r() >= 2)
                .collect::<Vec<_>>()
        );
    }
    let topology = state.committed_frontage_topology(source).unwrap();
    assert_eq!(topology.primary, primary);
    let containment = topology
        .components
        .iter()
        .find(|component| Some(component.id) != primary)
        .unwrap();
    assert_eq!(containment.kind, crate::FrontComponentKind::Open);
    assert_eq!(containment.edges.len(), 8);
    let anchors = containment.boundary_anchors;
    assert!(anchors.iter().all(Option::is_some));
    for (endpoint, anchor) in containment.endpoints().unwrap().into_iter().zip(anchors) {
        let anchor = anchor.unwrap();
        assert_eq!(anchor.endpoint, endpoint);
        assert_eq!(anchor.boundary, crate::FrontSealingBoundary::PlayableMap);
        assert!(anchor.is_valid(state.map()));
        assert!(
            containment
                .edges
                .iter()
                .all(|edge| edge.physical_edge() != Some(anchor.boundary_edge))
        );
    }
    assert!(containment.edges.contains(&FrontLineEdge::new(
        MicroHexCoord::new(2, 3),
        MicroHexCoord::new(1, 3),
        HexDirection::West,
    )));
    let responsible = state.front_line_unit_component(source, mover).unwrap();
    assert!(
        topology
            .component(responsible)
            .unwrap()
            .positions()
            .contains(&MicroHexCoord::new(2, 3))
    );
    let encoded = serde_json::to_string(topology).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::EffectiveFrontageTopology>(&encoded).unwrap(),
        *topology
    );
    println!("A work {:?}", state.work_diagnostics());
    let containment_id = containment.id;
    completion_assert_settled(&mut state, &[source]);
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .component(containment_id)
            .unwrap()
            .boundary_anchors,
        anchors
    );
    assert_eq!(state.unit(CORPS_HEADQUARTERS).unwrap().position(), hq);
}

fn completion_opposing_front(state: &mut GameState) -> FrontLineOrderId {
    let owner = FormationId::new(95_000);
    let headquarters = UnitId::new(95_001);
    state
        .insert_unit(Unit::new_with_role(
            headquarters,
            FactionId::SideB,
            "Completion opposing headquarters",
            MicroHexCoord::new(10, 7),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
    let mut oob = state.oob().definition().clone();
    oob.formations.push(
        FormationRecord::new(
            owner,
            FormationKind::Division,
            FactionId::SideB,
            "Completion opposing capable formation",
            None,
            0,
            None,
            Some(headquarters),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    state.install_order_of_battle(oob).unwrap();
    let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideB,
        commanding_formation: owner,
        edges: straight_front(0)
            .into_iter()
            .map(|edge| {
                FrontLineEdge::new(
                    edge.opposing(),
                    edge.friendly(),
                    match edge.direction() {
                        HexDirection::East => HexDirection::West,
                        HexDirection::NorthEast => HexDirection::SouthWest,
                        other => panic!("unexpected straight-front direction {other:?}"),
                    },
                )
            })
            .collect(),
    });
    match result {
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => order_id,
        other => panic!("opposing source creation failed {other:?}"),
    }
}

#[test]
fn topology_completion_two_sided_large_encirclement_split_reduction_merge_and_settlement() {
    let (mut state, first) = topology_fixture();
    let second = completion_opposing_front(&mut state);
    state.advance_ticks(120);
    let mover = DIVISION_BATTALIONS[0];
    let primary_ids =
        [first, second].map(|source| state.committed_frontage_topology(source).unwrap().primary);
    let mut equivalent = state.clone();
    let mut destinations = Vec::new();
    destinations.extend((1..=10).map(|q| MicroHexCoord::new(q, -3)));
    destinations.extend((-2..=3).map(|r| MicroHexCoord::new(10, r)));
    destinations.extend((1..=9).rev().map(|q| MicroHexCoord::new(q, 3)));
    for coordinate in destinations {
        completion_move_equal(&mut state, &mut equivalent, mover, coordinate);
        completion_assert_current(&state, &[first, second]);
        for (source, primary) in [first, second].into_iter().zip(primary_ids) {
            let topology = state.committed_frontage_topology(source).unwrap();
            assert_eq!(topology.primary, primary);
            println!(
                "two-sided {coordinate:?} source={source} primary={:?} edges={:?} unresolved={:?}",
                topology.primary,
                topology
                    .components
                    .iter()
                    .map(|c| c.edges.len())
                    .collect::<Vec<_>>(),
                topology.unresolved
            );
        }
    }
    for source in [first, second] {
        assert_eq!(
            state
                .committed_frontage_topology(source)
                .unwrap()
                .components
                .len(),
            2
        );
    }
    // Partition the enclosed region through normal movement along the captured
    // rim, then through its middle; neither final component is directly seeded.
    for coordinate in (2..=5)
        .map(|q| MicroHexCoord::new(q, 3))
        .chain((-3..=2).rev().map(|r| MicroHexCoord::new(5, r)))
    {
        completion_move_equal(&mut state, &mut equivalent, mover, coordinate);
        completion_assert_current(&state, &[first, second]);
    }
    for source in [first, second] {
        assert_eq!(
            state
                .committed_frontage_topology(source)
                .unwrap()
                .components
                .len(),
            3
        );
    }
    completion_move_equal(
        &mut state,
        &mut equivalent,
        mover,
        MicroHexCoord::new(4, -2),
    );
    completion_assert_current(&state, &[first, second]);
    let reconnecting_unit = Unit::new(
        UnitId::new(95_002),
        FactionId::SideB,
        "Completion manual reconnection",
        MicroHexCoord::new(4, 1),
        MovementProfile::ProvisionalGround,
    );
    state.insert_unit(reconnecting_unit.clone()).unwrap();
    equivalent.insert_unit(reconnecting_unit).unwrap();
    completion_move_equal(
        &mut state,
        &mut equivalent,
        UnitId::new(95_002),
        MicroHexCoord::new(5, 0),
    );
    completion_assert_current(&state, &[first, second]);
    for (source, primary) in [first, second].into_iter().zip(primary_ids) {
        let topology = state.committed_frontage_topology(source).unwrap();
        assert_eq!(topology.components.len(), 2);
        assert_eq!(topology.primary, primary);
        assert!(
            topology
                .changes
                .iter()
                .any(|change| matches!(change, crate::FrontTopologyChange::Merged { .. }))
        );
    }
    println!(
        "B two-sided split/reduce/merge work {:?}",
        state.work_diagnostics()
    );
    completion_assert_settled(&mut state, &[first, second]);
}

#[test]
fn topology_completion_local_contact_does_not_steal_neighbouring_responsibility() {
    let (mut state, source) = topology_fixture();
    let edges = (5..=7)
        .flat_map(|r| {
            [
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r),
                    HexDirection::East,
                ),
            ]
        })
        .collect();
    let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: BRIGADE,
        edges,
    });
    let neighbour = match result {
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => order_id,
        other => panic!("neighbouring frontage rejected {other:?}"),
    };
    state.advance_ticks(120);
    let original = state
        .committed_frontage_topology(source)
        .unwrap()
        .components
        .clone();
    let neighbour_original = state
        .committed_frontage_topology(neighbour)
        .unwrap()
        .components
        .clone();
    // The Corps participant has manual authority to move, but that does not
    // confer this other authored line's responsibility on its original owner.
    for coordinate in [
        MicroHexCoord::new(-1, 6),
        MicroHexCoord::new(0, 6),
        MicroHexCoord::new(1, 6),
    ] {
        completion_move(&mut state, DIVISION_BATTALIONS[0], coordinate);
    }
    completion_assert_current(&state, &[source, neighbour]);
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components,
        original
    );
    assert_ne!(
        state
            .committed_frontage_topology(neighbour)
            .unwrap()
            .components,
        neighbour_original
    );
    let source_edges: BTreeSet<_> = state
        .committed_frontage_topology(source)
        .unwrap()
        .components
        .iter()
        .flat_map(|c| c.edges.iter().copied())
        .collect();
    assert!(
        state
            .committed_frontage_topology(neighbour)
            .unwrap()
            .components
            .iter()
            .flat_map(|c| &c.edges)
            .all(|edge| !source_edges.contains(edge))
    );
    completion_assert_settled(&mut state, &[source, neighbour]);
}

#[test]
fn topology_completion_changed_frontier_work_is_independent_of_distant_map_size() {
    let (mut local, source) = topology_fixture();
    let mut expanded = corps_line_state();
    // Add 1,000 unrelated scenario cells before creating the order. This is an
    // initial map variant, not a runtime map mutation or a topology shortcut.
    for q in 100..200 {
        for r in 0..10 {
            let coordinate = MicroHexCoord::new(q, r);
            expanded
                .map
                .insert(MicroHexTile::new(
                    coordinate,
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            expanded
                .control
                .insert(coordinate, TerritorialControl::Controlled(FactionId::SideA));
        }
    }
    let expanded_source = create_corps_front_line(&mut expanded);
    expanded.advance_ticks(120);
    let before_local = local.work_diagnostics();
    let before_expanded = expanded.work_diagnostics();
    for coordinate in [
        MicroHexCoord::new(1, -1),
        MicroHexCoord::new(2, -1),
        MicroHexCoord::new(2, 0),
        MicroHexCoord::new(1, 1),
    ] {
        for state in [&mut local, &mut expanded] {
            completion_move(state, DIVISION_BATTALIONS[0], coordinate);
        }
        assert_eq!(
            local.committed_frontage_topology(source),
            expanded.committed_frontage_topology(expanded_source)
        );
    }
    let local_work = local.work_diagnostics().since(before_local);
    let expanded_work = expanded.work_diagnostics().since(before_expanded);
    assert_eq!(
        local_work.front_topology_boundary_edges,
        expanded_work.front_topology_boundary_edges
    );
    assert_eq!(
        local_work.front_topology_rebuilds,
        expanded_work.front_topology_rebuilds
    );
    assert_eq!(
        local_work.front_topology_discoveries,
        expanded_work.front_topology_discoveries
    );
    assert_eq!(
        local_work.front_topology_lineage_comparisons,
        expanded_work.front_topology_lineage_comparisons
    );
    assert_eq!(
        local_work.front_topology_sector_reassignments,
        expanded_work.front_topology_sector_reassignments
    );
    assert!(local_work.front_topology_boundary_edges > 0);
    completion_assert_settled(&mut expanded, &[expanded_source]);
}

#[test]
fn topology_completion_pending_lineage_is_authority_and_never_mutates_display_history() {
    let (mut state, source) = topology_fixture();
    let historical = state
        .last_committed_frontage_presentation(source)
        .unwrap()
        .clone();
    state
        .set_control(
            MicroHexCoord::new(1, 7),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    assert!(!state.front_line_contact_continuations.contains_key(&source));
    assert_eq!(
        state.last_committed_frontage_presentation(source),
        Some(&historical)
    );

    state
        .set_control(
            MicroHexCoord::new(1, 0),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    assert!(state.committed_frontage_topology(source).is_none());
    assert_eq!(
        state.last_committed_frontage_presentation(source),
        Some(&historical)
    );
    let pending = state.front_line_contact_continuations.get(&source).unwrap();
    let encoded = serde_json::to_string(pending).unwrap();
    let restored =
        serde_json::from_str::<crate::frontline::continuation::FrontContactContinuation>(&encoded)
            .unwrap();
    assert_eq!(*pending, restored);
    let mut without_lineage = state.clone();
    without_lineage.front_line_contact_continuations.clear();
    assert_ne!(
        state, without_lineage,
        "pending lineage is authoritative future input"
    );
    state.advance_one_tick();
    assert!(!state.front_line_contact_continuations.contains_key(&source));
    completion_assert_current(&state, &[source]);
}
