// Authoritative Army scopes, independent of rendered line sampling.
fn assert_army_partition_complete(state: &GameState, source: FrontLineOrderId) {
    let audit = state.army_frontage_audit(source).unwrap();
    assert_eq!(
        audit.status,
        crate::ArmyFrontageStatus::Complete,
        "{audit:#?}"
    );
    assert!(audit.delegation_gaps.is_empty());
    assert!(audit.overlaps.is_empty());
    for sector in &audit.sectors {
        assert!(
            state
                .frontage_coverage_observation(sector.source)
                .unwrap()
                .resolved
        );
    }
    let parent = state
        .committed_frontage_topology(source)
        .unwrap()
        .primary_component()
        .unwrap();
    let union = audit
        .sectors
        .iter()
        .flat_map(|s| s.edges.iter().copied())
        .collect::<Vec<_>>();
    assert_eq!(
        union, parent.edges,
        "ordered contiguous scopes cover the exact parent contact"
    );
    for sector in &audit.sectors {
        assert!(!sector.edges.is_empty());
        assert_eq!(
            state
                .committed_frontage_topology(sector.source)
                .unwrap()
                .primary_component()
                .unwrap()
                .edges,
            sector.edges
        );
    }
}

#[test]
fn army_partition_complete_weighted_stable_and_passive() {
    let (mut state, army, source) = command_v13_front();
    assert_army_partition_complete(&state, source);
    let audit = state.army_frontage_audit(source).unwrap();
    assert!(audit.sectors.len() >= 2);
    let counts = audit
        .sectors
        .iter()
        .map(|s| {
            s.edges
                .iter()
                .map(|e| e.friendly())
                .collect::<BTreeSet<_>>()
                .len()
        })
        .collect::<Vec<_>>();
    assert!(
        counts.windows(2).any(|w| w[0] != w[1]),
        "unequal Corps power gives unequal burden: {counts:?}"
    );
    let before = state.clone();
    let work = state.work_diagnostics();
    for _ in 0..20 {
        assert_eq!(state.army_frontage_audit(source), Some(audit.clone()));
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
    let initial_scopes = state.command.armies[&source].scopes.clone();
    state.advance_ticks(20);
    assert_army_partition_complete(&state, source);
    assert_eq!(state.command.armies[&source].scopes, initial_scopes);
    assert!(
        state
            .front_line_order(source)
            .unwrap()
            .deployment()
            .unit_ids()
            .is_empty()
    );
    assert_eq!(
        state
            .front_line_order(source)
            .unwrap()
            .commanding_formation(),
        army
    );
}

#[test]
fn army_partition_projection_preserves_complete_scopes_and_primary_lineage() {
    let (mut state, _, source) = command_v13_front();
    let children = state.command.armies[&source].children.clone();
    let primary = children
        .values()
        .map(|child| {
            (
                *child,
                state.committed_frontage_topology(*child).unwrap().primary,
            )
        })
        .collect::<BTreeMap<_, _>>();
    for r in -4..=4 {
        state
            .set_control(
                MicroHexCoord::new(1, r),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
    }
    assert_eq!(
        state.army_frontage_audit(source).unwrap().status,
        crate::ArmyFrontageStatus::ProjectionPending
    );
    for _ in 0..3 {
        state.advance_one_tick();
    }
    assert_army_partition_complete(&state, source);
    for child in children.values() {
        assert_eq!(
            state.committed_frontage_topology(*child).unwrap().primary,
            primary[child]
        );
    }
    let mut clone = state.clone();
    state.advance_ticks(8);
    clone.advance_ticks(8);
    assert_eq!(state, clone);
}

#[test]
fn army_partition_new_corps_hq_receives_real_responsibility_and_rear_positioning() {
    let (mut state, _, source) = command_v13_front();
    let children = state.command.armies[&source].children.clone();
    for (&corps, &child) in &children {
        assert!(state.headquarters_positioning_is_pending(corps));
        let d = state.headquarters_positioning_diagnostic(corps).unwrap();
        let crate::HeadquartersResponsibility::Resolved {
            order_id, edges, ..
        } = d.responsibility
        else {
            panic!("{d:?}");
        };
        assert_eq!(order_id, child);
        assert_eq!(edges, state.command.armies[&source].scopes[&corps]);
    }
    state.advance_ticks(80);
    for corps in children.keys() {
        let d = state.headquarters_positioning_diagnostic(*corps).unwrap();
        assert!(
            d.current_position_acceptable || d.active_destination_acceptable,
            "{d:#?}"
        );
        assert!(!d.offensive_controls_headquarters);
        assert!(d.distance_to_front.is_some_and(|distance| distance >= 2));
    }
}

#[test]
fn army_partition_explicit_reconsideration_is_bounded_and_preserves_manual_orders() {
    let (mut state, _, source) = command_v13_front();
    state.advance_ticks(80);
    let d = state.command.armies[&source].clone();
    let first = d.scope_order[0];
    let second = d.scope_order[1];
    // Inject already-reduced summary inputs: this tests partition work independently of Battalion scans.
    let a = state.command.summaries.get_mut(&first).unwrap();
    a.power = 100;
    a.ready_power = 100;
    a.coverage_gaps = 2;
    a.critical_gaps = 1;
    let b = state.command.summaries.get_mut(&second).unwrap();
    b.power = 100_000;
    b.ready_power = 100_000;
    b.coverage_gaps = 0;
    b.critical_gaps = 0;
    state.command.dirty.clear();
    let unit = state
        .front_line_order(d.children[&second])
        .unwrap()
        .deployment()
        .unit_ids()[0];
    let position = state.unit(unit).unwrap().position();
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: position,
    });
    let manual = state.order(unit).cloned();
    state.command.dirty.clear();
    state.reset_work_diagnostics();
    let before = state.command.armies[&source].scopes.clone();
    let result = state.apply_command(&GameCommand::ReconsiderArmyResponsibility {
        issuing_faction: FactionId::SideA,
        source,
    });
    assert_eq!(
        result,
        CommandResult::ArmyResponsibility {
            source,
            changed: true
        }
    );
    assert_army_partition_complete(&state, source);
    assert_eq!(state.order(unit), manual.as_ref());
    let after = &state.command.armies[&source].scopes;
    let old = before[&first]
        .iter()
        .map(|e| e.friendly())
        .collect::<BTreeSet<_>>();
    let new = after[&first]
        .iter()
        .map(|e| e.friendly())
        .collect::<BTreeSet<_>>();
    assert_eq!(old.len(), new.len() + 1);
    assert_eq!(state.work_diagnostics().command_summary_units, 0);
}

