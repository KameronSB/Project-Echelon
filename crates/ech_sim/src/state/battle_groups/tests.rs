use super::*;
use ech_core::{Elevation, MicroHexTile, TerrainClass};

fn fixture() -> GameState {
    let mut map = MicroHexMap::new();
    for coord in MicroHexCoord::new(0, 0).checked_within_radius(8).unwrap() {
        map.insert(MicroHexTile::new(
            coord,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut state = GameState::new(map);
    for coord in state
        .map
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>()
    {
        state
            .set_control(coord, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    let mut formations = Vec::new();
    for parent in 1..=4_u32 {
        let hq = UnitId::new(100 + parent);
        state
            .insert_unit(Unit::new_with_role(
                hq,
                FactionId::SideA,
                "HQ",
                MicroHexCoord::new(parent as i32 - 3, -3),
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        formations.push(
            FormationRecord::new(
                FormationId::new(parent),
                FormationKind::Regiment,
                FactionId::SideA,
                format!("Regiment {parent}"),
                None,
                parent as u16,
                None,
                Some(hq),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for slot in 0..3_u32 {
            let id = UnitId::new(parent * 10 + slot);
            state
                .insert_unit(Unit::new(
                    id,
                    FactionId::SideA,
                    "Battalion",
                    MicroHexCoord::new(parent as i32 - 3, slot as i32 - 1),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            formations.push(FormationRecord::new(
                FormationId::new(1000 + id.value()),
                FormationKind::BattalionFormation,
                FactionId::SideA,
                "Battalion",
                Some(FormationId::new(parent)),
                slot as u16,
                Some(id),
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
        .enable_supply(crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: crate::SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(0, -3),
            output_per_cycle: 96,
            range_cost: 16,
        }]))
        .unwrap();
    state
}

fn create_request(duration: Option<u64>) -> BattleGroupRequest {
    BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: BattleGroupAction::Create {
            host: FormationId::new(1),
            name: "Temporary North".into(),
            loan_units: vec![UnitId::new(20), UnitId::new(30)],
            duration_ticks: duration,
        },
    }
}

fn submit(state: &mut GameState, request: BattleGroupRequest) -> BattleGroupCommandResult {
    let preview = state.preview_battle_group(&request).unwrap();
    let approved_handoffs = preview.required_handoffs.clone();
    let CommandResult::BattleGroup(result) = state
        .apply_faction_command(
            request.issuing_faction,
            &GameCommand::ApplyBattleGroup {
                preview: Box::new(preview),
                approved_handoffs,
            },
        )
        .unwrap()
    else {
        panic!("battle group result")
    };
    result
}

fn create(state: &mut GameState, duration: Option<u64>) -> BattleGroupId {
    let BattleGroupCommandResult::Created { group_id } = submit(state, create_request(duration))
    else {
        panic!("group created")
    };
    group_id
}

#[test]
fn independent_commands_refresh_effective_battalion_counts_on_group_loan_and_dissolution() {
    let mut state = fixture();
    state
        .enable_personnel(crate::PersonnelConfig::v1(
            [crate::PersonnelPools::new(10, 10, 10, 10); 2],
            crate::SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    state.enable_named_commanders(1).unwrap();
    let owner = crate::CountryId::legacy(FactionId::SideA);
    let counts = |state: &GameState| {
        state
            .independent_commands(owner)
            .iter()
            .map(|row| (row.formation.value(), row.battalions))
            .collect::<Vec<_>>()
    };
    let initial = counts(&state);
    assert_eq!(initial, vec![(1, 3), (2, 3), (3, 3), (4, 3)]);
    let group_id = create(&mut state, None);
    assert_eq!(counts(&state), vec![(1, 5), (2, 2), (3, 2), (4, 3)]);
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Dissolve { group_id },
        },
    );
    assert_eq!(counts(&state), initial);
}

#[test]
fn battle_group_two_donors_preserves_physical_units_supply_and_administration() {
    let mut state = fixture();
    let physical = state.units.clone();
    let stock = state.supply.clone();
    let formations = state.oob.definition().formations.clone();
    let id = create(&mut state, None);
    assert_eq!(state.units, physical);
    assert_eq!(state.supply, stock);
    assert_eq!(state.oob.definition().formations, formations);
    assert_eq!(
        state
            .formation_supply_summary(FormationId::new(1))
            .unwrap()
            .units,
        6
    );
    assert_eq!(
        state
            .operational_summary(FormationId::new(1))
            .unwrap()
            .line_units,
        5
    );
    assert_eq!(
        (1..=4)
            .map(|id| state
                .formation_supply_summary(FormationId::new(id))
                .unwrap()
                .units)
            .sum::<usize>(),
        16
    );
    assert_eq!(
        (1..=4)
            .map(|id| state
                .formation_supply_summary(FormationId::new(id))
                .unwrap()
                .demand_per_cycle)
            .sum::<u64>(),
        28
    );
    assert_eq!(
        state.effective_operational_manoeuvre_battalion_ids(FormationId::new(1)),
        [10, 11, 12, 20, 30].map(UnitId::new)
    );
    assert_eq!(
        state.effective_operational_manoeuvre_battalion_ids(FormationId::new(2)),
        [21, 22].map(UnitId::new)
    );
    let group = state.battle_group(id).unwrap();
    assert_eq!(
        group
            .loans
            .iter()
            .map(|loan| loan.source_parent)
            .collect::<Vec<_>>(),
        [FormationId::new(2), FormationId::new(3)]
    );
    assert_eq!(state.validate_battle_groups(), Ok(()));
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Dissolve { group_id: id },
        },
    );
    assert_eq!(state.units, physical);
    assert_eq!(state.supply, stock);
    assert_eq!(state.oob.definition().formations, formations);
    assert_eq!(
        state.effective_operational_manoeuvre_battalion_ids(FormationId::new(1)),
        [10, 11, 12].map(UnitId::new)
    );
    assert!(state.battle_groups().next().is_none());
}

#[test]
fn battle_group_rejections_are_transactional_stale_duplicate_wrong_faction_conflict_and_repeat() {
    let mut state = fixture();
    let preview = state.preview_battle_group(&create_request(None)).unwrap();
    let command = GameCommand::ApplyBattleGroup {
        preview: Box::new(preview.clone()),
        approved_handoffs: Vec::new(),
    };
    let before = state.clone();
    assert!(
        state
            .apply_faction_command(FactionId::SideB, &command)
            .is_err()
    );
    assert_eq!(state, before);
    let mut duplicate = create_request(None);
    if let BattleGroupAction::Create { loan_units, .. } = &mut duplicate.action {
        loan_units.push(UnitId::new(20));
    }
    assert_eq!(
        state.preview_battle_group(&duplicate),
        Err(BattleGroupRejection::DuplicateUnit(UnitId::new(20)))
    );
    assert_eq!(state, before);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(20),
        destination: MicroHexCoord::new(-4, 0),
    });
    let before = state.clone();
    assert_eq!(
        state.apply_command(&command),
        CommandResult::BattleGroup(BattleGroupCommandResult::Rejected(
            BattleGroupRejection::StalePreview
        ))
    );
    assert_eq!(state, before);
    create(&mut state, None);
    let before = state.clone();
    assert!(matches!(
        state.apply_command(&command),
        CommandResult::BattleGroup(BattleGroupCommandResult::Rejected(_))
    ));
    assert_eq!(state, before);
    let conflict = BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: BattleGroupAction::Create {
            host: FormationId::new(4),
            name: "No stealing".into(),
            loan_units: vec![UnitId::new(20)],
            duration_ticks: None,
        },
    };
    assert_eq!(
        state.preview_battle_group(&conflict),
        Err(BattleGroupRejection::ActiveAssignmentConflict(UnitId::new(
            20
        )))
    );
    assert_eq!(state, before);
}

#[test]
fn battle_group_return_preserves_preexisting_host_attachment_and_later_manual_order() {
    let mut state = fixture();
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 7,
            assignee: FormationId::new(1040),
            operational_parent: FormationId::new(1),
            effective_tick: SimTick::ZERO,
            expiry_tick: None,
            sequence: 7,
        });
    state.install_order_of_battle(definition).unwrap();
    let id = create(&mut state, None);
    assert_eq!(state.battle_group(id).unwrap().loans.len(), 2);
    let order = GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(20),
        destination: MicroHexCoord::new(-4, 0),
    };
    assert!(matches!(
        state.apply_command(&order),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let manual = state.order(UnitId::new(20)).cloned();
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Update {
                group_id: id,
                name: Some("Renamed".into()),
                add_units: Vec::new(),
                remove_units: vec![UnitId::new(20)],
            },
        },
    );
    assert_eq!(state.order(UnitId::new(20)), manual.as_ref());
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Dissolve { group_id: id },
        },
    );
    assert_eq!(state.order(UnitId::new(20)), manual.as_ref());
    assert_eq!(
        state
            .oob
            .active_operational_assignment(FormationId::new(1040), state.clock.elapsed())
            .unwrap()
            .assignment_id,
        7
    );
    assert!(state.unit(UnitId::new(101)).is_some());
}

#[test]
fn battle_group_expiry_is_tick_driven_idle_work_is_zero_and_continuation_is_deterministic() {
    let mut state = fixture();
    let id = create(&mut state, Some(3));
    state.reset_battle_group_work_diagnostics();
    let mut same = state.clone();
    for _ in 0..30 {
        assert_eq!(
            state.battle_group(id).unwrap().expires_at,
            Some(SimTick::new(3))
        );
    }
    assert_eq!(state.clock.elapsed(), SimTick::ZERO);
    for tick in 1..=3 {
        state.advance_one_tick();
        same.advance_one_tick();
        assert_eq!(state, same);
        if tick < 3 {
            assert!(state.battle_group(id).is_some());
            assert_eq!(state.battle_group_work_diagnostics().expiry_visits, 0);
        }
    }
    assert!(state.battle_group(id).is_none());
    assert_eq!(state.battle_group_work_diagnostics().expiry_visits, 1);
    assert_eq!(state.battle_group_work_diagnostics().changed_members, 2);
    state.reset_battle_group_work_diagnostics();
    state.advance_ticks(5);
    assert_eq!(
        state.battle_group_work_diagnostics(),
        BattleGroupWorkDiagnostics::default()
    );
}

#[test]
fn battle_group_host_loss_returns_loans_member_loss_releases_only_that_loan() {
    let mut state = fixture();
    let id = create(&mut state, None);
    state.defeat_unit(UnitId::new(20));
    state.process_battle_groups();
    assert_eq!(
        state
            .battle_group(id)
            .unwrap()
            .loans
            .iter()
            .map(|loan| loan.unit_id)
            .collect::<Vec<_>>(),
        [UnitId::new(30)]
    );
    state.defeat_unit(UnitId::new(101));
    state.process_battle_groups();
    assert!(state.battle_group(id).is_none());
    assert_eq!(
        state
            .oob
            .effective_parent(FormationId::new(1030), state.clock.elapsed())
            .unwrap()
            .id(),
        FormationId::new(3)
    );
    assert!(state.unit(UnitId::new(10)).is_some());
}

#[test]
fn battle_group_return_uses_changed_current_parent_and_preserves_newer_assignment() {
    let mut state = fixture();
    let id = create(&mut state, None);
    let mut definition = state.oob.definition().clone();
    // Swap administrative leaves, preserving each Regiment's structural bounds.
    for record in &mut definition.formations {
        if record.id() == FormationId::new(1020) || record.id() == FormationId::new(1040) {
            let parent = if record.id() == FormationId::new(1020) {
                FormationId::new(4)
            } else {
                FormationId::new(2)
            };
            *record = FormationRecord::new(
                record.id(),
                record.kind(),
                record.faction(),
                record.technical_label(),
                Some(parent),
                record.display_slot(),
                record.unit(),
                record.hq_unit(),
                record.is_active(),
            );
        }
    }
    let loan = state
        .battle_group(id)
        .unwrap()
        .loans
        .iter()
        .find(|loan| loan.unit_id == UnitId::new(30))
        .unwrap()
        .clone();
    definition
        .operational_assignments
        .retain(|a| a.assignment_id != loan.assignment_id);
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 900,
            assignee: loan.formation,
            operational_parent: FormationId::new(4),
            effective_tick: SimTick::ZERO,
            expiry_tick: None,
            sequence: 900,
        });
    state.install_order_of_battle(definition).unwrap();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(30),
        destination: MicroHexCoord::new(-4, 1),
    });
    let manual = state.order(UnitId::new(30)).cloned();
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Dissolve { group_id: id },
        },
    );
    assert_eq!(
        state
            .oob
            .effective_parent(FormationId::new(1020), state.clock.elapsed())
            .unwrap()
            .id(),
        FormationId::new(4)
    );
    assert_eq!(
        state
            .oob
            .active_operational_assignment(loan.formation, state.clock.elapsed())
            .unwrap()
            .assignment_id,
        900
    );
    assert_eq!(state.order(UnitId::new(30)), manual.as_ref());
}

