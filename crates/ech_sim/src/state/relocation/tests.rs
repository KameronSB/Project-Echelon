use super::*;
use ech_core::{Elevation, MicroHexTile, TerrainClass};

mod march_tests;
mod player_march_tests;

const OWNER: FormationId = FormationId::new(10);
const HQ: UnitId = UnitId::new(100);

fn fixture(kind: FormationKind, counts: &[u16], subordinate_hqs: bool) -> GameState {
    let mut map = MicroHexMap::new();
    for coordinate in MicroHexCoord::new(0, 0).checked_within_radius(14).unwrap() {
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut state = GameState::new(map);
    for coordinate in state
        .map
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>()
    {
        state
            .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state
        .insert_unit(Unit::new_with_role(
            HQ,
            FactionId::SideA,
            "Actual HQ",
            MicroHexCoord::new(-8, 1),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
    let mut formations = vec![
        FormationRecord::new(
            OWNER,
            kind,
            FactionId::SideA,
            "Actual source",
            None,
            0,
            None,
            Some(HQ),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    ];
    let mut next_unit = 1;
    for (group, count) in counts.iter().enumerate() {
        let regiment = if kind == FormationKind::Regiment {
            OWNER
        } else {
            FormationId::new(20 + group as u32)
        };
        if regiment != OWNER {
            let hq = subordinate_hqs.then_some(UnitId::new(200 + group as u32));
            if let Some(hq) = hq {
                state
                    .insert_unit(Unit::new_with_role(
                        hq,
                        FactionId::SideA,
                        "Real subordinate HQ",
                        MicroHexCoord::new(-10, group as i32),
                        MovementProfile::ProvisionalGround,
                        UnitRole::Headquarters,
                    ))
                    .unwrap();
            }
            formations.push(FormationRecord::new(
                regiment,
                FormationKind::Regiment,
                FactionId::SideA,
                format!("Regiment {group}"),
                Some(OWNER),
                group as u16,
                None,
                hq,
                true,
            ));
        }
        for slot in 0..*count {
            let id = UnitId::new(next_unit);
            state
                .insert_unit(Unit::new(
                    id,
                    FactionId::SideA,
                    format!("Battalion {next_unit}"),
                    MicroHexCoord::new(-9 + group as i32, i32::from(slot) - 4),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            formations.push(FormationRecord::new(
                FormationId::new(1000 + next_unit),
                FormationKind::BattalionFormation,
                FactionId::SideA,
                "Leaf",
                Some(regiment),
                slot,
                Some(id),
                None,
                true,
            ));
            next_unit += 1;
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

fn request() -> RelocationRequest {
    RelocationRequest {
        issuing_faction: FactionId::SideA,
        formation: OWNER,
        hq_destination: MicroHexCoord::new(-3, 0),
        facing: HexDirection::East,
    }
}

fn admit(state: &mut GameState) -> RelocationPlanId {
    let preview = state.preview_formation_relocation(request()).unwrap();
    let result = state.apply_command(&GameCommand::RepositionFormation {
        preview: Box::new(preview),
    });
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = result
    else {
        panic!("{result:?}")
    };
    plan_id
}

#[test]
fn player_order_legacy_relocation_rechecks_manual_holds_before_installation() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let preview = state.preview_formation_relocation(request()).unwrap();
    state.apply_command(&GameCommand::PlayerOrder {
        unit_ids: vec![HQ],
        target: MicroHexCoord::new(-7, 1),
        append: false,
    });
    state.advance_ticks(40);
    assert!(state.has_player_order(HQ));
    let before = state.clone();
    let result = state.apply_command(&GameCommand::RepositionFormation {
        preview: Box::new(preview),
    });
    assert!(matches!(
        result,
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::WithdrawalRequired(_)
        ))
    ));
    assert!(state == before);
    state.apply_command(&GameCommand::ResumePlan { unit_ids: vec![HQ] });
    state.preview_formation_relocation(request()).unwrap();
}

#[test]
fn player_order_invalid_ownership_cannot_cancel_relocation_on_resume() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let plan = admit(&mut state);
    assert_eq!(state.relocation_owner(HQ), Some(plan));
    state.player_orders.insert(HQ);
    assert!(state.validate_persistence_bounds().is_err());
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::ResumePlan { unit_ids: vec![HQ] }),
        CommandResult::PlanResumed {
            unit_ids: Vec::new()
        }
    );
    assert!(state == before);
}

#[test]
fn relocation_three_regiments_have_distinct_coherent_destinations_and_pure_determinism() {
    let state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let before = state.clone();
    let preview = state.preview_formation_relocation(request()).unwrap();
    assert_eq!(
        preview,
        state.preview_formation_relocation(request()).unwrap()
    );
    assert_eq!(state, before);
    assert_eq!(preview.participants.len(), 10);
    assert_eq!(preview.areas.len(), 3);
    assert_eq!(
        preview
            .participants
            .iter()
            .find(|p| p.unit_id == HQ)
            .unwrap()
            .destination,
        request().hq_destination
    );
    for (index, area) in preview.areas.iter().enumerate() {
        assert_eq!(area.formation, FormationId::new(20 + index as u32));
        assert_eq!(area.destinations.len(), 3);
        assert!(
            area.destinations
                .iter()
                .all(|cell| cell.distance_to(area.centre) <= 2)
        );
    }
    assert!(preview.work.route_nodes <= RELOCATION_MAX_ROUTE_NODES);
    assert_eq!(preview.work.route_searches, 10);
    assert!(preview.work.candidates <= 1 + 9 * 19);
    assert_eq!(
        preview.areas.iter().map(|a| a.centre).collect::<Vec<_>>(),
        vec![
            MicroHexCoord::new(1, -2),
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(-1, 2)
        ]
    );
    eprintln!(
        "relocation clear division planning work: {:?}",
        preview.work
    );
}

#[test]
fn relocation_irregular_brigade_regiment_and_real_subordinate_hqs_use_actual_counts() {
    for (kind, counts, expected, areas) in [
        (FormationKind::Brigade, vec![2, 4], 9, 2),
        (FormationKind::Regiment, vec![5], 6, 1),
    ] {
        let state = fixture(kind, &counts, true);
        let preview = state.preview_formation_relocation(request()).unwrap();
        assert_eq!(preview.participants.len(), expected);
        assert_eq!(preview.areas.len(), areas);
        assert_eq!(
            preview
                .participants
                .iter()
                .filter(|p| p.role == UnitRole::Headquarters)
                .count(),
            expected - counts.iter().map(|n| usize::from(*n)).sum::<usize>()
        );
        assert_eq!(state.units.len(), expected);
    }
}

#[test]
fn relocation_attachment_uses_effective_regiment_and_expiry_invalidates_preview() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 1,
            assignee: FormationId::new(1001),
            operational_parent: FormationId::new(21),
            effective_tick: SimTick::new(0),
            expiry_tick: Some(SimTick::new(0)),
            sequence: 1,
        });
    state.install_order_of_battle(definition).unwrap();
    let preview = state.preview_formation_relocation(request()).unwrap();
    assert_eq!(
        preview
            .participants
            .iter()
            .find(|p| p.unit_id == UnitId::new(1))
            .unwrap()
            .formation,
        FormationId::new(21)
    );
    assert_eq!(preview.areas[0].destinations.len(), 2);
    assert_eq!(preview.areas[1].destinations.len(), 4);
    state.advance_one_tick();
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::RepositionFormation {
            preview: Box::new(preview)
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::MembershipChanged
        ))
    );
    assert_eq!(state, before);
}

