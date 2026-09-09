fn central_frontline_chain(state: &ech_sim::GameState) -> Vec<FrontLineEdge> {
    let mut boundary = state
        .territorial_boundary(FactionId::SideA)
        .edges()
        .to_vec();
    boundary.sort_by_key(|edge| (edge.friendly().distance_to(MicroHexCoord::new(0, 0)), *edge));
    let incident = boundary_incidence(state, FactionId::SideA);
    boundary
        .iter()
        .copied()
        .find_map(|start| {
            boundary.iter().copied().find_map(|target| {
                let chain =
                    extend_front_line_stroke(state, FactionId::SideA, &[start], target, &incident)?;
                (chain.len() >= 6).then(|| chain[..6].to_vec())
            })
        })
        .expect("the synthetic map has a central six-edge boundary")
}

#[test]
fn raised_frontline_shared_corners_are_welded_before_sector_splitting() {
    let state = state();
    let edges = central_frontline_chain(&state);
    let raw = edges
        .iter()
        .map(|edge| front_line_world_edge(&state, *edge, 0.0).unwrap())
        .collect::<Vec<_>>();
    let segments = front_line_world_chain(&state, &edges).unwrap();
    let mut saw_vertical_gap = false;
    for index in 1..edges.len() {
        let first = edges[index - 1].physical_edge().unwrap().endpoints();
        let second = edges[index].physical_edge().unwrap().endpoints();
        let shared = first
            .into_iter()
            .find(|endpoint| second.contains(endpoint))
            .unwrap();
        let position = |segment: FrontLineWorldEdge, endpoints: [BoundaryEndpoint; 2]| {
            let (start, end) = segment.world_segment(0.0);
            if endpoints[0] == shared { start } else { end }
        };
        let before = position(raw[index - 1], first);
        let after = position(raw[index], second);
        saw_vertical_gap |= (before.y - after.y).abs() > 0.01;
        assert_eq!(
            position(segments[index - 1], first),
            position(segments[index], second)
        );
        assert!(position(segments[index], second).y >= before.y.max(after.y));
    }
    assert!(
        saw_vertical_gap,
        "fixture must reproduce disconnected independently elevated rails"
    );
    let GeneratedGeometry::NonEmpty(data) = front_line_world_rail_geometry(
        &segments,
        COVERAGE_RAIL_WIDTH,
        COVERAGE_RAIL_CLEARANCE,
        false,
    ) else {
        panic!("valid rail expected")
    };
    assert!(data.is_valid());
    let (edge_vertices, remainder) = data.positions.as_chunks::<24>();
    assert!(remainder.is_empty());
    for (segment, vertices) in segments.iter().zip(edge_vertices) {
        assert_eq!(vertices[0][1], segment.height + COVERAGE_RAIL_CLEARANCE);
        assert_eq!(vertices[2][1], segment.end_height + COVERAGE_RAIL_CLEARANCE);
    }
}

#[test]
fn frontline_geometry_conversion_never_publishes_a_partial_chain() {
    let state = state();
    let mut edges = central_frontline_chain(&state);
    edges.push(FrontLineEdge::new(
        MicroHexCoord::new(1000, 0),
        MicroHexCoord::new(1001, 0),
        HexDirection::East,
    ));
    assert!(front_line_world_chain(&state, &edges).is_none());
    assert_eq!(
        front_line_rail_geometry(
            &state,
            &edges,
            COVERAGE_RAIL_WIDTH,
            COVERAGE_RAIL_CLEARANCE,
            true
        ),
        GeneratedGeometry::Empty
    );
}