#[test]
fn army_partition_audit_marks_fallback_relinquishment_without_ordinary_gap() {
    let (mut state, army, source) = command_v13_front();
    state.advance_ticks(80);
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: army,
        source,
        cells: (-3..=3).map(|r| MicroHexCoord::new(-2, r)).collect(),
    });
    let CommandResult::Fallback(crate::FallbackCommandResult::Created(plan_id)) = result else {
        panic!("{result:?}");
    };
    state.apply_command(&GameCommand::SetFallbackExecution {
        issuing_faction: FactionId::SideA,
        plan_id,
        action: crate::FallbackAction::Execute,
    });
    let audit = state.army_frontage_audit(source).unwrap();
    assert_eq!(audit.status, crate::ArmyFrontageStatus::Fallback);
    let during_fallback = state.clone();
    let mut shorter = straight_front(0);
    shorter.pop();
    assert_eq!(
        state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
            issuing_faction: FactionId::SideA,
            order_id: source,
            edges: shorter,
        }),
        CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
            crate::FrontLineRejection::ActiveFrontlineDuty
        ))
    );
    assert!(state == during_fallback);
    assert!(audit.sectors.iter().all(|s| s.edges.is_empty()));
    assert!(audit.delegation_gaps.is_empty());
    let before = state.clone();
    assert!(matches!(
        state.apply_command(&GameCommand::ReconsiderArmyResponsibility {
            issuing_faction: FactionId::SideA,
            source
        }),
        CommandResult::HierarchyRejected(_)
    ));
    assert_eq!(state, before);
}

#[test]
fn army_partition_three_corps_boundary_change_leaves_distant_scope_untouched() {
    let mut state = command_v13_scenario();
    let mut corps = Vec::new();
    for formations in [[110, 130], [112, 115]] {
        let result = state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: formations.map(FormationId::new).to_vec(),
        });
        let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) =
            result
        else {
            panic!("{result:?}");
        };
        corps.push(corps_id);
    }
    corps.push(FormationId::new(140));
    let result = state.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: corps,
    });
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = result
    else {
        panic!("{result:?}");
    };
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges: straight_front(0),
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = result
    else {
        panic!("{result:?}");
    };
    state.advance_ticks(100);
    assert_army_partition_complete(&state, source);
    let d = state.command.armies[&source].clone();
    assert_eq!(d.scope_order.len(), 3);
    for (index, corps) in d.scope_order.iter().enumerate() {
        let summary = state.command.summaries.get_mut(corps).unwrap();
        summary.power = if index == 0 { 100 } else { 100_000 };
        summary.ready_power = summary.power;
        summary.coverage_gaps = usize::from(index == 0);
        summary.critical_gaps = usize::from(index == 0);
    }
    state.command.dirty.clear();
    state.defensive.pending.clear();
    let unaffected = d.children[&d.scope_order[2]];
    let topology = state
        .committed_frontage_topology(unaffected)
        .unwrap()
        .clone();
    let deployment = state
        .front_line_order(unaffected)
        .unwrap()
        .deployment()
        .clone();
    let defence = state.defensive_operation(unaffected).unwrap().clone();
    state.reset_work_diagnostics();
    assert_eq!(
        state.apply_command(&GameCommand::ReconsiderArmyResponsibility {
            issuing_faction: FactionId::SideA,
            source
        }),
        CommandResult::ArmyResponsibility {
            source,
            changed: true
        }
    );
    assert_army_partition_complete(&state, source);
    assert_eq!(
        state.committed_frontage_topology(unaffected),
        Some(&topology)
    );
    assert_eq!(
        state.front_line_order(unaffected).unwrap().deployment(),
        &deployment
    );
    assert_eq!(state.defensive_operation(unaffected), Some(&defence));
    // Adjacent physical occupancy can enqueue a harmless local watch. The
    // unchanged third source must not execute a planner during this transaction.
    assert_eq!(state.work_diagnostics().defensive_reconsiderations, 0);
    assert!(
        !state
            .pending_front_line_reconciliation
            .contains_key(&unaffected)
    );
    assert_eq!(state.work_diagnostics().command_summary_units, 0);
    assert!(state.work_diagnostics().front_line_reconciliations <= 2);
}

