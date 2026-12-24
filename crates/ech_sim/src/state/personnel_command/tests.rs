use super::*;
use crate::{
    OfficerRank, PersonnelConfig, PersonnelCounts, PersonnelPools, SupplyOffReplacementPolicy,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

fn fixture() -> GameState {
    crate::build_personnel_command_demo(
        generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap()
}

fn standard_fixture() -> GameState {
    let mut state = crate::build_provisional_scenario(
        generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    state
        .enable_personnel(PersonnelConfig::v1(
            [PersonnelPools::new(100, 10, 10, 10); 2],
            SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    state
}

fn apply_transfer(game: &mut GameState, ids: &[FormationId], parent: Option<FormationId>) {
    let owner = game.unique_country_for_faction(FactionId::SideA).unwrap();
    let before = game.clone();
    let command = game.preview_command_transfer(owner, ids, parent).unwrap();
    assert_eq!(game, &before);
    assert_eq!(
        game.independent_commands_revision(),
        before.independent_commands_revision()
    );
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    assert_eq!(
        game.apply_country_command(owner, &command).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Transferred {
            formations: sorted,
            parent
        })
    );
    assert_eq!(
        game.operational_membership_revision(),
        before.operational_membership_revision() + 1
    );
    assert_eq!(game.units, before.units);
    assert_eq!(game.orders, before.orders);
    assert_eq!(game.personnel, before.personnel);
    assert_eq!(
        game.command_personnel.records,
        before.command_personnel.records
    );
    assert_eq!(
        game.oob.definition().formations,
        before.oob.definition().formations
    );
    for &id in ids {
        assert_eq!(
            game.oob
                .effective_parent(id, game.clock.elapsed())
                .map(FormationRecord::id),
            parent
        );
    }
}

#[test]
fn command_transfer_free_play_batch_preserves_manual_orders_identity_and_save_continuation() {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    let mut game = crate::build_northern_italy_free_play(map.clone(), rivers.clone()).unwrap();
    let side = FactionId::SideA;
    let owner = game.unique_country_for_faction(side).unwrap();
    let enemy = game.unique_country_for_faction(FactionId::SideB).unwrap();
    let create = |state: &mut GameState, ids: [u32; 2]| {
        let result = state
            .apply_country_command(
                owner,
                &GameCommand::CreateCorps {
                    issuing_faction: side,
                    subordinate_formations: ids.map(FormationId::new).to_vec(),
                },
            )
            .unwrap();
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("{result:?}");
        };
        corps_id
    };
    let first = create(&mut game, [112, 115]);
    let second = create(&mut game, [130, 140]);
    let selected = [140, 110].map(FormationId::new);
    let command = game
        .preview_command_transfer(owner, &selected, Some(first))
        .unwrap();
    let before = game.clone();
    assert!(game.apply_country_command(enemy, &command).is_err());
    assert!(game.apply_faction_command(side, &command).is_err());
    assert_eq!(
        game.apply_command(&command),
        CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
            AssignmentRejection::CountryAuthorityRequired
        ))
    );
    assert_eq!(game, before);
    let unit_id = UnitId::new(1001);
    let destination = game
        .unit(unit_id)
        .unwrap()
        .position()
        .checked_neighbours()
        .unwrap()
        .into_iter()
        .find(|coord| {
            game.occupants_at(*coord).is_empty()
                && game.control_at(*coord) == Some(TerritorialControl::Controlled(side))
                && game
                    .map()
                    .get(*coord)
                    .is_some_and(|cell| cell.is_traversable())
        })
        .unwrap();
    game.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id,
        destination,
    });
    assert!(
        game.order(unit_id)
            .is_some_and(|order| order.status().is_active())
    );
    // An unrelated manual order after preview remains under its original owner.
    assert_eq!(
        game.preview_command_transfer(owner, &selected, Some(first))
            .unwrap(),
        command
    );
    apply_transfer(&mut game, &selected, Some(first));
    assert_eq!(game.independent_commands(owner).len(), 2);
    let before = game.clone();
    assert_eq!(
        game.apply_country_command(owner, &command).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
            AssignmentRejection::StaleMembership
        ))
    );
    assert_eq!(game, before);
    game.advance_one_tick();
    apply_transfer(&mut game, &selected, Some(second));
    assert_eq!(
        game.oob
            .effective_parent(selected[0], SimTick::ZERO)
            .unwrap()
            .id(),
        first
    );
    let next_id = game.next_operational_assignment_id;
    apply_transfer(&mut game, &selected, None);
    assert_eq!(game.next_operational_assignment_id, next_id);
    assert_eq!(game.independent_commands(owner).len(), 4);
    let form_army = |state: &mut GameState, child| {
        let result = state
            .apply_country_command(
                owner,
                &GameCommand::FormArmy {
                    issuing_faction: side,
                    subordinate_formations: vec![child],
                },
            )
            .unwrap();
        let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = result
        else {
            panic!("{result:?}");
        };
        army
    };
    let army_one = form_army(&mut game, first);
    let army_two = form_army(&mut game, selected[0]);
    // Exercise returning the last organic Corps to an explicitly retained HQ.
    game.apply_country_command(
        owner,
        &GameCommand::SetCommandRetention {
            formation: army_two,
            retain: true,
        },
    )
    .unwrap();
    let organic_corps = game.oob.effective_children(army_two, game.clock.elapsed())[0].id();
    assert_eq!(
        game.preview_command_transfer(owner, &[organic_corps], None),
        Err(AssignmentRejection::OrganicSuperior(army_two))
    );
    apply_transfer(&mut game, &[second], Some(army_one));
    apply_transfer(&mut game, &[second], Some(army_two));
    apply_transfer(&mut game, &[second], None);
    apply_transfer(&mut game, &[organic_corps], Some(army_one));
    apply_transfer(&mut game, &[organic_corps], Some(army_two));
    assert!(
        game.oob
            .active_operational_assignment(organic_corps, game.clock.elapsed())
            .is_none()
    );
    game.validate_countries().unwrap();
    let mut restored = crate::FrozenSimulation::capture(&game)
        .unwrap()
        .restore_with_supply_environment(map, rivers, crate::free_play_supply_config())
        .unwrap();
    assert_eq!(game, restored);
    game.advance_ticks(4);
    restored.advance_ticks(4);
    assert_eq!(game, restored);
}

