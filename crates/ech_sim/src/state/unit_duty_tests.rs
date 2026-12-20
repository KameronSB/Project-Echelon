#[test]
fn unit_duty_distinguishes_unassigned_from_arrival_and_does_no_planning() {
    let mut state = command_v13_scenario();
    let id = UnitId::new(1001);
    let duty = state.unit_duty(id).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Unassigned);
    assert_eq!(duty.destination, None);
    assert_eq!(duty.execution, crate::UnitDutyExecution::AwaitingOrders);
    let source = match state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: FormationId::new(110),
        edges: straight_front(0),
    }) {
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => order_id,
        other => panic!("{other:?}"),
    };
    state.advance_ticks(200);
    let primary = state
        .front_line_order(source)
        .unwrap()
        .deployment()
        .assignments()[0];
    let duty = state.unit_duty(primary.unit_id()).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Frontline);
    assert_eq!(duty.destination, Some(primary.target()));
    assert_eq!(duty.execution, crate::UnitDutyExecution::AtAssignedPosition);
    let before = state.clone();
    let work = state.work_diagnostics();
    for unit in state.units() {
        let duty = state.unit_duty(unit.id()).unwrap();
        let reserve = duty.role == crate::UnitDutyRole::Reserve;
        assert_eq!(
            state.unit_reserve_status(unit.id()),
            Some((reserve, reserve && duty.committed))
        );
    }
    assert_eq!(state.unit_reserve_status(UnitId::new(u32::MAX)), None);
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
}

#[test]
fn unit_duty_manual_protection_does_not_erase_reserve_identity_or_owner() {
    let mut state = command_v13_scenario();
    let formation = FormationId::new(115);
    let owner = match state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
    }) {
        CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) => {
            corps_id
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(
        state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner,
            formation,
            designated: true,
        }),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(formation))
    );
    let reserve = state.reserve_formation(formation).unwrap();
    let id = *reserve.participants.first().unwrap();
    assert_eq!(state.unit_reserve_status(id), Some((true, false)));
    let hq = state.oob.formation(formation).unwrap().hq_unit().unwrap();
    let target = MicroHexCoord::new(-8, 4);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: id,
        destination: target,
    });
    let duty = state.unit_duty(id).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
    assert_eq!(duty.reserve_owner, Some(owner));
    assert_eq!(duty.reserve_formation, Some(formation));
    assert!(duty.manual_protected);
    assert!(duty.committed);
    assert_eq!(state.unit_reserve_status(id), Some((true, true)));
    assert_eq!(state.unit_reserve_status(hq), Some((false, false)));
    assert_eq!(duty.destination, Some(target));
    assert_eq!(duty.execution, crate::UnitDutyExecution::Moving);
    let headquarters = state.unit_duty(hq).unwrap();
    assert_eq!(headquarters.role, crate::UnitDutyRole::Headquarters);
    assert_eq!(headquarters.reserve_owner, None);
    assert!(headquarters.headquarters_formations.contains(&formation));
}

#[test]
fn unit_duty_army_reserve_keeps_corps_controller_and_army_owner() {
    let mut state = command_v13_scenario();
    let army = command_v13_army(&mut state);
    let corps = state.oob.effective_children(army, state.clock.elapsed())[0].id();
    assert_eq!(
        state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner: army,
            formation: corps,
            designated: true,
        }),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(corps))
    );
    let unit = *state
        .reserve_formation(corps)
        .unwrap()
        .participants
        .first()
        .unwrap();
    let duty = state.unit_duty(unit).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
    assert_eq!(duty.reserve_owner, Some(army));
    assert_eq!(duty.controller, Some(corps));
    assert_eq!(duty.destination, None);
    assert_ne!(duty.execution, crate::UnitDutyExecution::AtAssignedPosition);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: MicroHexCoord::new(-9, 4),
    });
    let duty = state.unit_duty(unit).unwrap();
    assert_eq!(duty.reserve_owner, Some(army));
    assert_eq!(duty.controller, Some(corps));
    assert!(duty.manual_protected);
}

