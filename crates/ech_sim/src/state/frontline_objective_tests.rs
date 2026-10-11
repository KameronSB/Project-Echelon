fn objective_test_request(
    source: FrontLineOrderId,
    target: MicroHexCoord,
) -> crate::FrontLineObjectiveRequest {
    crate::FrontLineObjectiveRequest {
        issuing_faction: FactionId::SideA,
        source,
        execution_source: None,
        objective: crate::FrontLineObjectiveSpec {
            target,
            ..Default::default()
        },
        relocation_handoffs: Vec::new(),
        offensive_handoff: None,
    }
}

#[test]
fn point_objective_stale_orders_wrong_faction_and_invalid_target_are_transactional() {
    let (mut state, source) = point_hold_fixture();
    let request = objective_test_request(source, MicroHexCoord::new(-1, 0));
    let preview = state.preview_frontline_objective(request.clone()).unwrap();
    let before = state.clone();
    assert!(
        state
            .apply_faction_command(
                FactionId::SideB,
                &GameCommand::SetFrontLineObjective {
                    preview: Box::new(preview.clone())
                }
            )
            .is_err()
    );
    assert_eq!(state, before);
    let id = *preview.participants.last().unwrap();
    let command = GameCommand::ReplaceMovementPlan {
        unit_id: id,
        destination: MicroHexCoord::new(-2, 0),
    };
    assert!(matches!(
        state.apply_faction_command(FactionId::SideA, &command),
        Ok(CommandResult::MovementPlanReplaced { .. })
    ));
    let after_manual = state.clone();
    assert!(matches!(
        state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::SetFrontLineObjective {
                preview: Box::new(preview)
            }
        ),
        Ok(CommandResult::FrontLineObjective(
            crate::FrontLineObjectiveCommandResult::Rejected(_)
        ))
    ));
    assert_eq!(state, after_manual);
    let mut invalid = request;
    invalid.objective.target = MicroHexCoord::new(999, 999);
    assert_eq!(
        state.preview_frontline_objective(invalid),
        Err(crate::FrontLineObjectiveRejection::InvalidTarget)
    );
    assert_eq!(state, after_manual);
}

#[test]
fn point_hold_rejects_unrelated_legacy_offensive_ownership_until_explicit_clear() {
    let (mut state, source) = point_hold_fixture();
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 1);
    state.advance_ticks(80);
    let before = state.clone();
    let command = GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: vec![MicroHexCoord::new(1, 0), MicroHexCoord::new(2, 0)],
    };
    assert_eq!(
        state.apply_faction_command(FactionId::SideA, &command),
        Ok(CommandResult::OffensivePlan(
            crate::OffensivePlanCommandResult::Rejected(
                crate::OffensivePlanRejection::PointObjectiveOwnsPlan
            )
        ))
    );
    assert_eq!(
        state, before,
        "rejection retains physical holders and leases"
    );
    let revision = state.objective_for_source(source).unwrap().revision;
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ClearFrontLineObjective {
                issuing_faction: FactionId::SideA,
                source,
                expected_revision: revision,
            },
        )
        .unwrap();
    assert!(matches!(
        state.apply_faction_command(FactionId::SideA, &command),
        Ok(CommandResult::OffensivePlan(
            crate::OffensivePlanCommandResult::Created(_)
        ))
    ));
}