#[test]
fn reinforcement_keeps_delegation_and_updates_roster_when_the_source_acquires_duties() {
    use crate::{ArmyFormationResult, FrontLineEdge, HexDirection};
    use ech_core::MicroHexCoord;

    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    let mut game = crate::build_northern_italy_free_play(map.clone(), rivers.clone()).unwrap();
    let issuing_faction = FactionId::SideA;
    let country = game.unique_country_for_faction(issuing_faction).unwrap();
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = game
        .apply_country_command(
            country,
            &GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations: [110, 112, 115].map(FormationId::new).to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("create initial Army")
    };
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = game
        .apply_country_command(
            country,
            &GameCommand::CreateCorps {
                issuing_faction,
                subordinate_formations: [130, 140].map(FormationId::new).to_vec(),
            },
        )
        .unwrap()
    else {
        panic!("create reinforcement Corps")
    };
    let draw = |game: &mut GameState, commanding_formation| {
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
        let result = game
            .apply_country_command(
                country,
                &GameCommand::CreateDefensiveFrontLineOrder {
                    issuing_faction,
                    commanding_formation,
                    edges,
                },
            )
            .unwrap();
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("{result:?}")
        };
        order_id
    };
    let proposal = game
        .preview_command_transfer(country, &[corps_id], Some(army))
        .unwrap();
    let blocked = |game: &GameState| {
        game.independent_commands(country)
            .iter()
            .find(|r| r.formation == corps_id)
            .unwrap()
            .blocked
            .clone()
    };
    assert_eq!(blocked(&game), None);
    let source = draw(&mut game, corps_id);
    let conflict = AssignmentRejection::FrontLineConflict(corps_id);
    assert_eq!(blocked(&game), Some(conflict.clone()));
    assert!(game.country_command_parents(country, corps_id).is_empty());
    let before = game.clone();
    assert_eq!(
        game.apply_country_command(country, &proposal).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(conflict))
    );
    assert_eq!(game, before);
    game.apply_country_command(
        country,
        &GameCommand::DeleteFrontLineOrder {
            issuing_faction,
            order_id: source,
        },
    )
    .unwrap();
    assert_eq!(blocked(&game), None);
    let source = draw(&mut game, army);
    assert_eq!(blocked(&game), None);
    assert_eq!(game.country_command_parents(country, corps_id), [army]);
    let before = game.clone();
    apply_transfer(&mut game, &[corps_id], Some(army));
    assert_eq!(game.army_delegation(source), before.army_delegation(source));
    assert!(game.front_line_orders().eq(before.front_line_orders()));
    assert_eq!(game.reinforcement_front(corps_id), Some(source));
    assert!(game.front_line_order_for_formation(corps_id).is_none());
    assert_eq!(
        game.preview_front_line_join(issuing_faction, source, corps_id),
        Err(FrontLineRejection::ParticipationRequiresCorps)
    );
    let mut restored = crate::FrozenSimulation::capture(&game)
        .unwrap()
        .restore_with_supply_environment(map, rivers, crate::free_play_supply_config())
        .unwrap();
    assert_eq!(game, restored);
    game.advance_ticks(4);
    restored.advance_ticks(4);
    assert_eq!(game, restored);
    assert_eq!(restored.reinforcement_front(corps_id), Some(source));
    assert!(restored.front_line_order_for_formation(corps_id).is_none());
}

