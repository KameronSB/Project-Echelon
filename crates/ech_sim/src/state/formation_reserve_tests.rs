// Selection is exercised only through normal hierarchy/frontline commands.
fn formation_reserve_fixture(
    side: FactionId,
    independent: bool,
) -> (GameState, FormationId, FrontLineOrderId) {
    formation_reserve_on_state(command_v13_scenario(), side, independent)
}

fn formation_reserve_on_state(
    mut state: GameState,
    side: FactionId,
    independent: bool,
) -> (GameState, FormationId, FrontLineOrderId) {
    let base = if side == FactionId::SideA { 0 } else { 100 };
    let mut children = vec![FormationId::new(110 + base), FormationId::new(130 + base)];
    if independent {
        children.push(FormationId::new(112 + base));
    }
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) = state
        .apply_command(&GameCommand::CreateCorps {
            issuing_faction: side,
            subordinate_formations: children,
        })
    else {
        panic!("create Corps");
    };
    let edges = if side == FactionId::SideA {
        straight_front(0)
    } else {
        let mut edges = Vec::new();
        for r in -3..=3 {
            edges.push(FrontLineEdge::new(
                MicroHexCoord::new(1, r),
                MicroHexCoord::new(0, r),
                HexDirection::West,
            ));
            edges.push(FrontLineEdge::new(
                MicroHexCoord::new(1, r),
                MicroHexCoord::new(0, r + 1),
                HexDirection::SouthWest,
            ));
        }
        edges
    };
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: side,
        commanding_formation: corps_id,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    (state, corps_id, order_id)
}

#[test]
fn formation_reserve_exact_three_power_target_and_unequal_strength_metric() {
    let mut state = command_v13_scenario();
    // Fifteen equally strong eligible battalions: a target of 30 defence power.
    // Six other divisional battalions are genuinely recovering at admission.
    for id in 1001..=1006 {
        state
            .units
            .get_mut(&UnitId::new(id))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(0),
                crate::Strength::new(100),
                crate::UnitDisposition::Routed,
            );
    }
    let (state, owner, source) = formation_reserve_on_state(state, FactionId::SideA, true);
    assert_eq!(
        state
            .defensive_operation(source)
            .unwrap()
            .reserve_target_power,
        30
    );
    let r = state.reserve_formation(FormationId::new(112)).unwrap();
    assert_eq!(r.owner, owner);
    assert_eq!(r.participants, [1010, 1011, 1012].map(UnitId::new).into());

    let mut unequal = command_v13_scenario();
    for id in 1010..=1012 {
        unequal
            .units
            .get_mut(&UnitId::new(id))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(100),
                crate::Strength::new(50),
                crate::UnitDisposition::Active,
            );
    }
    let (mut unequal, _, source) = formation_reserve_on_state(unequal, FactionId::SideA, true);
    unequal.advance_ticks(450);
    let record = unequal.defensive_operation(source).unwrap();
    assert_eq!(
        record.reserve_target_power, 39,
        "195 actual defence power at 20 percent"
    );
    let group = unequal.reserve_formation(FormationId::new(112)).unwrap();
    assert_eq!(group.participants.len(), 3);
    let power: u64 = group
        .participants
        .iter()
        .chain(record.reserves.keys())
        .map(|id| u64::from(super::aggregate_combat_value(&unequal.units, &[*id], false)))
        .sum();
    assert!(power <= record.reserve_target_power);
}