#[test]
fn point_hold_rejects_unrelated_executor_activation_and_army_parent_bypass() {
    let (mut state, source) = point_hold_fixture();
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 1);
    // The existing defensive layer may privately prepare a scoped counterattack.
    // A raw player activation cannot repurpose it while point authority remains.
    let crate::OffensivePlanCommandResult::Created(plan_id) = state.create_offensive_plan(
        FactionId::SideA,
        source,
        &[MicroHexCoord::new(1, 0), MicroHexCoord::new(2, 0)],
    ) else {
        panic!("counterattack preparation fixture")
    };
    let before = state.clone();
    for action in [
        crate::OffensiveExecutionAction::Execute,
        crate::OffensiveExecutionAction::Resume,
    ] {
        assert_eq!(
            state.apply_faction_command(
                FactionId::SideA,
                &GameCommand::SetOffensiveExecution {
                    issuing_faction: FactionId::SideA,
                    plan_id,
                    action,
                },
            ),
            Ok(CommandResult::OffensivePlan(
                crate::OffensivePlanCommandResult::Rejected(
                    crate::OffensivePlanRejection::PointObjectiveOwnsPlan
                )
            ))
        );
        assert_eq!(state, before);
    }

    let (mut army_state, _, army_source) = command_v13_front();
    let child = *army_state
        .army_delegation(army_source)
        .unwrap()
        .children
        .values()
        .next()
        .unwrap();
    let target = army_state
        .committed_frontage_topology(child)
        .unwrap()
        .primary_component()
        .unwrap()
        .edges[0]
        .friendly();
    assign_point_hold(&mut army_state, child, target, 1);
    let before = army_state.clone();
    assert_eq!(
        army_state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::CreateOffensivePlan {
                issuing_faction: FactionId::SideA,
                source: army_source,
                objective_cells: vec![
                    MicroHexCoord::new(1, -2),
                    MicroHexCoord::new(1, -1),
                    MicroHexCoord::new(1, 0),
                    MicroHexCoord::new(1, 1),
                ],
            },
        ),
        Ok(CommandResult::OffensivePlan(
            crate::OffensivePlanCommandResult::Rejected(
                crate::OffensivePlanRejection::PointObjectiveOwnsPlan
            )
        ))
    );
    assert_eq!(army_state, before);
}

#[test]
fn point_objective_single_cell_does_not_weaken_legacy_offensive_geometry() {
    let (mut state, source) = point_hold_fixture();
    let before = state.clone();
    let target = MicroHexCoord::new(1, 0);
    assert_eq!(
        state.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![target]
        }),
        CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Rejected(
            crate::OffensivePlanRejection::TooShort
        ))
    );
    assert_eq!(state, before);
    let mut request = objective_test_request(source, target);
    request.objective.mode = crate::FrontLineObjectiveMode::CaptureAndHold;
    let preview = state.preview_frontline_objective(request).unwrap();
    assert!(matches!(
        state.apply_command(&GameCommand::SetFrontLineObjective {
            preview: Box::new(preview)
        }),
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated { .. })
    ));
    let objective = state.objective_for_source(source).unwrap();
    assert_eq!(objective.phase, crate::FrontLineObjectivePhase::Capturing);
    assert_eq!(
        state
            .offensive_plan(objective.offensive_plan.unwrap())
            .unwrap()
            .objective_cells,
        vec![target]
    );
}

#[test]
fn point_objective_clear_keeps_future_manual_work_and_rejects_stale_revision() {
    let (mut state, source) = point_hold_fixture();
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 1);
    advance_execution_ticks(&mut state, 80);
    let objective = state.objective_for_source(source).unwrap().clone();
    let holder = *objective.holders.first().unwrap();
    assert!(matches!(
        state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::ReplaceMovementPlan {
                unit_id: holder,
                destination: MicroHexCoord::new(-2, 0)
            }
        ),
        Ok(CommandResult::MovementPlanReplaced { .. })
    ));
    let after = state.clone();
    assert!(matches!(
        state.apply_command(&GameCommand::ClearFrontLineObjective {
            issuing_faction: FactionId::SideA,
            source,
            expected_revision: objective.revision + 1
        }),
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Rejected(
            crate::FrontLineObjectiveRejection::StaleObjective
        ))
    ));
    assert_eq!(state, after);
    state.apply_command(&GameCommand::ClearFrontLineObjective {
        issuing_faction: FactionId::SideA,
        source,
        expected_revision: objective.revision,
    });
    assert_eq!(state.order(holder), after.order(holder));
    assert_eq!(
        state.objective_for_source(source).unwrap().phase,
        crate::FrontLineObjectivePhase::Cleared
    );
}