#[test]
fn command_transfer_rejects_bad_batch_and_revalidates_new_frontage_before_commit() {
    let mut game = fixture();
    let owner = CountryId::legacy(FactionId::SideA);
    let [corps, division, loose, regiment, brigade] =
        [102, 110, 140, 112, 115].map(FormationId::new);
    let mut oob = game.oob.definition().clone();
    oob.policy.division_max_manoeuvre_formations = 4;
    game.install_order_of_battle(oob).unwrap();
    let before = game.clone();
    assert!(
        game.preview_command_transfer(owner, &[regiment], Some(division))
            .is_ok()
    );
    assert!(
        game.preview_command_transfer(owner, &[brigade], Some(division))
            .is_ok()
    );
    for (ids, target, reason) in [
        (
            vec![regiment, brigade],
            division,
            AssignmentRejection::CapacityReached,
        ),
        (
            vec![loose, FormationId::new(210)],
            corps,
            AssignmentRejection::WrongFaction,
        ),
        (vec![corps], division, AssignmentRejection::Cycle),
        (
            vec![corps, division],
            loose,
            AssignmentRejection::InvalidTransferSelection,
        ),
        (
            vec![division, loose],
            corps,
            AssignmentRejection::SameSuperior,
        ),
    ] {
        assert_eq!(
            game.preview_command_transfer(owner, &ids, Some(target)),
            Err(reason.clone())
        );
        assert_eq!(
            game.apply_command(&GameCommand::TransferFormations {
                issuing_faction: FactionId::SideA,
                formations: ids,
                parent: Some(target),
                expected_membership_revision: game.operational_membership_revision(),
            }),
            CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(reason))
        );
    }
    assert_eq!(game, before);
    let command = game
        .preview_command_transfer(owner, &[division], None)
        .unwrap();
    crate::install_provisional_front_lines(&mut game).unwrap();
    let before = game.clone();
    assert_eq!(
        game.apply_country_command(owner, &command).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
            AssignmentRejection::FrontLineConflict(division)
        ))
    );
    assert_eq!(game, before);
}

#[test]
fn command_transfer_preserves_reserve_rosters_and_army_delegation() {
    let mut game = fixture();
    let side = FactionId::SideA;
    let owner = CountryId::legacy(side);
    let [army, corps, division] = [101, 102, 110].map(FormationId::new);
    let proposal = game
        .preview_command_transfer(owner, &[division], None)
        .unwrap();
    let reserve = |designated| GameCommand::SetReserveFormation {
        issuing_faction: side,
        owner: corps,
        formation: division,
        designated,
    };
    game.apply_command(&reserve(true));
    assert!(game.reserve_formation(division).is_some());
    let before = game.clone();
    assert_eq!(
        game.apply_country_command(owner, &proposal).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
            AssignmentRejection::OperationalConflict(division)
        ))
    );
    assert_eq!(game, before);
    game.apply_command(&reserve(false));
    let [order_id, _] = crate::install_provisional_front_lines(&mut game).unwrap();
    let edges = game.front_line_order(order_id).unwrap().edges().to_vec();
    game.apply_command(&GameCommand::DeleteFrontLineOrder {
        issuing_faction: side,
        order_id,
    });
    let result = game.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: side,
        commanding_formation: army,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    assert!(game.army_delegation(order_id).is_some());
    let before = game.clone();
    assert_eq!(
        game.apply_country_command(owner, &proposal).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
            AssignmentRejection::FrontLineConflict(army)
        ))
    );
    assert_eq!(game, before);
}

#[test]
fn independent_commands_count_effective_roots_across_assignment_loss_and_restore() {
    let mut game = standard_fixture();
    game.enable_named_commanders(1).unwrap();
    let side = FactionId::SideA;
    let country = CountryId::legacy(side);
    let division = FormationId::new(110);
    let regiment = FormationId::new(112);
    let summary = |state: &GameState, formation| {
        state
            .independent_commands(country)
            .iter()
            .find(|row| row.formation == formation)
            .cloned()
            .unwrap()
    };
    assert_eq!(game.independent_commands(country).len(), 5);
    assert_eq!(summary(&game, division).battalions, 9);
    assert!(game.can_keep_independent(country, division));
    assert_eq!(
        summary(&game, division).blocked,
        Some(AssignmentRejection::NoLegalSuperior)
    );
    assert_eq!(summary(&game, regiment).battalions, 3);
    assert_eq!(summary(&game, regiment).blocked, None);
    let revision = game.independent_commands_revision();
    let result = game
        .apply_country_command(
            country,
            &GameCommand::AssignFormation {
                issuing_faction: side,
                formation: regiment,
                parent: division,
                expected_membership_revision: game.operational_membership_revision(),
            },
        )
        .unwrap();
    assert!(matches!(
        result,
        CommandResult::CommandAssignment(CommandAssignmentResult::Assigned { .. })
    ));
    assert!(game.independent_commands_revision() > revision);
    assert_eq!(game.independent_commands(country).len(), 4);
    assert_eq!(summary(&game, division).battalions, 12);
    assert!(game.oob.administrative_parent(regiment).is_none());
    game.defeat_unit(UnitId::new(1001));
    assert_eq!(summary(&game, division).battalions, 11);
    assert_eq!(
        game.independent_commands(CountryId::legacy(FactionId::SideB))
            .len(),
        5
    );
    let restored = crate::FrozenSimulation::capture(&game)
        .unwrap()
        .restore(game.map().clone())
        .unwrap();
    assert_eq!(
        restored.independent_commands(country),
        game.independent_commands(country)
    );
    assert_eq!(restored, game);
}

#[test]
fn independent_commands_future_cycle_blocks_the_preview_and_submission() {
    let mut game = fixture();
    let side = FactionId::SideA;
    let owner = CountryId::legacy(side);
    let child = FormationId::new(140);
    let parent = FormationId::new(102);
    let mut oob = game.oob.definition().clone();
    oob.operational_assignments.push(OperationalAssignment {
        assignment_id: 998,
        assignee: parent,
        operational_parent: child,
        effective_tick: SimTick::new(10),
        expiry_tick: Some(SimTick::new(12)),
        sequence: 998,
    });
    game.install_order_of_battle(oob).unwrap();
    assert!(!game.country_command_parents(owner, child).contains(&parent));
    let row = game
        .independent_commands(owner)
        .iter()
        .find(|row| row.formation == child)
        .unwrap();
    assert_eq!(row.blocked, Some(AssignmentRejection::Cycle));
    let before = game.clone();
    assert_eq!(
        game.apply_country_command(
            owner,
            &GameCommand::AssignFormation {
                issuing_faction: side,
                formation: child,
                parent,
                expected_membership_revision: game.operational_membership_revision(),
            }
        ),
        Ok(CommandResult::CommandAssignment(
            CommandAssignmentResult::Rejected(AssignmentRejection::Cycle)
        ))
    );
    assert_eq!(game, before);
    game.advance_ticks(13);
    assert!(game.country_command_parents(owner, child).contains(&parent));
}

