use super::*;

const FIRST: FormationId = FormationId::new(110);
const SECOND: FormationId = FormationId::new(130);
const ANCHOR: MicroHexCoord = MicroHexCoord::new(-7, 6);

#[test]
fn newly_raised_army_moves_with_its_active_command_posts_and_reloads() {
    let mut s = fixture();
    let (owner, corps) = army(&mut s, &[110, 130]);
    let review = s
        .preview_player_march(
            RelocationRequest {
                formation: owner,
                issuing_faction: SIDE,
                hq_destination: ANCHOR,
                facing: HexDirection::West,
            },
            false,
        )
        .unwrap();
    assert!(review.march.excluded.is_empty());
    let hqs = [owner, corps].map(|id| s.oob.formation(id).unwrap().hq_unit().unwrap());
    for hq in hqs {
        assert!(
            review
                .march
                .preview
                .participants
                .iter()
                .any(|p| p.unit_id == hq)
        );
    }
    assert!(matches!(
        issue(&mut s, review.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    let mut replay = reload(&s);
    s.advance_ticks(320);
    replay.advance_ticks(320);
    assert!(s == replay);
    for hq in hqs {
        let slot = review
            .march
            .preview
            .participants
            .iter()
            .find(|p| p.unit_id == hq)
            .unwrap();
        assert_eq!(s.unit(hq).unwrap().position(), slot.destination);
    }
}

#[test]
fn organic_regiment_tactical_advance_reaches_clicked_point_without_taking_parent_authority() {
    let mut s = fixture();
    let regiment = FormationId::new(111);
    let before = parent(&s, regiment);
    let target = MicroHexCoord::new(1, 2);
    let review = s
        .preview_formation_advance(regiment, SIDE, target, false)
        .unwrap();
    let CommandResult::GroupAreaAdvance(result) = issue(&mut s, review.command()) else {
        panic!("organic Regiment advance refused");
    };
    assert_eq!(result.assigned.len(), 3);
    assert!(
        result
            .assigned
            .iter()
            .any(|order| order.destination == target)
    );
    assert!(result.unassigned.is_empty());
    assert_eq!(parent(&s, regiment), before);
    assert_eq!(s.front_line_orders().count(), 0);
    let mut replay = reload(&s);
    s.advance_ticks(80);
    replay.advance_ticks(80);
    assert!(s == replay);
}

#[test]
fn point_after_assembly_redeploys_and_army_execution_stays_with_corps() {
    for higher in [false, true] {
        let mut s = fixture();
        let (owner, executor) = if higher {
            army(&mut s, &[110, 130])
        } else {
            (FIRST, FIRST)
        };
        let march = s
            .preview_player_march(
                RelocationRequest {
                    formation: owner,
                    issuing_faction: SIDE,
                    hq_destination: ANCHOR,
                    facing: HexDirection::West,
                },
                false,
            )
            .unwrap();
        let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
            issue(&mut s, march.command())
        else {
            panic!("march refused")
        };
        s.advance_ticks(320);
        let before = s.clone();
        let target = MicroHexCoord::new(1, 0);
        let review = s
            .preview_formation_advance(owner, SIDE, target, false)
            .unwrap();
        assert!(review.requires_review());
        assert!(s == before);
        let CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated {
            source,
            ..
        }) = issue(&mut s, review.command())
        else {
            panic!("point refused")
        };
        let objective = s.objective_for_source(source).unwrap();
        assert_eq!(objective.execution_owner, executor);
        assert_eq!(objective.owner, owner);
        assert_eq!(
            s.relocation_plan(plan_id).unwrap().status,
            crate::RelocationStatus::Cancelled
        );
        assert!(objective.participants.iter().any(|&id| {
            s.order(id).is_some_and(|o| {
                o.status().is_active()
                    && matches!(o.source(), MovementPlanSource::OffensivePlan { .. })
            })
        }));
        let mut replay = reload(&s);
        s.advance_ticks(120);
        replay.advance_ticks(120);
        assert!(s == replay);
        assert!(
            s.objective_for_source(source)
                .unwrap()
                .participants
                .iter()
                .any(|&id| before.unit(id).unwrap().position() != s.unit(id).unwrap().position())
        );
    }
}

#[test]
fn reviewed_march_pauses_own_offensive_only_after_valid_admission() {
    let mut s = fixture();
    let source = front(&mut s, FIRST);
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(plan_id)) = issue(
        &mut s,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SIDE,
            source,
            objective_cells: (-3..=3).map(|r| MicroHexCoord::new(2, r)).collect(),
        },
    ) else {
        panic!("offensive")
    };
    issue(
        &mut s,
        GameCommand::SetOffensiveExecution {
            issuing_faction: SIDE,
            plan_id,
            action: crate::OffensiveExecutionAction::Execute,
        },
    );
    let old = s.clone();
    let review = s
        .preview_player_march(
            RelocationRequest {
                issuing_faction: SIDE,
                formation: FIRST,
                hq_destination: ANCHOR,
                facing: HexDirection::West,
            },
            false,
        )
        .unwrap();
    assert_eq!(review.pause_offensive.unwrap().0, plan_id);
    assert!(review.requires_review());
    let mut forged = review.clone();
    forged.pause_offensive = None;
    assert!(matches!(
        issue(&mut s, forged.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(_))
    ));
    assert!(s == old);
    assert!(matches!(
        issue(&mut s, review.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    assert_eq!(
        s.offensive_plan(plan_id).unwrap().execution.phase,
        crate::OffensiveExecutionPhase::Paused
    );
    assert!(s == reload(&s));
}

pub(super) fn front(s: &mut GameState, owner: FormationId) -> FrontLineOrderId {
    let edges = (-3..=3)
        .flat_map(|r| {
            let cell = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(cell, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = issue(
        s,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: owner,
            edges,
        },
    );
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    order_id
}

#[test]
fn combined_join_is_atomic_and_leaving_a_sector_keeps_its_parent() {
    let mut s = fixture();
    let (_, corps) = army(&mut s, &[110]);
    let source = front(&mut s, corps);
    let action = Action::ReportAndJoin {
        superior: corps,
        source,
    };
    let stale = s.preview_handoff(actor(&s), &[SECOND], action).unwrap();
    let old = s.clone();
    assert!(s.preview_handoff(actor(&s), &[FIRST], action).is_err());
    assert!(s == old);
    complete(&mut s, SECOND, action);
    assert_eq!(parent(&s, SECOND), Some(corps));
    assert!(s.admitted(source, SECOND));
    let mut s = reload(&s);
    let old = s.clone();
    assert!(matches!(
        issue(&mut s, stale.command()),
        CommandResult::Handoff(Outcome::Rejected(_))
    ));
    assert!(s == old);
    complete(&mut s, SECOND, Action::Withdraw(source));
    assert_eq!(parent(&s, SECOND), Some(corps));
    assert!(!s.admitted(source, SECOND));
    complete(&mut s, SECOND, Action::Join(source));
    assert!(s.admitted(source, SECOND));
    assert!(s == reload(&s));
}

#[test]
fn leave_owned_while_marching_preserves_routes_and_command() {
    let mut s = fixture();
    let source = front(&mut s, FIRST);
    let review = s
        .preview_player_march(
            RelocationRequest {
                issuing_faction: SIDE,
                formation: FIRST,
                hq_destination: ANCHOR,
                facing: HexDirection::East,
            },
            false,
        )
        .unwrap();
    assert!(review.requires_review());
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        issue(&mut s, review.command())
    else {
        panic!("reviewed march");
    };
    let prior = parent(&s, FIRST);
    let before = s.clone();
    complete(&mut s, FIRST, Action::LeaveOwned(source));
    assert!(s.front_line_order(source).is_none());
    assert_eq!(parent(&s, FIRST), prior);
    for p in &review.march.preview.participants {
        assert_eq!(s.relocation_owner(p.unit_id), Some(plan_id));
        assert_eq!(s.order(p.unit_id), before.order(p.unit_id));
    }
    assert!(s == reload(&s));
}

#[test]
fn player_batch_is_order_independent_and_rolls_back_after_a_late_failure() {
    let mut s = fixture();
    let batch = s
        .preview_player_marches(&[FIRST, SECOND], SIDE, ANCHOR, false, None)
        .unwrap();
    assert_eq!(
        batch,
        s.preview_player_marches(&[SECOND, FIRST], SIDE, ANCHOR, false, None)
            .unwrap()
    );
    assert!(
        s.preview_player_marches(&[FIRST, FIRST], SIDE, ANCHOR, false, None)
            .is_err()
    );
    let old = s.clone();
    let mut bad = batch.clone();
    bad.reviews
        .last_mut()
        .unwrap()
        .march
        .preview
        .participants
        .clear();
    assert!(matches!(
        issue(&mut s, bad.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Rejected(_))
    ));
    assert!(s == old);
    assert!(matches!(
        issue(&mut s, batch.command()),
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    assert_eq!(s.relocation_plans().count(), 2);
    let mut replay = reload(&s);
    s.advance_ticks(16);
    replay.advance_ticks(16);
    assert!(s == replay);
}

#[test]
fn advance_point_protects_intent_and_uses_the_existing_planner() {
    for existing in [false, true] {
        let mut s = fixture();
        if existing {
            front(&mut s, FIRST);
        }
        let old = s.clone();
        let point = MicroHexCoord::new(1, 0);
        let review = s
            .preview_formation_advance(FIRST, SIDE, point, false)
            .unwrap();
        assert_eq!(review.requires_review(), existing);
        assert!(
            s.preview_formation_advance(FIRST, SIDE.opposite(), point, false)
                .is_err()
        );
        assert!(
            s.preview_formation_advance(FIRST, SIDE, MicroHexCoord::new(20, 0), false)
                .is_err()
        );
        assert!(s == old);
        let result = issue(&mut s, review.command());
        let CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated {
            source,
            ..
        }) = result
        else {
            panic!("{result:?}");
        };
        let order = s.objective_for_source(source).unwrap();
        assert_eq!(order.objective.target, point);
        let plan = s.offensive_plan(order.offensive_plan.unwrap()).unwrap();
        assert_eq!(
            plan.execution.exploitation_policy,
            crate::OffensiveExploitationPolicy::Limited
        );
        assert_eq!(s.units, old.units);
        assert_eq!(s.control_at(point), old.control_at(point));
        let old = s.clone();
        assert!(matches!(
            issue(&mut s, review.command()),
            CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Rejected(_))
        ));
        assert!(s == old);
        assert!(
            s.preview_handoff(actor(&s), &[FIRST], Action::LeaveOwned(source))
                .is_err()
        );
        let mut replay = reload(&s);
        for _ in 0..90 {
            s.advance_ticks(1);
            replay.advance_ticks(1);
            s.validate_combat_indexes().unwrap();
        }
        assert!(s == replay);
    }
}