#[test]
fn formation_reserve_selects_independent_regiment_and_deploys_both_sides() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let (mut state, owner, source) = formation_reserve_fixture(side, true);
        let group = FormationId::new(if side == FactionId::SideA { 112 } else { 212 });
        state.advance_ticks(450);
        let record = state.defensive_operation(source).unwrap();
        eprintln!(
            "FORMATION-AUDIT {side:?} owner={owner:?} target={} local={:?}",
            record.reserve_target_power,
            record.reserves.keys()
        );
        let reserve = state
            .reserve_formation(group)
            .unwrap_or_else(|| panic!("independent Regiment not selected: {side:?}"));
        assert_eq!(reserve.owner, owner);
        assert_eq!(reserve.participants.len(), 3);
        let anchor = reserve.staging.unwrap();
        let headquarters = state.oob.formation(group).unwrap().hq_unit().unwrap();
        assert!(
            state
                .unit(headquarters)
                .unwrap()
                .position()
                .distance_to(anchor)
                <= 2,
            "HQ did not support reserve staging"
        );
        for id in &reserve.participants {
            let unit = state.unit(*id).unwrap();
            let duty = state.unit_duty(*id).unwrap();
            assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
            assert_eq!(duty.reserve_owner, Some(owner));
            assert_eq!(duty.destination, Some(unit.position()), "{id:?}: {duty:?}");
            assert!(unit.position().distance_to(anchor) <= 2);
            assert!(state.order(*id).is_none_or(|o| !o.status().is_active()));
        }
        let retained = reserve.clone();
        state.advance_ticks(100);
        assert_eq!(state.reserve_formation(group).unwrap(), &retained);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

#[test]
fn formation_reserve_matching_division_is_selected_whole() {
    let mut state = command_v13_scenario();
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) = state
        .apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [110, 130, 140, 112].map(FormationId::new).to_vec(),
        })
    else {
        panic!("Corps");
    };
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = state
        .apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps_id,
            edges: straight_front(0),
        })
    else {
        panic!("line");
    };
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source: order_id,
        intent: Some(crate::DefensiveIntent {
            reserve_policy: crate::OffensiveReservePolicy::Percent30,
            ..Default::default()
        }),
    });
    state.advance_ticks(450);
    let record = state.defensive_operation(order_id).unwrap();
    assert_eq!(record.reserve_target_power, 90);
    let groups = state
        .command
        .reserves
        .values()
        .filter(|r| r.owner == corps_id)
        .collect::<Vec<_>>();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].participants.len(), 9);
    assert!(record.reserves.is_empty());
}

#[test]
fn formation_reserve_replacement_precedes_occupied_front_withdrawal() {
    let (mut state, owner, source) = formation_reserve_fixture(FactionId::SideA, true);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: None,
    });
    state.advance_ticks(200);
    let occupied = state
        .front_line_order(source)
        .unwrap()
        .deployment()
        .assignments()
        .iter()
        .map(|a| a.target())
        .collect::<BTreeSet<_>>();
    assert!(occupied.iter().all(|c| !state.occupants_at(*c).is_empty()));
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    for _ in 0..450 {
        state.advance_one_tick();
        assert!(
            occupied
                .iter()
                .all(|c| state
                    .occupants_at(*c)
                    .iter()
                    .any(|id| state.unit(*id).is_some_and(
                        |u| u.faction() == FactionId::SideA && u.is_organised_combat_unit()
                    ))),
            "opened physical gap"
        );
    }
    assert_eq!(
        state
            .reserve_formation(FormationId::new(112))
            .unwrap()
            .owner,
        owner
    );
}

#[test]
fn formation_reserve_manual_member_prevents_whole_group_theft() {
    let (mut state, _, source) = formation_reserve_fixture(FactionId::SideA, true);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: None,
    });
    let id = UnitId::new(1010);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: id,
        destination: MicroHexCoord::new(-9, -9),
    });
    let original = state.order(id).unwrap().clone();
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent::default()),
    });
    assert!(state.reserve_formation(FormationId::new(112)).is_none());
    assert_eq!(state.order(id), Some(&original));
}

#[test]
fn formation_reserve_selects_nested_regiment_without_reparenting() {
    let (mut state, owner, _) = formation_reserve_fixture(FactionId::SideA, false);
    let oob = state.oob.definition().clone();
    state.advance_ticks(450);
    let groups = state
        .command
        .reserves
        .values()
        .filter(|r| r.owner == owner)
        .collect::<Vec<_>>();
    assert!(
        groups.iter().any(|r| r.participants.len() == 3),
        "no whole nested Regiment: {groups:?}"
    );
    assert_eq!(state.oob.definition(), &oob);
}