#[test]
fn independent_battalion_visibility_and_assignment_follow_its_existing_hq_requirement() {
    let mut game = standard_fixture();
    let side = FactionId::SideA;
    let country = CountryId::legacy(side);
    let unit = UnitId::new(1001);
    let leaf = game.oob.battalion_formation_for_unit(unit).unwrap().id();
    let mut oob = game.oob.definition().clone();
    let index = oob
        .formations
        .iter()
        .position(|node| node.id() == leaf)
        .unwrap();
    oob.formations[index] = FormationRecord::new(
        leaf,
        FormationKind::BattalionFormation,
        side,
        "Independent Battalion",
        None,
        999,
        Some(unit),
        None,
        true,
    )
    .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
    game.install_order_of_battle(oob.clone()).unwrap();
    game.enable_named_commanders(1).unwrap();
    let row = game
        .independent_commands(country)
        .iter()
        .find(|row| row.formation == leaf)
        .unwrap();
    assert_eq!(row.battalions, 1);
    assert!(!game.can_keep_independent(country, leaf));
    assert_eq!(
        row.blocked,
        Some(AssignmentRejection::NotIndependentHeadquarters)
    );
    assert!(game.country_command_parents(country, leaf).is_empty());
    let mut lost = game.clone();
    lost.defeat_unit(unit);
    assert!(
        !lost
            .independent_commands(country)
            .iter()
            .any(|row| row.formation == leaf)
    );
    // An authored own HQ enables only the existing legal echelons.
    let hq = UnitId::new(50000);
    let coord = game
        .map()
        .iter()
        .map(|cell| cell.coordinate())
        .find(|coord| {
            game.occupants_at(*coord).is_empty() && game.map().get(*coord).unwrap().is_traversable()
        })
        .unwrap();
    game.insert_unit(Unit::new_with_role(
        hq,
        side,
        "Battalion HQ",
        coord,
        MovementProfile::ProvisionalGround,
        UnitRole::Headquarters,
    ))
    .unwrap();
    oob.formations[index] = FormationRecord::new(
        leaf,
        FormationKind::BattalionFormation,
        side,
        "Independent Battalion",
        None,
        999,
        Some(unit),
        Some(hq),
        true,
    )
    .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
    game.install_order_of_battle(oob).unwrap();
    let parents = game.country_command_parents(country, leaf);
    assert!(parents.contains(&FormationId::new(112)));
    assert!(!parents.contains(&FormationId::new(110)));
    assert!(matches!(
        game.apply_country_command(
            country,
            &GameCommand::AssignFormation {
                issuing_faction: side,
                formation: leaf,
                parent: FormationId::new(112),
                expected_membership_revision: game.operational_membership_revision(),
            }
        ),
        Ok(CommandResult::CommandAssignment(
            CommandAssignmentResult::Assigned { .. }
        ))
    ));
    assert!(
        !game
            .independent_commands(country)
            .iter()
            .any(|row| row.formation == leaf)
    );
}

#[test]
fn named_officers_are_deterministic_counted_people_with_scenario_ages() {
    let mut state = standard_fixture();
    let before_personnel = state.personnel.clone();
    let mut second = state.clone();
    state.enable_named_commanders(910).unwrap();
    second.enable_named_commanders(910).unwrap();
    assert_eq!(state.command_personnel, second.command_personnel);
    assert_eq!(state.personnel, before_personnel);
    for officer in state.command_personnel_state().officers() {
        assert!((29..=49).contains(&officer.age(state.clock().calendar())));
        assert_eq!(
            officer.portrait_asset(),
            crate::OFFICER_PORTRAIT_PLACEHOLDER
        );
    }
    let commander = state
        .commander_for_formation(FormationId::new(10001))
        .unwrap();
    assert_eq!(commander.rank, OfficerRank::LieutenantColonel);
    let old_age = commander.age(state.clock().calendar());
    let mut future = *state.clock();
    future.advance_by(365 * 24 * 4);
    assert_eq!(commander.age(future.calendar()), old_age + 1);
    assert_eq!(state.validate_named_commanders(), Ok(()));
}

#[test]
fn logical_regiment_billets_share_real_container_without_phantom_people() {
    let mut state = standard_fixture();
    state.enable_named_commanders(1).unwrap();
    let regiment = FormationId::new(111);
    let container = state.formation_officer_container(regiment).unwrap();
    assert!(state.oob.descendant_unit_ids(regiment).contains(&container));
    assert_eq!(state.commanders_for_formation(regiment).len(), 2);
    for (unit, names) in &state.command_personnel.indexes.by_container {
        assert!(
            names.len() <= state.unit_personnel_status(*unit).unwrap().actual.officers as usize
        );
        let slots = names
            .iter()
            .map(|id| state.command_personnel.records[id].personnel_slot)
            .collect::<BTreeSet<_>>();
        assert_eq!(slots.len(), names.len());
    }
    let roster_before = state.personnel.clone();
    for _ in 0..10 {
        let _ = state.commanders_for_formation(regiment);
        let _ = state.independent_hq_alert(FactionId::SideA);
    }
    assert_eq!(state.personnel, roster_before);
}

