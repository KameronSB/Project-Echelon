fn topology_fixture() -> (GameState, FrontLineOrderId) {
    let mut state = corps_line_state();
    let id = create_corps_front_line(&mut state);
    state.advance_ticks(120);
    (state, id)
}

fn assert_contact_audit_complete(state: &GameState, id: FrontLineOrderId) -> (usize, usize, usize) {
    let before = state.work_diagnostics();
    let topology = state.committed_frontage_topology(id).unwrap();
    let audit = state.front_line_contact_audit(id).unwrap();
    assert_eq!(audit.generation, topology.generation);
    let committed: BTreeSet<_> = topology
        .components
        .iter()
        .flat_map(|c| c.edges.iter().copied())
        .collect();
    let eligible: BTreeSet<_> = audit
        .edges
        .iter()
        .filter(|r| r.omission.is_none())
        .map(|r| r.edge)
        .collect();
    assert_eq!(eligible, committed, "eligible contact disappeared");
    for component in &topology.components {
        let mut degrees = BTreeMap::new();
        for edge in &component.edges {
            for endpoint in edge.physical_edge().unwrap().endpoints() {
                *degrees.entry(endpoint).or_insert(0) += 1;
            }
            assert!(audit.edges.iter().any(|r| r.edge == *edge && r.component == Some((component.id, component.kind))));
        }
        let endpoints: Vec<_> = degrees
            .iter()
            .filter(|(_, degree)| **degree == 1)
            .map(|(p, _)| *p)
            .collect();
        match component.kind {
            crate::FrontComponentKind::Open => {
                assert_eq!(endpoints.len(), 2);
                let expected = component.endpoints().unwrap();
                assert!(endpoints.iter().all(|p| expected.contains(p)));
            }
            crate::FrontComponentKind::Closed => {
                assert!(endpoints.is_empty());
                assert_eq!(component.vertices.first(), component.vertices.last());
            }
        }
        assert!(degrees.values().all(|degree| *degree == 1 || *degree == 2));
    }
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
    assert_eq!(
        state.work_diagnostics(),
        before,
        "diagnostics must be passive"
    );
    (
        audit.edges.len(),
        eligible.len(),
        audit.edges.len() - eligible.len(),
    )
}

#[test]
fn contact_audit_open_split_multiple_cycles_reduction_merge_and_settled_exact_coverage() {
    let (mut state, id) = topology_fixture();
    let mut twin = state.clone();
    println!(
        "audit initial local/eligible/omitted {:?}",
        assert_contact_audit_complete(&state, id)
    );
    for (q, r, control) in [
        (1, -1, FactionId::SideA),
        (2, -1, FactionId::SideA),
        (2, 0, FactionId::SideA),
        (2, 1, FactionId::SideA),
        (1, 2, FactionId::SideA),
        (1, -4, FactionId::SideA),
        (2, -4, FactionId::SideA),
        (2, -3, FactionId::SideA),
        (1, -2, FactionId::SideA),
        (1, 0, FactionId::SideA),
        (2, 1, FactionId::SideB),
        (1, -3, FactionId::SideA),
    ] {
        for s in [&mut state, &mut twin] {
            s.set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(control),
            )
            .unwrap();
            s.advance_one_tick();
        }
        assert_eq!(state, twin);
        if (q, r) == (1, -2) {
            assert_eq!(
                state
                    .committed_frontage_topology(id)
                    .unwrap()
                    .components
                    .iter()
                    .filter(|c| c.kind == crate::FrontComponentKind::Closed)
                    .count(),
                2
            );
        }
        println!(
            "audit {q},{r} {control:?} local/eligible/omitted {:?}",
            assert_contact_audit_complete(&state, id)
        );
    }
    state.advance_ticks(150);
    let before = state.work_diagnostics();
    for _ in 0..60 {
        assert_contact_audit_complete(&state, id);
        state.advance_one_tick();
    }
    assert_eq!(
        state
            .work_diagnostics()
            .since(before)
            .front_topology_rebuilds,
        0
    );
    let mut equal = state.clone();
    state.front_line_contact_audits.clear();
    assert_eq!(state, equal, "audit observations are not authority");
    assert!(state.front_line_contact_audit(id).is_none());
    assert_eq!(
        state
            .work_diagnostics()
            .since(before)
            .front_topology_boundary_edges,
        0
    );
    for _ in 0..20 {
        state.advance_one_tick();
        equal.advance_one_tick();
        assert_eq!(state, equal);
    }
}