#[test]
fn formation_reserve_eligible_surplus_has_a_destination() {
    let (mut state, _, source) = formation_reserve_fixture(FactionId::SideA, true);
    state.advance_ticks(450);
    let record = state.defensive_operation(source).unwrap();
    for id in &record.participants {
        if state.defensive_available(record, *id) {
            let duty = state.unit_duty(*id).unwrap();
            assert!(
                duty.destination.is_some(),
                "eligible participant fell through: {id:?} {duty:?}"
            );
        }
    }
}

#[test]
fn formation_reserve_small_target_keeps_fragments_in_one_regiment() {
    let mut state = command_v13_scenario();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = state
        .apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: straight_front(0).into_iter().take(6).collect(),
        })
    else {
        panic!("front");
    };
    let mut twin = state.clone();
    for _ in 0..450 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
    }
    let record = state.defensive_operation(order_id).unwrap();
    assert_eq!(record.reserve_target_power, 18);
    assert_eq!(record.reserves.len(), 2);
    let parents = record
        .reserves
        .keys()
        .map(|id| {
            let leaf = state.oob.battalion_formation_for_unit(*id).unwrap();
            state
                .oob
                .effective_parent(leaf.id(), state.clock.elapsed())
                .unwrap()
                .id()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(parents.len(), 1);
}

#[test]
fn formation_reserve_sector_affinity_distinguishes_lateral_hex_distance_ties() {
    let a = [
        MicroHexCoord::new(0, -3),
        MicroHexCoord::new(0, -2),
        MicroHexCoord::new(0, -1),
        MicroHexCoord::new(0, 0),
    ];
    let b = [
        MicroHexCoord::new(1, -4),
        MicroHexCoord::new(1, -3),
        MicroHexCoord::new(1, -2),
        MicroHexCoord::new(1, -1),
        MicroHexCoord::new(1, 0),
    ];
    assert!(!GameState::rear_sector_affinity(
        MicroHexCoord::new(-4, 1),
        a[..1].iter().copied(),
        a.into_iter()
    ));
    assert!(!GameState::rear_sector_affinity(
        MicroHexCoord::new(3, -3),
        b[4..].iter().copied(),
        b.into_iter()
    ));
    assert!(GameState::rear_sector_affinity(
        MicroHexCoord::new(-2, -2),
        a[..1].iter().copied(),
        a.into_iter()
    ));
    assert!(GameState::rear_sector_affinity(
        MicroHexCoord::new(3, -1),
        b[4..].iter().copied(),
        b.into_iter()
    ));
}

fn sector_reserve_italy() -> GameState {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    let crossings = crate::RiverCrossings::from_imported(
        &data.rivers,
        &data.map,
        crate::RiverCrossingRules::v1(),
    )
    .unwrap();
    crate::build_northern_italy_free_play(data.map, crossings).unwrap()
}

fn sector_reserve_command(
    state: &mut GameState,
    faction: FactionId,
    command: GameCommand,
) -> CommandResult {
    state
        .apply_country_command(state.unique_country_for_faction(faction).unwrap(), &command)
        .unwrap()
}

fn sector_reserve_edges(faction: FactionId, start: i32, end: i32) -> Vec<FrontLineEdge> {
    (start..=end)
        .flat_map(|r| {
            let west = MicroHexCoord::new(0, r);
            let northeast = MicroHexCoord::new(1, r - 1);
            let east = MicroHexCoord::new(1, r);
            if faction == FactionId::SideA {
                [
                    FrontLineEdge::new(west, northeast, HexDirection::NorthEast),
                    FrontLineEdge::new(west, east, HexDirection::East),
                ]
            } else {
                [
                    FrontLineEdge::new(northeast, west, HexDirection::SouthWest),
                    FrontLineEdge::new(east, west, HexDirection::West),
                ]
            }
        })
        .collect()
}

#[test]
fn formation_reserve_sector_anchor_finds_unsampled_opening_and_watches_obstructions() {
    let faction = FactionId::SideA;
    let mut map = MicroHexMap::new();
    for q in -6..=2 {
        for r in -18..=18 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut state = GameState::new(map);
    for r in -18..=18 {
        for q in 0..=2 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(if q == 0 {
                        faction
                    } else {
                        faction.opposite()
                    }),
                )
                .unwrap();
        }
    }
    let edges = sector_reserve_edges(faction, -16, 16);
    let opening = MicroHexCoord::new(-3, -12);
    let radius = u64::from(crate::CommandCohesionRules::default().staging_front_radius);
    for i in [
        0,
        edges.len() / 4,
        edges.len() / 2,
        3 * edges.len() / 4,
        edges.len() - 1,
    ] {
        assert!(opening.distance_to(edges[i].friendly()) > radius);
    }
    let (empty, watched) = state.reserve_anchor_candidates(faction, &edges, None, true);
    assert!(empty.is_empty());
    assert!(watched.contains(&opening));
    for cell in super::defensive::local_cells(opening, 1) {
        assert!(watched.contains(&cell));
        state
            .set_control(cell, TerritorialControl::Controlled(faction))
            .unwrap();
    }
    let (available, watched) = state.reserve_anchor_candidates(faction, &edges, None, true);
    assert_eq!(available, BTreeSet::from([opening]));
    assert!(watched.is_empty());
}