#[test]
fn deputy_succeeds_with_same_identity_and_rank_after_commander_casualty() {
    let mut state = standard_fixture();
    state.enable_named_commanders(2).unwrap();
    let formation = FormationId::new(10001);
    let commander = state.commander_for_formation(formation).unwrap().id;
    let deputy = state
        .commanders_for_formation(formation)
        .iter()
        .find(|officer| officer.billet == OfficerBillet::Deputy)
        .unwrap()
        .id;
    let rank = state.command_personnel.records[&deputy].rank;
    let mut actual = state
        .unit_personnel_status(UnitId::new(1001))
        .unwrap()
        .actual;
    actual.officers -= 1;
    state
        .set_initial_unit_personnel(UnitId::new(1001), actual)
        .unwrap();
    assert_eq!(
        state.command_personnel.records[&commander].status,
        OfficerStatus::Lost
    );
    assert_eq!(state.command_personnel.records[&commander].formation, None);
    assert_eq!(state.commander_for_formation(formation).unwrap().id, deputy);
    assert_eq!(state.commander_for_formation(formation).unwrap().rank, rank);
    assert_eq!(state.validate_named_commanders(), Ok(()));
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn repeated_officer_losses_can_remove_every_named_occupant_and_leave_vacancies() {
    let mut state = standard_fixture();
    state.enable_named_commanders(3).unwrap();
    let unit = UnitId::new(1001);
    let initial_names = state.command_personnel.indexes.by_container[&unit].clone();
    let reserve = state.personnel_pools(FactionId::SideA);
    for remaining in (0..20).rev() {
        let mut actual = state.unit_personnel_status(unit).unwrap().actual;
        actual.officers = remaining;
        state.set_initial_unit_personnel(unit, actual).unwrap();
        assert_eq!(state.validate_named_commanders(), Ok(()));
    }
    assert!(
        initial_names
            .iter()
            .all(|id| state.command_personnel.records[id].status == OfficerStatus::Lost)
    );
    assert!(
        state
            .commanders_for_formation(FormationId::new(10001))
            .is_empty()
    );
    assert_eq!(state.personnel_pools(FactionId::SideA), reserve);
    assert_eq!(
        state.unit_personnel_status(unit).unwrap().losses.officers,
        20
    );
}

#[test]
fn alert_scopes_real_unassigned_hqs_and_excludes_roots_and_kept_independents() {
    let state = fixture();
    assert_eq!(
        state.independent_hq_alert(FactionId::SideA).ready,
        vec![FormationId::new(140)]
    );
    assert_eq!(
        state.independent_hq_alert(FactionId::SideB).ready,
        vec![FormationId::new(240)]
    );
    for faction in [FactionId::SideA, FactionId::SideB] {
        assert!(
            state
                .independent_hq_alert(faction)
                .no_legal_parent
                .is_empty()
        );
    }
    assert!(state.formation_kept_independent(FormationId::new(112)));
    assert!(
        state
            .eligible_command_parents(FactionId::SideA, FormationId::new(140))
            .contains(&FormationId::new(102))
    );
    assert!(
        state
            .eligible_command_parents(FactionId::SideB, FormationId::new(140))
            .is_empty()
    );
    let mut without_higher_parent = standard_fixture();
    without_higher_parent.enable_named_commanders(4).unwrap();
    assert!(
        without_higher_parent
            .independent_hq_alert(FactionId::SideA)
            .no_legal_parent
            .contains(&FormationId::new(140))
    );
}

#[test]
fn assignment_preserves_subtree_names_people_and_existing_manual_orders() {
    let mut state = fixture();
    let unit = UnitId::new(1041);
    let origin = state.unit(unit).unwrap().position();
    if let Some(destination) = origin
        .checked_neighbours()
        .unwrap()
        .into_iter()
        .find(|coordinate| {
            state
                .map()
                .get(*coordinate)
                .is_some_and(|tile| tile.is_traversable())
                && state.occupants_at(*coordinate).is_empty()
                && state.control_at(*coordinate)
                    == Some(TerritorialControl::Controlled(FactionId::SideA))
        })
    {
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: unit,
            destination,
        });
    }
    let units = state.units.clone();
    let personnel = state.personnel.clone();
    let names = state.command_personnel.records.clone();
    let orders = state.orders.clone();
    let organic = state.oob.descendant_unit_ids(FormationId::new(140));
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::AssignFormation {
                issuing_faction: FactionId::SideA,
                formation: FormationId::new(140),
                parent: FormationId::new(102),
                expected_membership_revision: state.operational_membership_revision(),
            },
        )
        .unwrap();
    assert_eq!(
        result,
        CommandResult::CommandAssignment(CommandAssignmentResult::Assigned {
            formation: FormationId::new(140),
            parent: FormationId::new(102)
        })
    );
    assert_eq!(state.units, units);
    assert_eq!(state.personnel, personnel);
    assert_eq!(state.command_personnel.records, names);
    assert_eq!(state.orders, orders);
    assert_eq!(
        state.oob.descendant_unit_ids(FormationId::new(140)),
        organic
    );
    assert_eq!(
        state
            .oob
            .formation(FormationId::new(140))
            .unwrap()
            .administrative_parent(),
        None
    );
    assert!(
        state
            .independent_hq_alert(FactionId::SideA)
            .ready
            .is_empty()
    );
    assert_eq!(
        state
            .oob
            .effective_parent(FormationId::new(140), state.clock.elapsed())
            .unwrap()
            .id(),
        FormationId::new(102)
    );
}