fn line(state: &mut GameState, owner: FormationId) -> FrontLineOrderId {
    for coord in state
        .map
        .iter()
        .filter(|tile| tile.coordinate().q() >= 2)
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>()
    {
        state
            .set_control(coord, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: owner,
        edges: vec![FrontLineEdge::new(
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
            HexDirection::East,
        )],
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}")
    };
    order_id
}

#[test]
fn battle_group_affected_plans_require_explicit_handoffs_and_recipient_fresh_admission() {
    let mut state = fixture();
    let donor_source = line(&mut state, FormationId::new(2));
    let preview = state.preview_battle_group(&create_request(None)).unwrap();
    assert!(
        preview
            .required_handoffs
            .contains(&BattleGroupHandoff::FrontLine(donor_source))
    );
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::ApplyBattleGroup {
            preview: Box::new(preview),
            approved_handoffs: Vec::new()
        }),
        CommandResult::BattleGroup(BattleGroupCommandResult::Rejected(
            BattleGroupRejection::UnapprovedHandoffs
        ))
    );
    assert_eq!(state, before);
    let id = create(&mut state, None);
    assert!(state.front_line_order(donor_source).is_none());
    let host_source = line(&mut state, FormationId::new(1));
    assert!(
        state
            .defensive_operation(host_source)
            .unwrap()
            .participants
            .contains(&UnitId::new(20))
    );
    let add = BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: BattleGroupAction::Update {
            group_id: id,
            name: None,
            add_units: vec![UnitId::new(21)],
            remove_units: Vec::new(),
        },
    };
    let preview = state.preview_battle_group(&add).unwrap();
    assert!(
        preview
            .required_handoffs
            .contains(&BattleGroupHandoff::FrontLine(host_source))
    );
    assert!(
        !state
            .defensive_operation(host_source)
            .unwrap()
            .participants
            .contains(&UnitId::new(21))
    );
    let before = state.clone();
    let mut stale = preview.clone();
    stale.expected_membership_revision += 1;
    assert!(matches!(
        state.apply_command(&GameCommand::ApplyBattleGroup {
            approved_handoffs: stale.required_handoffs.clone(),
            preview: Box::new(stale)
        }),
        CommandResult::BattleGroup(BattleGroupCommandResult::Rejected(
            BattleGroupRejection::StalePreview
        ))
    ));
    assert_eq!(state, before);
    submit(&mut state, add);
    assert!(state.front_line_order(host_source).is_none());
    let fresh_source = line(&mut state, FormationId::new(1));
    let organic = state
        .defensive_operation(fresh_source)
        .unwrap()
        .participants
        .clone();
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Update {
                group_id: id,
                name: None,
                add_units: Vec::new(),
                remove_units: vec![UnitId::new(20)],
            },
        },
    );
    assert!(state.front_line_order(fresh_source).is_some());
    assert!(
        !state
            .defensive_operation(fresh_source)
            .unwrap()
            .participants
            .contains(&UnitId::new(20))
    );
    for unit in organic.into_iter().filter(|id| *id != UnitId::new(20)) {
        assert!(
            state
                .defensive_operation(fresh_source)
                .unwrap()
                .participants
                .contains(&unit)
        );
    }
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn player_march_releases_expiring_battle_group_loans_while_the_host_continues() {
    let mut state = fixture();
    let id = create(&mut state, Some(3));
    let review = state
        .preview_player_march(
            crate::RelocationRequest {
                issuing_faction: FactionId::SideA,
                formation: FormationId::new(1),
                hq_destination: MicroHexCoord::new(-4, -2),
                facing: HexDirection::East,
            },
            false,
        )
        .unwrap();
    let result = state.apply_command(&review.command());
    let CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted { plan_id }) =
        result
    else {
        panic!("{result:?}")
    };
    for id in [UnitId::new(20), UnitId::new(30)] {
        assert_eq!(state.relocation_owner(id), Some(plan_id));
    }
    let mut replay = state.clone();
    state.advance_ticks(4);
    replay.advance_ticks(4);
    assert_eq!(state, replay);
    assert!(state.battle_group(id).is_none());
    for member in &review.march.preview.participants {
        let loan = matches!(member.unit_id.value(), 20 | 30);
        assert_eq!(
            state.relocation_owner(member.unit_id),
            (!loan).then_some(plan_id)
        );
    }
    state.validate_movement_order_index().unwrap();
}