#[test]
fn accumulated_frontline_generations_keep_authority_render_hit_and_sector_edges_equal() {
    let mut state = state();
    let reference = central_frontline_chain(&state);
    let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: FormationId::new(102),
        edges: reference.clone(),
    });
    let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
        order_id,
        ..
    }) = result
    else {
        panic!("valid Corps line expected")
    };
    let reference = state
        .front_line_order(order_id)
        .unwrap()
        .reference_edges()
        .to_vec();
    let mut app = render_test_app(state.clone());
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(order_id));
    let mut generations = BTreeSet::new();
    for depth in 0..=6 {
        if depth > 0 {
            let coordinates = state
                .map()
                .iter()
                .filter(|tile| tile.coordinate().q() == depth)
                .map(|tile| tile.coordinate())
                .collect::<Vec<_>>();
            for cell in coordinates {
                state
                    .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
                    .unwrap();
            }
            state.advance_one_tick();
        }
        let effective = state.effective_front_line(order_id);
        let edges = effective
            .edges()
            .expect("successive one-cell advances preserve a valid effective chain");
        assert!(validate_front_line_edges(&state, FactionId::SideA, edges).is_ok());
        assert_eq!(
            edges
                .iter()
                .map(|edge| edge.physical_edge().unwrap())
                .collect::<BTreeSet<_>>()
                .len(),
            edges.len()
        );
        generations.insert(state.front_line_effective_generation(order_id));
        let segments = front_line_world_chain(&state, edges).unwrap();
        app.insert_resource(SimulationResource::new(state.clone()));
        app.update();
        let mut cache = app.world_mut().resource_mut::<EffectiveFrontLineCache>();
        assert_eq!(cache.result(&state, order_id), Some(effective.clone()));
        assert_eq!(
            front_line_hit_world_segments(
                &state,
                &mut cache,
                state.front_line_order(order_id).unwrap()
            ),
            segments
                .iter()
                .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
                .collect::<Vec<_>>()
        );
        let ownership = app.world().resource::<FrontLineLayers>().0[&LayerKind::SideAOwnership]
            .mesh()
            .unwrap();
        let mesh = app
            .world()
            .resource::<Assets<Mesh>>()
            .get(ownership)
            .unwrap();
        let GeneratedGeometry::NonEmpty(expected) = front_line_world_rail_geometry(
            &segments,
            OWNERSHIP_RAIL_WIDTH,
            OWNERSHIP_RAIL_CLEARANCE,
            false,
        ) else {
            panic!("resolved ownership rail expected")
        };
        assert_eq!(
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap(),
            expected.positions.as_slice()
        );
        let partition = state
            .front_line_subordinate_sector_partition_for_effective(order_id, &effective)
            .unwrap()
            .unwrap();
        for edge in edges {
            assert_eq!(
                partition
                    .sectors()
                    .iter()
                    .filter(|sector| partition
                        .positions_for_sector(**sector)
                        .unwrap()
                        .contains(&edge.friendly()))
                    .count(),
                1
            );
        }
        assert!(layer_is_visible(&app, LayerKind::SideAOwnership));
        assert!(!layer_is_visible(
            &app,
            LayerKind::SelectedUnresolvedWarning
        ));
    }
    assert!(
        generations.len() >= 6,
        "advance must exercise repeated committed generations"
    );
    let settled = *app.world().resource::<FrontLineRenderDiagnostics>();
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(
        *app.world().resource::<FrontLineRenderDiagnostics>(),
        settled
    );
    assert_eq!(
        state.front_line_order(order_id).unwrap().reference_edges(),
        reference
    );
}