#[test]
fn point_objective_legacy_plan_cancel_delete_and_source_delete_release_only_owned_work() {
    for deletion in [false, true] {
        let (mut state, source) = point_hold_fixture();
        let mut request = objective_test_request(source, MicroHexCoord::new(1, 0));
        request.objective.mode = crate::FrontLineObjectiveMode::CaptureAndHold;
        let preview = state.preview_frontline_objective(request).unwrap();
        state.apply_command(&GameCommand::SetFrontLineObjective {
            preview: Box::new(preview),
        });
        let id = state
            .objective_for_source(source)
            .unwrap()
            .offensive_plan
            .unwrap();
        let before = state.clone();
        let result = state.apply_command(&GameCommand::EditOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            objective_cells: vec![MicroHexCoord::new(1, 0), MicroHexCoord::new(2, 0)],
        });
        assert_eq!(
            result,
            CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Rejected(
                crate::OffensivePlanRejection::PointObjectiveOwnsPlan
            ))
        );
        assert_eq!(state, before);
        let command = if deletion {
            GameCommand::DeleteOffensivePlan {
                issuing_faction: FactionId::SideA,
                plan_id: id,
            }
        } else {
            GameCommand::SetOffensiveExecution {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                action: crate::OffensiveExecutionAction::Cancel,
            }
        };
        state
            .apply_faction_command(FactionId::SideA, &command)
            .unwrap();
        assert_eq!(
            state.objective_for_source(source).unwrap().phase,
            crate::FrontLineObjectivePhase::Cleared
        );
        assert!(
            !state
                .offensive
                .controllers
                .values()
                .any(|owner| *owner == id)
        );
        state.validate_combat_indexes().unwrap();
    }
    let (mut state, source) = point_hold_fixture();
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 1);
    state.advance_ticks(2);
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::DeleteFrontLineOrder {
                issuing_faction: FactionId::SideA,
                order_id: source,
            },
        )
        .unwrap();
    let objective = state.objective_for_source(source).unwrap();
    assert_eq!(objective.phase, crate::FrontLineObjectivePhase::Cleared);
    assert_eq!(
        objective.hold_blocked,
        Some(crate::FrontLineObjectiveWaitReason::SourceDeleted)
    );
    assert!(objective.assigned_holders.is_empty());
    assert!(!state.orders.values().any(|order|order.status().is_active() && matches!(order.source(),MovementPlanSource::ObjectiveHold{source:owner,..} if owner==source)));
}

#[test]
fn point_objective_defence_disable_and_reenable_preserve_fixed_target_and_policy() {
    let (mut state, source) = point_hold_fixture();
    let target = MicroHexCoord::new(-1, 0);
    assign_point_hold(&mut state, source, target, 1);
    state.advance_ticks(80);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: None,
    });
    state.advance_ticks(8);
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Suspended
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().hold_blocked,
        Some(crate::FrontLineObjectiveWaitReason::DefenceDisabled)
    );
    let policy = crate::DefensiveIntent {
        counterattacks: false,
        policy: crate::DefensivePolicy::Hold,
        ..Default::default()
    };
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(policy),
    });
    state.advance_ticks(80);
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Secured
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().objective.target,
        target
    );
    let revision = state.objective_for_source(source).unwrap().revision;
    state.apply_command(&GameCommand::ClearFrontLineObjective {
        issuing_faction: FactionId::SideA,
        source,
        expected_revision: revision,
    });
    assert_eq!(state.defensive_operation(source).unwrap().intent, policy);
}

#[test]
fn point_objective_existing_offensive_handoff_is_explicit_and_atomic() {
    let (mut state, source) = point_hold_fixture();
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) = state
        .apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![MicroHexCoord::new(1, 0), MicroHexCoord::new(2, 0)],
        })
    else {
        panic!()
    };
    let revision = state.offensive_plan(id).unwrap().revision;
    let mut request = objective_test_request(source, MicroHexCoord::new(-1, 0));
    let before = state.clone();
    assert_eq!(
        state.preview_frontline_objective(request.clone()),
        Err(crate::FrontLineObjectiveRejection::OffensiveHandoffRequired(id, revision))
    );
    assert_eq!(state, before);
    request.offensive_handoff = Some((id, revision + 1));
    assert!(state.preview_frontline_objective(request.clone()).is_err());
    assert_eq!(state, before);
    request.offensive_handoff = Some((id, revision));
    let preview = state.preview_frontline_objective(request).unwrap();
    let command = GameCommand::SetFrontLineObjective {
        preview: Box::new(preview),
    };
    assert_eq!(
        serde_json::from_str::<GameCommand>(&serde_json::to_string(&command).unwrap()).unwrap(),
        command
    );
    assert!(matches!(
        state.apply_faction_command(FactionId::SideA, &command),
        Ok(CommandResult::FrontLineObjective(
            crate::FrontLineObjectiveCommandResult::Updated { .. }
        ))
    ));
    assert!(state.offensive_plan(id).is_none());
}