#[test]
fn battle_group_host_relocation_executes_whole_effective_roster_and_detach_preserves_manual() {
    let mut state = fixture();
    let id = create(&mut state, None);
    let preview = state
        .preview_formation_relocation(crate::RelocationRequest {
            issuing_faction: FactionId::SideA,
            formation: FormationId::new(1),
            hq_destination: MicroHexCoord::new(-4, -2),
            facing: HexDirection::East,
        })
        .unwrap();
    assert_eq!(
        preview
            .participants
            .iter()
            .filter(|p| p.role == UnitRole::Battalion)
            .count(),
        5
    );
    let before = state.units.clone();
    let result = state.apply_command(&GameCommand::RepositionFormation {
        preview: Box::new(preview),
    });
    let CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted { plan_id }) =
        result
    else {
        panic!("{result:?}")
    };
    assert_eq!(state.units, before);
    assert_eq!(state.relocation_owner(UnitId::new(20)), Some(plan_id));
    state.advance_ticks(16);
    assert!(state.units.values().any(|unit| {
        before
            .get(&unit.id())
            .is_some_and(|previous| previous.position() != unit.position())
    }));
    let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(20),
        destination: MicroHexCoord::new(-6, 0),
    });
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
    let manual = state.order(UnitId::new(20)).cloned();
    let stock = state.supply.clone();
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Update {
                group_id: id,
                name: None,
                add_units: Vec::new(),
                remove_units: vec![UnitId::new(20)],
            },
        },
    );
    assert_eq!(state.order(UnitId::new(20)), manual.as_ref());
    assert_eq!(state.supply, stock);
    assert_eq!(state.relocation_owner(UnitId::new(20)), None);
    state.refresh_formation_relocations();
    assert_eq!(state.order(UnitId::new(20)), manual.as_ref());
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn battle_group_host_invalid_name_duration_and_size_limits_fail_before_mutation() {
    let state = fixture();
    let before = state.clone();
    for (host, name, duration, units) in [
        (999, "Missing", None, vec![]),
        (1, "Bad\nname", None, vec![]),
        (1, "Duration", Some(0), vec![]),
        (1, "Duration", Some(u64::MAX), vec![UnitId::new(101)]),
        (
            1,
            "Large",
            None,
            vec![UnitId::new(20); MAX_BATTLE_GROUP_LOANS + 1],
        ),
    ] {
        assert!(
            state
                .preview_battle_group(&BattleGroupRequest {
                    issuing_faction: FactionId::SideA,
                    action: BattleGroupAction::Create {
                        host: FormationId::new(host),
                        name: name.into(),
                        duration_ticks: duration,
                        loan_units: units
                    }
                })
                .is_err()
        );
        assert_eq!(state, before);
    }
}