/// Exercise the ordinary nine-battalion 2nd Division on a shorter front for
/// each faction. Role, physical frontage and the active task remain distinct.
fn verify_second_division_participation(game: &GameState) {
    use crate::{
        UnitDutyExecution as Execution, UnitDutyRole as Role, UnitFrontlineSlotStatus as Slot,
    };
    for (faction, division) in [(FactionId::SideA, 130), (FactionId::SideB, 230)] {
        let mut state = game.clone();
        let division = FormationId::new(division);
        let country = state.unique_country_for_faction(faction).unwrap();
        let edges = participation_front(faction, -3..=0);
        let result = state
            .apply_country_command(
                country,
                &GameCommand::CreateDefensiveFrontLineOrder {
                    issuing_faction: faction,
                    commanding_formation: division,
                    edges,
                },
            )
            .unwrap();
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
            order_id: source, ..
        }) = result
        else {
            panic!("{result:?}");
        };
        let roster = state.effective_operational_manoeuvre_battalion_ids(division);
        assert_eq!(roster.len(), 9);
        state.advance_ticks(400);
        let physical = state.physical_frontage_observation(source).unwrap();
        assert!(physical.resolved && physical.occupied() > 0);
        let before = state.clone();
        let work = state.work_diagnostics();
        let mut rear = None;
        for unit in roster {
            let duty = state.unit_duty(unit).unwrap();
            let frontage = state.unit_frontline_participation(unit).unwrap();
            assert_eq!(duty.frontage, Some(frontage));
            assert_eq!(frontage.source, source);
            assert_eq!(frontage.owner, division);
            assert_eq!(frontage.sector, Some(division));
            assert!(frontage.component.is_some());
            let position = state.unit(unit).unwrap().position();
            println!(
                "{faction:?} {unit}: ({}, {}) {:?} {:?}, frontage {:?}, task destination {:?}; {}",
                position.q(),
                position.r(),
                duty.role,
                duty.execution,
                frontage,
                duty.destination,
                duty.reason
            );
            if frontage.status == Slot::AtTarget {
                assert_eq!(frontage.target, Some(position));
            }
            if matches!(duty.role, Role::Reserve | Role::RearSupport)
                && duty.execution == Execution::AtAssignedPosition
                && frontage.status == Slot::NoSlot
            {
                assert_eq!(duty.destination, Some(position));
                rear = Some(unit);
            }
        }
        assert_eq!(state, before);
        assert_eq!(state.work_diagnostics(), work);
        let unit = rear.expect("settled reserve/rear support with no ordinary frontage slot");
        let position = state.unit(unit).unwrap().position();
        let destination = position
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|&cell| {
                state
                    .map()
                    .get(cell)
                    .is_some_and(|tile| tile.is_traversable())
                    && state.control_at(cell) == Some(TerritorialControl::Controlled(faction))
                    && state
                        .remaining_capacity(cell, faction)
                        .is_some_and(|capacity| {
                            capacity.value() >= state.unit(unit).unwrap().stack_cost().value()
                        })
            })
            .expect("legal adjacent manual destination");
        let result = state
            .apply_country_command(
                country,
                &GameCommand::ReplaceMovementPlan {
                    unit_id: unit,
                    destination,
                },
            )
            .unwrap();
        assert!(
            matches!(result, CommandResult::MovementPlanReplaced { .. }),
            "{result:?}"
        );
        let duty = state.unit_duty(unit).unwrap();
        assert!(duty.manual_protected);
        assert_eq!(duty.execution, Execution::Moving);
        assert_eq!(duty.destination, Some(destination));
        assert_eq!(
            state.order(unit).unwrap().source(),
            MovementPlanSource::Direct
        );
        assert!(state.order(unit).unwrap().remaining_path().len() >= 2);
        println!(
            "{faction:?} {unit} protected route: {:?}; {}",
            state.order(unit).unwrap().remaining_path(),
            duty.reason
        );
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
    }
}

