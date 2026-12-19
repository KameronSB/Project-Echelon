use super::*;
use crate::{FrozenSimulation, SaveMetadata, decode_save, encode_save, map_fingerprint};

fn admit_march(state: &mut GameState, review: FormationMarchReview) -> RelocationPlanId {
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::MarchFormation {
                review: Box::new(review),
            },
        )
        .unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = result
    else {
        panic!("{result:?}");
    };
    plan_id
}

#[test]
fn formation_march_leaves_engagement_and_manual_queues_untouched() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let engaged = UnitId::new(1);
    let queued = UnitId::new(2);
    let advancing = UnitId::new(3);
    let enemy_cell = MicroHexCoord::new(-10, -4);
    state
        .insert_unit(Unit::new(
            UnitId::new(999),
            FactionId::SideB,
            "Opponent",
            enemy_cell,
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let result = state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![engaged],
        target: enemy_cell,
    });
    assert!(matches!(result, CommandResult::AttackOrder(ref orders)
        if orders.accepted_attackers().any(|id| id == engaged)));
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: queued,
            destination: MicroHexCoord::new(-8, -3),
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    assert!(matches!(
        state.apply_command(&GameCommand::AppendMovementWaypoint {
            unit_id: queued,
            destination: MicroHexCoord::new(-7, -3),
        }),
        CommandResult::MovementWaypointAppended { .. }
    ));
    assert!(matches!(
        state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: advancing,
            destination: MicroHexCoord::new(-8, -2),
            append: false,
        }),
        CommandResult::DestinationIntentSet { .. }
    ));
    let before = state.clone();
    let player = state.preview_player_march(request(), false).unwrap();
    assert!(player.requires_review());
    let mut candidate = state.clone();
    assert!(matches!(
        candidate.apply_command(&player.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    let combat = state.engagement_for_unit(engaged).unwrap();
    assert_eq!(candidate.combat(combat), before.combat(combat));
    candidate.validate_combat_indexes().unwrap();
    for protected in [engaged, queued, advancing] {
        assert_eq!(candidate.relocation_owner(protected), None);
        assert_eq!(candidate.order(protected), before.order(protected));
        assert_eq!(
            candidate.destination_intent(protected),
            before.destination_intent(protected)
        );
    }
    let review = state.preview_formation_march(request()).unwrap();
    assert_eq!(state, before);
    for (unit_id, reason) in [
        (engaged, RelocationExclusionReason::Engaged),
        (queued, RelocationExclusionReason::ManualOrder),
        (advancing, RelocationExclusionReason::ManualOrder),
    ] {
        assert!(
            review
                .excluded
                .iter()
                .any(|p| p.unit_id == unit_id && p.reason == reason)
        );
    }
    assert!(review.preview.participants.len() >= 2);
    let id = admit_march(&mut state, review);
    for protected in [engaged, queued, advancing] {
        assert_eq!(state.relocation_owner(protected), None);
        assert_eq!(state.order(protected), before.order(protected));
        assert_eq!(
            state.destination_intent(protected),
            before.destination_intent(protected)
        );
    }
    let battle = before.engagement_for_unit(engaged).unwrap();
    assert_eq!(state.engagement_for_unit(engaged), Some(battle));
    assert_eq!(state.combat(battle), before.combat(battle));
    assert_eq!(state.units, before.units);
    assert_eq!(state.oob, before.oob);
    assert_eq!(state.relocation_owner(HQ), Some(id));
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn formation_march_rejects_forged_review_and_protects_source_hq() {
    let mut state = fixture(FormationKind::Division, &[3], false);
    let mut review = state.preview_formation_march(request()).unwrap();
    let before = state.clone();
    review.excluded.push(RelocationExclusion {
        unit_id: UnitId::new(1),
        origin: None,
        reason: RelocationExclusionReason::ManualOrder,
    });
    assert_eq!(
        state.apply_command(&GameCommand::MarchFormation {
            review: Box::new(review)
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::PreviewChanged
        ))
    );
    assert_eq!(state, before);

    let review = state.preview_formation_march(request()).unwrap();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: HQ,
        destination: MicroHexCoord::new(-5, 1),
    });
    let before = state.clone();
    let rejection = RelocationRejection::ProtectedHeadquarters {
        unit_id: HQ,
        reason: RelocationExclusionReason::ManualOrder,
    };
    assert_eq!(
        state.preview_formation_march(request()),
        Err(rejection.clone())
    );
    assert_eq!(
        state.apply_command(&GameCommand::MarchFormation {
            review: Box::new(review)
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(rejection))
    );
    assert_eq!(state, before);
}

#[test]
fn formation_march_partial_completion_survives_disk_restore_and_replay() {
    let mut state = fixture(FormationKind::Division, &[2, 2], false);
    let excluded = UnitId::new(1);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: excluded,
        destination: MicroHexCoord::new(-10, -4),
    });
    let review = state.preview_formation_march(request()).unwrap();
    assert_eq!(review.excluded.len(), 1);
    let id = admit_march(&mut state, review);
    state.advance_ticks(3);
    let metadata = SaveMetadata {
        name: "Formation march".into(),
        scenario: "original".into(),
        map_fingerprint: map_fingerprint(state.map()),
        content_fingerprint: "a".repeat(64),
        player_faction: None,
        objective_demo: None,
    };
    let snapshot = FrozenSimulation::capture(&state).unwrap();
    let bytes = encode_save(&metadata, &snapshot).unwrap();
    let (_, decoded) = decode_save(&bytes).unwrap();
    let mut restored = decoded.restore(state.map().clone()).unwrap();
    assert_eq!(restored, state);
    for _ in 0..180 {
        assert_eq!(
            state.advance_one_tick_detailed(),
            restored.advance_one_tick_detailed()
        );
        assert_eq!(state, restored);
        if state.relocation_plan(id).unwrap().status == RelocationStatus::PartialCompletion {
            break;
        }
    }
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::PartialCompletion
    );
    assert_eq!(state.relocation_owner(excluded), None);
    assert_eq!(state.relocation_owner(HQ), Some(id));
    assert_eq!(
        state.apply_command(&GameCommand::CancelFormationRelocation {
            issuing_faction: FactionId::SideA,
            plan_id: id,
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Cancelled { plan_id: id })
    );
    assert_eq!(
        state.order(excluded).unwrap().source(),
        MovementPlanSource::Direct
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn formation_march_internal_attachment_expiry_retains_member_leases() {
    let mut state = fixture(FormationKind::Division, &[3, 3], false);
    let mut definition = state.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 1,
            assignee: FormationId::new(1001),
            operational_parent: FormationId::new(21),
            effective_tick: SimTick::new(0),
            expiry_tick: Some(SimTick::new(2)),
            sequence: 1,
        });
    state.install_order_of_battle(definition).unwrap();
    let review = state.preview_formation_march(request()).unwrap();
    assert_eq!(
        review
            .preview
            .participants
            .iter()
            .find(|p| p.unit_id == UnitId::new(1))
            .unwrap()
            .formation,
        FormationId::new(21)
    );
    let id = admit_march(&mut state, review);
    // Expiry is inclusive. The attachment leaves at the next boundary.
    state.advance_ticks(2);
    state.advance_ticks(1);
    // This loan returns to an organic Regiment inside the same moving
    // Division. No member has left the admitted command's authority.
    assert!(
        state
            .relocation_plan(id)
            .unwrap()
            .participants
            .iter()
            .all(|p| state.relocation_owner(p.unit_id) == Some(id))
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn formation_march_manual_override_and_hq_defeat_do_not_reclaim_members() {
    let mut state = fixture(FormationKind::Division, &[3], false);
    let review = state.preview_formation_march(request()).unwrap();
    let id = admit_march(&mut state, review);
    state.advance_one_tick();
    let overridden = UnitId::new(1);
    let before = state.clone();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: overridden,
        destination: MicroHexCoord::new(80, 80),
    });
    assert_eq!(state, before);
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: overridden,
            destination: MicroHexCoord::new(-10, -4),
        }),
        CommandResult::MovementPlanReplaced { .. }
    ));
    let membership = state.operational_membership_revision;
    state.defeat_unit(HQ);
    state.advance_one_tick();
    assert_eq!(state.operational_membership_revision, membership);
    let plan = state.relocation_plan(id).unwrap();
    assert_eq!(plan.status, RelocationStatus::Stalled);
    assert!(plan.participants.iter().any(|p| {
        p.unit_id == HQ
            && p.status == RelocationParticipantStatus::Stalled(RelocationBlockReason::Ineligible)
    }));
    assert!(plan.participants.iter().any(|p| {
        p.unit_id == overridden
            && p.status
                == RelocationParticipantStatus::Released(RelocationReleaseReason::ManualOrder)
    }));
    let manual = state.order(overridden).unwrap().clone();
    state.apply_command(&GameCommand::CancelFormationRelocation {
        issuing_faction: FactionId::SideA,
        plan_id: id,
    });
    assert_eq!(state.order(overridden), Some(&manual));
    assert_eq!(state.relocation_owner(overridden), None);
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn formation_march_confirmation_rechecks_hq_capacity_without_side_effects() {
    let mut state = fixture(FormationKind::Division, &[3], false);
    let review = state.preview_formation_march(request()).unwrap();
    let destination = request().hq_destination;
    for id in 500..500 + u32::from(state.stack_capacity(destination).value()) {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                FactionId::SideA,
                "Unrelated occupant",
                destination,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::MarchFormation {
            review: Box::new(review)
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::InvalidHeadquartersDestination
        ))
    );
    assert_eq!(state, before);
}