#[test]
fn army_partition_unsupported_multicomponent_authority_fails_closed_and_retains_lineage() {
    let (mut state, army, source) = command_v13_front();
    let d = state.command.armies[&source].clone();
    let prior = state.committed_frontage_topology(source).unwrap().clone();
    let child_primaries = d
        .children
        .values()
        .map(|child| {
            (
                *child,
                state.committed_frontage_topology(*child).unwrap().primary,
            )
        })
        .collect::<BTreeMap<_, _>>();
    // Supply a multi-component committed generation at the parent boundary. The
    // delegated path must reject it independently of how topology discovered it.
    let mut multiple = prior.clone();
    let mut second = multiple.components[0].clone();
    second.id = crate::FrontComponentId::new(999);
    multiple.components.push(second);
    multiple.generation += 1;
    state.front_line_topologies.insert(source, multiple);
    state.synchronise_army_scopes(source);
    state.reconcile_pending_front_lines();
    assert_eq!(
        state.army_frontage_audit(source).unwrap().status,
        crate::ArmyFrontageStatus::MultiComponent
    );
    for child in d.children.values() {
        assert!(
            state
                .committed_effective_front_line_result(*child)
                .unwrap()
                .edges()
                .is_none()
        );
        assert!(
            state
                .front_line_order(*child)
                .unwrap()
                .deployment()
                .assignments()
                .is_empty()
        );
    }
    let before = state.clone();
    let result = state.apply_command(&GameCommand::CreateFallbackLine {
        issuing_faction: FactionId::SideA,
        owner: army,
        source,
        cells: (-3..=3).map(|r| MicroHexCoord::new(-2, r)).collect(),
    });
    assert!(
        matches!(result, CommandResult::HierarchyRejected(_)),
        "{result:?}"
    );
    assert_eq!(state, before);
    let mut restored = prior;
    restored.generation += 2;
    state.front_line_topologies.insert(source, restored);
    state.synchronise_army_scopes(source);
    state.reconcile_pending_front_lines();
    assert_army_partition_complete(&state, source);
    for child in d.children.values() {
        assert_eq!(
            state.committed_frontage_topology(*child).unwrap().primary,
            child_primaries[child]
        );
    }
}

#[test]
fn army_partition_closed_secondary_preserves_primary_and_rejects_implicit_release() {
    let (mut state, _, source) = command_v13_front();
    let prior = state.command.armies[&source].clone();
    let mut twin = state.clone();
    let mut split = false;
    for (q, r, faction) in [
        (1, -1, FactionId::SideA),
        (2, -1, FactionId::SideA),
        (2, 0, FactionId::SideA),
        (2, 1, FactionId::SideA),
        (1, 2, FactionId::SideA),
        (2, 1, FactionId::SideB),
    ] {
        for game in [&mut state, &mut twin] {
            game.set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(faction),
            )
            .unwrap();
            game.advance_one_tick();
        }
        assert!(state == twin);
        let audit = state.army_frontage_audit(source).unwrap();
        let t = state.committed_frontage_topology(source).unwrap();
        let d = &state.command.armies[&source];
        assert_eq!(d.children, prior.children);
        assert_eq!(d.scope_generation, Some(t.generation));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        if t.components.len() > 1 {
            split = true;
            assert_army_partition_complete(&state, source);
            assert_eq!(d.scopes, d.retained_scopes);
            let contacts = state.secondary_frontage_contact_cells(source);
            assert!(!contacts.is_empty());
            for sector in &audit.sectors {
                assert_eq!(
                    state.secondary_frontage_contact_cells(sector.source),
                    contacts
                );
                assert_eq!(
                    state
                        .committed_frontage_topology(sector.source)
                        .unwrap()
                        .components
                        .len(),
                    1
                );
            }
            let before = state.clone();
            assert_eq!(
                state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
                    issuing_faction: FactionId::SideA,
                    order_id: source,
                    edges: t.primary_component().unwrap().edges.clone(),
                }),
                CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(
                    crate::FrontLineRejection::UnsafeFrontageChange
                ))
            );
            assert!(state == before);
        } else {
            assert_army_partition_complete(&state, source);
        }
    }
    assert!(split);
    assert_army_partition_complete(&state, source);
}