#[test]
fn battle_group_pending_missing_host_and_member_can_save_then_cleanup_without_replaying_transfers()
{
    for host_lost in [false, true] {
        let mut state = fixture();
        let id = create(&mut state, None);
        let mut definition = state.oob.definition().clone();
        if host_lost {
            definition.formations.retain(|record| {
                record.id() != FormationId::new(1)
                    && record.administrative_parent() != Some(FormationId::new(1))
            });
            definition
                .operational_assignments
                .retain(|assignment| assignment.operational_parent != FormationId::new(1));
        } else {
            definition
                .formations
                .retain(|record| record.id() != FormationId::new(1020));
            definition
                .operational_assignments
                .retain(|assignment| assignment.assignee != FormationId::new(1020));
        }
        state.install_order_of_battle(definition).unwrap();
        assert_eq!(state.validate_battle_groups(), Ok(()));
        let frozen = crate::FrozenSimulation::capture(&state).unwrap();
        let mut restored = frozen
            .restore_with_supply_environment(
                state.map.clone(),
                state.river_crossings().clone(),
                state.supply_config().unwrap().clone(),
            )
            .unwrap();
        assert_eq!(state, restored);
        state.advance_one_tick();
        restored.advance_one_tick();
        assert_eq!(state, restored);
        if host_lost {
            assert!(state.battle_group(id).is_none());
        } else {
            assert_eq!(state.battle_group(id).unwrap().loans.len(), 1);
        }
        assert!(state.unit(UnitId::new(20)).is_some());
    }
}