#[test]
fn unit_frontline_participation_second_divisions_both_factions() {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    let game = crate::build_northern_italy_free_play(map, rivers).unwrap();
    verify_second_division_participation(&game);
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn unit_frontline_participation_v3_second_divisions_both_factions() {
    verify_second_division_participation(&participation_free_play());
}

fn participation_free_play() -> GameState {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    let rivers = crate::RiverCrossings::from_imported(
        &imported.rivers,
        &imported.map,
        crate::RiverCrossingRules::v1(),
    )
    .unwrap();
    crate::build_northern_italy_free_play(imported.map, rivers).unwrap()
}

/// Compare actual travel with the Corps HQ across short, long and offset lines.
/// Position alone cannot distinguish an authorised rear hold from a failed route.
#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn unit_frontline_participation_v3_corps_outlier_diagnostic() {
    use crate::{UnitDutyExecution as Execution, UnitDutyRole as Role};
    let baseline = participation_free_play();
    for (faction, divisions) in [
        (FactionId::SideA, [130, 110]),
        (FactionId::SideB, [230, 210]),
    ] {
        for (first, last) in [(-3, 0), (-5, 2), (-8, 5), (2, 7)] {
            let mut state = baseline.clone();
            let country = state.unique_country_for_faction(faction).unwrap();
            let result = state
                .apply_country_command(
                    country,
                    &GameCommand::CreateCorps {
                        issuing_faction: faction,
                        subordinate_formations: divisions.map(FormationId::new).to_vec(),
                    },
                )
                .unwrap();
            let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
                corps_id: corps,
                ..
            }) = result
            else {
                panic!("{result:?}");
            };
            let roster = state.effective_operational_manoeuvre_battalion_ids(corps);
            assert_eq!(roster.len(), 18);
            let second = FormationId::new(divisions[0]);
            let second_members = state.effective_operational_manoeuvre_battalion_ids(second);
            assert_eq!(second_members.len(), 9);
            let hq = state.oob().formation(corps).unwrap().hq_unit().unwrap();
            let result = state
                .apply_country_command(
                    country,
                    &GameCommand::CreateDefensiveFrontLineOrder {
                        issuing_faction: faction,
                        commanding_formation: corps,
                        edges: participation_front(faction, first..=last),
                    },
                )
                .unwrap();
            let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
                order_id: source,
                ..
            }) = result
            else {
                panic!("{faction:?} {first}..={last} {result:?}");
            };
            let mut moved = BTreeSet::new();
            let mut first_order = BTreeMap::new();
            for tick in 0..=600 {
                for &id in &roster {
                    if state.unit(id).unwrap().position() != baseline.unit(id).unwrap().position() {
                        moved.insert(id);
                    }
                    if let Some(order) = state.order(id).filter(|o| o.status().is_active()) {
                        first_order.entry(id).or_insert((
                            tick,
                            order.source(),
                            order.destination(),
                        ));
                    }
                }
                if tick < 600 {
                    state.advance_one_tick();
                }
            }
            let work = state.work_diagnostics();
            let cells = state
                .committed_frontage_topology(source)
                .unwrap()
                .components
                .iter()
                .flat_map(|component| component.edges.iter().map(|edge| edge.friendly()))
                .collect::<BTreeSet<_>>();
            let distance = |id| {
                cells
                    .iter()
                    .map(|cell| state.unit(id).unwrap().position().distance_to(*cell))
                    .min()
                    .unwrap()
            };
            let physical = state.physical_frontage_observation(source).unwrap();
            assert!(physical.resolved && physical.occupied() > 0);
            let defence = state.defensive_operation(source).unwrap();
            assert_eq!(defence.participants.len(), roster.len());
            println!(
                "{faction:?} {first}..={last} t600 held {}/{} HQ {hq} distance {}",
                physical.occupied(),
                cells.len(),
                distance(hq)
            );
            for id in roster {
                let position = state.unit(id).unwrap().position();
                let duty = state.unit_duty(id).unwrap();
                let slot = duty.frontage.unwrap();
                assert_eq!(slot.owner, corps);
                assert_eq!(slot.source, source);
                assert!(slot.component.is_some());
                let origin = baseline.unit(id).unwrap().position();
                assert_eq!(
                    slot.sector,
                    Some(if second_members.contains(&id) {
                        second
                    } else {
                        FormationId::new(divisions[1])
                    })
                );
                let stationary = !moved.contains(&id);
                println!(
                    "{id} {origin:?} -> {position:?} distance {} stationary {stationary} first leg {:?} slot {:?} task {:?} {:?} {:?} {}",
                    distance(id),
                    first_order.get(&id),
                    slot.target,
                    duty.role,
                    duty.execution,
                    duty.destination,
                    duty.reason
                );
                if stationary && distance(id) > distance(hq) {
                    assert_ne!(duty.execution, Execution::AwaitingOrders);
                    assert!(!duty.reason.is_empty());
                }
                if duty.execution == Execution::AtAssignedPosition {
                    assert_eq!(duty.destination, Some(position));
                    if let Some(rear) = defence
                        .reserves
                        .get(&id)
                        .or_else(|| defence.surplus.get(&id))
                    {
                        assert_eq!(rear.destination, Some(position));
                        assert!(
                            distance(id)
                                <= defence.intent.posture.rules().reserve_acceptable_distance
                        );
                    }
                }
                // V1.1 left 1028 at (-10, 0) all 600 ticks, 12 hexes from
                // the closest owned cell, with a role and no actual route.
                if faction == FactionId::SideA && first == 2 && id == UnitId::new(1028) {
                    assert_eq!(origin, MicroHexCoord::new(-10, 0));
                    assert!(moved.contains(&id) && first_order.contains_key(&id));
                    assert!(matches!(duty.role, Role::RearSupport | Role::Reserve));
                    assert_eq!(duty.execution, Execution::AtAssignedPosition);
                    assert_eq!(physical.occupied(), 6);
                }
            }
            assert_eq!(state.work_diagnostics(), work);
            state.validate_combat_indexes().unwrap();
            state.validate_movement_order_index().unwrap();
        }
    }
}

fn participation_front(
    faction: FactionId,
    rows: std::ops::RangeInclusive<i32>,
) -> Vec<FrontLineEdge> {
    rows.flat_map(|r| {
        let a = MicroHexCoord::new(0, r);
        let b = MicroHexCoord::new(1, r - 1);
        let c = MicroHexCoord::new(1, r);
        match faction {
            FactionId::SideA => [
                FrontLineEdge::new(a, b, HexDirection::NorthEast),
                FrontLineEdge::new(a, c, HexDirection::East),
            ],
            FactionId::SideB => [
                FrontLineEdge::new(b, a, HexDirection::SouthWest),
                FrontLineEdge::new(c, a, HexDirection::West),
            ],
        }
    })
    .collect()
}
