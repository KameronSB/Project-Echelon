//! Exercise the reported Free Play reinforcement through national admission.
use ech_core::MicroHexCoord;
use ech_sim::*;

fn army_with_orders(
    mut state: GameState,
) -> (
    GameState,
    CountryId,
    FormationId,
    Vec<FormationId>,
    FormationId,
    FrontLineOrderId,
) {
    let issuing_faction = FactionId::SideA;
    let country = state.unique_country_for_faction(issuing_faction).unwrap();
    let mut roots = state
        .independent_commands(country)
        .iter()
        .map(|r| r.formation)
        .collect::<Vec<_>>();
    let arriving = roots.remove(
        roots
            .iter()
            .position(|id| {
                state
                    .oob()
                    .formation(*id)
                    .unwrap()
                    .technical_label()
                    .contains("3rd Infantry")
            })
            .unwrap(),
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = state
        .apply_country_command(
            country,
            &GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations: roots,
            },
        )
        .unwrap()
    else {
        panic!("form Army")
    };
    assert_eq!(corps.len(), 2);
    assert_eq!(
        state
            .effective_operational_manoeuvre_battalion_ids(army)
            .len(),
        25
    );
    let edges = (-3..=0)
        .flat_map(|r| {
            let friendly = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(
                    friendly,
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(friendly, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = state
        .apply_country_command(
            country,
            &GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction,
                commanding_formation: army,
                edges,
            },
        )
        .unwrap();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    let result = state
        .apply_country_command(
            country,
            &GameCommand::CreateOffensivePlan {
                issuing_faction,
                source,
                objective_cells: (-3..=0).map(|r| MicroHexCoord::new(2, r)).collect(),
            },
        )
        .unwrap();
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        panic!("{result:?}")
    };
    let result = state
        .apply_country_command(
            country,
            &GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action: OffensiveExecutionAction::Execute,
            },
        )
        .unwrap();
    assert_eq!(
        state.offensive_plan(plan_id).unwrap().execution.phase,
        OffensiveExecutionPhase::Active,
        "{result:?}"
    );
    (state, country, army, corps, arriving, source)
}

#[test]
#[ignore = "requires checked-in Northern Italy V3 package"]
fn free_play_v3_reinforcement() {
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let (state, country, army, corps, arriving, source) =
        army_with_orders(build_northern_italy_free_play(data.map.clone(), rivers.clone()).unwrap());
    let arriving_units = state.effective_operational_manoeuvre_battalion_ids(arriving);
    assert_eq!(arriving_units.len(), 9);
    assert_eq!(state.independent_commands(country)[0].blocked, None);
    assert_eq!(
        state.preview_command_transfer(country, &[arriving], Some(army)),
        Err(CommandAssignmentRejection::InvalidEchelon)
    );
    let candidates = state.country_command_parents(country, arriving);
    assert_eq!(candidates.len(), 2);
    for corps_id in corps {
        assert!(candidates.contains(&corps_id));
        let command = state
            .preview_command_transfer(country, &[arriving], Some(corps_id))
            .unwrap();
        let mut assigned = state.clone();
        let admission = assigned.apply_country_command(country, &command).unwrap();
        assert!(
            matches!(
                admission,
                CommandResult::CommandAssignment(CommandAssignmentResult::Transferred { .. })
            ),
            "{admission:?}"
        );
        let line = state.front_line_order_for_formation(corps_id).unwrap().id();
        assert_eq!(assigned.reinforcement_front(arriving), Some(line));
        assert_eq!(
            assigned
                .effective_operational_manoeuvre_battalion_ids(army)
                .len(),
            34
        );
        assert_eq!(
            assigned.army_delegation(source),
            state.army_delegation(source)
        );
        assert!(assigned.front_line_orders().eq(state.front_line_orders()));
        assert!(assigned.offensive_plans().eq(state.offensive_plans()));
        assert_eq!(
            assigned.defensive_operation(line),
            state.defensive_operation(line)
        );
        assert!(assigned.units().eq(state.units()));
        assert!(assigned.orders().eq(state.orders()));
        assert_eq!(assigned.personnel_state(), state.personnel_state());
        for id in &arriving_units {
            assert_eq!(assigned.unit_duty(*id), state.unit_duty(*id));
        }
        assert_eq!(
            assigned.apply_country_command(country, &command).unwrap(),
            CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
                CommandAssignmentRejection::StaleMembership
            ))
        );
        let mut reloaded = FrozenSimulation::capture(&assigned)
            .unwrap()
            .restore_with_supply_environment(
                data.map.clone(),
                rivers.clone(),
                free_play_supply_config(),
            )
            .unwrap();
        assert!(assigned == reloaded);
        for _ in 0..12 {
            assigned.advance_one_tick();
            reloaded.advance_one_tick();
            assert!(assigned == reloaded);
            assert_eq!(assigned.reinforcement_front(arriving), Some(line));
            for &id in &arriving_units {
                assert!(assigned.unit_duty(id).unwrap().source.is_none());
                assert!(
                    !assigned
                        .defensive_operation(line)
                        .unwrap()
                        .participants
                        .contains(&id)
                );
                assert!(assigned.offensive_plans().all(|p| {
                    p.execution
                        .participants
                        .iter()
                        .all(|part| part.unit_id != id)
                }));
            }
        }
        let plans = assigned.offensive_plans().cloned().collect::<Vec<_>>();
        let join = GameCommand::SetFrontLineParticipation {
            issuing_faction: FactionId::SideA,
            order_id: line,
            formation: arriving,
            participating: true,
        };
        let result = assigned.apply_country_command(country, &join).unwrap();
        assert!(
            matches!(
                result,
                CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet {
                    participating: true,
                    ..
                })
            ),
            "{result:?}"
        );
        assert!(assigned.reinforcement_front(arriving).is_none());
        assert!(
            assigned
                .front_line_order(line)
                .unwrap()
                .participating_formations()
                .contains(&arriving)
        );
        for plan in &plans {
            assert_eq!(
                assigned
                    .offensive_plan(plan.id)
                    .unwrap()
                    .execution
                    .participants,
                plan.execution.participants
            );
        }
        let mut legacy = state.clone();
        let result = legacy
            .apply_country_command(
                country,
                &GameCommand::AssignFormation {
                    issuing_faction: FactionId::SideA,
                    formation: arriving,
                    parent: corps_id,
                    expected_membership_revision: state.operational_membership_revision(),
                },
            )
            .unwrap();
        assert!(matches!(
            result,
            CommandResult::CommandAssignment(CommandAssignmentResult::Assigned { .. })
        ));
        assert!(legacy.front_line_orders().eq(state.front_line_orders()));
    }
}
