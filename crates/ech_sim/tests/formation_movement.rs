//! Real command openings on the installed Northern Italy V3 package.
use ech_core::imported_map::ImportedMap;
use ech_sim::*;
use std::path::PathBuf;

fn fresh() -> GameState {
    let root = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&root).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

use ech_core::MicroHexCoord;

#[test]
#[ignore = "Northern Italy V3"]
fn runtime_headquarters_follow_new_fronts() {
    let base = fresh();
    for side in [FactionId::SideA, FactionId::SideB] {
        let a = side == FactionId::SideA;
        let country = base.unique_country_for_faction(side).unwrap();
        for army in [false, true] {
            let mut game = base.clone();
            let roots = [110, 130]
                .map(|id| FormationId::new(if a { id } else { id + 100 }))
                .to_vec();
            let command = if army {
                GameCommand::FormArmy {
                    issuing_faction: side,
                    subordinate_formations: roots,
                }
            } else {
                GameCommand::CreateCorps {
                    issuing_faction: side,
                    subordinate_formations: roots,
                }
            };
            let mut nodes = match game.apply_country_command(country, &command).unwrap() {
                CommandResult::ArmyFormation(ArmyFormationResult::Created {
                    army, corps, ..
                }) => [army].into_iter().chain(corps).collect(),
                CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => {
                    vec![corps_id]
                }
                other => panic!("{other:?}"),
            };
            let owner = nodes[0];
            let rows = if a { 11..=14 } else { -14..=-11 };
            let edges = rows
                .flat_map(|r| {
                    if a {
                        let own = MicroHexCoord::new(0, r);
                        [
                            FrontLineEdge::new(
                                own,
                                MicroHexCoord::new(1, r - 1),
                                HexDirection::NorthEast,
                            ),
                            FrontLineEdge::new(own, MicroHexCoord::new(1, r), HexDirection::East),
                        ]
                    } else {
                        let own = MicroHexCoord::new(1, r);
                        [
                            FrontLineEdge::new(own, MicroHexCoord::new(0, r), HexDirection::West),
                            FrontLineEdge::new(
                                own,
                                MicroHexCoord::new(0, r + 1),
                                HexDirection::SouthWest,
                            ),
                        ]
                    }
                })
                .collect();
            let result = game
                .apply_country_command(
                    country,
                    &GameCommand::CreateDefensiveFrontLineOrder {
                        issuing_faction: side,
                        commanding_formation: owner,
                        edges,
                    },
                )
                .unwrap();
            assert!(
                matches!(
                    result,
                    CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
                ),
                "{result:?}"
            );
            nodes.push(FormationId::new(if a { 110 } else { 210 }));
            game.advance_one_tick();
            let diagnostic =
                |game: &GameState, id| game.headquarters_positioning_diagnostic(id).unwrap();
            let start = nodes
                .iter()
                .map(|&id| diagnostic(&game, id))
                .collect::<Vec<_>>();
            for h in &start {
                assert!(!h.current_position_acceptable && h.active_destination_acceptable);
                assert!(
                    matches!(game.order(h.unit_id).unwrap().source(),MovementPlanSource::HeadquartersPositioning{formation_id,..} if formation_id == h.formation_id)
                );
            }
            let mut previous = start.iter().map(|h| h.current_position).collect::<Vec<_>>();
            for _ in 1..384 {
                game.advance_one_tick();
                for (pos, h) in previous.iter_mut().zip(&start) {
                    let next = game.unit(h.unit_id).unwrap().position();
                    assert!(pos.distance_to(next) <= 1);
                    assert!(game.occupants_at(next).contains(&h.unit_id));
                    *pos = next;
                }
            }
            for h in &start {
                let after = diagnostic(&game, h.formation_id);
                assert_eq!(Some(after.current_position), h.active_destination);
                assert_ne!(after.current_position, h.current_position);
                assert!(after.current_position_acceptable);
                assert_eq!(after.decision, HeadquartersPositioningDecision::Stay);
                assert!(after.distance_to_front < h.distance_to_front);
                println!(
                    "{side:?} Army order {army} {:?} {:?} from {:?} to {:?}, distance {:?} to {:?}",
                    h.formation_id,
                    h.unit_id,
                    h.current_position,
                    after.current_position,
                    h.distance_to_front,
                    after.distance_to_front
                );
            }
            game.advance_ticks(24);
            for (h, pos) in start.iter().zip(previous) {
                assert_eq!(game.unit(h.unit_id).unwrap().position(), pos);
            }
        }
    }
}