#[test]
fn relocation_requires_own_hq_scope_and_faction_without_mutation() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let before = state.clone();
    assert_eq!(
        state.preview_formation_relocation(RelocationRequest {
            issuing_faction: FactionId::SideB,
            ..request()
        }),
        Err(RelocationRejection::WrongFaction)
    );
    assert!(matches!(
        state.preview_formation_relocation(RelocationRequest {
            formation: FormationId::new(20),
            ..request()
        }),
        Err(RelocationRejection::NotCommandable | RelocationRejection::MissingPhysicalHeadquarters)
    ));
    let preview = state.preview_formation_relocation(request()).unwrap();
    assert!(
        state
            .apply_faction_command(
                FactionId::SideB,
                &GameCommand::RepositionFormation {
                    preview: Box::new(preview)
                }
            )
            .is_err()
    );
    assert_eq!(state, before);
    let mut definition = state.oob.definition().clone();
    let corps = FormationId::new(700);
    let corps_hq = UnitId::new(800);
    state
        .insert_unit(Unit::new_with_role(
            corps_hq,
            FactionId::SideA,
            "Corps HQ",
            MicroHexCoord::new(-7, 1),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
    definition.formations.push(
        FormationRecord::new(
            corps,
            FormationKind::ArmyCorps,
            FactionId::SideA,
            "Corps",
            None,
            1,
            None,
            Some(corps_hq),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(
        state.preview_formation_relocation(RelocationRequest {
            formation: corps,
            ..request()
        }),
        Err(RelocationRejection::UnsupportedScope)
    );
}

#[test]
fn relocation_rejects_tampered_preview_and_stationary_later_orders_transactionally() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let preview = state.preview_formation_relocation(request()).unwrap();
    let mut forged = preview.clone();
    forged.participants[0].destination = MicroHexCoord::new(8, 8);
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::RepositionFormation {
            preview: Box::new(forged)
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::PreviewChanged
        ))
    );
    assert_eq!(state, before);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(1),
        destination: MicroHexCoord::new(-8, -3),
    });
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::RepositionFormation {
            preview: Box::new(preview)
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::PreviewChanged
        ))
    );
    assert_eq!(state, before);
}