#[test]
fn contact_audit_sustained_offensive_captures_and_pause_equivalent_observation() {
    let (mut state, plan) = sustained_v3_open_front_fixture();
    let id = state.offensive_plan(plan).unwrap().source;
    let mut generations = BTreeSet::new();
    for _ in 0..1200 {
        state.advance_one_tick();
        if state.committed_frontage_topology(id).is_some() {
            let counts = assert_contact_audit_complete(&state, id);
            let generation = state.committed_frontage_topology(id).unwrap().generation;
            if generations.insert(generation) {
                println!("offensive audit generation {generation}: {counts:?}");
            }
        }
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert!(generations.len() > 5);
    let before = state.clone();
    let work = state.work_diagnostics();
    for _ in 0..120 {
        assert_contact_audit_complete(&state, id);
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
}

#[test]
fn contact_audit_zero_containment_capacity_and_removed_participation_preserve_geometry() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    let before = state
        .committed_frontage_topology(id)
        .unwrap()
        .components
        .clone();
    let participants = state
        .front_line_order(id)
        .unwrap()
        .participating_formations()
        .to_vec();
    for formation in participants {
        state.apply_command(&GameCommand::SetFrontLineParticipation {
            issuing_faction: FactionId::SideA,
            order_id: id,
            formation,
            participating: false,
        });
        assert_eq!(
            state.committed_frontage_topology(id).unwrap().components,
            before
        );
        assert_contact_audit_complete(&state, id);
    }
    assert!(
        state
            .committed_frontage_topology(id)
            .unwrap()
            .responsibilities
            .is_empty()
    );
    state.advance_ticks(50);
    assert_eq!(
        state.committed_frontage_topology(id).unwrap().components,
        before
    );
}

#[test]
fn contact_audit_routed_and_defeated_cohorts_cannot_erase_contact_geometry() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    let before = state
        .committed_frontage_topology(id)
        .unwrap()
        .components
        .clone();
    let units = state
        .front_line_order(id)
        .unwrap()
        .deployment()
        .unit_ids()
        .to_vec();
    for unit in &units {
        let record = state.units.get_mut(unit).unwrap();
        record.set_combat_state_for_test(
            crate::Organisation::new(0),
            record.strength(),
            crate::UnitDisposition::Routed,
        );
    }
    state.advance_one_tick();
    assert_eq!(
        state.committed_frontage_topology(id).unwrap().components,
        before
    );
    assert_contact_audit_complete(&state, id);
    for unit in units {
        state.defeat_unit(unit);
    }
    state.advance_ticks(25);
    assert_eq!(
        state.committed_frontage_topology(id).unwrap().components,
        before
    );
    assert_contact_audit_complete(&state, id);
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn contact_audit_missing_cycle_seam_is_detected_by_authoritative_validator() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    let cycle = state
        .front_line_topologies
        .get_mut(&id)
        .unwrap()
        .components
        .iter_mut()
        .find(|c| c.kind == crate::FrontComponentKind::Closed)
        .unwrap();
    cycle.edges.pop();
    cycle.vertices.pop();
    assert!(state.validate_frontage_topology(id).is_err());
}

fn topology_capture(state: &mut GameState, q: i32, r: i32) {
    state
        .set_control(
            MicroHexCoord::new(q, r),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    state.advance_one_tick();
}

fn topology_close_pocket(state: &mut GameState) {
    for (q, r) in [(1, -1), (2, -1), (2, 0), (1, 1)] {
        topology_capture(state, q, r);
    }
}

#[test]
fn topology_open_main_and_local_closed_hostile_component() {
    let (mut state, id) = topology_fixture();
    let old = state.committed_frontage_topology(id).unwrap().clone();
    assert_eq!(old.components.len(), 1);
    assert_eq!(
        old.primary_component().unwrap().edges,
        state.effective_front_line(id).edges().unwrap()
    );
    topology_close_pocket(&mut state);
    let topology = state.committed_frontage_topology(id).unwrap();
    assert_eq!(topology.components.len(), 2, "{topology:#?}");
    assert_eq!(topology.primary, old.primary);
    let closed = topology
        .components
        .iter()
        .find(|c| c.kind == crate::FrontComponentKind::Closed)
        .unwrap();
    assert_eq!(closed.edges.len(), 6);
    assert_eq!(closed.endpoints(), None);
    assert_eq!(
        closed.interior,
        Some(crate::FrontComponentInterior::Controlled(FactionId::SideB))
    );
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
}

#[test]
fn topology_pending_retains_complete_generation_and_settles() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    let before = state
        .last_committed_frontage_presentation(id)
        .unwrap()
        .clone();
    state
        .set_control(
            MicroHexCoord::new(2, 1),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    assert!(state.committed_frontage_topology(id).is_none());
    assert_eq!(
        state.last_committed_frontage_presentation(id),
        Some(&before)
    );
    state.advance_ticks(150);
    let settled = state.work_diagnostics();
    let topology = state.committed_frontage_topology(id).unwrap().clone();
    state.advance_ticks(50);
    assert_eq!(state.committed_frontage_topology(id), Some(&topology));
    assert_eq!(
        state
            .work_diagnostics()
            .since(settled)
            .front_topology_rebuilds,
        0
    );
}

#[test]
fn topology_pocket_elimination_releases_identity_and_responsibility() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    let old = state.committed_frontage_topology(id).unwrap().clone();
    assert_eq!(old.components.len(), 2);
    topology_capture(&mut state, 1, 0);
    let next = state.committed_frontage_topology(id).unwrap();
    assert_eq!(next.components.len(), 1);
    assert_eq!(next.primary, old.primary);
    assert!(
        next.responsibilities
            .values()
            .all(|id| Some(*id) == next.primary)
    );
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
}

