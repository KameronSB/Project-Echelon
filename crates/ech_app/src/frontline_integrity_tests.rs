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
fn contact_audit_open_endpoint_rail_clears_third_incident_raised_tile() {
    let mut map = ech_core::MicroHexMap::new();
    for (q, r, height) in [(0, 0, 0), (1, 0, 0), (1, -1, 220), (0, 1, 0)] {
        map.insert(ech_core::MicroHexTile::new(
            MicroHexCoord::new(q, r),
            ech_core::TerrainClass::Plains,
            ech_core::Elevation::new(height),
            true,
        ))
        .unwrap();
    }
    let state = ech_sim::GameState::new(map);
    let edge = FrontLineEdge::new(
        MicroHexCoord::new(0, 0),
        MicroHexCoord::new(1, 0),
        HexDirection::East,
    );
    let segment = front_line_world_chain(&state, &[edge]).unwrap()[0];
    let GeneratedGeometry::NonEmpty(mesh) = front_line_world_rail_geometry(
        &[segment],
        SELECTED_OUTLINE_WIDTH,
        SELECTED_OUTLINE_CLEARANCE,
        false,
    ) else {
        panic!("rail");
    };
    let raised = micro_hex_center_xz(MicroHexCoord::new(1, -1));
    let under_terrain = mesh
        .positions
        .iter()
        .filter(|p| {
            let local = (Vec2::new(p[0], p[2]) - raised).abs();
            let inside =
                local.y < SQRT_3 * 0.5 - 0.0001 && SQRT_3 * local.x + local.y < SQRT_3 - 0.0001;
            inside && p[1] < 2.2
        })
        .count();
    assert_eq!(
        under_terrain, 0,
        "ownership endpoint join is buried in the third corner tile"
    );
}

fn topology_app_fixture() -> (ech_sim::GameState, FrontLineOrderId) {
    topology_app_fixture_for(FactionId::SideA)
}

fn rectangular_topology_app_fixture(maximum_r: i32) -> (ech_sim::GameState, FrontLineOrderId) {
    let mut map = ech_core::MicroHexMap::new();
    for q in -12..=12 {
        for r in -8..=maximum_r {
            map.insert(ech_core::MicroHexTile::new(
                MicroHexCoord::new(q, r),
                ech_core::TerrainClass::Plains,
                ech_core::Elevation::new((q - r).rem_euclid(3) * 30),
                true,
            ))
            .unwrap();
        }
    }
    let mut state = build_provisional_scenario(map).unwrap();
    let cells: Vec<_> = state.map().iter().map(|tile| tile.coordinate()).collect();
    for cell in cells {
        state
            .set_control(
                cell,
                TerritorialControl::Controlled(if cell.q() <= 0 {
                    FactionId::SideA
                } else {
                    FactionId::SideB
                }),
            )
            .unwrap();
    }
    let edges = (-3..=3)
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
    let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
    let id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: corps,
        edges,
    }) {
        ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) => order_id,
        other => panic!("{other:?}"),
    };
    (state, id)
}

fn boundary_topology_app_fixture() -> (ech_sim::GameState, FrontLineOrderId) {
    let (mut state, id) = rectangular_topology_app_fixture(3);
    for (q, r) in [(1, 1), (2, 1), (2, 2), (2, 3)] {
        state
            .set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        state.advance_one_tick();
    }
    (state, id)
}