#[test]
fn point_objective_army_delegates_to_one_actual_corps_and_keeps_parent_passive() {
    let (mut state, army, source) = command_v13_front();
    let children = state.army_delegation(source).unwrap().children.clone();
    let child = *children.values().next().unwrap();
    let target = state
        .committed_frontage_topology(child)
        .unwrap()
        .primary_component()
        .unwrap()
        .edges[0]
        .friendly();
    let mut request = objective_test_request(source, target);
    request.execution_source = Some(child);
    let preview = state.preview_frontline_objective(request).unwrap();
    let members = state.effective_operational_manoeuvre_battalion_ids(
        state
            .front_line_order(child)
            .unwrap()
            .commanding_formation(),
    );
    assert!(preview.participants.iter().all(|id| members.contains(id)));
    assert!(matches!(
        state.apply_command(&GameCommand::SetFrontLineObjective {
            preview: Box::new(preview)
        }),
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated { .. })
    ));
    assert_eq!(state.objective_for_source(child).unwrap().source, source);
    assert_eq!(state.objective_for_source(source).unwrap().owner, army);
    assert!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .is_empty()
    );
    state.advance_ticks(16);
    assert_eq!(
        state.objective_for_source(child).unwrap().execution_source,
        child
    );
    assert!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .is_empty()
    );
}

#[test]
fn point_objective_completed_division_relocation_requires_full_explicit_handoff_including_hq() {
    let mut state = command_v13_scenario();
    let owner = FormationId::new(110);
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: owner,
        edges: straight_front(0),
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}")
    };
    let preview = state
        .preview_formation_relocation(crate::RelocationRequest {
            issuing_faction: FactionId::SideA,
            formation: owner,
            hq_destination: MicroHexCoord::new(-3, 0),
            facing: HexDirection::West,
        })
        .unwrap();
    let ids = preview
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect::<Vec<_>>();
    let CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted { plan_id }) =
        state.apply_command(&GameCommand::RepositionFormation {
            preview: Box::new(preview),
        })
    else {
        panic!()
    };
    for _ in 0..600 {
        state.advance_one_tick();
        if state.relocation_plan(plan_id).unwrap().status == crate::RelocationStatus::Completed {
            break;
        }
    }
    assert_eq!(
        state.relocation_plan(plan_id).unwrap().status,
        crate::RelocationStatus::Completed
    );
    let mut request = objective_test_request(source, MicroHexCoord::new(-1, 0));
    let before = state.clone();
    assert_eq!(
        state.preview_frontline_objective(request.clone()),
        Err(crate::FrontLineObjectiveRejection::RelocationHandoffRequired(vec![plan_id]))
    );
    assert_eq!(state, before);
    request.relocation_handoffs.push(plan_id);
    let mut stale = state.preview_frontline_objective(request.clone()).unwrap();
    assert!(
        ids.iter().all(|id| stale.membership.contains(id)),
        "includes real physical HQ as handoff participant"
    );
    assert_eq!(stale.participants.len(), 9);
    stale.source_revision = stale.source_revision.saturating_add(1);
    assert!(matches!(
        state.apply_command(&GameCommand::SetFrontLineObjective {
            preview: Box::new(stale)
        }),
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Rejected(
            crate::FrontLineObjectiveRejection::StalePreview
        ))
    ));
    assert_eq!(state, before);
    let preview = state.preview_frontline_objective(request).unwrap();
    assert!(matches!(
        state.apply_command(&GameCommand::SetFrontLineObjective {
            preview: Box::new(preview)
        }),
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Updated { .. })
    ));
    assert!(ids.iter().all(|id| state.relocation_owner(*id).is_none()));
    assert_eq!(
        state.relocation_plan(plan_id).unwrap().status,
        crate::RelocationStatus::Cancelled
    );
}

#[test]
fn point_objective_membership_is_a_snapshot_with_permanent_release() {
    let mut state = command_v13_scenario();
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        corps_id: owner, ..
    }) = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
    })
    else {
        panic!()
    };
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: owner,
        edges: straight_front(0),
    })
    else {
        panic!()
    };
    let participation = |formation, participating| GameCommand::SetFrontLineParticipation {
        issuing_faction: FactionId::SideA,
        order_id: source,
        formation: FormationId::new(formation),
        participating,
    };
    state.apply_command(&participation(112, false));
    assign_point_hold(&mut state, source, MicroHexCoord::new(-1, 0), 1);
    let original = state
        .objective_for_source(source)
        .unwrap()
        .participants
        .clone();
    assert_eq!(original.len(), 9);
    state.apply_command(&participation(112, true));
    state.advance_ticks(2);
    assert_eq!(
        state.objective_for_source(source).unwrap().participants,
        original
    );
    assert_eq!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .len(),
        12
    );
    state.apply_command(&participation(110, false));
    state.advance_ticks(2);
    assert_eq!(
        state.objective_for_source(source).unwrap().released,
        original
    );
    state.apply_command(&participation(110, true));
    state.advance_ticks(16);
    let objective = state.objective_for_source(source).unwrap();
    assert_eq!(objective.participants, original);
    assert_eq!(objective.released, original);
    assert!(objective.assigned_holders.is_empty());
    assert!(objective.holders.is_empty());
}

