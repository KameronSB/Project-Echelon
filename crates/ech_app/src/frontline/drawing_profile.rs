// Included by the frontline test module. Profiles the production pointer system
// via Bevy's input and window resources, including first-use boundary indexing.
// The camera and hover publication are test fixtures; no renderer is timed.
#[test]
#[ignore = "installed V3 assets; before/after rapid pointer timing"]
fn tactical_v11_rapid_drawing_profile() {
    use ech_core::imported_map::ImportedMap;
    use ech_sim::{
        FrozenSimulation, RiverCrossingRules, RiverCrossings, build_northern_italy_free_play,
    };
    use std::{fmt::Write, path::PathBuf, time::Instant};

    let directory = PathBuf::from(
        std::env::var_os("ECH_V3_ASSET_DIR").expect("set installed V3 asset directory"),
    );
    let data = ImportedMap::load(&directory).unwrap();
    assert_eq!(data.metadata["candidate"]["scenario_version"], 3);
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let state = build_northern_italy_free_play(data.map, rivers).unwrap();
    let initial_digest = FrozenSimulation::capture(&state)
        .unwrap()
        .canonical_digest()
        .unwrap();
    let baseline = std::env::var("ECH_TACTICAL_V11_BASELINE").as_deref() == Ok("1");
    let mut results = String::from(
        "initial_authority,viewport_width,viewport_height,side,zoom_span,mode,pointer_samples,initial_update_ns,warm_update_ns,ready,complete_reference,edge_count,draft_revisions,ordered_edges,movement_searches,frontline_projections,offensive_reconsiderations,headquarters_solves\n",
    );
    for (side, owner) in [(FactionId::SideA, 110), (FactionId::SideB, 210)] {
        // Real zigzagged initial contact in installed Northern Italy V3. This
        // known ordered reference is identical for the baseline and candidate.
        let chain: Vec<_> = if side == FactionId::SideA {
            (-6..=1)
                .flat_map(|r| {
                    let own = MicroHexCoord::new(0, r);
                    [
                        FrontLineEdge::new(
                            own,
                            MicroHexCoord::new(1, r - 1),
                            HexDirection::NorthEast,
                        ),
                        FrontLineEdge::new(own, MicroHexCoord::new(1, r), HexDirection::East),
                    ]
                })
                .collect()
        } else {
            (-14..=-7)
                .rev()
                .flat_map(|r| {
                    let own = MicroHexCoord::new(1, r);
                    [
                        FrontLineEdge::new(
                            own,
                            MicroHexCoord::new(0, r + 1),
                            HexDirection::SouthWest,
                        ),
                        FrontLineEdge::new(own, MicroHexCoord::new(0, r), HexDirection::West),
                    ]
                })
                .collect()
        };
        assert!(validate_front_line_edges(&state, side, &chain).is_ok());
        let points = chain
            .iter()
            .map(|&edge| probe_midpoint(&state, edge))
            .collect::<Vec<_>>();
        let centre = (points[0].xz() + points[points.len() - 1].xz()) * 0.5;
        for span in [36., 80.] {
            let (mut camera, transform, global) = test_camera(centre);
            let mut projection = OrthographicProjection {
                near: 0.,
                far: 200.,
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: span,
                },
                ..OrthographicProjection::default_3d()
            };
            projection.update(TEST_VIEWPORT.x as f32, TEST_VIEWPORT.y as f32);
            camera.computed.clip_from_view = projection.get_clip_from_view();
            let positions = points
                .iter()
                .map(|&point| camera.world_to_viewport(&global, point).unwrap())
                .collect::<Vec<_>>();
            let (mut app, window) = input_test_app(state.clone(), camera, transform, global);
            app.init_resource::<ButtonInput<KeyCode>>();
            let last = chain.len() - 1;
            for (mode, indices, ctrl) in [
                ("dense", (0..chain.len()).collect::<Vec<_>>(), false),
                ("sparse", vec![0, 4, 8, 12, last], false),
                ("rapid-two-samples", vec![0, last], false),
                ("ctrl-click", vec![8], true),
            ] {
                let mut times = Vec::new();
                let mut outcomes = Vec::new();
                let work_before = app
                    .world()
                    .resource::<SimulationResource>()
                    .state()
                    .work_diagnostics();
                for iteration in 0..=12 {
                    let mut tool = app.world_mut().resource_mut::<FrontLineToolState>();
                    *tool = FrontLineToolState::default();
                    tool.activate_for_test(FormationId::new(owner), side);
                    app.world_mut()
                        .resource_mut::<ButtonInput<KeyCode>>()
                        .reset_all();
                    if ctrl {
                        app.world_mut()
                            .resource_mut::<ButtonInput<KeyCode>>()
                            .press(KeyCode::ControlLeft);
                    }
                    for (index, &sample) in indices.iter().enumerate() {
                        // Off-centre but within the rendered border's screen neighbourhood.
                        let cursor = positions[sample]
                            + if index > 0 && index + 1 < indices.len() {
                                Vec2::new(2., -2.)
                            } else {
                                Vec2::ZERO
                            };
                        set_test_cursor(&mut app, window, cursor);
                        app.world_mut().resource_mut::<CurrentFrameHover>().0 =
                            Some(chain[sample].friendly());
                        let mut buttons =
                            app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                        buttons.clear();
                        if index == 0 {
                            buttons.press(MouseButton::Left);
                        }
                        let start = Instant::now();
                        app.update();
                        times.push(start.elapsed().as_nanos());
                    }
                    let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                    buttons.clear();
                    buttons.release(MouseButton::Left);
                    let start = Instant::now();
                    app.update();
                    times.push(start.elapsed().as_nanos());
                    let tool = app.world().resource::<FrontLineToolState>();
                    let edges = tool.probe_edges();
                    let complete = edges == chain || edges.iter().rev().eq(chain.iter());
                    let ready = tool.proposal_ready();
                    if !edges.is_empty() && ready {
                        assert!(validate_front_line_edges(&state, side, edges).is_ok());
                    }
                    let outcome = (edges.to_vec(), ready, complete, tool.revision());
                    if iteration == 0 {
                        outcomes.push(outcome);
                    } else {
                        assert_eq!(
                            outcomes[0], outcome,
                            "{side:?}/{span}/{mode} unstable preview"
                        );
                    }
                    if !baseline {
                        if ctrl {
                            assert!(
                                ready && edges.len() >= chain.len() && edges.contains(&chain[8]),
                                "connected auto proposal {side:?}/{span} only {} edges: {}",
                                edges.len(),
                                tool.draft_hint()
                            );
                        } else {
                            assert!(
                                ready && complete,
                                "{side:?}/{span}/{mode} incomplete draft: {} edges: {}",
                                edges.len(),
                                tool.draft_hint()
                            );
                        }
                    }
                    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
                }
                // First stroke starts on a previously untouched indexed cache for
                // the dense case. Keep it visible separately from warmed updates.
                let cold = times.drain(..indices.len() + 1).collect::<Vec<_>>();
                let work = app
                    .world()
                    .resource::<SimulationResource>()
                    .state()
                    .work_diagnostics()
                    .since(work_before);
                assert_eq!(work.movement_searches, 0);
                assert_eq!(work.offensive_plans_reconsidered, 0);
                let (edges, ready, complete, revision) = &outcomes[0];
                let edges_string = edges
                    .iter()
                    .map(|edge| {
                        let own = edge.friendly();
                        let enemy = edge.opposing();
                        format!("{}:{}:{}:{}", own.q(), own.r(), enemy.q(), enemy.r())
                    })
                    .collect::<Vec<_>>()
                    .join("|");
                let ns_string = |values: &[u128]| {
                    values
                        .iter()
                        .map(u128::to_string)
                        .collect::<Vec<_>>()
                        .join("|")
                };
                writeln!(results, "{initial_digest},1280,720,{side:?},{span},{mode},{},{},{},{ready},{complete},{},{revision},{edges_string},{},{},{},{}", indices.len(),ns_string(&cold),ns_string(&times),edges.len(),work.movement_searches,work.front_line_projections,work.offensive_plans_reconsidered,work.headquarters_solves).unwrap();
            }
        }
    }
    let output = PathBuf::from(
        std::env::var_os("ECH_TACTICAL_V11_DRAWING_OUTPUT")
            .expect("set drawing profile CSV output path"),
    );
    std::fs::write(output, results).unwrap();
}