#[test]
fn formation_march_respects_an_executing_offensive_roster() {
    use crate::{OffensiveExecutionAction, OffensivePlanCommandResult};

    let faction = FactionId::SideA;
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let enemy = state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .filter(|cell| cell.q() >= 5)
        .collect::<Vec<_>>();
    for cell in enemy {
        state
            .set_control(cell, TerritorialControl::Controlled(faction.opposite()))
            .unwrap();
    }
    let mut edges = vec![FrontLineEdge::new(
        MicroHexCoord::new(4, -2),
        MicroHexCoord::new(5, -2),
        HexDirection::East,
    )];
    for r in -1..=2 {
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
    let command = GameCommand::CreateFrontLineOrder {
        issuing_faction: faction,
        commanding_formation: OWNER,
        edges,
    };
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = state.apply_command(&command)
    else {
        panic!("expected contact frontage");
    };
    state.advance_ticks(96);
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: faction,
        source,
        objective_cells: vec![MicroHexCoord::new(5, 0), MicroHexCoord::new(6, 0)],
    });
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(plan_id)) = result else {
        panic!("expected offensive plan: {result:?}");
    };
    assert_eq!(
        state.apply_command(&GameCommand::SetOffensiveExecution {
            issuing_faction: faction,
            plan_id,
            action: OffensiveExecutionAction::Execute,
        }),
        CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(plan_id))
    );
    let protected = state
        .offensive
        .controllers
        .keys()
        .copied()
        .collect::<Vec<_>>();
    assert!(!protected.is_empty());
    let before = state.clone();
    let excluded = match state.preview_formation_march(request()) {
        Ok(review) => review.excluded,
        Err(RelocationRejection::NoMarchParticipants { excluded }) => excluded,
        result => panic!("unexpected march review {result:?}"),
    };
    for unit_id in protected {
        assert!(excluded.iter().any(|row| {
            row.unit_id == unit_id && row.reason == RelocationExclusionReason::OffensiveDuty
        }));
    }
    assert_eq!(state, before);
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn formation_march_respects_an_active_milan_containment_mission() {
    use crate::{
        FrontComponentKind, FrontageDemo, FrontageMissionKind, FrontageMissionRequest,
        FrontageMissionResult, RiverCrossingRules, RiverCrossings, build_northern_italy_free_play,
        prepare_frontage_demo,
    };
    use ech_core::imported_map::ImportedMap;
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let imported = ImportedMap::load(&directory).unwrap();
    let rivers =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    let mut state = build_northern_italy_free_play(imported.map, rivers).unwrap();
    prepare_frontage_demo(&mut state, FrontageDemo::Milan).unwrap();
    state.advance_ticks(98);

    let faction = FactionId::SideA;
    let actor = state.unique_country_for_faction(faction).unwrap();
    let owner = FormationId::new(140);
    let source = FrontLineOrderId::new(1);
    let topology = state.committed_frontage_topology(source).unwrap();
    let pocket = topology
        .components
        .iter()
        .find(|c| c.kind == FrontComponentKind::Closed)
        .unwrap();
    let mission = state
        .preview_frontage_mission(FrontageMissionRequest {
            source,
            component: pocket.id,
            generation: topology.generation,
            owner,
            kind: FrontageMissionKind::Contain,
        })
        .unwrap();
    let CommandResult::FrontageMission(FrontageMissionResult::Assigned(_)) = state
        .apply_country_command(
            actor,
            &GameCommand::AssignFrontageMission {
                issuing_faction: faction,
                preview: Box::new(mission.clone()),
            },
        )
        .unwrap()
    else {
        panic!("expected an admitted containment mission");
    };
    let hq = state.oob().formation(owner).unwrap().hq_unit().unwrap();
    let before = state.clone();
    let request = RelocationRequest {
        issuing_faction: faction,
        formation: owner,
        hq_destination: state.unit(hq).unwrap().position(),
        facing: HexDirection::West,
    };
    let excluded = match state.preview_formation_march(request) {
        Ok(review) => review.excluded,
        Err(RelocationRejection::NoMarchParticipants { excluded }) => excluded,
        other => panic!("unexpected march review {other:?}"),
    };
    let protected = match state.preview_player_march(request, false) {
        Ok(review) => review.march.excluded,
        Err(
            RelocationRejection::NoMarchParticipants { excluded }
            | RelocationRejection::InsufficientMarchParticipants { excluded, .. },
        ) => excluded,
        other => panic!("unexpected player containment decision {other:?}"),
    };
    for unit_id in mission.participants {
        assert!(protected.iter().any(|row| row.unit_id == unit_id
            && row.reason == RelocationExclusionReason::FrontageMission));
        assert!(excluded.iter().any(|row| {
            row.unit_id == unit_id && row.reason == RelocationExclusionReason::FrontageMission
        }));
    }
    assert_eq!(state, before);
}