#[test]
fn battle_group_failed_expiry_retains_authority_and_bounded_retry_then_recovers() {
    let mut state = fixture();
    let id = create(&mut state, Some(1));
    let source = line(&mut state, FormationId::new(1));
    assert!(matches!(
        state.replace_movement_plan(
            UnitId::new(20),
            MicroHexCoord::new(-4, 1),
            UnitEntryCause::FrontlineDeployment,
            MovementPlanSource::FrontLine {
                order_id: source,
                deployment_revision: 1
            }
        ),
        CommandResult::MovementPlanReplaced { .. }
    ));
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(30),
            destination: MicroHexCoord::new(-4, 0)
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let manual = state.order(UnitId::new(30)).cloned();
    // Deliberately corrupt a referenced unit to exercise otherwise unreachable cleanup failure.
    let missing = state.units.remove(&UnitId::new(10)).unwrap();
    state.clock.advance();
    state.process_battle_groups();
    assert!(!state.order(UnitId::new(20)).unwrap().status().is_active());
    assert_eq!(state.order(UnitId::new(30)), manual.as_ref());
    assert!(state.battle_group(id).unwrap().return_unresolved);
    assert!(state.battle_groups.pending.contains(&id));
    assert!(state.battle_groups.due.is_empty());
    assert_eq!(state.battle_group(id).unwrap().loans.len(), 2);
    let mut rebuilt = state.battle_groups.clone();
    rebuilt.rebuild_indexes();
    assert_eq!(rebuilt.due, state.battle_groups.due);
    state.process_battle_groups();
    assert_eq!(state.battle_group_work_diagnostics().expiry_visits, 1);
    assert_eq!(state.battle_group_work_diagnostics().loss_visits, 1);
    state.units.insert(missing.id(), missing);
    state.process_battle_groups();
    assert!(state.battle_group(id).is_none());
    assert!(state.battle_groups.pending.is_empty());
}