#[test]
fn corps_edit_preserves_both_factions_manual_queues_reserves_and_rosters() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let (mut state, _, source) = formation_reserve_fixture(side, true);
        state.advance_ticks(450);
        let group = FormationId::new(if side == FactionId::SideA { 112 } else { 212 });
        let reserve = state.reserve_formation(group).unwrap().clone();
        let line = state.front_line_order(source).unwrap().clone();
        let unit = *line
            .deployment()
            .unit_ids()
            .iter()
            .find(|id| !reserve.participants.contains(id))
            .unwrap();
        let destination = MicroHexCoord::new(if side == FactionId::SideA { -3 } else { 4 }, 0);
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: unit,
            destination,
        });
        let manual = state.order(unit).unwrap().clone();
        assert!(manual.status().is_active());
        let mut edges = line.reference_edges().to_vec();
        edges.pop();
        let before = state.clone();
        let result = state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
            issuing_faction: side,
            order_id: source,
            edges,
        });
        assert!(
            matches!(
                result,
                CommandResult::FrontLineOrder(FrontLineCommandResult::Replaced { .. })
            ),
            "{result:?}"
        );
        assert_eq!(state.reserve_formation(group), Some(&reserve));
        assert_eq!(state.order(unit), Some(&manual));
        assert_eq!(
            state.defensive_operation(source).unwrap().participants,
            before.defensive_operation(source).unwrap().participants
        );
        let edited = state.front_line_order(source).unwrap();
        assert_eq!(
            edited.participation_revision(),
            line.participation_revision()
        );
        assert_eq!(
            edited.participating_formations(),
            line.participating_formations()
        );
        assert_eq!(edited.deployment().unit_ids(), line.deployment().unit_ids());
    }
}

#[test]
fn army_partition_same_hex_missing_edge_cannot_report_complete_coverage() {
    let (mut state, _, source) = command_v13_front();
    let child = *state.command.armies[&source]
        .children
        .values()
        .next()
        .unwrap();
    // Simulate a partial child publish. The friendly position still has a
    // second edge, so a position-only audit would silently accept the gap.
    let topology = state.front_line_topologies.get_mut(&child).unwrap();
    let edges = &mut topology.components[0].edges;
    let pair = edges
        .windows(2)
        .position(|w| w[0].friendly() == w[1].friendly())
        .unwrap();
    let missing = edges.remove(pair);
    let audit = state.army_frontage_audit(source).unwrap();
    assert_eq!(audit.status, crate::ArmyFrontageStatus::DelegationGap);
    assert!(audit.delegation_gaps.contains(&missing.friendly()));
}

#[test]
fn army_partition_no_clear_surplus_does_not_shift_boundary() {
    let (mut state, _, source) = command_v13_front();
    state.advance_ticks(80);
    let d = state.command.armies[&source].clone();
    for (index, corps) in d.scope_order.iter().enumerate() {
        let summary = state.command.summaries.get_mut(corps).unwrap();
        summary.power = if index == 0 { 100 } else { 100_000 };
        summary.ready_power = summary.power;
        summary.critical_gaps = usize::from(index == 0);
        summary.coverage_gaps = usize::from(index == 0);
        summary.coverage_assigned_power = summary.coverage_required_power;
    }
    state.command.dirty.clear();
    let before = state.clone();
    assert_eq!(
        state.apply_command(&GameCommand::ReconsiderArmyResponsibility {
            issuing_faction: FactionId::SideA,
            source
        }),
        CommandResult::ArmyResponsibility {
            source,
            changed: false
        }
    );
    assert_eq!(state, before);
}

#[test]
fn army_partition_authored_orientation_cannot_reverse_geographical_corps_order() {
    let mut state = command_v13_scenario();
    let army = command_v13_army(&mut state);
    let mut reversed = state.clone();
    let edges = straight_front(0);
    let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges: edges.clone(),
    });
    let reversed_result = reversed.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges: edges.into_iter().rev().collect(),
    });
    assert_eq!(result, reversed_result);
    assert_eq!(state, reversed);
}