#[test]
fn point_objective_secure_intervals_reset_on_contest_and_hold_never_restarts_capture() {
    let (mut state, source) = point_hold_fixture();
    let target = MicroHexCoord::new(-3, 0);
    let mut request = objective_test_request(source, target);
    request.objective.secure_ticks = 3;
    let preview = state.preview_frontline_objective(request).unwrap();
    state.apply_command(&GameCommand::SetFrontLineObjective {
        preview: Box::new(preview),
    });
    for _ in 0..80 {
        state.advance_one_tick();
        if state
            .objective_for_source(source)
            .unwrap()
            .secure_started_at
            .is_some()
        {
            break;
        }
    }
    let start = state
        .objective_for_source(source)
        .unwrap()
        .secure_started_at
        .unwrap();
    assert_eq!(
        state.objective_for_source(source).unwrap().secure_progress,
        0
    );
    state.advance_ticks(2);
    assert_eq!(
        state.objective_for_source(source).unwrap().secure_progress,
        2
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Securing
    );
    let opposing = UnitId::new(98);
    state
        .insert_unit(Unit::new(
            opposing,
            FactionId::SideB,
            "Ordinary counterattack",
            MicroHexCoord::new(-4, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let CommandResult::AttackOrder(attack) = state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::IssueAttackOrder {
                attacker_ids: vec![opposing],
                target,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let combat = attack.combat_id.unwrap();
    state.advance_one_tick();
    assert_eq!(
        state.objective_for_source(source).unwrap().secure_progress,
        0
    );
    assert_eq!(
        state
            .objective_for_source(source)
            .unwrap()
            .secure_started_at,
        None
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Waiting(crate::FrontLineObjectiveWaitReason::Contested)
    );
    state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::CancelCombat { combat_id: combat },
        )
        .unwrap();
    state.advance_one_tick();
    assert!(
        state
            .objective_for_source(source)
            .unwrap()
            .secure_started_at
            .unwrap()
            > start
    );
    state.advance_ticks(3);
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Secured
    );
    state
        .set_control(target, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    state.observe_frontline_objective_progress();
    let objective = state.objective_for_source(source).unwrap();
    assert_eq!(objective.secure_progress, 0);
    assert_eq!(objective.phase, crate::FrontLineObjectivePhase::Holding);
    assert!(objective.offensive_plan.is_none());
    assert_eq!(objective.objective.target, target);
    assert_ne!(objective.status, crate::FrontLineObjectiveStatus::Secured);
}

#[test]
fn point_objective_source_edit_and_pending_reprojection_keep_target_fixed_and_reject_stale_draft() {
    let mut state = command_v13_scenario();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: FormationId::new(110),
        edges: straight_front(0),
    })
    else {
        panic!()
    };
    let target = MicroHexCoord::new(-1, 0);
    assign_point_hold(&mut state, source, target, 1);
    let request = objective_test_request(source, target);
    let draft = state.preview_frontline_objective(request.clone()).unwrap();
    let mut edges = state
        .front_line_order(source)
        .unwrap()
        .reference_edges()
        .to_vec();
    edges.pop();
    assert!(matches!(
        state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
            issuing_faction: FactionId::SideA,
            order_id: source,
            edges
        }),
        CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
    ));
    let before = state.clone();
    assert!(matches!(
        state.apply_command(&GameCommand::SetFrontLineObjective {
            preview: Box::new(draft)
        }),
        CommandResult::FrontLineObjective(crate::FrontLineObjectiveCommandResult::Rejected(_))
    ));
    assert_eq!(state, before);
    state.mark_front_line_pending(source, super::FrontLineReconcileRequest::projection());
    assert_eq!(
        state.preview_frontline_objective(request),
        Err(crate::FrontLineObjectiveRejection::SourceUnresolved)
    );
    state.advance_ticks(3);
    assert_eq!(
        state.objective_for_source(source).unwrap().objective.target,
        target
    );
    assert_ne!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Suspended
    );
}