#[test]
fn shared_march_supports_brigades_regiments_and_hqless_organic_rosters() {
    for (kind, counts) in [
        (FormationKind::Brigade, &[2, 2][..]),
        (FormationKind::Regiment, &[3][..]),
    ] {
        let mut state = fixture(kind, counts, false);
        let review = state.preview_formation_march(request()).unwrap();
        assert_eq!(review.preview.headquarters, Some(HQ));
        assert!(review.excluded.is_empty());
        let id = admit_march(&mut state, review);
        state.advance_ticks(240);
        assert_eq!(
            state.relocation_plan(id).unwrap().status,
            RelocationStatus::Completed
        );
    }

    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let regiment = FormationId::new(20);
    let request = RelocationRequest {
        formation: regiment,
        ..request()
    };
    let before = state.clone();
    let review = state.preview_formation_march(request).unwrap();
    assert_eq!(review.preview.headquarters, None);
    assert_eq!(review.preview.participants.len(), 3);
    assert!(review.excluded.is_empty());
    assert!(
        review
            .preview
            .participants
            .iter()
            .all(|p| p.role == UnitRole::Battalion
                && p.formation == regiment
                && p.destination.distance_to(request.hq_destination) <= 2)
    );
    let id = admit_march(&mut state, review);
    assert_eq!(state.unit(HQ), before.unit(HQ));
    assert_eq!(state.order(HQ), before.order(HQ));
    assert_eq!(state.relocation_owner(HQ), None);
    assert_eq!(state.oob, before.oob);
    assert_eq!(state.units, before.units);

    let metadata = SaveMetadata {
        name: "Coordinate assembly".into(),
        scenario: "original".into(),
        map_fingerprint: map_fingerprint(state.map()),
        content_fingerprint: "a".repeat(64),
        player_faction: None,
        objective_demo: None,
    };
    let snapshot = FrozenSimulation::capture(&state).unwrap();
    let bytes = encode_save(&metadata, &snapshot).unwrap();
    let (_, decoded) = decode_save(&bytes).unwrap();
    let mut restored = decoded.restore(state.map().clone()).unwrap();
    assert_eq!(state, restored);
    state.advance_ticks(240);
    restored.advance_ticks(240);
    assert_eq!(state, restored);
    assert_eq!(
        state.relocation_plan(id).unwrap().status,
        RelocationStatus::Completed
    );
}