#[test]
fn topology_large_encirclement_commits_complete_contact_render_and_hit_generations() {
    let (mut state, id) = rectangular_topology_app_fixture(8);
    let mut app = render_test_app(state.clone());
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(id));
    app.update();
    let initial_primary = state.committed_frontage_topology(id).unwrap().primary;
    let captures: Vec<_> = (1..=10)
        .map(|q| (q, -3))
        .chain((-2..=3).map(|r| (10, r)))
        .chain((1..=9).rev().map(|q| (q, 3)))
        .chain((-3..=2).rev().map(|r| (5, r)))
        .chain([(4, -2)])
        .collect();
    let mut maximum_components = 1;
    for (q, r) in captures {
        state
            .set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        state.advance_one_tick();
        let topology = state.committed_frontage_topology(id).unwrap();
        assert!(
            topology.unresolved.is_none(),
            "capture ({q},{r}): {:?}",
            topology.unresolved
        );
        assert_eq!(topology.primary, initial_primary);
        maximum_components = maximum_components.max(topology.components.len());
        app.insert_resource(SimulationResource::new(state.clone()));
        app.update();
        assert_presented_contact_coverage(&app, id);
        assert!(!layer_is_visible(
            &app,
            LayerKind::SelectedUnresolvedWarning
        ));
    }
    assert!(
        maximum_components >= 3,
        "main and multiple pockets must be rendered"
    );
    state
        .set_control(
            MicroHexCoord::new(5, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state.advance_one_tick();
    app.insert_resource(SimulationResource::new(state.clone()));
    app.update();
    assert_presented_contact_coverage(&app, id);
    assert_eq!(
        state.committed_frontage_topology(id).unwrap().primary,
        initial_primary
    );
}

#[test]
fn topology_boundary_anchored_open_contact_has_exact_render_hit_edges_without_closure() {
    let (state, id) = boundary_topology_app_fixture();
    let topology = state.committed_frontage_topology(id).unwrap();
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
    let component = topology
        .components
        .iter()
        .find(|component| {
            Some(component.id) != topology.primary
                && component.boundary_anchors.iter().all(Option::is_some)
        })
        .expect("cutoff at the playable boundary creates open containment");
    assert_eq!(component.kind, ech_sim::FrontComponentKind::Open);
    let endpoints = component.endpoints().unwrap();
    assert_ne!(endpoints[0], endpoints[1]);
    assert_ne!(component.vertices.first(), component.vertices.last());
    for anchor in component.boundary_anchors.iter().flatten() {
        assert!(endpoints.contains(&anchor.endpoint));
        assert!(
            component
                .edges
                .iter()
                .all(|edge| { edge.physical_edge() != Some(anchor.boundary_edge) }),
            "a sealing edge is not enemy contact"
        );
    }
    let contact: BTreeSet<_> = state
        .territorial_boundary(FactionId::SideA)
        .edges()
        .iter()
        .copied()
        .collect();
    assert!(component.edges.iter().all(|edge| contact.contains(edge)));
    let mut app = render_test_app(state.clone());
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(id));
    app.update();
    assert_presented_contact_coverage(&app, id);
    let mut cache = app.world_mut().resource_mut::<EffectiveFrontLineCache>();
    let hits =
        front_line_hit_world_segments(&state, &mut cache, state.front_line_order(id).unwrap());
    let expected: Vec<_> = topology
        .components
        .iter()
        .flat_map(|component| {
            front_line_world_chain(&state, &component.edges)
                .unwrap()
                .into_iter()
                .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
        })
        .collect();
    assert_eq!(hits, expected);
    assert_eq!(
        hits.len(),
        topology
            .components
            .iter()
            .map(|component| component.edges.len())
            .sum::<usize>()
    );
}

#[test]
fn topology_large_pending_replacement_retains_complete_main_and_secondary_presentation() {
    let (mut state, id) = topology_app_fixture();
    let mut app = render_test_app(state.clone());
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(id));
    app.update();
    let before = state.committed_frontage_topology(id).unwrap().clone();
    let previous_edges = app
        .world()
        .resource::<FrontLineRenderCache>()
        .rendered_edges[&id]
        .clone();
    let previous_world: Vec<_> = app.world().resource::<EffectiveFrontLineCache>().entries[&id]
        .world_edges
        .as_ref()
        .unwrap()
        .iter()
        .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
        .collect();
    for q in 1..=5 {
        for r in -4..=3 {
            if ![(1, 0), (2, -2), (3, 1)].contains(&(q, r)) {
                state
                    .set_control(
                        MicroHexCoord::new(q, r),
                        TerritorialControl::Controlled(FactionId::SideA),
                    )
                    .unwrap();
            }
        }
    }
    assert!(state.committed_frontage_topology(id).is_none());
    let work = state.work_diagnostics();
    app.insert_resource(SimulationResource::new(state.clone()));
    for _ in 0..120 {
        cycle_front_component(
            &mut app.world_mut().resource_mut::<FrontLineToolState>(),
            &state,
            false,
        );
        app.update();
        let cache = app.world().resource::<EffectiveFrontLineCache>();
        assert_eq!(cache.entries[&id].topology.as_ref(), Some(&before));
        assert_eq!(
            cache.entries[&id]
                .world_edges
                .as_ref()
                .unwrap()
                .iter()
                .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
                .collect::<Vec<_>>(),
            previous_world
        );
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .rendered_edges[&id],
            previous_edges
        );
    }
    assert_eq!(*app.world().resource::<SimulationResource>().state(), state);
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        work
    );
    assert_eq!(
        app.world()
            .resource::<EffectiveFrontLineCache>()
            .recomputation_count,
        1
    );
}