#[test]
fn battle_group_unresolved_return_never_releases_a_newer_assignments_automatic_work() {
    let mut state = fixture();
    let id = create(&mut state, Some(1));
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 100,
            assignee: FormationId::new(1020),
            operational_parent: FormationId::new(4),
            effective_tick: SimTick::new(1),
            expiry_tick: None,
            sequence: 100,
        });
    state.install_order_of_battle(definition).unwrap();
    let source = line(&mut state, FormationId::new(4));
    state.clock.advance();
    assert!(matches!(
        state.replace_movement_plan(
            UnitId::new(20),
            MicroHexCoord::new(-4, 1),
            UnitEntryCause::FrontlineDeployment,
            MovementPlanSource::FrontLine {
                order_id: source,
                deployment_revision: 1
            }
        ),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let newer = state.order(UnitId::new(20)).cloned();
    state.units.remove(&UnitId::new(10));
    state.process_battle_groups();
    assert!(state.battle_group(id).unwrap().return_unresolved);
    assert_eq!(state.order(UnitId::new(20)), newer.as_ref());
    assert_eq!(
        state
            .oob
            .active_operational_assignment(FormationId::new(1020), state.clock.elapsed())
            .unwrap()
            .assignment_id,
        100
    );
}

#[test]
fn battle_group_later_nested_host_change_dissolves_descendant_without_touching_ancestor() {
    let mut state = fixture();
    let first = create(&mut state, None);
    let second = submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Create {
                host: FormationId::new(4),
                name: "Other".into(),
                loan_units: vec![UnitId::new(21)],
                duration_ticks: None,
            },
        },
    );
    let BattleGroupCommandResult::Created { group_id: second } = second else {
        panic!("second group")
    };
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 100,
            assignee: FormationId::new(4),
            operational_parent: FormationId::new(1),
            effective_tick: SimTick::ZERO,
            expiry_tick: None,
            sequence: 100,
        });
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(state.validate_battle_groups(), Ok(()));
    state.process_battle_groups();
    assert!(state.battle_group(first).is_some());
    assert!(state.battle_group(second).is_none());
    assert_eq!(
        state
            .oob
            .active_operational_assignment(FormationId::new(4), state.clock.elapsed())
            .unwrap()
            .assignment_id,
        100
    );
}