fn point_capture_without_reserve(
    state: &mut GameState,
    source: FrontLineOrderId,
    target: MicroHexCoord,
) -> crate::OffensivePlanId {
    let mut request = objective_test_request(source, target);
    request.objective.mode = crate::FrontLineObjectiveMode::CaptureAndHold;
    let preview = state.preview_frontline_objective(request).unwrap();
    assert!(matches!(
        state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::SetFrontLineObjective {
                preview: Box::new(preview)
            }
        ),
        Ok(CommandResult::FrontLineObjective(
            crate::FrontLineObjectiveCommandResult::Updated { .. }
        ))
    ));
    let plan = state
        .objective_for_source(source)
        .unwrap()
        .offensive_plan
        .unwrap();
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::SetOffensiveReservePolicy {
                issuing_faction: FactionId::SideA,
                plan_id: plan,
                policy: crate::OffensiveReservePolicy::None,
            },
        )
        .unwrap();
    plan
}

#[test]
fn point_objective_pending_source_reports_authority_wait_with_real_holders() {
    let (mut state, source) = point_hold_fixture();
    let target = MicroHexCoord::new(-3, 0);
    assign_point_hold(&mut state, source, target, 1);
    state.advance_ticks(80);
    let held = state.objective_for_source(source).unwrap().clone();
    assert_eq!(held.status, crate::FrontLineObjectiveStatus::Secured);
    assert!(!held.holders.is_empty());
    assert!(
        state
            .observe_objective_cell(FactionId::SideA, target)
            .is_held()
    );

    state.mark_front_line_pending(source, super::FrontLineReconcileRequest::projection());
    let units = state.units().cloned().collect::<Vec<_>>();
    let orders = state.orders.clone();
    let work = state.work_diagnostics();
    state.observe_frontline_objective_progress();
    let pending = state.objective_for_source(source).unwrap();
    assert_eq!(
        pending.status,
        crate::FrontLineObjectiveStatus::Waiting(
            crate::FrontLineObjectiveWaitReason::SourceUnresolved
        )
    );
    assert_eq!(pending.holders, held.holders);
    assert_eq!(pending.assigned_holders, held.assigned_holders);
    assert_eq!(pending.secure_started_at, None);
    assert_eq!(pending.secure_progress, 0);
    assert_eq!(state.units().cloned().collect::<Vec<_>>(), units);
    assert_eq!(state.orders, orders);
    assert_eq!(
        state.work_diagnostics(),
        work,
        "observation does no planning"
    );

    state.refresh_frontline_objective_lifecycle();
    state.observe_frontline_objective_progress();
    let suspended = state.objective_for_source(source).unwrap();
    assert_eq!(suspended.status, crate::FrontLineObjectiveStatus::Suspended);
    assert_eq!(
        suspended.hold_blocked,
        Some(crate::FrontLineObjectiveWaitReason::SourceUnresolved)
    );
    state.advance_one_tick();
    let secured = state.objective_for_source(source).unwrap();
    assert_eq!(secured.status, crate::FrontLineObjectiveStatus::Secured);
    assert_eq!(secured.secure_started_at, Some(state.clock().elapsed()));
    assert_eq!(secured.assigned_holders, held.assigned_holders);
}