#[test]
fn topology_multiple_pockets_never_acquires_unrelated_distant_cycle() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    for (q, r) in [(1, 2), (2, 2), (2, 3), (1, 4)] {
        topology_capture(&mut state, q, r);
    }
    let topology = state.committed_frontage_topology(id).unwrap();
    assert_eq!(
        topology
            .components
            .iter()
            .filter(|c| c.kind == crate::FrontComponentKind::Closed)
            .count(),
        2,
        "{topology:#?}"
    );
    let old = topology.clone();
    for coordinate in MicroHexCoord::new(10, 0).checked_ring(1).unwrap() {
        state
            .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state.advance_one_tick();
    assert_eq!(state.committed_frontage_topology(id), Some(&old));
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
}

#[test]
fn topology_split_merge_ids_and_clone_equivalence() {
    let (mut state, id) = topology_fixture();
    let mut twin = state.clone();
    for s in [&mut state, &mut twin] {
        topology_close_pocket(s);
    }
    assert_eq!(state, twin);
    let old = state.committed_frontage_topology(id).unwrap().clone();
    assert!(old.changes.iter().any(|change| matches!(change, crate::FrontTopologyChange::Split { parent, .. } if Some(*parent) == old.primary)));
    let retired = old
        .components
        .iter()
        .find(|c| Some(c.id) != old.primary)
        .unwrap()
        .id;
    for s in [&mut state, &mut twin] {
        s.set_control(
            MicroHexCoord::new(2, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
        s.advance_one_tick();
        assert_eq!(s.validate_combat_indexes(), Ok(()));
    }
    assert_eq!(state, twin);
    let merged = state.committed_frontage_topology(id).unwrap();
    assert_eq!(merged.components.len(), 1);
    assert_eq!(merged.primary, old.primary);
    assert!(merged.component(retired).is_none());
    assert!(merged.changes.iter().any(|change| matches!(change, crate::FrontTopologyChange::Merged { retired: ids, .. } if ids.contains(&retired))));
}

#[test]
fn topology_containment_is_bounded_and_preserves_unaffected_assignments_and_hq() {
    let (mut state, id) = topology_fixture();
    let hq = state.unit(CORPS_HEADQUARTERS).unwrap().position();
    let before = state
        .front_line_order(id)
        .unwrap()
        .deployment()
        .assignments()
        .to_vec();
    topology_close_pocket(&mut state);
    state.advance_ticks(100);
    let topology = state.committed_frontage_topology(id).unwrap();
    let containment: Vec<_> = topology
        .responsibilities
        .iter()
        .filter(|(_, c)| Some(**c) != topology.primary)
        .map(|(u, _)| *u)
        .collect();
    assert_eq!(containment.len(), 1);
    assert!(
        containment.len()
            <= state
                .front_line_order(id)
                .unwrap()
                .deployment()
                .unit_ids()
                .len()
                / 4
    );
    for assignment in before
        .iter()
        .filter(|a| !containment.contains(&a.unit_id()) && a.target().r().abs() >= 2)
    {
        assert!(
            state
                .front_line_order(id)
                .unwrap()
                .deployment()
                .assignments()
                .contains(assignment)
        );
    }
    assert_eq!(state.unit(CORPS_HEADQUARTERS).unwrap().position(), hq);
    assert!(
        topology
            .sectors
            .iter()
            .all(|s| s.units.iter().all(|u| containment.contains(u)))
    );
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
}

#[test]
fn topology_normal_manoeuvre_closes_contains_and_clears_hostile_pocket() {
    let (mut state, id) = topology_fixture();
    let mover = UnitId::new(90_001);
    state
        .insert_unit(Unit::new(
            mover,
            FactionId::SideA,
            "Topology manoeuvre",
            MicroHexCoord::new(0, -1),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let mut twin = state.clone();
    for target in [(1, -1), (2, -1), (2, 0), (1, 1)] {
        let coordinate = MicroHexCoord::new(target.0, target.1);
        let command = GameCommand::ReplaceMovementPlan {
            unit_id: mover,
            destination: coordinate,
        };
        assert_eq!(state.apply_command(&command), twin.apply_command(&command));
        for _ in 0..100 {
            state.advance_one_tick();
            twin.advance_one_tick();
            assert_eq!(state, twin);
            assert_eq!(state.validate_combat_indexes(), Ok(()));
            if state.unit(mover).unwrap().position() == coordinate {
                break;
            }
        }
        assert_eq!(state.unit(mover).unwrap().position(), coordinate);
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state.validate_frontage_topology(id), Ok(()));
    }
    assert_eq!(
        state
            .committed_frontage_topology(id)
            .unwrap()
            .components
            .len(),
        2
    );
    state.advance_ticks(100);
    twin.advance_ticks(100);
    assert_eq!(state, twin);
    let roles = state.frontage_responsibilities(id);
    let pocket = roles
        .iter()
        .find(|r| r.kind == crate::FrontageRole::HostilePocket)
        .unwrap();
    assert!(pocket.assigned > 0);
    let retired = pocket.component;
    let settled = state.work_diagnostics();
    let assignments = state
        .front_line_order(id)
        .unwrap()
        .deployment()
        .assignments()
        .to_vec();
    state.advance_ticks(20);
    twin.advance_ticks(20);
    assert_eq!(
        state
            .front_line_order(id)
            .unwrap()
            .deployment()
            .assignments(),
        assignments
    );
    assert_eq!(
        state
            .work_diagnostics()
            .since(settled)
            .front_topology_rebuilds,
        0
    );
    let command = GameCommand::ReplaceMovementPlan {
        unit_id: mover,
        destination: MicroHexCoord::new(1, 0),
    };
    assert_eq!(state.apply_command(&command), twin.apply_command(&command));
    for _ in 0..60 {
        state.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(state, twin);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
    assert_eq!(
        state
            .committed_frontage_topology(id)
            .unwrap()
            .components
            .len(),
        1
    );
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
    println!(
        "Topology command scenario work: {:?}",
        state.work_diagnostics()
    );
    assert!(
        state
            .frontage_responsibilities(id)
            .iter()
            .all(|r| r.component != retired)
    );
    assert!(
        !state
            .committed_frontage_topology(id)
            .unwrap()
            .responsibilities
            .values()
            .any(|&id| id == retired)
    );
}

#[test]
fn topology_small_cycle_change_retains_id_seam_cyclic_sector_and_cohort() {
    let (mut state, id) = topology_fixture();
    for (q, r) in [(1, -1), (2, -1), (2, 0), (2, 1), (1, 2)] {
        topology_capture(&mut state, q, r);
    }
    state.advance_ticks(100);
    let before = state.committed_frontage_topology(id).unwrap().clone();
    let cycle = before
        .components
        .iter()
        .find(|c| c.kind == crate::FrontComponentKind::Closed)
        .unwrap();
    assert_eq!(cycle.edges.len(), 10);
    let removed_cell = if cycle.edges[0].opposing() == MicroHexCoord::new(1, 0) {
        MicroHexCoord::new(1, 1)
    } else {
        MicroHexCoord::new(1, 0)
    };
    topology_capture(&mut state, removed_cell.q(), removed_cell.r());
    let after = state.committed_frontage_topology(id).unwrap();
    let next = after.component(cycle.id).unwrap();
    assert_eq!(next.kind, crate::FrontComponentKind::Closed);
    assert_eq!(next.edges.len(), 6);
    assert_eq!(next.edges.first(), cycle.edges.first());
    assert_eq!(next.vertices.first(), cycle.vertices.first());
    assert_eq!(before.responsibilities, after.responsibilities);
    assert_eq!(
        before
            .sectors
            .iter()
            .map(|s| (s.formation, s.units.clone()))
            .collect::<Vec<_>>(),
        after
            .sectors
            .iter()
            .map(|s| (s.formation, s.units.clone()))
            .collect::<Vec<_>>()
    );
    assert_eq!(state.validate_frontage_topology(id), Ok(()));
}

#[test]
fn topology_offensive_keeps_primary_and_containment_gets_no_execution() {
    let (mut state, source) = topology_fixture();
    let plan = match state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: vec![MicroHexCoord::new(4, -1), MicroHexCoord::new(4, 0)],
    }) {
        CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) => id,
        other => panic!("{other:?}"),
    };
    let binding = state.offensive_plan(plan).unwrap().source_component;
    topology_close_pocket(&mut state);
    let topology = state.committed_frontage_topology(source).unwrap();
    assert_eq!(topology.primary, binding);
    let containment: Vec<_> = topology
        .responsibilities
        .iter()
        .filter(|(_, c)| Some(**c) != topology.primary)
        .map(|(u, _)| *u)
        .collect();
    assert!(!containment.is_empty());
    execution_command(&mut state, plan, ExecutionAction::Execute);
    assert!(
        state
            .offensive_plan(plan)
            .unwrap()
            .execution
            .participants
            .iter()
            .all(|p| !containment.contains(&p.unit_id))
    );
    state.advance_ticks(20);
    assert_eq!(
        state.offensive_plan(plan).unwrap().source_component,
        binding
    );
    assert!(
        containment
            .iter()
            .all(|u| !state.offensive.controllers.contains_key(u))
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn topology_membership_removal_and_readdition_reconcile_without_stale_ids() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    let topology = state.committed_frontage_topology(id).unwrap();
    let formation = topology.sectors.first().unwrap().formation;
    let members = state.effective_operational_manoeuvre_battalion_ids(formation);
    for participating in [false, true] {
        let result = state.apply_command(&GameCommand::SetFrontLineParticipation {
            issuing_faction: FactionId::SideA,
            order_id: id,
            formation,
            participating,
        });
        assert!(matches!(
            result,
            CommandResult::FrontLineOrder(FrontLineCommandResult::ParticipationSet { .. })
        ));
        state.advance_one_tick();
        assert_eq!(state.validate_frontage_topology(id), Ok(()));
        if !participating {
            assert!(
                members
                    .iter()
                    .all(|u| state.front_line_unit_component(id, *u).is_none())
            );
        }
    }
    assert!(
        members
            .iter()
            .all(|u| state.front_line_unit_component(id, *u).is_some())
    );
}

#[test]
fn topology_passive_queries_cannot_change_future_lineage() {
    let (mut state, id) = topology_fixture();
    topology_close_pocket(&mut state);
    let mut twin = state.clone();
    let work = state.work_diagnostics();
    for _ in 0..120 {
        assert!(state.committed_frontage_topology(id).is_some());
        assert!(state.last_committed_frontage_presentation(id).is_some());
        assert_eq!(state.validate_frontage_topology(id), Ok(()));
        let _ = state.headquarters_positioning_diagnostic(CORPS);
    }
    assert_eq!(state.work_diagnostics(), work);
    for s in [&mut state, &mut twin] {
        topology_capture(s, 1, 0);
        s.advance_ticks(100);
    }
    assert_eq!(state, twin);
}

#[test]
fn topology_invalid_main_suspends_instead_of_promoting_the_last_pocket() {
    let (mut state, source) = topology_fixture();
    topology_close_pocket(&mut state);
    state.advance_ticks(80);
    let plan = match state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: vec![MicroHexCoord::new(1, 0), MicroHexCoord::new(1, 1)],
    }) {
        CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) => id,
        other => panic!("{other:?}"),
    };
    execution_command(&mut state, plan, ExecutionAction::Execute);
    let binding = state.offensive_plan(plan).unwrap().source_component;
    let coordinates: Vec<_> = state
        .map()
        .iter()
        .map(|t| t.coordinate())
        .filter(|p| *p != MicroHexCoord::new(1, 0))
        .collect();
    for p in coordinates {
        state
            .set_control(p, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state.advance_one_tick();
    assert!(
        state
            .committed_effective_front_line_result(source)
            .unwrap()
            .unresolved_reason()
            .is_some()
    );
    assert_eq!(
        state.committed_frontage_topology(source).unwrap().primary,
        None
    );
    let record = state.offensive_plan(plan).unwrap();
    assert_eq!(record.source_component, binding);
    assert_eq!(
        record.execution.phase,
        crate::OffensiveExecutionPhase::Paused
    );
    assert!(record.execution.suspended.is_some());
    state.advance_ticks(20);
    assert_eq!(
        state.control_at(MicroHexCoord::new(1, 0)),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    assert_eq!(state.validate_combat_indexes(), Ok(()));
}

#[test]
fn topology_active_offensive_and_reserves_never_enter_containment_contact() {
    let (mut state, source) = topology_fixture();
    let plan = match state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction: FactionId::SideA,
        source,
        objective_cells: vec![MicroHexCoord::new(4, -1), MicroHexCoord::new(4, 0)],
    }) {
        CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(id)) => id,
        other => panic!("{other:?}"),
    };
    reserve_policy_command(&mut state, plan, crate::OffensiveReservePolicy::Percent20);
    execution_command(&mut state, plan, ExecutionAction::Execute);
    let binding = state.offensive_plan(plan).unwrap().source_component;
    let units: Vec<_> = state
        .offensive_plan(plan)
        .unwrap()
        .execution
        .participants
        .iter()
        .map(|p| p.unit_id)
        .collect();
    for unit in &units {
        let r = state.unit(*unit).unwrap().position().r();
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: *unit,
            destination: MicroHexCoord::new(-7, r),
        });
    }
    topology_close_pocket(&mut state);
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components
            .len(),
        2
    );
    for unit in &units {
        state.apply_command(&GameCommand::ClearMovementPlan { unit_id: *unit });
    }
    for _ in 0..150 {
        state.advance_one_tick();
        let record = state.offensive_plan(plan).unwrap();
        assert_eq!(record.source_component, binding);
        for unit in &units {
            if let Some(intent) = state.destination_intent(*unit).filter(|i| {
                i.status().is_active()
                    && i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan })
            }) {
                assert_ne!(intent.current_destination(), Some(MicroHexCoord::new(1, 0)));
            }
        }
        assert_eq!(
            state.control_at(MicroHexCoord::new(1, 0)),
            Some(TerritorialControl::Controlled(FactionId::SideB))
        );
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}

