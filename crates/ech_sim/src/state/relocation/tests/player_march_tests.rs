//! V1.2 regression coverage through reviewed player command admission.
use super::*;

#[test]
fn player_march_releases_eight_assigned_battalions_and_retains_arrival_hold() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let faction = FactionId::SideA;
    let enemy: Vec<_> = state
        .map()
        .iter()
        .map(|t| t.coordinate())
        .filter(|c| c.q() >= 5)
        .collect();
    for cell in enemy {
        state
            .set_control(cell, TerritorialControl::Controlled(faction.opposite()))
            .unwrap();
    }
    let mut edges = vec![FrontLineEdge::new(
        MicroHexCoord::new(4, -4),
        MicroHexCoord::new(5, -4),
        HexDirection::East,
    )];
    for r in -3..=3 {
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
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = state
        .apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: faction,
            commanding_formation: OWNER,
            edges,
        })
    else {
        panic!("frontline creation failed")
    };
    assert_eq!(
        state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .len(),
        8
    );
    let legacy = state.preview_formation_march(request()).unwrap();
    assert_eq!(legacy.excluded.len(), 8);
    let before = state.clone();
    let review = state.preview_player_march(request(), false).unwrap();
    assert_eq!(state, before);
    assert_eq!(review.released_duties.len(), 8);
    assert!(review.requires_review());
    assert_eq!(review.march.preview.participants.len(), 10);
    let mut forged = review.clone();
    forged.released_duties.clear();
    assert_eq!(
        state.apply_command(&forged.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::PreviewChanged
        ))
    );
    assert_eq!(state, before);
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        state.apply_command(&review.command())
    else {
        panic!("player march rejected")
    };
    assert_eq!(state.oob, before.oob);
    state.advance_ticks(240);
    assert_eq!(
        state.relocation_plan(plan_id).unwrap().status,
        RelocationStatus::Completed
    );
    for unit in review.march.preview.participants {
        assert_eq!(
            state.unit(unit.unit_id).unwrap().position(),
            unit.destination
        );
        assert_eq!(state.relocation_owner(unit.unit_id), Some(plan_id));
    }
    assert!(state.front_line_order(order_id).is_some());
    assert!(
        state
            .front_line_order(order_id)
            .unwrap()
            .deployment()
            .assignments()
            .is_empty()
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
    assert_eq!(state.validate_movement_order_index(), Ok(()));
    let next = RelocationRequest {
        hq_destination: MicroHexCoord::new(-4, 2),
        ..request()
    };
    let next_review = state.preview_player_march(next, false).unwrap();
    assert_eq!(next_review.march.preview.participants.len(), 10);
    assert!(matches!(
        state.apply_command(&next_review.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
}

#[test]
fn player_march_effective_membership_change_releases_only_departure() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let mut definition = state.oob.definition().clone();
    for (id, assignee, parent) in [(1, 1001, 21), (2, 1004, 20)] {
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: id,
                assignee: FormationId::new(assignee),
                operational_parent: FormationId::new(parent),
                effective_tick: SimTick::new(2),
                expiry_tick: None,
                sequence: u64::from(id),
            });
    }
    state.install_order_of_battle(definition).unwrap();
    let request = RelocationRequest {
        formation: FormationId::new(20),
        ..request()
    };
    let review = state.preview_player_march(request, false).unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        state.apply_command(&review.command())
    else {
        panic!("player march rejected")
    };
    assert_eq!(state.relocation_owner(UnitId::new(1)), Some(plan_id));
    assert_eq!(state.relocation_owner(UnitId::new(4)), None);
    state.advance_ticks(2);
    assert_eq!(state.relocation_owner(UnitId::new(1)), None);
    assert_eq!(state.relocation_owner(UnitId::new(2)), Some(plan_id));
    assert_eq!(state.relocation_owner(UnitId::new(3)), Some(plan_id));
    assert_eq!(state.relocation_owner(UnitId::new(4)), None);
    assert_eq!(
        state.relocation_plan(plan_id).unwrap().status,
        RelocationStatus::Stalled
    );
    assert_eq!(state.validate_movement_order_index(), Ok(()));
}

#[test]
fn player_march_mostly_engaged_or_manual_rejects_without_stranding_hq() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    for id in 1..=8 {
        let result = state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(id),
            destination: MicroHexCoord::new(-6, id as i32 - 4),
        });
        assert!(matches!(result, CommandResult::MovementPlanReplaced { .. }));
    }
    let before = state.clone();
    assert!(matches!(
        state.preview_player_march(request(), false),
        Err(RelocationRejection::InsufficientMarchParticipants {
            mobile: 1,
            total: 9,
            ..
        })
    ));
    assert_eq!(state, before);
}

#[test]
fn player_march_whole_reserve_designation_requires_review_and_releases_atomically() {
    let mut state = fixture(FormationKind::Division, &[3, 3, 3], false);
    let group = FormationId::new(20);
    let mut definition = state.oob.definition().clone();
    let record = definition
        .formations
        .iter_mut()
        .find(|r| r.id() == group)
        .unwrap();
    *record = record
        .clone()
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE);
    state.install_order_of_battle(definition).unwrap();
    assert!(
        matches!(state.set_reserve_formation(FactionId::SideA, OWNER, group, true), crate::ReserveFormationResult::Updated(id) if id == group)
    );
    let before = state.clone();
    let review = state.preview_player_march(request(), false).unwrap();
    assert_eq!(review.reserve_releases, vec![(OWNER, group)]);
    assert!(review.requires_review());
    assert_eq!(state, before);
    let mut invalid = review.clone();
    invalid.reserve_releases.clear();
    assert!(matches!(
        state.apply_command(&invalid.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(
            RelocationRejection::PreviewChanged
        ))
    ));
    assert_eq!(state, before);
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        state.apply_command(&review.command())
    else {
        panic!("review admission failed")
    };
    assert!(state.reserve_formation(group).is_none());
    assert_eq!(state.relocation_owner(UnitId::new(1)), Some(plan_id));
    assert_eq!(state.oob, before.oob);
}