#[test]
fn battle_group_reserve_handoff_rejects_without_approval_then_releases_only_affected_designation() {
    let mut state = fixture();
    let mut definition = state.oob.definition().clone();
    for (assignment_id, child) in [(90, 2), (91, 3)] {
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id,
                assignee: FormationId::new(child),
                operational_parent: FormationId::new(4),
                effective_tick: SimTick::ZERO,
                expiry_tick: None,
                sequence: u64::from(assignment_id),
            });
    }
    state.install_order_of_battle(definition).unwrap();
    for formation in [2, 3] {
        assert_eq!(
            state.apply_command(&GameCommand::SetReserveFormation {
                issuing_faction: FactionId::SideA,
                owner: FormationId::new(4),
                formation: FormationId::new(formation),
                designated: true
            }),
            CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(
                FormationId::new(formation)
            ))
        );
        assert_eq!(
            state.apply_command(&GameCommand::CommitReserveFormation {
                issuing_faction: FactionId::SideA,
                owner: FormationId::new(4),
                formation: FormationId::new(formation),
            }),
            CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(
                FormationId::new(formation)
            ))
        );
    }
    assert!(state.command.reserve_due.values().any(|formations| {
        formations.contains(&FormationId::new(2)) && formations.contains(&FormationId::new(3))
    }));
    crate::FrozenSimulation::capture(&state).unwrap();
    let mut ordinary_clear = state.clone();
    assert_eq!(
        ordinary_clear.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner: FormationId::new(4),
            formation: FormationId::new(2),
            designated: false,
        }),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Removed(FormationId::new(
            2
        )))
    );
    crate::FrozenSimulation::capture(&ordinary_clear).unwrap();
    let unrelated = state.reserve_formation(FormationId::new(3)).cloned();
    let stock = state.supply.clone();
    let physical = state.units.clone();
    let request = BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: BattleGroupAction::Create {
            host: FormationId::new(1),
            name: "Reserve handoff".into(),
            loan_units: vec![UnitId::new(20)],
            duration_ticks: None,
        },
    };
    let preview = state.preview_battle_group(&request).unwrap();
    assert_eq!(
        preview.required_handoffs,
        vec![BattleGroupHandoff::ReserveFormation {
            owner: FormationId::new(4),
            formation: FormationId::new(2)
        }]
    );
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::ApplyBattleGroup {
            preview: Box::new(preview),
            approved_handoffs: Vec::new()
        }),
        CommandResult::BattleGroup(BattleGroupCommandResult::Rejected(
            BattleGroupRejection::UnapprovedHandoffs
        ))
    );
    assert_eq!(state, before);
    assert!(matches!(
        submit(&mut state, request),
        BattleGroupCommandResult::Created { .. }
    ));
    assert!(state.reserve_formation(FormationId::new(2)).is_none());
    assert_eq!(
        state.reserve_formation(FormationId::new(3)),
        unrelated.as_ref()
    );
    assert_eq!(state.units, physical);
    assert_eq!(state.supply, stock);
    assert!(!state.command.reserve_by_unit.contains_key(&UnitId::new(20)));
    assert!(
        state
            .command
            .reserve_due
            .values()
            .all(|formations| { !formations.contains(&FormationId::new(2)) })
    );
    assert!(
        state
            .command
            .reserve_due
            .values()
            .any(|formations| { formations.contains(&FormationId::new(3)) })
    );
    crate::FrozenSimulation::capture(&state).unwrap();
}

#[test]
fn battle_group_offensive_handoff_and_ordinary_deletion_retire_only_owned_timers() {
    let mut state = fixture();
    let donor_source = line(&mut state, FormationId::new(2));
    let other_source = line(&mut state, FormationId::new(4));
    let mut plans = Vec::new();
    for source in [donor_source, other_source] {
        let result = state.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![MicroHexCoord::new(2, 0), MicroHexCoord::new(2, 1)],
        });
        let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) = result
        else {
            panic!("{result:?}")
        };
        plans.push(id);
    }
    // Retained future wakeups can share a due tick. Capture proves the initial
    // authority is valid before exercising both production deletion paths.
    state
        .command
        .offensive_due
        .insert(100, plans.iter().copied().collect());
    state
        .command
        .offensive_due
        .insert(200, [plans[0]].into_iter().collect());
    crate::FrozenSimulation::capture(&state).unwrap();
    let mut ordinary_delete = state.clone();
    assert_eq!(
        ordinary_delete.apply_command(&GameCommand::DeleteOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: plans[0],
        }),
        CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Deleted(plans[0]))
    );
    assert_eq!(ordinary_delete.command.offensive_due.len(), 1);
    assert_eq!(
        ordinary_delete.command.offensive_due[&100],
        [plans[1]].into_iter().collect()
    );
    crate::FrozenSimulation::capture(&ordinary_delete).unwrap();
    let request = BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: BattleGroupAction::Create {
            host: FormationId::new(1),
            name: "Offensive timer handoff".into(),
            loan_units: vec![UnitId::new(20)],
            duration_ticks: None,
        },
    };
    let preview = state.preview_battle_group(&request).unwrap();
    assert_eq!(
        preview.required_handoffs,
        vec![BattleGroupHandoff::FrontLine(donor_source)]
    );
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::ApplyBattleGroup {
            preview: Box::new(preview),
            approved_handoffs: Vec::new(),
        }),
        CommandResult::BattleGroup(BattleGroupCommandResult::Rejected(
            BattleGroupRejection::UnapprovedHandoffs
        ))
    );
    assert_eq!(state, before);
    assert!(matches!(
        submit(&mut state, request),
        BattleGroupCommandResult::Created { .. }
    ));
    assert!(state.offensive_plan(plans[0]).is_none());
    assert_eq!(
        state.offensive_plan(plans[1]),
        before.offensive_plan(plans[1])
    );
    assert_eq!(state.command.offensive_due.len(), 1);
    assert_eq!(
        state.command.offensive_due[&100],
        [plans[1]].into_iter().collect()
    );
    assert_eq!(state.units, before.units);
    assert_eq!(state.supply, before.supply);
    crate::FrozenSimulation::capture(&state).unwrap();
}