fn topology_app_fixture_for(faction: FactionId) -> (ech_sim::GameState, FrontLineOrderId) {
    let mut state = state();
    let coordinates: Vec<_> = state.map().iter().map(|t| t.coordinate()).collect();
    for p in coordinates {
        state
            .set_control(
                p,
                TerritorialControl::Controlled(if p.q() <= 0 {
                    faction
                } else if faction == FactionId::SideA {
                    FactionId::SideB
                } else {
                    FactionId::SideA
                }),
            )
            .unwrap();
    }
    let edges = (-4..=4)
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
    let owner = match state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: faction,
        subordinate_formations: if faction == FactionId::SideA {
            vec![FormationId::new(110), FormationId::new(112)]
        } else {
            vec![FormationId::new(210), FormationId::new(212)]
        },
    }) {
        ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            corps_id,
            ..
        }) => corps_id,
        other => panic!("{other:?}"),
    };
    let id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: faction,
        commanding_formation: owner,
        edges,
    }) {
        ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) => order_id,
        other => panic!("{other:?}"),
    };
    for (q, r) in [(1, -1), (2, -1), (2, 0), (1, 1)] {
        state
            .set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(faction),
            )
            .unwrap();
        state.advance_one_tick();
    }
    assert_eq!(
        state
            .committed_frontage_topology(id)
            .unwrap()
            .components
            .len(),
        2
    );
    (state, id)
}

#[test]
fn topology_all_components_share_render_hit_generation_and_cycles_close_without_endpoint_markers() {
    let (state, id) = topology_app_fixture();
    let topology = state.committed_frontage_topology(id).unwrap();
    let mut app = render_test_app(state.clone());
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(id));
    app.update();
    let cache = app.world().resource::<EffectiveFrontLineCache>();
    let entry = cache.entries.get(&id).unwrap();
    assert_eq!(entry.topology.as_ref(), Some(topology));
    let expected: Vec<_> = topology
        .components
        .iter()
        .flat_map(|c| front_line_world_chain(&state, &c.edges).unwrap())
        .collect();
    assert_eq!(entry.world_edges.as_ref().unwrap().len(), expected.len());
    let cycle = topology
        .components
        .iter()
        .find(|c| c.kind == ech_sim::FrontComponentKind::Closed)
        .unwrap();
    assert!(cycle.endpoints().is_none());
    let world = front_line_world_chain(&state, &cycle.edges).unwrap();
    let mut vertices = BTreeMap::new();
    for (edge, segment) in cycle.edges.iter().zip(&world) {
        for (endpoint, p) in edge
            .physical_edge()
            .unwrap()
            .endpoints()
            .into_iter()
            .zip([segment.start, segment.end])
        {
            vertices.entry(endpoint).or_insert_with(Vec::new).push(p);
        }
    }
    assert!(
        vertices
            .values()
            .all(|points| points.len() == 2 && points[0] == points[1])
    );
    // The normal renderer adds join discs at every shared corner, no special endpoint caps.
    let mut cache = EffectiveFrontLineCache::default();
    let hits =
        front_line_hit_world_segments(&state, &mut cache, state.front_line_order(id).unwrap());
    assert_eq!(
        hits,
        expected
            .iter()
            .map(|s| s.world_segment(COVERAGE_RAIL_CLEARANCE))
            .collect::<Vec<_>>()
    );
    for sector in &topology.sectors {
        for edge in topology
            .component(sector.component)
            .unwrap()
            .edges
            .iter()
            .copied()
            .filter(|e| sector.positions.contains(&e.friendly()))
        {
            assert_eq!(
                front_line_responsible_formation(&state, &mut cache, id, edge),
                Some(sector.formation)
            );
        }
    }
}