#[test]
fn topology_subordinate_hq_can_follow_its_pocket_responsibility() {
    let (mut state, source) = topology_fixture();
    topology_close_pocket(&mut state);
    let sector = state.committed_frontage_topology(source).unwrap().sectors[0].clone();
    let members = state.effective_operational_manoeuvre_battalion_ids(sector.formation);
    for unit in members.into_iter().filter(|u| !sector.units.contains(u)) {
        state.defeat_unit(unit);
    }
    state.advance_ticks(80);
    let diagnostic = state
        .headquarters_positioning_diagnostic(sector.formation)
        .unwrap();
    let crate::HeadquartersResponsibility::Resolved { edges, .. } = diagnostic.responsibility
    else {
        panic!("pocket responsibility expected");
    };
    let topology = state.committed_frontage_topology(source).unwrap();
    let component = topology.component(sector.component).unwrap();
    assert!(!edges.is_empty());
    assert!(edges.iter().all(|e| component.edges.contains(e)));
    let hq = state
        .oob()
        .formation(sector.formation)
        .unwrap()
        .hq_unit()
        .unwrap();
    assert_eq!(
        state.control_at(state.unit(hq).unwrap().position()),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
}

#[test]
fn topology_local_change_does_not_rebuild_unrelated_front() {
    let (mut state, source) = topology_fixture();
    state
        .set_control(
            MicroHexCoord::new(9, 5),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    let distant = match state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: BRIGADE,
        edges: vec![FrontLineEdge::new(
            MicroHexCoord::new(9, 5),
            MicroHexCoord::new(10, 5),
            HexDirection::East,
        )],
    }) {
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => order_id,
        other => panic!("{other:?}"),
    };
    state.advance_ticks(100);
    let old = state.committed_frontage_topology(distant).unwrap().clone();
    let revision = state.front_line_projection_revision(distant);
    let work = state.work_diagnostics();
    topology_close_pocket(&mut state);
    assert_eq!(state.committed_frontage_topology(distant), Some(&old));
    assert_eq!(state.front_line_projection_revision(distant), revision);
    assert_eq!(
        state.work_diagnostics().since(work).front_topology_rebuilds,
        4
    );
    assert_eq!(
        state
            .committed_frontage_topology(source)
            .unwrap()
            .components
            .len(),
        2
    );
}