#[test]
#[ignore = "Northern Italy V3"]
fn march_reviews() {
    use MarchReview::*;
    use RelocationParticipantStatus as Member;
    use RelocationStatus as Status;
    let base = fresh();
    let side = FactionId::SideA;
    let actor = base.unique_country_for_faction(side).unwrap();
    for review in [
        Intact,
        Obstacle,
        Congestion,
        Protected,
        Split,
        Partial,
        Override,
        Transfer,
        Reload,
        Two,
        Headquarters,
    ] {
        let mut g = base.clone();
        let id = g.prepare_march_review(review).unwrap();
        assert_eq!(g.clock().elapsed().value(), review.tick());
        assert!(g.opponent().is_none());
        let first = UnitId::new(1001);
        if review == Headquarters {
            assert!(
                g.headquarters_positioning_diagnostic(id)
                    .unwrap()
                    .active_destination
                    .is_some()
            );
            continue;
        }
        assert_eq!(id, FormationId::new(110));
        if let Some(hq_destination) = review.draft() {
            let request = RelocationRequest {
                issuing_faction: side,
                formation: id,
                hq_destination,
                facing: HexDirection::East,
            };
            let before = g.clone();
            let result = g.preview_formation_march(request);
            assert!(before == g);
            if review == Congestion {
                assert_eq!(g.occupants_at(hq_destination).len(), MAX_UNITS_PER_HEX);
                assert_eq!(
                    result,
                    Err(RelocationRejection::InvalidHeadquartersDestination)
                );
                continue;
            }
            if review == Transfer {
                assert_eq!(
                    g.formation_relocation(id).unwrap().status,
                    Status::Cancelled
                );
                assert_eq!(
                    g.oob()
                        .effective_parent(id, g.clock().elapsed())
                        .unwrap()
                        .kind(),
                    FormationKind::ArmyCorps
                );
                assert!(g.relocation_owner(first).is_none());
            }
            let draft = result.unwrap();
            assert_eq!(draft, g.preview_formation_march(request).unwrap());
            let work = draft.routing_work;
            assert_eq!(work.shared_searches, 1);
            assert_eq!(work.fallback_searches, 0);
            assert_eq!(work.shared_routes, draft.preview.participants.len());
            assert_eq!(draft.preview.areas.len(), 3);
            assert_eq!(draft.excluded.len(), usize::from(review == Protected));
            assert_eq!(draft.preview.participants.len() + draft.excluded.len(), 10);
            for assignment in &draft.preview.participants {
                assert!(
                    assignment
                        .route
                        .path()
                        .windows(2)
                        .all(|step| step[0].distance_to(step[1]) == 1)
                );
                assert!(assignment.route.path().iter().all(|&c| g.control_at(c)
                    == Some(TerritorialControl::Controlled(side))
                    && g.map().get(c).unwrap().is_traversable()));
            }
            println!(
                "{review:?} {work:?} travel ticks {:?}",
                draft
                    .preview
                    .participants
                    .iter()
                    .map(|a| a.route.total_duration().value())
                    .collect::<Vec<_>>()
            );
            if review == Obstacle {
                assert_eq!(
                    g.map().get(hq_destination).unwrap().terrain(),
                    ech_core::TerrainClass::Mountains
                );
            }
            if review == Protected {
                assert_eq!(draft.excluded[0].unit_id, first);
                assert_eq!(
                    draft.excluded[0].reason,
                    RelocationExclusionReason::ManualOrder
                );
            }
            let result = g
                .apply_country_command(
                    actor,
                    &GameCommand::MarchFormation {
                        review: Box::new(draft),
                    },
                )
                .unwrap();
            assert!(matches!(
                result,
                CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
            ));
            if review == Protected {
                assert_eq!(g.order(first), before.order(first));
                assert!(g.relocation_owner(first).is_none());
            }
        }
        let active = g.formation_relocation(id).unwrap();
        let count = |status| {
            active
                .participants
                .iter()
                .filter(|p| p.status == status)
                .count()
        };
        match review {
            Split => {
                println!(
                    "split {} arrived and {} moving",
                    count(Member::Arrived),
                    count(Member::Moving)
                );
                assert!(count(Member::Arrived) > 0 && count(Member::Moving) > 0);
            }
            Partial => assert_eq!(active.status, Status::PartialCompletion),
            Override => {
                assert_eq!(
                    count(Member::Released(RelocationReleaseReason::ManualOrder)),
                    1
                );
                assert_eq!(g.order(first).unwrap().source(), MovementPlanSource::Direct);
                assert!(g.relocation_owner(first).is_none());
            }
            Two => {
                assert_eq!(g.relocation_plans().count(), 2);
                for plan in g.relocation_plans() {
                    for member in &plan.participants {
                        assert_eq!(g.relocation_owner(member.unit_id), Some(plan.id));
                    }
                }
            }
            Reload => assert_eq!(active.status, Status::Moving),
            _ => {}
        }
        let mut replay = base.clone();
        if review.draft().is_none() {
            replay.prepare_march_review(review).unwrap();
            assert!(replay == g);
        }
        g.advance_ticks(384);
        if review.draft().is_none() {
            replay.advance_ticks(384);
            assert!(replay == g);
        }
        for plan in g
            .relocation_plans()
            .filter(|p| p.status != Status::Cancelled)
        {
            let expected = match review {
                Override => Status::Stalled,
                Protected | Partial => Status::PartialCompletion,
                _ => Status::Completed,
            };
            assert_eq!(plan.status, expected, "{review:?} {:?}", plan.participants);
            for member in &plan.participants {
                if g.relocation_owner(member.unit_id) == Some(plan.id) {
                    assert_eq!(member.status, Member::Arrived);
                    assert_eq!(
                        g.unit(member.unit_id).unwrap().position(),
                        member.destination
                    );
                }
            }
        }
        g.validate_movement_order_index().unwrap();
        g.validate_combat_indexes().unwrap();
    }
}