fn assert_presented_contact_coverage(app: &App, id: FrontLineOrderId) {
    let state = app.world().resource::<SimulationResource>().state();
    let observation = state.front_line_contact_audit(id).unwrap();
    let entry = &app.world().resource::<EffectiveFrontLineCache>().entries[&id];
    let rendered = &app
        .world()
        .resource::<FrontLineRenderCache>()
        .rendered_edges[&id];
    let rows = contact_audit::compare(observation, Some(entry), rendered);
    let topology = state.committed_frontage_topology(id).unwrap();
    let expected: BTreeSet<_> = topology
        .components
        .iter()
        .flat_map(|c| c.edges.iter().copied())
        .collect();
    assert_eq!(rendered.iter().copied().collect::<BTreeSet<_>>(), expected);
    assert_eq!(
        rows.iter()
            .filter(|r| r.hit)
            .map(|r| r.contact.edge)
            .collect::<BTreeSet<_>>(),
        expected
    );
    assert!(rows.iter().all(|r| r.presentation_omission.is_none()));
    for cycle in topology
        .components
        .iter()
        .filter(|c| c.kind == ech_sim::FrontComponentKind::Closed)
    {
        let world = front_line_world_chain(state, &cycle.edges).unwrap();
        let mut corners = BTreeMap::new();
        for (edge, segment) in cycle.edges.iter().zip(&world) {
            let (a, b) = segment.world_segment(COVERAGE_RAIL_CLEARANCE);
            for (corner, point) in edge
                .physical_edge()
                .unwrap()
                .endpoints()
                .into_iter()
                .zip([a, b])
            {
                corners.entry(corner).or_insert_with(Vec::new).push(point);
            }
        }
        assert!(
            corners
                .values()
                .all(|points| points.len() == 2 && points[0] == points[1])
        );
    }
    let segments = entry.world_edges.as_ref().unwrap();
    let GeneratedGeometry::NonEmpty(expected_mesh) = front_line_world_rail_geometry(
        segments,
        OWNERSHIP_RAIL_WIDTH,
        OWNERSHIP_RAIL_CLEARANCE,
        false,
    ) else {
        panic!("ownership rail");
    };
    let kind = if state.front_line_order(id).unwrap().owning_faction() == FactionId::SideA {
        LayerKind::SideAOwnership
    } else {
        LayerKind::SideBOwnership
    };
    let mesh = app
        .world()
        .resource::<Assets<Mesh>>()
        .get(
            app.world().resource::<FrontLineLayers>().0[&kind]
                .mesh()
                .unwrap(),
        )
        .unwrap();
    assert_eq!(
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap(),
        expected_mesh.positions
    );
}

#[test]
fn contact_audit_both_factions_preserve_render_hit_edges_across_pockets_shoulders_and_merge() {
    for faction in [FactionId::SideA, FactionId::SideB] {
        let (mut state, id) = topology_app_fixture_for(faction);
        let mut twin = state.clone();
        let mut app = render_test_app(state.clone());
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(id));
        app.update();
        assert_presented_contact_coverage(&app, id);
        for (q, r, friendly) in [
            (1, 2, true),
            (2, 2, true),
            (2, 3, true),
            (1, 4, true),
            (2, 0, false),
            (1, 3, true),
        ] {
            for s in [&mut state, &mut twin] {
                let opposite = if faction == FactionId::SideA {
                    FactionId::SideB
                } else {
                    FactionId::SideA
                };
                s.set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(if friendly { faction } else { opposite }),
                )
                .unwrap();
                s.advance_one_tick();
            }
            assert_eq!(state, twin);
            if (q, r) == (1, 4) {
                assert_eq!(
                    state
                        .committed_frontage_topology(id)
                        .unwrap()
                        .components
                        .iter()
                        .filter(|c| c.kind == ech_sim::FrontComponentKind::Closed)
                        .count(),
                    2
                );
            }
            app.insert_resource(SimulationResource::new(state.clone()));
            app.update();
            assert_presented_contact_coverage(&app, id);
        }
        let work = state.work_diagnostics();
        for _ in 0..120 {
            app.update();
            assert_presented_contact_coverage(&app, id);
        }
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );
    }
}