#[test]
fn relocation_edges_impassable_and_insufficient_local_space_reject_whole_plan() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    for destination in [MicroHexCoord::new(99, 99), MicroHexCoord::new(i32::MAX, 0)] {
        assert!(
            state
                .preview_formation_relocation(RelocationRequest {
                    hq_destination: destination,
                    ..request()
                })
                .is_err()
        );
    }
    let destination = request().hq_destination;
    let mut replacement = MicroHexMap::new();
    for tile in state
        .map
        .iter()
        .filter(|tile| tile.coordinate() != destination)
    {
        replacement.insert(*tile).unwrap();
    }
    state.map = replacement;
    state
        .map
        .insert(MicroHexTile::new(
            destination,
            TerrainClass::Plains,
            Elevation::new(0),
            false,
        ))
        .unwrap();
    assert_eq!(
        state.preview_formation_relocation(request()),
        Err(RelocationRejection::InvalidHeadquartersDestination)
    );
    let mut replacement = MicroHexMap::new();
    for tile in state
        .map
        .iter()
        .filter(|tile| tile.coordinate() != destination)
    {
        replacement.insert(*tile).unwrap();
    }
    state.map = replacement;
    state
        .map
        .insert(MicroHexTile::new(
            destination,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    for q in -2..=4 {
        for r in -5..=5 {
            let cell = MicroHexCoord::new(q, r);
            if state.map.get(cell).is_some() {
                state
                    .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
                    .unwrap();
            }
        }
    }
    let before = state.clone();
    assert!(matches!(
        state.preview_formation_relocation(request()),
        Err(RelocationRejection::NoLocalDeployment { .. })
    ));
    assert_eq!(state, before);
}

#[test]
fn relocation_cancel_and_manual_supersession_release_only_accepted_owners() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let id = admit(&mut state);
    state.refresh_formation_relocations();
    assert_eq!(
        state.relocation_active_ids.as_ref(),
        Some(&BTreeSet::from([id]))
    );
    let unit = UnitId::new(1);
    let old = state.clone();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: MicroHexCoord::new(99, 99),
    });
    assert_eq!(state, old);
    assert!(matches!(
        state.apply_command(&GameCommand::AppendMovementWaypoint {
            unit_id: unit,
            destination: MicroHexCoord::new(-8, -3)
        }),
        CommandResult::MovementWaypointAppended {
            waypoint_count: 1,
            ..
        }
    ));
    assert!(state.relocation_active_ids.is_none());
    state.refresh_formation_relocations();
    assert_eq!(
        state.relocation_active_ids.as_ref(),
        Some(&BTreeSet::from([id]))
    );
    assert_eq!(state.relocation_owner(unit), None);
    assert_eq!(
        state.order(unit).unwrap().source(),
        MovementPlanSource::Direct
    );
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Stalled
    );
    let manual = state.order(unit).unwrap().clone();
    assert_eq!(
        state.apply_command(&GameCommand::CancelFormationRelocation {
            issuing_faction: FactionId::SideB,
            plan_id: id
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::WrongFaction
        ))
    );
    state.apply_command(&GameCommand::CancelFormationRelocation {
        issuing_faction: FactionId::SideA,
        plan_id: id,
    });
    assert_eq!(state.order(unit), Some(&manual));
    assert!(state.relocations.owners.is_empty());
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Cancelled
    );
    assert!(state.relocation_active_ids.is_none());
    state.refresh_formation_relocations();
    assert_eq!(state.relocation_active_ids.as_ref(), Some(&BTreeSet::new()));
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Cancelled
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn relocation_ordinary_travel_all_participants_arrive_and_hold_without_replanning() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let initial = state.units.clone();
    let id = admit(&mut state);
    assert_eq!(state.units, initial);
    let targets = state
        .relocation_plan(id)
        .unwrap()
        .preview
        .participants
        .clone();
    state.reset_work_diagnostics();
    let mut hq_arrived_before_complete = false;
    for _ in 0..240 {
        let positions = state
            .units
            .iter()
            .map(|(id, u)| (*id, u.position()))
            .collect::<BTreeMap<_, _>>();
        state.advance_one_tick();
        for (id, unit) in &state.units {
            assert!(positions[id].distance_to(unit.position()) <= 1);
        }
        let plan = state.relocation_plan(id).unwrap();
        hq_arrived_before_complete |= plan
            .participants
            .iter()
            .any(|p| p.unit_id == HQ && p.status == RelocationParticipantStatus::Arrived)
            && plan.status != RelocationStatus::Completed;
    }
    assert!(hq_arrived_before_complete);
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Completed
    );
    for p in targets {
        assert_eq!(state.unit(p.unit_id).unwrap().position(), p.destination);
        assert!(state.defensive_manual(p.unit_id));
    }
    assert_eq!(state.work_diagnostics().movement_searches, 0);
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn relocation_route_interruption_stalls_without_empty_queue_completion_or_repair() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let id = admit(&mut state);
    let unit = UnitId::new(1);
    let next = state.order(unit).unwrap().remaining_path()[1];
    state
        .set_control(next, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.advance_ticks(30);
    let p = state
        .relocation_plan(id)
        .unwrap()
        .participants
        .iter()
        .find(|p| p.unit_id == unit)
        .unwrap();
    assert!(matches!(p.status, RelocationParticipantStatus::Stalled(_)));
    assert_eq!(state.relocation_owner(unit), Some(id));
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Stalled
    );
    state.apply_command(&GameCommand::CancelFormationRelocation {
        issuing_faction: FactionId::SideA,
        plan_id: id,
    });
    assert_eq!(state.relocation_owner(unit), None);
}