#[test]
fn battle_group_host_hold_uses_full_roster_and_detach_releases_only_returning_objective_member() {
    let mut state = fixture();
    let id = create(&mut state, None);
    let source = line(&mut state, FormationId::new(1));
    let preview = state
        .preview_frontline_objective(crate::FrontLineObjectiveRequest {
            issuing_faction: FactionId::SideA,
            source,
            execution_source: None,
            objective: crate::FrontLineObjectiveSpec {
                target: MicroHexCoord::new(0, 0),
                ..Default::default()
            },
            relocation_handoffs: Vec::new(),
            offensive_handoff: None,
        })
        .unwrap();
    assert_eq!(preview.participants.len(), 5);
    assert!(
        preview.participants.contains(&UnitId::new(20))
            && preview.participants.contains(&UnitId::new(10))
    );
    assert!(matches!(
        state.apply_command(&GameCommand::SetFrontLineObjective {
            preview: Box::new(preview)
        }),
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated { .. })
    ));
    state.advance_ticks(4);
    submit(
        &mut state,
        BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Update {
                group_id: id,
                name: None,
                add_units: Vec::new(),
                remove_units: vec![UnitId::new(20)],
            },
        },
    );
    let objective = state.objective_for_source(source).unwrap();
    assert!(objective.released.contains(&UnitId::new(20)));
    assert!(!objective.released.contains(&UnitId::new(10)));
    assert!(!objective.assigned_holders.contains(&UnitId::new(20)));
    assert!(state.front_line_order(source).is_some());
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn battle_group_army_delegation_conflicts_reject_host_and_donor_atomically_until_normal_clear() {
    let mut state = fixture();
    let outside_request = BattleGroupRequest {
        issuing_faction: FactionId::SideA,
        action: BattleGroupAction::Create {
            host: FormationId::new(4),
            name: "Outside host".into(),
            loan_units: vec![UnitId::new(20)],
            duration_ticks: None,
        },
    };
    let stale = state.preview_battle_group(&outside_request).unwrap();
    let result = state.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: vec![
            FormationId::new(1),
            FormationId::new(2),
            FormationId::new(3),
        ],
    });
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = result
    else {
        panic!("{result:?}")
    };
    let source = line(&mut state, army);
    let delegation = state.army_delegation(source).unwrap().clone();
    let before = state.clone();
    for request in [create_request(None), outside_request.clone()] {
        assert_eq!(
            state.preview_battle_group(&request),
            Err(BattleGroupRejection::ArmyDelegationConflict(source))
        );
        assert_eq!(state, before);
    }
    assert_eq!(
        state.apply_command(&GameCommand::ApplyBattleGroup {
            preview: Box::new(stale),
            approved_handoffs: Vec::new()
        }),
        CommandResult::BattleGroup(BattleGroupCommandResult::Rejected(
            BattleGroupRejection::ArmyDelegationConflict(source)
        ))
    );
    assert_eq!(state, before);
    assert_eq!(state.army_delegation(source), Some(&delegation));
    let restored = crate::FrozenSimulation::capture(&state)
        .unwrap()
        .restore_with_supply_environment(
            state.map.clone(),
            state.river_crossings().clone(),
            state.supply_config().unwrap().clone(),
        )
        .unwrap();
    assert_eq!(state, restored);
    assert!(
        BattleGroupRejection::ArmyDelegationConflict(source)
            .to_string()
            .contains("clear that Army frontline")
    );
    assert_eq!(
        state.apply_command(&GameCommand::DeleteFrontLineOrder {
            issuing_faction: FactionId::SideA,
            order_id: source
        }),
        CommandResult::FrontLineOrder(FrontLineCommandResult::Deleted { order_id: source })
    );
    assert!(state.army_delegation(source).is_none());
    assert!(!state.command.army_pending.contains(&source));
    crate::FrozenSimulation::capture(&state).unwrap();
    assert!(
        delegation
            .children
            .values()
            .all(|child| state.front_line_order(*child).is_none())
    );
    // The same Corps remains legal as an independent frontline after Army intent is cleared.
    let corps = *delegation.children.keys().next().unwrap();
    let standalone = line(&mut state, corps);
    let preview = state.preview_battle_group(&outside_request).unwrap();
    assert!(
        preview
            .required_handoffs
            .contains(&BattleGroupHandoff::FrontLine(standalone))
    );
    assert!(matches!(
        submit(&mut state, outside_request),
        BattleGroupCommandResult::Created { .. }
    ));
    assert!(state.front_line_order(standalone).is_none());
    crate::FrozenSimulation::capture(&state).unwrap();
}