#[test]
fn contact_audit_reports_missing_render_hit_and_historical_generation_separately() {
    let (state, id) = topology_app_fixture();
    let mut app = render_test_app(state.clone());
    app.update();
    let mut entry = app.world().resource::<EffectiveFrontLineCache>().entries[&id].clone();
    let mut rendered = app
        .world()
        .resource::<FrontLineRenderCache>()
        .rendered_edges[&id]
        .clone();
    let audit = state.front_line_contact_audit(id).unwrap();
    let omitted = rendered.pop().unwrap();
    let rows = contact_audit::compare(audit, Some(&entry), &rendered);
    assert_eq!(
        rows.iter()
            .find(|r| r.contact.edge == omitted)
            .unwrap()
            .presentation_omission,
        Some(contact_audit::PresentationOmission::MissingRenderEdge)
    );
    rendered.push(omitted);
    entry.world_edges.as_mut().unwrap().pop();
    let rows = contact_audit::compare(audit, Some(&entry), &rendered);
    assert_eq!(
        rows.iter()
            .find(|r| r.contact.edge == omitted)
            .unwrap()
            .presentation_omission,
        Some(contact_audit::PresentationOmission::MissingHitEdge)
    );
    entry.topology.as_mut().unwrap().generation += 1;
    let rows = contact_audit::compare(audit, Some(&entry), &rendered);
    assert!(
        rows.iter()
            .filter(|r| r.contact.component.is_some())
            .all(|r| r.presentation_omission
                == Some(contact_audit::PresentationOmission::HistoricalGeneration))
    );
}

#[test]
fn contact_audit_f3_observation_pending_highlighting_and_dense_units_do_not_change_authority() {
    let (mut state, id) = topology_app_fixture();
    let mut app = render_test_app(state.clone());
    app.init_resource::<contact_audit::FrontContactPresentationAudit>();
    app.add_systems(
        Update,
        contact_audit::update.after(update_front_line_rendering),
    );
    let readout = app
        .world_mut()
        .spawn((
            crate::operational_ui::DevelopmentReadout,
            Visibility::Visible,
        ))
        .id();
    for kind in [
        LayerKind::AuditLocal,
        LayerKind::AuditCommitted,
        LayerKind::AuditOmitted,
    ] {
        app.world_mut()
            .resource_mut::<FrontLineMaterials>()
            .0
            .insert(kind, Handle::default());
    }
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(id));
    app.update();
    assert_presented_contact_coverage(&app, id);
    assert!(
        !app.world()
            .resource::<contact_audit::FrontContactPresentationAudit>()
            .rows
            .is_empty()
    );
    let geometry = app
        .world()
        .resource::<FrontLineRenderCache>()
        .rendered_edges[&id]
        .clone();
    let components = state
        .committed_frontage_topology(id)
        .unwrap()
        .components
        .clone();
    let cells: BTreeSet<_> = components
        .iter()
        .flat_map(|c| c.edges.iter().map(|e| e.friendly()))
        .collect();
    let mut inserted = 0;
    for (index, p) in cells.into_iter().enumerate() {
        if state
            .insert_unit(ech_sim::Unit::new(
                ech_sim::UnitId::new(990_000 + index as u32),
                FactionId::SideA,
                "Dense contact observation",
                p,
                ech_sim::MovementProfile::ProvisionalGround,
            ))
            .is_ok()
        {
            inserted += 1;
        }
    }
    assert!(inserted >= 6);
    let work = state.work_diagnostics();
    let before = state.clone();
    app.insert_resource(SimulationResource::new(state.clone()));
    app.update();
    assert_eq!(
        app.world()
            .resource::<FrontLineRenderCache>()
            .rendered_edges[&id],
        geometry
    );
    for _ in 0..20 {
        let tool = &mut app.world_mut().resource_mut::<FrontLineToolState>();
        cycle_front_component(tool, &state, false);
        app.update();
    }
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        work
    );
    state
        .set_control(
            MicroHexCoord::new(2, 1),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    let work = state.work_diagnostics();
    app.insert_resource(SimulationResource::new(state.clone()));
    for _ in 0..120 {
        app.update();
    }
    assert!(
        app.world()
            .resource::<contact_audit::FrontContactPresentationAudit>()
            .summary
            .contains("PENDING")
    );
    assert_eq!(
        app.world()
            .resource::<FrontLineRenderCache>()
            .rendered_edges[&id],
        geometry
    );
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        work
    );
    *app.world_mut().get_mut::<Visibility>(readout).unwrap() = Visibility::Hidden;
    app.update();
    assert!(!layer_is_visible(&app, LayerKind::AuditLocal));
    assert!(!layer_is_visible(&app, LayerKind::AuditOmitted));
    assert_eq!(
        app.world()
            .resource::<FrontLineRenderCache>()
            .rendered_edges[&id],
        geometry
    );
}