#[test]
fn relocation_ineligible_and_engaged_participants_are_not_omitted() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    for disposition in [UnitDisposition::Routed, UnitDisposition::Defeated] {
        state
            .units
            .get_mut(&UnitId::new(1))
            .unwrap()
            .set_combat_state_for_test(
                crate::Organisation::new(20),
                crate::Strength::new(100),
                disposition,
            );
        let before = state.clone();
        assert_eq!(
            state.preview_formation_relocation(request()),
            Err(RelocationRejection::IneligibleParticipant(UnitId::new(1)))
        );
        assert_eq!(state, before);
    }
    state
        .units
        .get_mut(&UnitId::new(1))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(100),
            crate::Strength::new(100),
            UnitDisposition::Active,
        );
    let enemy = MicroHexCoord::new(-10, -4);
    state
        .insert_unit(Unit::new(
            UnitId::new(999),
            FactionId::SideB,
            "Opponent",
            enemy,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let result = state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(1)],
        target: enemy,
    });
    assert!(matches!(result, CommandResult::AttackOrder(_)));
    assert_eq!(
        state.preview_formation_relocation(request()),
        Err(RelocationRejection::EngagedParticipant(UnitId::new(1)))
    );
}

#[test]
fn relocation_internal_membership_change_preserves_owned_participants() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let id = admit(&mut state);
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 1,
            assignee: FormationId::new(1001),
            operational_parent: FormationId::new(21),
            effective_tick: SimTick::new(1),
            expiry_tick: None,
            sequence: 1,
        });
    state.install_order_of_battle(definition).unwrap();
    state.advance_one_tick();
    // A change between organic Regiments inside the same moving Division
    // does not remove physical participants from the command's authority.
    assert_eq!(state.relocations.owners.len(), 10);
    assert!(
        state
            .relocation_plan(id)
            .unwrap()
            .participants
            .iter()
            .all(|p| state.relocation_owner(p.unit_id) == Some(id))
    );
    assert_ne!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Stalled
    );
}

#[test]
fn relocation_serialized_command_records_and_clone_continue_identically() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let command = GameCommand::RepositionFormation {
        preview: Box::new(state.preview_formation_relocation(request()).unwrap()),
    };
    let decoded: GameCommand =
        serde_json::from_str(&serde_json::to_string(&command).unwrap()).unwrap();
    assert_eq!(decoded, command);
    state.apply_command(&decoded);
    state.advance_ticks(13);
    let decoded: FormationRelocations =
        serde_json::from_str(&serde_json::to_string(&state.relocations).unwrap()).unwrap();
    assert_eq!(decoded, state.relocations);
    let mut resumed = state.clone();
    resumed.relocations = decoded;
    for _ in 0..180 {
        state.advance_one_tick();
        resumed.advance_one_tick();
        assert_eq!(state, resumed);
    }
}

#[test]
fn relocation_budget_failure_is_honest_bounded_and_non_mutating() {
    let state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let before = state.clone();
    let (result, nodes, exhausted) = crate::movement::plan_deployment_routes_with_budget(
        &state,
        HQ,
        &[request().hq_destination],
        Some(1),
        None,
    )
    .unwrap();
    assert!(exhausted);
    assert_eq!(nodes, 1);
    assert!(result.routes.is_empty());
    assert_eq!(state, before);
    assert!(
        RelocationRejection::SearchBudgetExhausted {
            unit_id: HQ,
            work: RelocationPlanningWork::default()
        }
        .to_string()
        .contains("budget exhausted")
    );
}

#[test]
fn specialised_reviewed_routes_share_mixed_pace_and_match_execution() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let id = UnitId::new(1);
    let scout = state.units.get_mut(&id).unwrap();
    *scout = Unit::new_battalion(
        id,
        scout.faction(),
        "Motorised scout",
        scout.position(),
        crate::BattalionType::MotorisedRecon,
    );
    let reviewed = state.preview_formation_march(request()).unwrap();
    assert_eq!(reviewed.routing_work.shared_searches, 1);
    let legacy = state.preview_formation_relocation(request()).unwrap();
    for preview in [&reviewed.preview, &legacy] {
        let assignment = preview
            .participants
            .iter()
            .find(|p| p.unit_id == id)
            .unwrap();
        let steps = assignment.route.path().len() as u64 - 1;
        assert_eq!(assignment.route.total_duration().value(), 6 * steps);
    }
    admit(&mut state);
    let order = state.order(id).unwrap();
    assert_eq!(order.march_pace(), Some([6, 9, 18]));
    assert_eq!(
        order.estimated_remaining(&state),
        order.active_route().unwrap().route().total_duration()
    );
}