#[test]
fn invalid_assignments_are_atomic_and_kept_independent_is_deliberate() {
    let state = fixture();
    for (child, parent, expected) in [
        (140, 140, AssignmentRejection::SelfParent),
        (140, 202, AssignmentRejection::WrongFaction),
        (102, 110, AssignmentRejection::Cycle),
        (140, 101, AssignmentRejection::InvalidEchelon),
        (
            140,
            99999,
            AssignmentRejection::UnknownFormation(FormationId::new(99999)),
        ),
    ] {
        let mut attempted = state.clone();
        let result = attempted.assign_personnel_command_formation(
            FactionId::SideA,
            FormationId::new(child),
            FormationId::new(parent),
            state.operational_membership_revision(),
        );
        assert_eq!(result, CommandAssignmentResult::Rejected(expected));
        assert_eq!(attempted, state);
    }
    let mut attempted = state.clone();
    assert_eq!(
        attempted.assign_personnel_command_formation(
            FactionId::SideA,
            FormationId::new(140),
            FormationId::new(102),
            0
        ),
        CommandAssignmentResult::Rejected(AssignmentRejection::StaleMembership)
    );
    assert_eq!(attempted, state);
    attempted.keep_personnel_command_independent(FactionId::SideA, FormationId::new(140), true);
    assert!(
        attempted
            .independent_hq_alert(FactionId::SideA)
            .ready
            .is_empty()
    );
    attempted.keep_personnel_command_independent(FactionId::SideA, FormationId::new(140), false);
    assert_eq!(
        attempted.independent_hq_alert(FactionId::SideA).ready,
        vec![FormationId::new(140)]
    );
}

#[test]
fn skipped_echelon_independent_regiment_assignment_is_legal_and_identity_stable() {
    let mut state = fixture();
    let before = state.command_personnel.records.clone();
    let result = state.assign_personnel_command_formation(
        FactionId::SideA,
        FormationId::new(112),
        FormationId::new(102),
        state.operational_membership_revision(),
    );
    assert!(matches!(result, CommandAssignmentResult::Assigned { .. }));
    assert_eq!(state.command_personnel.records, before);
    assert!(!state.formation_kept_independent(FormationId::new(112)));
    assert_eq!(
        state.oob.descendant_unit_ids(FormationId::new(112)).len(),
        3
    );
}

#[test]
fn destroyed_hq_has_no_active_commander_or_alert() {
    let mut state = fixture();
    state.defeat_unit(UnitId::new(1590));
    assert!(
        state
            .commanders_for_formation(FormationId::new(140))
            .is_empty()
    );
    assert!(
        state
            .independent_hq_alert(FactionId::SideA)
            .ready
            .is_empty()
    );
    assert_eq!(state.validate_named_commanders(), Ok(()));
}

#[test]
fn restore_rebuilds_indexes_without_rerolling_and_rejects_duplicate_slots() {
    let mut state = fixture();
    let binding = state.command_personnel.clone();
    let before = state.clone();
    state.command_personnel = Default::default();
    state.restore_named_commanders(binding.clone()).unwrap();
    assert_eq!(state, before);
    assert_eq!(
        state.independent_hq_alert(FactionId::SideA),
        before.independent_hq_alert(FactionId::SideA)
    );
    let mut invalid = binding;
    let ids = state.command_personnel.indexes.by_container[&UnitId::new(1001)].clone();
    let first_slot = invalid.records[&ids[0]].personnel_slot;
    invalid.records.get_mut(&ids[1]).unwrap().personnel_slot = first_slot;
    assert!(state.restore_named_commanders(invalid).is_err());
    assert_eq!(state, before);
    assert_eq!(state.validate_named_commanders(), Ok(()));
}

#[test]
fn rank_overrides_apply_to_appointments_without_recomputing_on_casualties() {
    let mut state = standard_fixture();
    let mut policy = AppointmentRankPolicy::default();
    policy.overrides.insert(
        (
            FactionId::SideA,
            FormationKind::BattalionFormation,
            OfficerBillet::Commander,
        ),
        OfficerRank::Major,
    );
    state
        .enable_named_commanders_with_policy(5, policy)
        .unwrap();
    assert_eq!(
        state
            .commander_for_formation(FormationId::new(10001))
            .unwrap()
            .rank,
        OfficerRank::Major
    );
    let current = state
        .unit_personnel_status(UnitId::new(1001))
        .unwrap()
        .actual;
    state
        .set_initial_unit_personnel(
            UnitId::new(1001),
            PersonnelCounts::new(current.regular / 2, current.ncos, current.officers),
        )
        .unwrap();
    assert_eq!(
        state
            .commander_for_formation(FormationId::new(10001))
            .unwrap()
            .rank,
        OfficerRank::Major
    );
}