#[test]
fn topology_paused_pending_and_local_component_highlighting_do_zero_authoritative_work() {
    let (mut state, id) = topology_app_fixture();
    let before = state
        .last_committed_frontage_presentation(id)
        .unwrap()
        .clone();
    state
        .set_control(
            MicroHexCoord::new(2, 1),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    let work = state.work_diagnostics();
    let mut app = render_test_app(state.clone());
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(id));
    for _ in 0..120 {
        {
            let mut tool = app.world_mut().resource_mut::<FrontLineToolState>();
            cycle_front_component(&mut tool, &state, false);
        }
        app.update();
        let cache = app.world().resource::<EffectiveFrontLineCache>();
        assert_eq!(cache.entries[&id].topology.as_ref(), Some(&before));
        assert!(layer_vertex_count(&app, LayerKind::SideAOwnership).unwrap() > 0);
    }
    let observed = app.world().resource::<SimulationResource>().state();
    assert_eq!(*observed, state);
    assert_eq!(observed.work_diagnostics(), work);
    assert_eq!(
        app.world()
            .resource::<EffectiveFrontLineCache>()
            .recomputation_count,
        1
    );
}

#[test]
fn topology_one_failed_component_conversion_retains_whole_previous_snapshot() {
    fn fail_cycle(
        state: &ech_sim::GameState,
        edges: &[FrontLineEdge],
    ) -> Option<Vec<FrontLineWorldEdge>> {
        if edges.len() == 6 {
            None
        } else {
            front_line_world_chain(state, edges)
        }
    }
    let (mut state, id) = topology_app_fixture();
    let mut cache = EffectiveFrontLineCache::default();
    cache.result(&state, id);
    let previous = cache.entries[&id].topology.clone();
    let old_hits =
        front_line_hit_world_segments(&state, &mut cache, state.front_line_order(id).unwrap());
    state
        .set_control(
            MicroHexCoord::new(2, 1),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    state.advance_one_tick();
    cache.result_with_conversion(&state, id, fail_cycle);
    assert_eq!(cache.entries[&id].topology, previous);
    assert_eq!(cache.conversion_failures, 1);
    assert_eq!(
        front_line_hit_world_segments(&state, &mut cache, state.front_line_order(id).unwrap()),
        old_hits
    );
}

#[test]
fn contact_audit_partial_cycle_conversion_cannot_publish_a_missing_seam() {
    fn truncate_cycle(
        state: &ech_sim::GameState,
        edges: &[FrontLineEdge],
    ) -> Option<Vec<FrontLineWorldEdge>> {
        let mut segments = front_line_world_chain(state, edges)?;
        if edges.len() == 6 {
            segments.pop();
        }
        Some(segments)
    }
    let (mut state, id) = topology_app_fixture();
    let mut cache = EffectiveFrontLineCache::default();
    cache.result(&state, id);
    let before = cache.entries[&id].topology.clone();
    let count = cache.entries[&id].world_edges.as_ref().unwrap().len();
    state
        .set_control(
            MicroHexCoord::new(2, 1),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    state.advance_one_tick();
    cache.result_with_conversion(&state, id, truncate_cycle);
    assert_eq!(
        cache.entries[&id].world_edges.as_ref().unwrap().len(),
        count
    );
    assert_eq!(cache.entries[&id].topology, before);
    assert_eq!(cache.conversion_failures, 1);
}

#[test]
fn topology_membership_metadata_refreshes_without_geometry_reconversion() {
    let (mut state, id) = topology_app_fixture();
    let mut cache = EffectiveFrontLineCache::default();
    cache.result(&state, id);
    let count = cache.recomputation_count;
    let result = state.apply_command(&GameCommand::SetFrontLineParticipation {
        issuing_faction: FactionId::SideA,
        order_id: id,
        formation: FormationId::new(110),
        participating: false,
    });
    assert!(matches!(
        result,
        ech_sim::CommandResult::FrontLineOrder(
            ech_sim::FrontLineCommandResult::ParticipationSet { .. }
        )
    ));
    state.advance_one_tick();
    cache.result(&state, id);
    assert_eq!(cache.recomputation_count, count);
    assert_eq!(
        cache.entries[&id]
            .topology
            .as_ref()
            .unwrap()
            .responsibilities,
        state
            .committed_frontage_topology(id)
            .unwrap()
            .responsibilities
    );
}

#[test]
fn paused_pending_frontline_retains_committed_visible_generation() {
    let (mut state, order_id, _) = captured_single_edge_fixture();
    let mut app = render_test_app(state.clone());
    app.init_resource::<crate::offensive::OffensiveTool>()
        .init_resource::<crate::operational_ui::FormationSelection>()
        .add_plugins(crate::diagnostics::WorkDiagnosticsPlugin);
    app.world_mut()
        .resource_mut::<FrontLineToolState>()
        .select_order(Some(order_id));
    app.update();
    let before = layer_vertex_count(&app, LayerKind::SideAOwnership);
    let displayed = app.world().resource::<EffectiveFrontLineCache>().entries[&order_id]
        .presented_result
        .clone();
    let generation = state.front_line_effective_generation(order_id);
    let geometry = front_line_hit_world_segments(
        &state,
        &mut app.world_mut().resource_mut::<EffectiveFrontLineCache>(),
        state.front_line_order(order_id).unwrap(),
    );
    let resolved_work = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .work_diagnostics();
    let resolved_render = *app.world().resource::<FrontLineRenderDiagnostics>();
    for _ in 0..32 {
        app.update();
        assert!(layer_is_visible(&app, LayerKind::SideAOwnership));
        assert_eq!(
            *app.world().resource::<FrontLineRenderDiagnostics>(),
            resolved_render
        );
    }
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        resolved_work
    );
    let edge = state
        .committed_effective_front_line_result(order_id)
        .unwrap()
        .edges()
        .unwrap()[0];
    state
        .set_control(
            edge.opposing(),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    assert!(
        state
            .committed_effective_front_line_result(order_id)
            .is_none()
    );
    let work = state.work_diagnostics();
    app.insert_resource(SimulationResource::new(state.clone()));
    app.update();
    let settled = *app.world().resource::<FrontLineRenderDiagnostics>();
    for frame in 0..64 {
        // Actual F3 readout refresh plus local role/inspection/hover activity.
        for mut visibility in app
            .world_mut()
            .query_filtered::<&mut Visibility, With<crate::operational_ui::DevelopmentReadout>>()
            .iter_mut(app.world_mut())
        {
            *visibility = if frame % 2 == 0 {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
        app.world_mut()
            .resource_mut::<crate::offensive::OffensiveTool>()
            .roles
            .toggle(crate::offensive::RoleFilter::All);
        app.update();
        assert!(
            layer_is_visible(&app, LayerKind::SideAOwnership),
            "pending projection erased the committed rail while paused"
        );
        assert_eq!(layer_vertex_count(&app, LayerKind::SideAOwnership), before);
        let mut cache = app.world_mut().resource_mut::<EffectiveFrontLineCache>();
        assert_eq!(cache.displayed_result(&state, order_id), displayed);
        assert_eq!(
            cache.entries[&order_id]
                .presented_stamp
                .effective_generation,
            generation
        );
        assert_eq!(
            front_line_hit_world_segments(
                &state,
                &mut cache,
                state.front_line_order(order_id).unwrap()
            ),
            geometry
        );
        let centre = (geometry[0].0 + geometry[0].1) * 0.5;
        let (camera, _, global) = test_camera(Vec2::new(centre.x + (frame % 3) as f32, centre.z));
        let cursor = camera.world_to_viewport(&global, centre).unwrap();
        assert_eq!(
            front_line_at_cursor(&state, &mut cache, &camera, &global, cursor, 12.),
            Some(order_id)
        );
    }
    assert_eq!(
        *app.world().resource::<FrontLineRenderDiagnostics>(),
        settled
    );
    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        work
    );
}

#[test]
fn failed_replacement_conversion_retains_complete_render_and_hit_snapshot() {
    let (mut state, order_id, _) = captured_single_edge_fixture();
    let mut cache = EffectiveFrontLineCache::default();
    let old = cache.displayed_result(&state, order_id).unwrap();
    let stamp = cache.entries[&order_id].presented_stamp;
    let hits = front_line_hit_world_segments(
        &state,
        &mut cache,
        state.front_line_order(order_id).unwrap(),
    );
    let edge = old.edges().unwrap()[0];
    state
        .set_control(
            edge.opposing(),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    state.advance_one_tick();
    assert_ne!(
        state.front_line_effective_generation(order_id),
        stamp.effective_generation
    );
    let work = state.work_diagnostics();
    assert!(
        cache
            .result_with_conversion(&state, order_id, |_, _| None)
            .is_some()
    );
    assert_eq!(cache.conversion_failures, 1);
    assert_eq!(cache.entries[&order_id].presented_stamp, stamp);
    assert_eq!(cache.displayed_result(&state, order_id), Some(old));
    assert_eq!(
        front_line_hit_world_segments(
            &state,
            &mut cache,
            state.front_line_order(order_id).unwrap()
        ),
        hits
    );
    assert_eq!(state.work_diagnostics(), work);
}

#[test]
fn cold_pending_cache_recovers_last_committed_geometry_without_projecting() {
    let (mut state, order_id, _) = captured_single_edge_fixture();
    let committed = state
        .committed_effective_front_line_result(order_id)
        .unwrap()
        .clone();
    let edge = committed.edges().unwrap()[0];
    state
        .set_control(
            edge.opposing(),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    let before = state.clone();
    let work = state.work_diagnostics();
    let mut cache = EffectiveFrontLineCache::default();
    assert_eq!(cache.result(&state, order_id), None);
    assert_eq!(cache.displayed_result(&state, order_id), Some(committed));
    assert_eq!(state, before);
    assert_eq!(
        state
            .work_diagnostics()
            .since(work)
            .front_line_projection_queries,
        0
    );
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
    let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
    let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: corps,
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
        assert_eq!(state.validate_frontage_topology(order_id), Ok(()));
        let segments: Vec<_> = state
            .committed_frontage_topology(order_id)
            .unwrap()
            .components
            .iter()
            .flat_map(|component| front_line_world_chain(&state, &component.edges).unwrap())
            .collect();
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
fn movement_capture_pending_retains_effective_presentation_until_atomic_commit() {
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
    for kind in [LayerKind::SideAOwnership, LayerKind::SelectedOutline] {
        assert!(layer_is_visible(&app, kind), "pending must retain {kind:?}");
    }
    assert!(!layer_is_visible(
        &app,
        LayerKind::SelectedUnresolvedWarning
    ));
    let mut cache = app.world_mut().resource_mut::<EffectiveFrontLineCache>();
    assert_eq!(cache.result(&state, order_id), None);
    assert_eq!(cache.entries[&order_id].stamp.effective_generation, None);
    assert_eq!(
        cache.entries[&order_id]
            .presented_stamp
            .effective_generation,
        generation
    );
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