#[test]
fn point_objective_invalid_capture_source_cleans_owned_execution_and_needs_explicit_resume() {
    let (mut state, source) = point_hold_fixture();
    let target = MicroHexCoord::new(1, 0);
    let plan = point_capture_without_reserve(&mut state, source, target);
    state.advance_one_tick();
    assert!(state.offensive.controllers.values().any(|id| *id == plan));
    state.mark_front_line_pending(source, super::FrontLineReconcileRequest::projection());
    state.refresh_frontline_objective_lifecycle();
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.phase,
        crate::OffensiveExecutionPhase::Paused
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Suspended
    );
    assert!(!state.offensive.controllers.values().any(|id| *id == plan));
    assert!(
        !state.orders.values().any(|order| order.status().is_active()
            && order.source() == MovementPlanSource::OffensivePlan { plan_id: plan })
    );
    assert!(
        !state
            .destination_intents
            .values()
            .any(|intent| intent.status().is_active()
                && intent.source()
                    == crate::DestinationIntentSource::OffensivePlan { plan_id: plan })
    );
    state.advance_ticks(16);
    assert_eq!(
        state.offensive_plan(plan).unwrap().execution.phase,
        crate::OffensiveExecutionPhase::Paused
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().objective.target,
        target
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Waiting(
            crate::FrontLineObjectiveWaitReason::OffensivePending
        )
    );
    assert!(matches!(
        state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::SetOffensiveExecution {
                issuing_faction: FactionId::SideA,
                plan_id: plan,
                action: crate::OffensiveExecutionAction::Resume
            }
        ),
        Ok(CommandResult::OffensivePlan(
            crate::OffensivePlanCommandResult::ExecutionChanged(_)
        ))
    ));
    state.validate_combat_indexes().unwrap();
}

#[test]
fn point_objective_without_safe_attack_subset_reports_frontage_conflict() {
    let (mut state, source) = point_hold_fixture();
    let primary = state
        .physical_frontage_observation(source)
        .unwrap()
        .positions[0]
        .primary
        .unwrap();
    let spare = [BATTALION_A, BATTALION_B]
        .into_iter()
        .find(|id| *id != primary)
        .unwrap();
    assert!(matches!(
        state.apply_faction_command(
            FactionId::SideA,
            &GameCommand::ReplaceMovementPlan {
                unit_id: spare,
                destination: MicroHexCoord::new(-5, 0),
            },
        ),
        Ok(CommandResult::MovementPlanReplaced { .. })
    ));
    let plan = point_capture_without_reserve(&mut state, source, MicroHexCoord::new(1, 0));
    state.advance_ticks(16);
    assert_eq!(
        state
            .objective_for_source(source)
            .unwrap()
            .participants
            .len(),
        1
    );
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .participants
            .iter()
            .all(|participant| participant.decision.reason
                == crate::OffensiveDecisionReason::FrontageSafety)
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Waiting(
            crate::FrontLineObjectiveWaitReason::DonorWouldOpenGap
        )
    );
    let physical = state.physical_frontage_observation(source).unwrap();
    assert_eq!(physical.occupied(), physical.required());
    assert_eq!(
        state.unit(primary).unwrap().position(),
        MicroHexCoord::new(0, 0)
    );
    assert!(
        !state
            .objective_for_source(source)
            .unwrap()
            .participants
            .contains(&spare)
    );
}

#[test]
fn point_objective_strong_defence_waits_with_bounded_cadence_and_stable_orders() {
    let (mut state, source) = point_hold_fixture();
    let target = MicroHexCoord::new(1, 0);
    for id in 91..=94 {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                FactionId::SideB,
                "Strong ordinary defence",
                target,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    let plan = point_capture_without_reserve(&mut state, source, target);
    state.advance_ticks(160);
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .participants
            .iter()
            .any(|participant| participant.decision.reason
                == crate::OffensiveDecisionReason::InsufficientEstimatedStrength
                && state
                    .unit(participant.unit_id)
                    .is_some_and(Unit::is_organised_combat_unit)),
        "{:?}",
        state.offensive_plan(plan)
    );
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .participants
            .iter()
            .any(|participant| participant.decision.reason
                == crate::OffensiveDecisionReason::FrontageSafety),
        "the required physical frontage is retained alongside the attack candidate"
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().status,
        crate::FrontLineObjectiveStatus::Waiting(
            crate::FrontLineObjectiveWaitReason::InsufficientAttackStrength
        )
    );
    assert!(state.active_combat_at(target).is_none());
    assert_eq!(
        state.control_at(target),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    let mut repeated = state.clone();
    let orders = state.orders.clone();
    state.reset_work_diagnostics();
    repeated.reset_work_diagnostics();
    state.advance_ticks(80);
    repeated.advance_ticks(80);
    assert_eq!(state, repeated);
    assert_eq!(state.orders, orders);
    assert_eq!(
        state.work_diagnostics().objective_capture_reconsiderations,
        10
    );
    assert_eq!(
        state.work_diagnostics().offensive_path_requests,
        0,
        "unchanged periodic wake retains route proposals"
    );
    assert_eq!(
        state.objective_for_source(source).unwrap().phase,
        crate::FrontLineObjectivePhase::Capturing
    );
}