fn sector_reserve_line(
    state: &mut GameState,
    faction: FactionId,
    owner: FormationId,
) -> FrontLineOrderId {
    let edges = sector_reserve_edges(faction, -3, 0);
    let result = sector_reserve_command(
        state,
        faction,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: faction,
            commanding_formation: owner,
            edges,
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}")
    };
    assert_eq!(
        state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .policy_version(),
        crate::FrontLineDeploymentPolicyVersion::SECTOR_REAR_STAGING
    );
    order_id
}

fn sector_reserve_roundtrip(state: &GameState, faction: FactionId) -> GameState {
    let frozen = crate::FrozenSimulation::capture(state).unwrap();
    let metadata = crate::SaveMetadata {
        name: "Piacenza reserves".into(),
        scenario: crate::FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: crate::free_play_content_fingerprint(),
        player_faction: Some(faction),
        objective_demo: None,
    };
    let (_, checkpoint) =
        crate::decode_save(&crate::encode_save(&metadata, &frozen).unwrap()).unwrap();
    checkpoint
        .restore_with_supply_environment(
            state.map().clone(),
            state.river_crossings().clone(),
            crate::free_play_supply_config(),
        )
        .unwrap()
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn formation_reserve_piace_legacy_deployment_policy_preserves_v1_positions() {
    let mut state = sector_reserve_italy();
    let faction = FactionId::SideB;
    let result = sector_reserve_command(
        &mut state,
        faction,
        GameCommand::CreateCorps {
            issuing_faction: faction,
            subordinate_formations: [210, 212, 215, 230].map(FormationId::new).to_vec(),
        },
    );
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) = result
    else {
        panic!("{result:?}")
    };
    let result = sector_reserve_command(
        &mut state,
        faction,
        GameCommand::CreateFrontLineOrder {
            issuing_faction: faction,
            commanding_formation: corps_id,
            edges: sector_reserve_edges(faction, -3, 0),
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    // Emulate an order authored by V1 before enabling its standing defence.
    state
        .front_line_orders
        .get_mut(&source)
        .unwrap()
        .set_deployment_policy_version(crate::FrontLineDeploymentPolicyVersion::CURRENT);
    assert!(!state.sector_rear_staging(faction, source));
    let result = sector_reserve_command(
        &mut state,
        faction,
        GameCommand::SetDefensiveIntent {
            issuing_faction: faction,
            source,
            intent: Some(crate::DefensiveIntent::default()),
        },
    );
    assert_eq!(
        result,
        CommandResult::Defensive(crate::DefensiveCommandResult::Updated(source))
    );
    state.advance_ticks(50);
    let mut restored = sector_reserve_roundtrip(&state, faction);
    state.advance_ticks(550);
    restored.advance_ticks(550);
    assert_eq!(restored, state);
    assert!(!restored.sector_rear_staging(faction, source));
    assert_eq!(
        restored
            .reserve_formation(FormationId::new(215))
            .unwrap()
            .staging,
        Some(MicroHexCoord::new(3, -3))
    );
    for (id, q, r) in [
        (2004, 2, 2),
        (2005, 5, 0),
        (2006, 4, -1),
        (2007, 3, 0),
        (2008, 2, 1),
        (2009, 3, 1),
    ] {
        assert_eq!(
            restored.unit(UnitId::new(id)).unwrap().position(),
            MicroHexCoord::new(q, r)
        );
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn formation_reserve_piace_sector_physical_staging_both_sides() {
    let base = sector_reserve_italy();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let mut state = base.clone();
        let offset = if faction == FactionId::SideA { 0 } else { 100 };
        let result = sector_reserve_command(
            &mut state,
            faction,
            GameCommand::CreateCorps {
                issuing_faction: faction,
                subordinate_formations: [110, 112, 115, 130]
                    .map(|n| FormationId::new(n + offset))
                    .to_vec(),
            },
        );
        let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) =
            result
        else {
            panic!("{result:?}")
        };
        let source = sector_reserve_line(&mut state, faction, corps_id);
        state.advance_ticks(50);
        let mut restored = sector_reserve_roundtrip(&state, faction);
        for _ in 0..20 {
            state.advance_one_tick();
            restored.advance_one_tick();
        }
        assert_eq!(
            state, restored,
            "reserve approach replay differs after loading"
        );
        state.advance_ticks(630);
        let topology = state.committed_frontage_topology(source).unwrap();
        let front = topology
            .component(topology.primary.unwrap())
            .unwrap()
            .positions();
        let sectors = state.primary_rear_sectors(source);
        let group = state
            .reserve_formation(FormationId::new(115 + offset))
            .unwrap()
            .clone();
        assert_eq!(group.owner, corps_id);
        assert_eq!(
            group.state,
            crate::ReserveFormationState::Coherent,
            "{group:?}"
        );
        let sector = sectors
            .iter()
            .find(|s| s.formation == group.formation)
            .unwrap();
        assert!(GameState::rear_sector_affinity(
            group.staging.unwrap(),
            sector.positions.iter().copied(),
            front.iter().copied()
        ));
        let mut staged = 0;
        let mut settled = BTreeMap::new();
        let record = state.defensive_operation(source).unwrap();
        for unit in record
            .surplus
            .keys()
            .chain(record.reserves.keys())
            .chain(group.participants.iter())
        {
            let physical = state.unit(*unit).unwrap().position();
            let duty = state.unit_duty(*unit).unwrap();
            let Some(sector) = sectors.iter().find(|s| s.units.contains(unit)) else {
                continue;
            };
            if duty.destination == Some(physical) {
                assert!(
                    GameState::rear_sector_affinity(
                        physical,
                        sector.positions.iter().copied(),
                        front.iter().copied()
                    ),
                    "{faction:?} {unit:?} at {physical:?} outside {:?}; {duty:?}",
                    sector.formation
                );
                assert_eq!(
                    state.control_at(physical),
                    Some(TerritorialControl::Controlled(faction))
                );
                assert!(state.map().get(physical).unwrap().is_traversable());
                settled.insert(*unit, physical);
                staged += 1;
            }
        }
        assert!(staged >= 8, "{faction:?} {staged}");
        let mut clone = state.clone();
        for _ in 0..100 {
            state.advance_one_tick();
            clone.advance_one_tick();
        }
        assert_eq!(state, clone);
        assert_eq!(state.reserve_formation(group.formation).unwrap(), &group);
        for (unit, position) in settled {
            assert_eq!(
                state.unit(unit).unwrap().position(),
                position,
                "{faction:?} {unit:?} rear staging churn"
            );
        }
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();

        // Extend the current exact chain where the command's normal safety
        // review permits it. A shorter retained arc is an alternative when a
        // particular side cannot acquire the extra contact at this tick.
        let edited = [(-4, 0), (-3, 1), (-2, 0)]
            .into_iter()
            .map(|(start, end)| sector_reserve_edges(faction, start, end))
            .find(|edges| state.check_front_line_edit(faction, source, edges).is_ok())
            .expect("at least one valid Piacenza endpoint edit");
        let old = state
            .reserve_formation(group.formation)
            .unwrap()
            .participants
            .clone();
        let result = sector_reserve_command(
            &mut state,
            faction,
            GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: faction,
                order_id: source,
                edges: edited,
            },
        );
        assert!(
            matches!(result, CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { order_id, .. }) if order_id == source),
            "{result:?}"
        );
        state.advance_ticks(500);
        let new = state.reserve_formation(group.formation).unwrap();
        assert_eq!(new.owner, corps_id);
        assert_eq!(new.participants, old);
        assert_eq!(new.state, crate::ReserveFormationState::Coherent, "{new:?}");
        let topology = state.committed_frontage_topology(source).unwrap();
        let front = topology
            .component(topology.primary.unwrap())
            .unwrap()
            .positions();
        let sectors = state.primary_rear_sectors(source);
        if let Some(sector) = sectors
            .iter()
            .find(|sector| sector.formation == group.formation)
        {
            for unit in &new.participants {
                let physical = state.unit(*unit).unwrap().position();
                assert_eq!(new.destinations.get(unit), Some(&physical));
                assert!(GameState::rear_sector_affinity(
                    physical,
                    sector.positions.iter().copied(),
                    front.iter().copied()
                ));
            }
        }
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn formation_reserve_piace_division_and_army_ownership() {
    let base = sector_reserve_italy();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let offset = if faction == FactionId::SideA { 0 } else { 100 };
        let mut division = base.clone();
        let owner = FormationId::new(110 + offset);
        let source = sector_reserve_line(&mut division, faction, owner);
        division.advance_ticks(600);
        let record = division.defensive_operation(source).unwrap();
        assert_eq!(record.owner, owner);
        assert!(!record.reserves.is_empty() || !record.surplus.is_empty());
        let mut arrived = 0;
        for unit in record.reserves.keys().chain(record.surplus.keys()) {
            let duty = division.unit_duty(*unit).unwrap();
            if duty.destination == division.unit(*unit).map(Unit::position) {
                arrived += 1;
                assert_eq!(duty.controller, Some(owner));
                assert!(duty.reason.contains("rear duty supports frontage"));
            }
        }
        assert!(arrived > 0);

        let mut army_state = base.clone();
        let result = sector_reserve_command(
            &mut army_state,
            faction,
            GameCommand::FormArmy {
                issuing_faction: faction,
                subordinate_formations: [110, 112, 115, 130]
                    .map(|n| FormationId::new(n + offset))
                    .to_vec(),
            },
        );
        let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created {
            army, corps, ..
        }) = result
        else {
            panic!("{result:?}")
        };
        assert!(corps.len() >= 2);
        let group = corps
            .iter()
            .copied()
            .min_by_key(|id| {
                (
                    army_state
                        .effective_operational_manoeuvre_battalion_ids(*id)
                        .len(),
                    *id,
                )
            })
            .unwrap();
        assert_eq!(
            sector_reserve_command(
                &mut army_state,
                faction,
                GameCommand::SetReserveFormation {
                    issuing_faction: faction,
                    owner: army,
                    formation: group,
                    designated: true,
                }
            ),
            CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(group))
        );
        let source = sector_reserve_line(&mut army_state, faction, army);
        army_state.advance_ticks(600);
        let reserve = army_state.reserve_formation(group).unwrap();
        assert_eq!(reserve.owner, army);
        assert!(reserve.committed.is_empty());
        assert!(reserve.staging.is_some());
        let arrivals = reserve
            .participants
            .iter()
            .filter(|unit| {
                reserve.destinations.get(unit).copied()
                    == army_state.unit(**unit).map(Unit::position)
            })
            .count();
        assert!(arrivals > 0, "{reserve:?}");
        for unit in &reserve.participants {
            assert!(!army_state.reserve_authority_permits(group, *unit));
            let duty = army_state.unit_duty(*unit).unwrap();
            assert_eq!(duty.reserve_owner, Some(army));
            assert_eq!(duty.controller, Some(group));
        }
        assert!(army_state.army_delegation(source).is_some());
        army_state.validate_combat_indexes().unwrap();
        army_state.validate_movement_order_index().unwrap();
    }
}