#[test]
fn relocation_actual_brigade_and_ad_hoc_attachments_keep_real_cohorts_and_hqs() {
    let mut state = fixture(FormationKind::Brigade, &[2, 2], false);
    let mut definition = state.oob.definition().clone();
    let brigade = FormationId::new(30);
    for record in &mut definition.formations {
        if record.id() == OWNER {
            *record = FormationRecord::new(
                brigade,
                FormationKind::Brigade,
                FactionId::SideA,
                "Attached real Brigade",
                Some(OWNER),
                0,
                None,
                Some(HQ),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
        } else if record.administrative_parent() == Some(OWNER) {
            *record = FormationRecord::new(
                record.id(),
                record.kind(),
                record.faction(),
                record.technical_label(),
                Some(brigade),
                record.display_slot(),
                record.unit(),
                record.hq_unit(),
                true,
            );
        }
    }
    let division_hq = UnitId::new(300);
    state
        .insert_unit(Unit::new_with_role(
            division_hq,
            FactionId::SideA,
            "Division HQ",
            MicroHexCoord::new(-8, 2),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
    definition.formations.push(
        FormationRecord::new(
            OWNER,
            FormationKind::Division,
            FactionId::SideA,
            "Division",
            None,
            0,
            None,
            Some(division_hq),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    let ad_hoc = FormationId::new(40);
    definition.formations.push(
        FormationRecord::new(
            ad_hoc,
            FormationKind::AdHocGroup,
            FactionId::SideA,
            "Real ad hoc attachment",
            None,
            1,
            None,
            None,
            true,
        )
        .with_command_host(OWNER),
    );
    for (id, assignee, parent) in [
        (1, FormationId::new(1001), brigade),
        (2, FormationId::new(1002), ad_hoc),
        (3, ad_hoc, OWNER),
    ] {
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: id,
                assignee,
                operational_parent: parent,
                effective_tick: SimTick::new(0),
                expiry_tick: None,
                sequence: u64::from(id),
            });
    }
    state.install_order_of_battle(definition).unwrap();
    let preview = state.preview_formation_relocation(request()).unwrap();
    assert_eq!(preview.headquarters, Some(division_hq));
    assert_eq!(preview.participants.len(), 6);
    assert_eq!(
        preview
            .participants
            .iter()
            .find(|p| p.unit_id == UnitId::new(1))
            .unwrap()
            .formation,
        brigade
    );
    assert_eq!(
        preview
            .participants
            .iter()
            .find(|p| p.unit_id == HQ)
            .unwrap()
            .formation,
        brigade
    );
    assert_eq!(
        preview
            .participants
            .iter()
            .find(|p| p.unit_id == UnitId::new(2))
            .unwrap()
            .formation,
        OWNER
    );
    assert_eq!(
        preview
            .participants
            .iter()
            .filter(|p| p.role == UnitRole::Headquarters)
            .count(),
        2
    );
    let march = state.preview_formation_march(request()).unwrap();
    assert!(march.excluded.is_empty());
    assert_eq!(march.preview.membership, preview.membership);
    assert_eq!(
        march
            .preview
            .participants
            .iter()
            .map(|p| (p.unit_id, p.formation, p.role))
            .collect::<Vec<_>>(),
        preview
            .participants
            .iter()
            .map(|p| (p.unit_id, p.formation, p.role))
            .collect::<Vec<_>>()
    );
}

#[test]
fn relocation_defensive_frontline_and_hq_automation_respect_arrived_and_completed_holds() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    for cell in state
        .map
        .iter()
        .map(|tile| tile.coordinate())
        .filter(|cell| cell.q() >= 5)
        .collect::<Vec<_>>()
    {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    let mut edges = vec![FrontLineEdge::new(
        MicroHexCoord::new(4, -3),
        MicroHexCoord::new(5, -3),
        HexDirection::East,
    )];
    for r in -2..=3 {
        edges.push(FrontLineEdge::new(
            MicroHexCoord::new(4, r),
            MicroHexCoord::new(5, r - 1),
            HexDirection::NorthEast,
        ));
        edges.push(FrontLineEdge::new(
            MicroHexCoord::new(4, r),
            MicroHexCoord::new(5, r),
            HexDirection::East,
        ));
    }
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: OWNER,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    assert!(state.defensive_operation(source).is_some());
    let id = admit(&mut state);
    let destinations = state
        .relocation_plan(id)
        .unwrap()
        .participants
        .iter()
        .map(|p| (p.unit_id, p.destination))
        .collect::<BTreeMap<_, _>>();
    for _ in 0..240 {
        state.advance_one_tick();
        for (unit, destination) in &destinations {
            assert_eq!(state.relocation_owner(*unit), Some(id));
            assert_eq!(
                state.order(*unit).unwrap().source(),
                MovementPlanSource::FormationRelocation { plan_id: id }
            );
            let duty = state.unit_duty(*unit).unwrap();
            assert_eq!(duty.controller, Some(OWNER));
            assert_eq!(duty.destination, Some(*destination));
            assert!(duty.manual_protected);
        }
    }
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Completed
    );
    let positions = state
        .units
        .iter()
        .map(|(id, unit)| (*id, unit.position()))
        .collect::<BTreeMap<_, _>>();
    state.mark_all_front_lines_pending(FrontLineReconcileRequest::full());
    state.pending_headquarters_positioning.insert(OWNER);
    state.advance_ticks(30);
    assert_eq!(
        positions,
        state
            .units
            .iter()
            .map(|(id, unit)| (*id, unit.position()))
            .collect()
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn relocation_legal_edge_and_obstructed_capacity_preserve_unrelated_orders() {
    let mut state = fixture(FormationKind::Regiment, &[3], false);
    let edge = RelocationRequest {
        hq_destination: MicroHexCoord::new(14, 0),
        facing: HexDirection::West,
        ..request()
    };
    assert!(state.preview_formation_relocation(edge).is_ok());
    let destination = request().hq_destination;
    for value in 400..404 {
        let unit = UnitId::new(value);
        state
            .insert_unit(Unit::new(
                unit,
                FactionId::SideA,
                "Unrelated incoming",
                MicroHexCoord::new(-4, 3),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: unit,
                destination
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
    }
    let before = state.clone();
    assert_eq!(
        state.preview_formation_relocation(request()),
        Err(RelocationRejection::InvalidHeadquartersDestination)
    );
    assert_eq!(state, before);
    // Existing occupancy is independently protected even when no route reserves it.
    for value in 400..404 {
        state.apply_command(&GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(value),
        });
    }
    let occupied = RelocationRequest {
        hq_destination: MicroHexCoord::new(-4, 3),
        ..request()
    };
    assert_eq!(
        state.preview_formation_relocation(occupied),
        Err(RelocationRejection::InvalidHeadquartersDestination)
    );
}

#[test]
fn relocation_production_preview_reports_route_budget_exhaustion() {
    let mut state = fixture(FormationKind::Regiment, &[3], false);
    // A long friendly rectangle forces the same ordinary local Dijkstra to hit
    // its hard per-unit budget before reaching the distant command destination.
    for q in -14..=330 {
        for r in -14..=14 {
            let cell = MicroHexCoord::new(q, r);
            if state.map.get(cell).is_none() {
                state
                    .map
                    .insert(MicroHexTile::new(
                        cell,
                        TerrainClass::Plains,
                        Elevation::new(0),
                        true,
                    ))
                    .unwrap();
                state
                    .control
                    .insert(cell, TerritorialControl::Controlled(FactionId::SideA));
            }
        }
    }
    let before = state.clone();
    let result = state.preview_formation_relocation(RelocationRequest {
        hq_destination: MicroHexCoord::new(320, 0),
        facing: HexDirection::West,
        ..request()
    });
    let Err(RelocationRejection::SearchBudgetExhausted { unit_id, work }) = result else {
        panic!("{result:?}")
    };
    assert_eq!(unit_id, HQ);
    assert_eq!(work.route_searches, 1);
    assert_eq!(work.route_nodes, RELOCATION_MAX_ROUTE_NODES_PER_UNIT);
    assert_eq!(state, before);
}

#[test]
fn relocation_all_six_facings_are_explicit_deterministic_and_hq_arrival_is_separate() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let centres = HexDirection::ALL
        .into_iter()
        .map(|facing| {
            let request = RelocationRequest {
                facing,
                ..request()
            };
            let first = state.preview_formation_relocation(request).unwrap();
            assert_eq!(first, state.preview_formation_relocation(request).unwrap());
            first
                .areas
                .iter()
                .map(|area| area.centre)
                .collect::<Vec<_>>()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(centres.len(), 6);
    let request = RelocationRequest {
        hq_destination: state.unit(HQ).unwrap().position(),
        ..request()
    };
    let mut preview = state.preview_formation_relocation(request).unwrap();
    // Diagnostic values never grant or deny authority; the host recomputes them.
    preview.work = RelocationPlanningWork {
        candidates: usize::MAX,
        route_nodes: usize::MAX,
        route_searches: usize::MAX,
    };
    let result = state.apply_command(&GameCommand::RepositionFormation {
        preview: Box::new(preview),
    });
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = result
    else {
        panic!("{result:?}")
    };
    let plan = state.relocation_plan(plan_id).unwrap();
    assert_ne!(plan.status, RelocationStatus::Completed);
    assert_eq!(
        plan.participants
            .iter()
            .find(|p| p.unit_id == HQ)
            .unwrap()
            .status,
        RelocationParticipantStatus::Arrived
    );
    assert_eq!(state.order(HQ).unwrap().waypoint_count(), 0);
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn relocation_commandable_organic_regiment_without_physical_hq_rejects_no_fictional_replacement() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let regiment = FormationId::new(20);
    let mut definition = state.oob.definition().clone();
    let record = definition
        .formations
        .iter_mut()
        .find(|record| record.id() == regiment)
        .unwrap();
    *record = record
        .clone()
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
    state.install_order_of_battle(definition).unwrap();
    let before = state.clone();
    assert_eq!(
        state.preview_formation_relocation(RelocationRequest {
            formation: regiment,
            ..request()
        }),
        Err(RelocationRejection::MissingPhysicalHeadquarters)
    );
    assert_eq!(state, before);
}

#[test]
fn relocation_manual_group_append_uses_current_positions_like_replacement() {
    let mut original = fixture(FormationKind::Division, &[3, 3, 3], false);
    let plan = admit(&mut original);
    let units = vec![UnitId::new(1), HQ];
    let target = MicroHexCoord::new(-8, -4);
    let mut replace = original.clone();
    let mut append = original;
    let CommandResult::GroupAreaMove(replaced) =
        replace.apply_command(&GameCommand::IssueGroupAreaMove {
            unit_ids: units.clone(),
            target,
            append: false,
        })
    else {
        panic!("expected group move");
    };
    let CommandResult::GroupAreaMove(appended) =
        append.apply_command(&GameCommand::IssueGroupAreaMove {
            unit_ids: units.clone(),
            target,
            append: true,
        })
    else {
        panic!("expected group append");
    };
    assert!(replaced.unassigned.is_empty());
    assert!(appended.unassigned.is_empty());
    // Appending over automation is a manual replacement, so allocation and its
    // arrival estimate must use the same current origins as ordinary replacement.
    let allocations = |result: &GroupAreaMoveResult| {
        result
            .assigned
            .iter()
            .map(|p| (p.unit_id, p.destination, p.estimated_arrival))
            .collect::<Vec<_>>()
    };
    assert_eq!(allocations(&appended), allocations(&replaced));
    for unit in units {
        assert_eq!(append.relocation_owner(unit), None);
        let order = append.order(unit).unwrap();
        assert_eq!(order.source(), MovementPlanSource::GroupArea);
        assert_eq!(order.waypoints().count(), 1);
    }
    assert_eq!(append.relocation_owner(UnitId::new(2)), Some(plan));
    assert_eq!(append.validate_movement_order_index(), Ok(()));
}

#[test]
fn relocation_partial_manual_group_releases_only_admitted_participants() {
    for advance in [false, true] {
        let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
        let plan = admit(&mut state);
        let rejected = UnitId::new(2);
        let accepted = UnitId::new(1);
        let enemy = UnitId::new(999);
        state
            .insert_unit(Unit::new(
                enemy,
                FactionId::SideB,
                "Opponent",
                MicroHexCoord::new(-10, -3),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let target = state.unit(rejected).unwrap().position();
        let result = state
            .apply_faction_command(
                FactionId::SideB,
                &GameCommand::IssueAttackOrder {
                    attacker_ids: vec![enemy],
                    target,
                },
            )
            .unwrap();
        assert!(matches!(result, CommandResult::AttackOrder(ref attack)
            if attack.accepted_attackers().collect::<Vec<_>>() == vec![enemy]));
        assert_eq!(state.relocation_owner(rejected), Some(plan));
        let retained_order = state.order(rejected).cloned();
        let command = if advance {
            GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![accepted, rejected],
                target: MicroHexCoord::new(-5, -4),
                append: false,
            }
        } else {
            GameCommand::IssueGroupAreaMove {
                unit_ids: vec![accepted, rejected],
                target: MicroHexCoord::new(-5, -4),
                append: false,
            }
        };
        let result = state
            .apply_faction_command(FactionId::SideA, &command)
            .unwrap();
        let (CommandResult::GroupAreaMove(result) | CommandResult::GroupAreaAdvance(result)) =
            result
        else {
            panic!("expected group result");
        };
        assert_eq!(result.assigned.len(), 1);
        assert_eq!(result.assigned[0].unit_id, accepted);
        assert_eq!(
            result.unassigned,
            vec![GroupUnitFailure {
                unit_id: rejected,
                reason: GroupUnitFailureReason::AlreadyEngaged,
            }]
        );
        assert_eq!(state.relocation_owner(accepted), None);
        assert_eq!(state.relocation_owner(rejected), Some(plan));
        assert_eq!(state.order(rejected), retained_order.as_ref());
        assert_eq!(state.relocation_owner(UnitId::new(3)), Some(plan));
        assert_eq!(state.validate_movement_order_index(), Ok(()));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

#[test]
fn relocation_partial_manual_attack_preserves_rejected_participant_order_and_owner() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let plan = admit(&mut state);
    let accepted = UnitId::new(1);
    let rejected = UnitId::new(3);
    let target = MicroHexCoord::new(-10, -4);
    state
        .insert_unit(Unit::new(
            UnitId::new(999),
            FactionId::SideB,
            "Opponent",
            target,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let retained_order = state.order(rejected).unwrap().clone();
    let CommandResult::AttackOrder(result) = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueAttackOrder {
                attacker_ids: vec![rejected, accepted],
                target,
            },
        )
        .unwrap()
    else {
        panic!("expected attack result");
    };
    assert_eq!(
        result.accepted_attackers().collect::<Vec<_>>(),
        vec![accepted]
    );
    assert_eq!(result.rejected_attackers.len(), 1);
    assert_eq!(result.rejected_attackers[0].unit_id, rejected);
    assert_eq!(state.relocation_owner(accepted), None);
    assert_eq!(state.relocation_owner(rejected), Some(plan));
    assert_eq!(state.order(rejected), Some(&retained_order));
    let combat = state.engagement_for_unit(accepted);
    state.apply_command(&GameCommand::CancelFormationRelocation {
        issuing_faction: FactionId::SideA,
        plan_id: plan,
    });
    assert_eq!(state.engagement_for_unit(accepted), combat);
    assert!(combat.is_some());
    assert_eq!(state.validate_movement_order_index(), Ok(()));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn relocation_defeated_physical_participant_stalls_without_false_completion_or_resurrection() {
    for defeated in [UnitId::new(1), HQ] {
        let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
        let plan = admit(&mut state);
        let preview = state.preview_formation_relocation(request()).unwrap();
        // Use the same authoritative removal boundary as combat defeat. UnitId
        // and OOB history remain retained; defeated units leave map occupancy.
        state.defeat_unit(defeated);
        let before = state.clone();
        assert!(matches!(
            state.apply_command(&GameCommand::RepositionFormation {
                preview: Box::new(preview),
            }),
            CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
                RelocationRejection::IneligibleParticipant(id)
            )) if id == defeated
        ));
        assert_eq!(state, before);
        state.advance_ticks(240);
        let record = state.relocation_plan(plan).unwrap();
        assert_eq!(record.status, RelocationStatus::Stalled);
        assert_eq!(
            record
                .participants
                .iter()
                .find(|p| p.unit_id == defeated)
                .unwrap()
                .status,
            RelocationParticipantStatus::Stalled(RelocationBlockReason::Ineligible)
        );
        assert!(!state.unit(defeated).unwrap().is_on_map());
        assert!(!state.active_movement_order_ids.contains(&defeated));
        assert!(
            !state
                .occupancy
                .values()
                .any(|members| members.contains(&defeated))
        );
        assert_eq!(state.relocation_owner(defeated), Some(plan));
        state.apply_command(&GameCommand::CancelFormationRelocation {
            issuing_faction: FactionId::SideA,
            plan_id: plan,
        });
        assert!(state.relocations.owners.is_empty());
        state.advance_ticks(12);
        assert!(!state.unit(defeated).unwrap().is_on_map());
        assert_eq!(state.validate_movement_order_index(), Ok(()));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

#[test]
fn relocation_superseding_completed_hold_preserves_new_owner_when_old_plan_cancelled() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let old = admit(&mut state);
    state.advance_ticks(240);
    assert_eq!(
        state.relocation_plan(old).unwrap().status,
        RelocationStatus::Completed
    );
    let preview = state
        .preview_formation_relocation(RelocationRequest {
            hq_destination: MicroHexCoord::new(0, 2),
            ..request()
        })
        .unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id: new }) =
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::RepositionFormation {
                    preview: Box::new(preview),
                },
            )
            .unwrap()
    else {
        panic!("expected replacement relocation");
    };
    assert_ne!(old, new);
    assert!(
        state
            .relocation_plan(old)
            .unwrap()
            .participants
            .iter()
            .all(|p| p.status
                == RelocationParticipantStatus::Released(RelocationReleaseReason::Superseded))
    );
    let orders = state.orders.clone();
    let owners = state.relocations.owners.clone();
    state.apply_command(&GameCommand::CancelFormationRelocation {
        issuing_faction: FactionId::SideA,
        plan_id: old,
    });
    assert_eq!(state.orders, orders);
    assert_eq!(state.relocations.owners, owners);
    assert!(state.relocations.owners.values().all(|owner| *owner == new));
    state.advance_ticks(240);
    assert_eq!(
        state.relocation_plan(new).unwrap().status,
        RelocationStatus::Completed
    );
    assert_eq!(
        state.relocation_plan(old).unwrap().status,
        RelocationStatus::Cancelled
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}