#[test]
fn assignment_boundary_expiry_and_dead_parent_refresh_cached_alerts() {
    let mut state = fixture();
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 999,
            assignee: FormationId::new(140),
            operational_parent: FormationId::new(102),
            effective_tick: SimTick::ZERO,
            expiry_tick: Some(SimTick::new(1)),
            sequence: 999,
        });
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(state.independent_hq_counts(FactionId::SideA), (0, 0));
    state.advance_one_tick();
    assert_eq!(state.independent_hq_counts(FactionId::SideA), (0, 0));
    state.advance_one_tick();
    assert_eq!(state.independent_hq_counts(FactionId::SideA), (1, 0));
    state.defeat_unit(UnitId::new(1091));
    assert_eq!(state.independent_hq_counts(FactionId::SideA), (0, 1));
    assert_eq!(
        state.independent_hq_alert(FactionId::SideA).no_legal_parent,
        vec![FormationId::new(140)]
    );
}

#[test]
fn existing_capacity_future_attachment_and_temporary_group_constraints_apply() {
    let mut state = fixture();
    let mut definition = state.oob.definition().clone();
    definition.policy.division_max_manoeuvre_formations = 3;
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(
        state.assign_personnel_command_formation(
            FactionId::SideA,
            FormationId::new(112),
            FormationId::new(110),
            state.operational_membership_revision()
        ),
        CommandAssignmentResult::Rejected(AssignmentRejection::CapacityReached)
    );
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 998,
            assignee: FormationId::new(140),
            operational_parent: FormationId::new(102),
            effective_tick: SimTick::new(10),
            expiry_tick: None,
            sequence: 998,
        });
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(
        state.assign_personnel_command_formation(
            FactionId::SideA,
            FormationId::new(140),
            FormationId::new(102),
            state.operational_membership_revision()
        ),
        CommandAssignmentResult::Rejected(AssignmentRejection::FutureAssignment)
    );
    let request = crate::BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: crate::BattleGroupAction::Create {
            host: FormationId::new(112),
            name: "Personnel identity group".into(),
            loan_units: vec![UnitId::new(1001)],
            duration_ticks: Some(8),
        },
    };
    let preview = state.preview_battle_group(&request).unwrap();
    let names = state.command_personnel.records.clone();
    let personnel = state.personnel.clone();
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            },
        )
        .unwrap();
    assert!(matches!(
        result,
        CommandResult::BattleGroup(crate::BattleGroupCommandResult::Created { .. })
    ));
    assert_eq!(state.command_personnel.records, names);
    assert_eq!(state.personnel, personnel);
    let loans = state
        .battle_group_for_host(FormationId::new(112))
        .unwrap()
        .loans
        .clone();
    let other_request = crate::BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: crate::BattleGroupAction::Create {
            host: FormationId::new(115),
            name: "Other temporary host".into(),
            loan_units: vec![],
            duration_ticks: None,
        },
    };
    let preview = state.preview_battle_group(&other_request).unwrap();
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            },
        )
        .unwrap();
    let before_nested = state.clone();
    assert_eq!(
        state.assign_personnel_command_formation(
            FactionId::SideA,
            FormationId::new(112),
            FormationId::new(115),
            state.operational_membership_revision()
        ),
        CommandAssignmentResult::Rejected(AssignmentRejection::BattleGroupConflict)
    );
    assert_eq!(state, before_nested);
    assert_eq!(
        state.assign_personnel_command_formation(
            FactionId::SideA,
            FormationId::new(112),
            FormationId::new(102),
            state.operational_membership_revision()
        ),
        CommandAssignmentResult::Assigned {
            formation: FormationId::new(112),
            parent: FormationId::new(102)
        }
    );
    assert_eq!(
        state
            .battle_group_for_host(FormationId::new(112))
            .unwrap()
            .loans,
        loans
    );
    assert_eq!(state.command_personnel.records, names);
    assert_eq!(state.personnel, personnel);
    state.advance_ticks(8);
    assert!(state.battle_group_for_host(FormationId::new(112)).is_none());
    assert_eq!(
        state
            .oob
            .effective_parent(FormationId::new(10001), state.clock.elapsed())
            .unwrap()
            .id(),
        FormationId::new(111)
    );
    assert_eq!(
        state
            .oob
            .effective_parent(FormationId::new(112), state.clock.elapsed())
            .unwrap()
            .id(),
        FormationId::new(102)
    );
    assert_eq!(state.validate_named_commanders(), Ok(()));
}