#[test]
fn repeated_march_replaces_current_leases_and_rejects_invalid_replacement() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let review = state.preview_formation_march(request()).unwrap();
    let id = admit_march(&mut state, review);
    state.advance_ticks(3);
    let next = RelocationRequest {
        hq_destination: MicroHexCoord::new(3, -2),
        ..request()
    };
    let review = state.preview_formation_march(next).unwrap();
    assert!(review.excluded.is_empty());
    let before = state.clone();
    let mut forged = review.clone();
    forged.preview.request.hq_destination = MicroHexCoord::new(99, 99);
    assert!(matches!(
        state.apply_command(&GameCommand::MarchFormation {
            review: Box::new(forged),
        }),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(_))
    ));
    assert_eq!(state, before);
    let replacement = admit_march(&mut state, review);
    assert_ne!(id, replacement);
    assert!(
        state
            .relocations
            .owners
            .values()
            .all(|&owner| owner == replacement)
    );
    assert!(
        state
            .relocation_plan(id)
            .unwrap()
            .participants
            .iter()
            .all(|p| p.status
                == RelocationParticipantStatus::Released(RelocationReleaseReason::Superseded))
    );
    state.advance_ticks(240);
    assert_eq!(
        state.relocation_plan(replacement).unwrap().status,
        RelocationStatus::Completed
    );

    let review = state.preview_formation_march(request()).unwrap();
    assert!(review.excluded.is_empty());
    let third = admit_march(&mut state, review);
    assert_ne!(third, replacement);
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn queued_march_retains_current_edges_and_survives_save_restore() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let review = state.preview_formation_march(request()).unwrap();
    let old = admit_march(&mut state, review);
    state.advance_ticks(3);
    let next = RelocationRequest {
        hq_destination: MicroHexCoord::new(2, -2),
        ..request()
    };
    let review = state.preview_formation_march_append(next).unwrap();
    assert!(review.excluded.is_empty());
    let before = state.clone();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = state
        .apply_command(&GameCommand::AppendFormationMarch {
            review: Box::new(review),
        })
    else {
        panic!("append rejected")
    };
    assert_ne!(old, plan_id);
    let prior = before.order(HQ).unwrap();
    let queued = state.order(HQ).unwrap();
    assert_eq!(prior.active_route(), queued.active_route());
    assert_eq!(queued.waypoint_count(), 2);
    assert_eq!(queued.destination(), Some(next.hq_destination));
    assert_eq!(state.relocation_owner(HQ), Some(plan_id));
    assert_eq!(state.validate_movement_order_index(), Ok(()));

    let metadata = SaveMetadata {
        name: "Queued formation march".into(),
        scenario: "original".into(),
        map_fingerprint: map_fingerprint(state.map()),
        content_fingerprint: "a".repeat(64),
        player_faction: None,
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &FrozenSimulation::capture(&state).unwrap()).unwrap();
    let (_, decoded) = decode_save(&bytes).unwrap();
    let mut restored = decoded.restore(state.map().clone()).unwrap();
    assert_eq!(restored, state);
    for _ in 0..300 {
        assert_eq!(
            state.advance_one_tick_detailed(),
            restored.advance_one_tick_detailed()
        );
        assert_eq!(state, restored);
        if state.relocation_plan(plan_id).unwrap().status == RelocationStatus::Completed {
            break;
        }
    }
    assert_eq!(
        state.relocation_plan(plan_id).unwrap().status,
        RelocationStatus::Completed
    );
    assert_eq!(state.unit(HQ).unwrap().position(), next.hq_destination);
    assert_eq!(state.order(HQ).unwrap().waypoint_count(), 0);

    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(1),
        destination: MicroHexCoord::new(-3, 0),
    });
    let before = state.clone();
    assert_eq!(
        state.preview_formation_march_append(request()),
        Err(RelocationRejection::UnsafeAppend)
    );
    assert_eq!(state, before);
}
