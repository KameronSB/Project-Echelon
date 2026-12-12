// Opt-in edge samples on the real Free Play map. These bypass screen picking.
// Only the bend and pocket fixtures change territory, on in-memory copies.
mod free_play_matrix {
    use super::*;
    use ech_core::{TerrainClass, imported_map::ImportedMap, imported_rivers::RiverPresence};
    use ech_sim::{
        ArmyFormationResult, CommandResult, FrontLineCommandResult, GameState, RiverCrossingRules,
        RiverCrossings,
    };

    fn command(game: &mut GameState, side: FactionId, army: bool) -> FormationId {
        let base = if side == FactionId::SideA { 100 } else { 200 };
        let [first, second, third, fourth] = [10, 12, 15, 30].map(|n| FormationId::new(base + n));
        let request = if army {
            GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: vec![first, second, third, fourth],
            }
        } else {
            GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: vec![first, second],
            }
        };
        let country = game.unique_country_for_faction(side).unwrap();
        match game.apply_country_command(country, &request).unwrap() {
            CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) => army,
            CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => corps_id,
            result => panic!("Free Play command creation failed {result:?}"),
        }
    }

    fn open_chain(game: &GameState, side: FactionId) -> Vec<FrontLineEdge> {
        let boundary = game.territorial_boundary(side);
        let oriented = boundary
            .edges()
            .iter()
            .map(|&e| (e.physical_edge().unwrap(), e))
            .collect::<BTreeMap<_, _>>();
        army_sectors::verification_frontage(game)
            .iter()
            .map(|e| oriented[&e.physical_edge().unwrap()])
            .collect()
    }

    fn check_delegation(game: &GameState, id: FrontLineOrderId) {
        let master = game.front_line_order(id).unwrap();
        assert!(master.deployment().unit_ids().is_empty());
        let delegation = game.army_delegation(id).unwrap();
        assert_eq!(delegation.children.len(), 2);
        let mut edges = BTreeSet::new();
        for (&corps, &source) in &delegation.children {
            let sector = game.front_line_order(source).unwrap();
            assert_eq!(sector.commanding_formation(), corps);
            for &edge in sector.reference_edges() {
                assert!(edges.insert(edge), "overlapping delegated edge");
            }
            let midpoint = boundary_edge_midpoint(game, sector.reference_edges()[0]);
            let (camera, _, transform) = test_camera(midpoint);
            let cursor = edge_cursor(&camera, &transform, midpoint);
            let mut cache = EffectiveFrontLineCache::default();
            for preferred in [source, id] {
                let hit = ranked_front_line_hit(
                    game,
                    &mut cache,
                    &camera,
                    &transform,
                    cursor,
                    12.,
                    Some(preferred),
                )
                .unwrap();
                assert_eq!(
                    hit.order_id, preferred,
                    "same rail must follow command focus"
                );
            }
            let units = sector.deployment().unit_ids();
            assert!(!units.is_empty());
            for &unit in units {
                let duty = game.unit_duty(unit).unwrap();
                assert_eq!((duty.source, duty.controller), (Some(source), Some(corps)));
            }
        }
        assert_eq!(edges, master.reference_edges().iter().copied().collect());
    }

    fn exercise(
        game: &GameState,
        owner: FormationId,
        name: &str,
        path: &[FrontLineEdge],
        relieved: Option<&GameState>,
    ) {
        use FrontLineAuthoringMode::*;
        let actor = game.oob().formation(owner).unwrap();
        let side = actor.faction();
        let country = game.unique_country_for_faction(side).unwrap();
        let incident = boundary_incidence(game, side);
        let &[start, .., end] = path else {
            panic!("missing test span")
        };
        let canonical = validate_front_line_edges(game, side, path).unwrap();
        for mode in [Automatic, Endpoints, Freehand] {
            let mut tool = FrontLineToolState::default();
            assert!(tool.begin_create(game, owner));
            assert!(tool.draft_action(DraftAction::Mode(mode)));
            tool.begin_boundary_stroke();
            assert!(tool.sample_edge(game, start, &incident));
            if mode == Endpoints {
                tool.finish_boundary_stroke(game, true);
                assert!(!tool.proposal_ready());
                tool.begin_boundary_stroke();
            }
            if mode != Automatic {
                assert!(
                    tool.sample_edge(game, end, &incident),
                    "{}",
                    tool.draft_hint()
                );
            }
            tool.finish_boundary_stroke(game, true);
            assert!(tool.proposal_ready(), "{}", tool.draft_hint());
            let expected = validate_front_line_edges(game, side, &tool.preview).unwrap();
            if mode == Automatic {
                assert!(expected.contains(&start) && (2..=32).contains(&expected.len()));
                if relieved.is_some() {
                    assert_eq!(expected.len(), 5, "keep the six-edge ring open");
                }
            } else {
                assert_eq!(expected, canonical);
            }
            assert!(
                complete_front_line_world_chain(game, &expected, front_line_world_chain).is_some()
            );
            let mut queue = CommandQueue::default();
            if let Some(closed) = relieved {
                let mut stale = tool.clone();
                assert!(stale.confirm_checked(closed, &mut queue).is_err());
                stale.cancel();
                assert!(queue.is_empty() && closed.front_line_orders().next().is_none());
            }
            tool.confirm_checked(game, &mut queue).unwrap();
            let commands = queue.drain();
            let [order] = commands.as_slice() else {
                panic!("expected one confirmation")
            };
            assert!(game.front_line_orders().next().is_none());
            let mut applied = game.clone();
            let result = applied.apply_country_command(country, order).unwrap();
            let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
                result
            else {
                panic!("{name} {side:?} {mode:?} {result:?}");
            };
            let line = applied.front_line_order(order_id).unwrap();
            assert_eq!(line.commanding_formation(), owner);
            assert_eq!(line.reference_edges(), expected);
            if actor.kind() == FormationKind::Army {
                check_delegation(&applied, order_id);
            }
            eprintln!(
                "Free Play {side:?} {:?} {name} {mode:?} · {} edges",
                actor.kind(),
                expected.len()
            );
        }
    }

    #[test]
    #[ignore = "requires the canonical Northern Italy V3 package"]
    fn all_modes_on_both_sides_of_the_free_play_boundary() {
        let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let data = ImportedMap::load(&dir).unwrap();
        let rivers =
            RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1())
                .unwrap();
        let initial = ech_sim::build_northern_italy_free_play(data.map, rivers).unwrap();
        for side in [FactionId::SideA, FactionId::SideB] {
            measure_picking(&initial, side);
            for army in [false, true] {
                let mut game = initial.clone();
                let owner = command(&mut game, side, army);
                let chain = open_chain(&game, side);
                assert!((60..=97).contains(&chain.len()));
                for edge in [chain.first().unwrap(), chain.last().unwrap()] {
                    assert!(
                        edge.friendly()
                            .checked_neighbours()
                            .unwrap()
                            .iter()
                            .any(|&c| game.map().get(c).is_none())
                    );
                }
                exercise(&game, owner, "map edges", &chain, None);
                let river = chain
                    .windows(8)
                    .find(|span| {
                        let seed = span[0];
                        matches!(
                            game.river_crossings()
                                .presence(seed.friendly(), seed.opposing()),
                            RiverPresence::Present { .. }
                        )
                    })
                    .unwrap();
                exercise(&game, owner, "river", river, None);

                let mut bent = game.clone();
                let cell = MicroHexCoord::new(1, 9);
                assert!(bent.occupants_at(cell).is_empty());
                assert!(
                    bent.set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
                        .unwrap()
                );
                let changed = open_chain(&bent, side);
                let bend = changed
                    .windows(8)
                    .find(|span| {
                        let seed = span[0];
                        [seed.friendly(), seed.opposing()].contains(&cell)
                    })
                    .unwrap();
                assert!(
                    bend.iter()
                        .map(|e| e.direction())
                        .collect::<BTreeSet<_>>()
                        .len()
                        >= 3
                );
                exercise(&bent, owner, "bend", bend, None);

                mountain_pocket(game, owner, side);
            }
        }
    }

    fn measure_picking(state: &GameState, side: FactionId) {
        let chain = open_chain(state, side);
        let edge = chain[chain.len() / 2];
        let midpoint = boundary_edge_midpoint(state, edge);
        let (camera, _, transform) = test_camera(midpoint);
        let cursor = edge_cursor(&camera, &transform, midpoint);
        let mut cache = FrontLineStrokeBoundaryCache::default();
        let start = std::time::Instant::now();
        cache.incident_edges(state, side);
        let build = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..1000 {
            cache.incident_edges(state, side);
            let sample = cache
                .bins
                .nearest(&camera, &transform, std::hint::black_box(cursor), 16.);
            assert_eq!(sample, Some(edge));
        }
        eprintln!(
            "Free Play {side:?} boundary {} edges · index {build:?} · 1000 cached picks {:?}",
            chain.len(),
            start.elapsed()
        );
    }

    fn mountain_pocket(mut game: GameState, owner: FormationId, side: FactionId) {
        // Author from the perimeter so the Army can delegate distinct friendly cells.
        let friendly = TerritorialControl::Controlled(side);
        let enemy = match side {
            FactionId::SideA => FactionId::SideB,
            FactionId::SideB => FactionId::SideA,
        };
        let center = game
            .map()
            .iter()
            .filter(|tile| {
                let cell = tile.coordinate();
                tile.terrain() == TerrainClass::Mountains
                    && game.control_at(cell) == Some(friendly)
                    && game.occupants_at(cell).is_empty()
                    && cell
                        .checked_neighbours()
                        .unwrap()
                        .iter()
                        .all(|&c| game.control_at(c) == Some(friendly))
            })
            .max_by_key(|tile| tile.elevation())
            .unwrap()
            .coordinate();
        game.set_control(center, TerritorialControl::Controlled(enemy))
            .unwrap();
        let boundary = game.territorial_boundary(side);
        let ring = center.checked_neighbours().unwrap().map(|cell| {
            *boundary
                .edges()
                .iter()
                .find(|edge| edge.friendly() == cell && edge.opposing() == center)
                .unwrap()
        });
        assert_eq!(
            validate_front_line_edges(&game, side, &ring),
            Err(ech_sim::FrontLineRejection::ClosedLoop)
        );
        let mut relieved = game.clone();
        relieved.set_control(center, friendly).unwrap();
        exercise(&game, owner, "mountain pocket", &ring[..3], Some(&relieved));
    }
}