#[test]
fn runtime_corps_starts_with_no_free_staff_and_names_arrive_only_after_officers() {
    let mut state = fixture();
    let initial = state.personnel_state().ledger().initial;
    let named_count = state.command_personnel.records.len();
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![FormationId::new(140), FormationId::new(115)],
            },
        )
        .unwrap();
    let CommandResult::CorpsCreation(CorpsCreationResult::Created {
        corps_id,
        headquarters_unit,
        ..
    }) = result
    else {
        panic!("unexpected Corps result {result:?}")
    };
    assert_eq!(
        state
            .unit_personnel_status(headquarters_unit)
            .unwrap()
            .actual
            .total(),
        0
    );
    assert!(state.commanders_for_formation(corps_id).is_empty());
    assert_eq!(state.command_personnel.records.len(), named_count);
    assert_eq!(state.personnel_state().ledger().initial, initial);
    for _ in 0..120 {
        state.advance_one_tick();
        if state
            .unit_personnel_status(headquarters_unit)
            .unwrap()
            .actual
            .officers
            > 0
        {
            break;
        }
    }
    let staff = state
        .unit_personnel_status(headquarters_unit)
        .unwrap()
        .actual
        .officers;
    assert!(
        staff > 0,
        "configured existing supply must deliver an officer to the new HQ"
    );
    assert_eq!(
        state.commanders_for_formation(corps_id).len(),
        staff.min(2) as usize
    );
    assert_eq!(state.validate_named_commanders(), Ok(()));
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn logical_regiment_refills_vacancies_from_next_live_container_after_destruction() {
    let mut state = standard_fixture();
    state.enable_named_commanders(481).unwrap();
    let regiment = FormationId::new(111);
    let original_names = state
        .commanders_for_formation(regiment)
        .iter()
        .map(|officer| officer.id)
        .collect::<Vec<_>>();
    let surviving_battalion_names = state
        .commanders_for_formation(FormationId::new(10002))
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    let reserves = [FactionId::SideA, FactionId::SideB].map(|side| state.personnel_pools(side));
    assert_eq!(
        state.formation_officer_container(regiment),
        Some(UnitId::new(1001))
    );
    state.defeat_unit(UnitId::new(1001));
    assert_eq!(
        state.formation_officer_container(regiment),
        Some(UnitId::new(1002))
    );
    assert_eq!(state.commanders_for_formation(regiment).len(), 2);
    assert!(
        original_names
            .iter()
            .all(|id| state.command_personnel.records[id].status == OfficerStatus::Lost)
    );
    assert!(
        state
            .commanders_for_formation(regiment)
            .iter()
            .all(|officer| officer.container == UnitId::new(1002))
    );
    assert_eq!(
        state
            .commanders_for_formation(FormationId::new(10002))
            .into_iter()
            .cloned()
            .collect::<Vec<_>>(),
        surviving_battalion_names
    );
    assert_eq!(
        [FactionId::SideA, FactionId::SideB].map(|side| state.personnel_pools(side)),
        reserves
    );
    assert_eq!(state.validate_named_commanders(), Ok(()));
    assert_eq!(state.validate_personnel(), Ok(()));
    let snapshot = crate::FrozenSimulation::capture(&state).unwrap();
    let restored = snapshot.restore(state.map().clone()).unwrap();
    assert_eq!(restored.command_personnel, state.command_personnel);
    assert_eq!(
        restored.formation_officer_container(regiment),
        Some(UnitId::new(1002))
    );
    state.defeat_unit(UnitId::new(1002));
    assert_eq!(
        state.formation_officer_container(regiment),
        Some(UnitId::new(1003))
    );
    state.defeat_unit(UnitId::new(1003));
    assert_eq!(state.formation_officer_container(regiment), None);
    assert!(state.commanders_for_formation(regiment).is_empty());
    assert_eq!(
        [FactionId::SideA, FactionId::SideB].map(|side| state.personnel_pools(side)),
        reserves
    );
    assert_eq!(state.validate_named_commanders(), Ok(()));
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn destroying_already_officer_empty_logical_container_still_rebinds() {
    let mut state = standard_fixture();
    state.enable_named_commanders(482).unwrap();
    let actual = state
        .unit_personnel_status(UnitId::new(1001))
        .unwrap()
        .actual;
    state
        .set_initial_unit_personnel(
            UnitId::new(1001),
            PersonnelCounts::new(actual.regular, actual.ncos, 0),
        )
        .unwrap();
    assert!(
        state
            .commanders_for_formation(FormationId::new(111))
            .is_empty()
    );
    state.defeat_unit(UnitId::new(1001));
    assert_eq!(
        state.formation_officer_container(FormationId::new(111)),
        Some(UnitId::new(1002))
    );
    assert_eq!(
        state.commanders_for_formation(FormationId::new(111)).len(),
        2
    );
    assert_eq!(state.validate_named_commanders(), Ok(()));
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn rebound_vacancies_use_same_physical_first_order_after_save_resume() {
    let mut state = standard_fixture();
    state.enable_named_commanders(483).unwrap();
    for id in [1001, 1002] {
        let unit = UnitId::new(id);
        let actual = state.unit_personnel_status(unit).unwrap().actual;
        state
            .set_initial_unit_personnel(unit, PersonnelCounts::new(actual.regular, actual.ncos, 0))
            .unwrap();
    }
    state.defeat_unit(UnitId::new(1001));
    assert!(
        state
            .commanders_for_formation(FormationId::new(111))
            .is_empty()
    );
    let mut restored = crate::FrozenSimulation::capture(&state)
        .unwrap()
        .restore(state.map().clone())
        .unwrap();
    assert_eq!(
        state.advance_one_tick_detailed(),
        restored.advance_one_tick_detailed()
    );
    assert_eq!(
        crate::FrozenSimulation::capture(&state)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        crate::FrozenSimulation::capture(&restored)
            .unwrap()
            .canonical_bytes()
            .unwrap()
    );
    assert_eq!(
        state
            .commanders_for_formation(FormationId::new(10002))
            .len(),
        2
    );
    assert_eq!(
        state.commanders_for_formation(FormationId::new(111)).len(),
        2
    );
}