#[test]
fn movement_capture_pending_generation_shows_only_selectable_authored_intent() {
    let (_, _, reference) = captured_single_edge_fixture();
    let mut state = state();
    let order_id = create_front_line(&mut state, vec![reference]);
    let mover = ech_sim::UnitId::new(990_001);
    state
        .insert_unit(ech_sim::Unit::new(
            mover,
            FactionId::SideA,
            "Projection pending regression",
            reference.friendly(),
            ech_sim::MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: mover,
            destination: reference.opposing(),
        }),
        ech_sim::CommandResult::MovementPlanReplaced { .. }
    ));
    let generation = state.front_line_effective_generation(order_id);
    let mut app = render_test_app(state.clone());
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(order_id));
    app.update();
    assert!(layer_is_visible(&app, LayerKind::SideAOwnership));
    for _ in 0..128 {
        state.advance_one_tick();
        if state.unit(mover).unwrap().position() == reference.opposing() {
            break;
        }
    }
    assert_eq!(state.unit(mover).unwrap().position(), reference.opposing());
    assert_eq!(
        state.control_at(reference.opposing()),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    assert_eq!(state.front_line_effective_generation(order_id), generation);
    assert!(
        state
            .committed_effective_front_line_result(order_id)
            .is_none(),
        "capture occurs after this tick's authoritative projection stage"
    );
    let work = state.work_diagnostics();
    let before = state.clone();
    app.insert_resource(SimulationResource::new(state.clone()));
    app.update();
    for kind in [
        LayerKind::SideAOwnership,
        LayerKind::CorpsSectorEven,
        LayerKind::CorpsSectorOdd,
        LayerKind::SelectedOutline,
        LayerKind::AssignedAligned,
        LayerKind::AssignedMoving,
        LayerKind::AssignedUnavailable,
    ] {
        assert!(
            !layer_is_visible(&app, kind),
            "pending generation cannot publish {kind:?}"
        );
    }
    assert!(layer_is_visible(&app, LayerKind::SelectedUnresolvedWarning));
    assert_eq!(
        app.world()
            .resource::<FrontLineRenderCache>()
            .coverage_levels
            .get(&order_id),
        Some(&None)
    );
    let mut cache = app.world_mut().resource_mut::<EffectiveFrontLineCache>();
    assert_eq!(cache.result(&state, order_id), None);
    assert_eq!(cache.entries[&order_id].stamp.effective_generation, None);
    let segments = front_line_world_chain(&state, &[reference]).unwrap();
    assert_eq!(
        front_line_hit_world_segments(
            &state,
            &mut cache,
            state.front_line_order(order_id).unwrap()
        ),
        segments
            .iter()
            .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
            .collect::<Vec<_>>()
    );
    let (start, end) = segments[0].world_segment(COVERAGE_RAIL_CLEARANCE);
    let centre = (start + end) * 0.5;
    let (camera, _, global) = test_camera(Vec2::new(centre.x, centre.z));
    let cursor = camera.world_to_viewport(&global, centre).unwrap();
    assert_eq!(
        front_line_at_cursor(&state, &mut cache, &camera, &global, cursor, 12.0),
        Some(order_id)
    );
    assert_eq!(
        front_line_responsible_formation(&state, &mut cache, order_id, reference),
        None
    );
    assert!(
        front_line_hover_text(
            &state,
            FrontLineHoverTarget {
                order_id,
                edge: Some(reference),
                responsible_formation: None,
                unresolved_reason: None,
            }
        )
        .unwrap()
        .contains("PENDING")
    );
    assert_eq!(state, before);
    assert_eq!(
        state
            .work_diagnostics()
            .since(work)
            .front_line_projection_queries,
        0
    );
    state.advance_one_tick();
    let committed = state
        .committed_effective_front_line_result(order_id)
        .cloned()
        .unwrap();
    app.insert_resource(SimulationResource::new(state.clone()));
    app.update();
    let mut cache = app.world_mut().resource_mut::<EffectiveFrontLineCache>();
    assert_eq!(cache.result(&state, order_id), Some(committed.clone()));
    assert_eq!(
        cache.entries[&order_id].stamp.effective_generation,
        state.front_line_effective_generation(order_id)
    );
    assert!(
        committed.edges().is_some(),
        "bounded capture must recover a complete resolved chain"
    );
    assert!(layer_is_visible(&app, LayerKind::SideAOwnership));
    assert!(!layer_is_visible(
        &app,
        LayerKind::SelectedUnresolvedWarning
    ));
}

#[test]
fn pending_projection_rebuilds_on_commit_even_when_effective_generation_stays_equal() {
    let mut state = state();
    let reference = central_frontline_chain(&state);
    let order_id = create_front_line(&mut state, reference);
    let generation = state.front_line_effective_generation(order_id);
    let mut cache = EffectiveFrontLineCache::default();
    let committed = cache.result(&state, order_id).unwrap();
    let candidate = state
        .control()
        .find_map(|(cell, control)| {
            if control != TerritorialControl::Controlled(FactionId::SideB) {
                return None;
            }
            let mut probe = state.clone();
            probe
                .set_control(cell, TerritorialControl::Neutral)
                .unwrap();
            if probe
                .committed_effective_front_line_result(order_id)
                .is_some()
            {
                return None;
            }
            probe.advance_one_tick();
            (probe.front_line_effective_generation(order_id) == generation
                && probe.committed_effective_front_line_result(order_id) == Some(&committed))
            .then_some(cell)
        })
        .expect("local hostile-to-neutral change can leave the effective boundary unchanged");
    state
        .set_control(candidate, TerritorialControl::Neutral)
        .unwrap();
    assert_eq!(cache.result(&state, order_id), None);
    let pending_rebuilds = cache.recomputation_count();
    state.advance_one_tick();
    assert_eq!(state.front_line_effective_generation(order_id), generation);
    assert_eq!(cache.result(&state, order_id), Some(committed));
    assert_eq!(cache.recomputation_count(), pending_rebuilds + 1);
}
