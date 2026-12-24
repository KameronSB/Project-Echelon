use super::*;
use ech_core::{Elevation, MicroHexTile, TerrainClass};

fn hierarchy(faction: FactionId) -> GameState {
    let anchor = MicroHexCoord::new(0, 0);
    let mut map = MicroHexMap::new();
    for cell in anchor.checked_within_radius(22).unwrap() {
        let terrain = if cell.q() % 4 == 0 {
            TerrainClass::Hills
        } else {
            TerrainClass::Plains
        };
        map.insert(MicroHexTile::new(cell, terrain, Elevation::new(0), true))
            .unwrap();
    }
    let cells = map.iter().map(|tile| tile.coordinate()).collect::<Vec<_>>();
    let mut state = GameState::new(map);
    for cell in cells {
        state
            .set_control(cell, TerritorialControl::Controlled(faction))
            .unwrap();
    }
    let mut formations = Vec::new();
    let f = FormationId::new;
    for (id, parent, kind, physical) in [
        (1, None, FormationKind::ArmyGroup, false),
        (2, Some(1), FormationKind::Army, true),
        (3, Some(2), FormationKind::ArmyCorps, true),
        (4, Some(2), FormationKind::ArmyCorps, true),
        (5, Some(3), FormationKind::Division, true),
        (6, Some(4), FormationKind::Division, true),
        (7, Some(5), FormationKind::Brigade, true),
        (8, Some(6), FormationKind::Brigade, true),
        (9, Some(7), FormationKind::Regiment, false),
        (10, Some(7), FormationKind::Regiment, false),
        (11, Some(8), FormationKind::Regiment, false),
        (12, Some(8), FormationKind::Regiment, false),
    ] {
        let hq = physical.then(|| UnitId::new(100 + id));
        if let Some(hq) = hq {
            state
                .insert_unit(Unit::new_with_role(
                    hq,
                    faction,
                    "HQ",
                    MicroHexCoord::new(-10, id as i32 - 5),
                    MovementProfile::ProvisionalGround,
                    UnitRole::Headquarters,
                ))
                .unwrap();
        }
        let capabilities = if physical || kind == FormationKind::ArmyGroup {
            FormationCapabilities::INDEPENDENTLY_COMMANDABLE
        } else {
            FormationCapabilities::ORGANIC
        };
        formations.push(
            FormationRecord::new(
                f(id),
                kind,
                faction,
                "Command",
                parent.map(f),
                id as u16,
                None,
                hq,
                true,
            )
            .with_capabilities(capabilities),
        );
    }
    for regiment in 9..=12 {
        for slot in 0..3 {
            let id = regiment * 10 + slot;
            let unit = UnitId::new(300 + id);
            state
                .insert_unit(Unit::new(
                    unit,
                    faction,
                    "Battalion",
                    MicroHexCoord::new(-9 + slot as i32, regiment as i32 - 10),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            formations.push(FormationRecord::new(
                f(id),
                FormationKind::BattalionFormation,
                faction,
                "Leaf",
                Some(f(regiment)),
                slot as u16,
                Some(unit),
                None,
                true,
            ));
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: crate::OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .unwrap();
    state
}

fn scoped_roster(
    state: &GameState,
    formation: FormationId,
) -> (Option<UnitId>, BTreeMap<UnitId, FormationId>) {
    let headquarters = state.oob.formation(formation).unwrap().hq_unit();
    let mut eligible = state
        .oob
        .effective_descendant_unit_ids(formation, state.clock.elapsed())
        .into_iter()
        .map(|unit| (unit, formation))
        .collect::<BTreeMap<_, _>>();
    let mut pending = vec![formation];
    while let Some(member) = pending.pop() {
        let record = state.oob.formation(member).unwrap();
        if let Some(id) = record.hq_unit() {
            eligible.insert(id, formation);
        }
        pending.extend(
            state
                .oob
                .effective_children(member, state.clock.elapsed())
                .into_iter()
                .map(FormationRecord::id),
        );
    }
    (headquarters, eligible)
}

#[test]
fn all_echelons_allocate_exact_effective_cohorts_without_inventing_hqs() {
    for faction in [FactionId::SideA, FactionId::SideB] {
        let state = hierarchy(faction);
        let before = state.clone();
        for root in [1, 2, 3, 5, 7, 9] {
            let formation = FormationId::new(root);
            let (headquarters, eligible) = scoped_roster(&state, formation);
            let request = RelocationRequest {
                issuing_faction: faction,
                formation,
                hq_destination: MicroHexCoord::new(0, 0),
                facing: HexDirection::East,
            };
            let deployment = state
                .plan_player_march_deployment(request, headquarters, &eligible, &BTreeMap::new())
                .unwrap();
            assert!(
                deployment.excluded.is_empty(),
                "{root}: {:?}",
                deployment.excluded
            );
            assert_eq!(deployment.participants.len(), eligible.len());
            let assigned = deployment
                .participants
                .iter()
                .map(|p| p.destination)
                .collect::<BTreeSet<_>>();
            assert_eq!(assigned.len(), deployment.participants.len());
            if let Some(hq) = headquarters {
                assert_eq!(
                    deployment
                        .participants
                        .iter()
                        .find(|p| p.unit_id == hq)
                        .unwrap()
                        .destination,
                    request.hq_destination
                );
            }
            for assignment in &deployment.participants {
                let unit = state.unit(assignment.unit_id).unwrap();
                if unit.role() == UnitRole::Battalion {
                    assert_eq!(
                        state
                            .oob
                            .effective_parent(
                                state
                                    .oob
                                    .battalion_formation_for_unit(unit.id())
                                    .unwrap()
                                    .id(),
                                state.clock.elapsed()
                            )
                            .unwrap()
                            .id(),
                        assignment.formation
                    );
                } else {
                    assert_eq!(
                        state.oob.hq_formation_for_unit(unit.id()).unwrap().id(),
                        assignment.formation
                    );
                }
                assert!(
                    assignment
                        .route
                        .path()
                        .windows(2)
                        .all(|edge| edge[0].distance_to(edge[1]) == 1)
                );
                assert!(
                    assignment
                        .route
                        .path()
                        .iter()
                        .all(|&cell| state.control_at(cell)
                            == Some(TerritorialControl::Controlled(faction)))
                );
            }
            assert_eq!(deployment.routing_work.shared_searches, 1);
        }
        assert_eq!(state, before);
    }
}

#[test]
fn redeployment_reuses_effective_nested_areas_and_queues_projected_origins() {
    for faction in [FactionId::SideA, FactionId::SideB] {
        let state = hierarchy(faction);
        let before = state.clone();
        for root in [1, 2, 3, 5, 7, 9] {
            let formation = FormationId::new(root);
            let (hq, eligible) = scoped_roster(&state, formation);
            let target = MicroHexCoord::new(8, 0);
            let origins = eligible
                .keys()
                .map(|&id| (id, state.unit(id).unwrap().position()))
                .collect::<BTreeMap<_, _>>();
            let routes = state.redeployment_routes(&origins, target, faction);
            assert_eq!(routes.len(), eligible.len());
            let mut destinations = BTreeSet::new();
            for (&id, route) in &routes {
                let path = route.as_ref().unwrap().path();
                assert_eq!(path.first(), origins.get(&id));
                assert!(path.len() > 1);
                assert!(
                    path.windows(2)
                        .all(|edge| edge[0].distance_to(edge[1]) == 1)
                );
                assert!(destinations.insert(*path.last().unwrap()));
                if Some(id) == hq {
                    assert_eq!(path.last(), Some(&target));
                }
            }
            assert_eq!(routes, state.redeployment_routes(&origins, target, faction));
            let queued = routes
                .into_iter()
                .map(|(id, route)| (id, *route.unwrap().path().last().unwrap()))
                .collect::<BTreeMap<_, _>>();
            for (id, route) in
                state.redeployment_routes(&queued, MicroHexCoord::new(0, -10), faction)
            {
                assert_eq!(route.unwrap().path().first(), queued.get(&id));
            }
        }
        assert_eq!(state, before);
    }
}

#[test]
fn redeployment_shares_a_long_friendly_detour_and_rejects_disconnection() {
    let c = MicroHexCoord::new;
    let faction = FactionId::SideA;
    let cells = (-2..=2)
        .flat_map(|q| (0..=70).map(move |r| c(q, r)))
        .filter(|cell| cell.q() != 0 || cell.r() == 70)
        .collect::<Vec<_>>();
    let mut map = MicroHexMap::new();
    for &cell in &cells {
        map.insert(MicroHexTile::new(
            cell,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut state = GameState::new(map);
    for cell in cells {
        state
            .set_control(cell, TerritorialControl::Controlled(faction))
            .unwrap();
    }
    let mut origins = BTreeMap::new();
    for n in 0..10 {
        let id = UnitId::new(n);
        let start = c(-2, n as i32);
        state
            .insert_unit(Unit::new(
                id,
                faction,
                "Detached",
                start,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        origins.insert(id, start);
    }
    let target = c(2, 0);
    state.reset_work_diagnostics();
    let routes = state.redeployment_routes(&origins, target, faction);
    assert_eq!(routes.len(), origins.len());
    for route in routes.values() {
        let path = route.as_ref().unwrap().path();
        assert!(path.contains(&c(0, 70)));
        assert!(path.len() > 100);
    }
    assert_eq!(
        state.work_diagnostics().movement_searches,
        2,
        "one shared approach and one local tree"
    );
    let id = UnitId::new(0);
    let one = BTreeMap::from([(id, c(-2, 0))]);
    assert_eq!(
        state.redeployment_routes(&one, target, faction)[&id]
            .as_ref()
            .unwrap()
            .path()
            .last(),
        Some(&target)
    );
    state
        .set_control(c(0, 70), TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.reset_work_diagnostics();
    assert!(
        state
            .redeployment_routes(&origins, target, faction)
            .values()
            .all(|r| r == &Err(GroupUnitFailureReason::NoRoute))
    );
    assert_eq!(state.work_diagnostics().movement_searches, 1);
    assert!(state.work_diagnostics().movement_nodes_visited <= state.map().len() as u64);
}

#[test]
fn redeployment_respects_inbound_slots_and_mixed_parentless_units() {
    let faction = FactionId::SideA;
    let mut state = hierarchy(faction);
    let target = MicroHexCoord::new(8, 0);
    let detached = UnitId::new(999);
    for n in 996..=999 {
        let position = if n == 999 {
            MicroHexCoord::new(-9, 0)
        } else {
            target
        };
        state
            .insert_unit(Unit::new(
                UnitId::new(n),
                faction,
                "Detached",
                position,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    let reserving = UnitId::new(390);
    let other = UnitId::new(391);
    let answer = state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: reserving,
        destination: target,
    });
    assert!(matches!(answer, CommandResult::MovementPlanReplaced { .. }));
    let before = state.clone();
    let roster = |ids: &[UnitId]| {
        ids.iter()
            .map(|&id| (id, state.unit(id).unwrap().position()))
            .collect::<BTreeMap<_, _>>()
    };
    let direct = state.redeployment_routes(&roster(&[other]), target, faction);
    assert_eq!(
        direct[&other],
        Err(GroupUnitFailureReason::NoAvailableStackSlot)
    );
    let replacement = state.redeployment_routes(&roster(&[reserving]), target, faction);
    assert_eq!(
        replacement[&reserving].as_ref().unwrap().path().last(),
        Some(&target)
    );

    let mixed = state.redeployment_routes(&roster(&[other, detached]), target, faction);
    assert_eq!(
        mixed,
        state.redeployment_routes(&roster(&[detached, other]), target, faction)
    );
    let slots = mixed
        .values()
        .map(|route| *route.as_ref().unwrap().path().last().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(slots.len(), 2);
    assert!(!slots.contains(&target));
    assert_eq!(state, before);
}

#[test]
fn threatened_assembly_keeps_physical_headquarters_behind_and_routes_friendly() {
    let faction = FactionId::SideA;
    let mut state = hierarchy(faction);
    for cell in state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .filter(|cell| cell.q() >= 2)
        .collect::<Vec<_>>()
    {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    let formation = FormationId::new(5);
    let (headquarters, eligible) = scoped_roster(&state, formation);
    let request = RelocationRequest {
        issuing_faction: faction,
        formation,
        hq_destination: MicroHexCoord::new(0, 0),
        facing: HexDirection::East,
    };
    let deployment = state
        .plan_player_march_deployment(request, headquarters, &eligible, &BTreeMap::new())
        .unwrap();
    assert!(deployment.excluded.is_empty(), "{:?}", deployment.excluded);
    let root = deployment
        .participants
        .iter()
        .find(|p| Some(p.unit_id) == headquarters)
        .unwrap();
    assert!(projection(request.hq_destination, root.destination, HexDirection::East) <= 0);
    assert!(
        deployment
            .participants
            .iter()
            .all(|p| p.destination.q() < 2)
    );
    assert_eq!(
        state.automatic_march_facing(formation, faction, request.hq_destination, false),
        Ok(HexDirection::East)
    );
}

#[test]
fn orientation_uses_travel_and_keeps_retained_direction_at_repeated_target() {
    let origin = MicroHexCoord::new(-11, -7);
    let target = MicroHexCoord::new(-4, -7);
    assert_eq!(direction_towards(origin, target, None), HexDirection::East);
    assert_eq!(
        direction_towards(target, target, Some(HexDirection::NorthWest)),
        HexDirection::NorthWest
    );
    assert_eq!(
        direction_towards(target, origin, Some(HexDirection::East)),
        HexDirection::West
    );
}

#[test]
fn large_command_layout_uses_bounded_shared_routes_and_all_available_members() {
    let faction = FactionId::SideA;
    let anchor = MicroHexCoord::new(10, 0);
    let mut map = MicroHexMap::new();
    for cell in MicroHexCoord::new(0, 0).checked_within_radius(58).unwrap() {
        map.insert(MicroHexTile::new(
            cell,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let cells = map.iter().map(|tile| tile.coordinate()).collect::<Vec<_>>();
    let mut state = GameState::new(map);
    for cell in cells {
        state
            .set_control(cell, TerritorialControl::Controlled(faction))
            .unwrap();
    }
    let f = FormationId::new;
    let root = f(1);
    let mut formations = vec![
        FormationRecord::new(
            root,
            FormationKind::Army,
            faction,
            "Army",
            None,
            0,
            None,
            None,
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    ];
    let divisions = ((RELOCATION_MAX_GROUPS - 4) / 4).min(25) as u32;
    let corps_count = divisions.div_ceil(5);
    let mut next_unit = 1;
    let mut make_unit = |state: &mut GameState, role| {
        let id = UnitId::new(next_unit);
        let position =
            MicroHexCoord::new(-35 + (next_unit % 20) as i32, -10 + (next_unit / 20) as i32);
        next_unit += 1;
        state
            .insert_unit(Unit::new_with_role(
                id,
                faction,
                "Member",
                position,
                MovementProfile::ProvisionalGround,
                role,
            ))
            .unwrap();
        id
    };
    for corps in 0..corps_count {
        let id = f(2 + corps);
        formations.push(
            FormationRecord::new(
                id,
                FormationKind::ArmyCorps,
                faction,
                "Corps",
                Some(root),
                corps as u16,
                None,
                Some(make_unit(&mut state, UnitRole::Headquarters)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
    }
    for division in 0..divisions {
        let id = f(100 + division);
        formations.push(
            FormationRecord::new(
                id,
                FormationKind::Division,
                faction,
                "Division",
                Some(f(2 + division / 5)),
                division as u16,
                None,
                Some(make_unit(&mut state, UnitRole::Headquarters)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for slot in 0..3 {
            let regiment = 1000 + division * 3 + slot;
            formations.push(FormationRecord::new(
                f(regiment),
                FormationKind::Regiment,
                faction,
                "Regiment",
                Some(id),
                slot as u16,
                None,
                None,
                true,
            ));
            for member in 0..6 {
                formations.push(FormationRecord::new(
                    f(10000 + (regiment - 1000) * 6 + member),
                    FormationKind::BattalionFormation,
                    faction,
                    "Battalion",
                    Some(f(regiment)),
                    member as u16,
                    Some(make_unit(&mut state, UnitRole::Battalion)),
                    None,
                    true,
                ));
            }
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: crate::OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .unwrap();
    let (headquarters, eligible) = scoped_roster(&state, root);
    assert!(headquarters.is_none());
    let request = RelocationRequest {
        issuing_faction: faction,
        formation: root,
        hq_destination: anchor,
        facing: HexDirection::East,
    };
    let deployment = state
        .plan_player_march_deployment(request, headquarters, &eligible, &BTreeMap::new())
        .unwrap();
    assert!(
        deployment.excluded.is_empty(),
        "{} participants assigned, {:?} excluded",
        deployment.participants.len(),
        deployment.excluded
    );
    assert_eq!(deployment.participants.len(), eligible.len());
    assert_eq!(deployment.routing_work.shared_searches, 1);
    assert!(
        deployment.work.route_nodes
            <= AssemblyRoutingLimits::for_player(eligible.len()).route_nodes
    );
    assert_eq!(deployment.routing_work.inbound_orders_examined, 0);
    let destinations = deployment
        .participants
        .iter()
        .map(|p| p.destination)
        .collect::<BTreeSet<_>>();
    assert_eq!(destinations.len(), eligible.len());
    let repeated = state
        .plan_player_march_deployment(request, headquarters, &eligible, &BTreeMap::new())
        .unwrap();
    assert_eq!(deployment.participants, repeated.participants);
    assert_eq!(deployment.areas, repeated.areas);
    let origins = eligible
        .keys()
        .map(|&id| (id, state.unit(id).unwrap().position()))
        .collect::<BTreeMap<_, _>>();
    state.reset_work_diagnostics();
    let strategic = state.redeployment_routes(&origins, anchor, faction);
    assert_eq!(strategic.len(), origins.len());
    for assignment in &deployment.participants {
        assert_eq!(
            strategic[&assignment.unit_id].as_ref(),
            Ok(&assignment.route)
        );
    }
    let work = state.work_diagnostics();
    assert!(work.movement_searches <= deployment.work.route_searches as u64);
    assert!(work.movement_nodes_visited <= deployment.work.route_nodes as u64);
    eprintln!(
        "{} member hierarchy: {} route nodes, {} local fields, {} exact fallbacks",
        eligible.len(),
        deployment.work.route_nodes,
        deployment.routing_work.local_searches,
        deployment.routing_work.fallback_searches
    );
}
