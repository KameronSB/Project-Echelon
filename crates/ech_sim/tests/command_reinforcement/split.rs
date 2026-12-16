//! Disk restart at the first real Milan split, including active combat.
use super::*;
use std::path::PathBuf;

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn free_play_milan_handoff_preserves_battles_rosters_and_protected_duties() {
    let (mut game, rivers) = load_free_play_v3();
    prepare_frontage_demo(&mut game, FrontageDemo::Reduction).unwrap();
    assert_eq!(game.clock().elapsed(), SimTick::new(102));
    let delegation = game
        .front_line_orders()
        .find_map(|line| game.army_delegation(line.id()))
        .unwrap()
        .clone();
    let [corps, other] = delegation.scope_order.as_slice() else {
        panic!("expected two Corps at Milan split");
    };
    assert!(
        game.frontage_responsibilities(delegation.source)
            .iter()
            .any(|role| role.kind == FrontageRole::HostilePocket)
    );
    let plan = delegation.offensive.unwrap();
    let side = FactionId::SideA;
    let country = game.unique_country_for_faction(side).unwrap();
    let division = FormationId::new(140);
    let parent = |state: &GameState| {
        state
            .oob()
            .effective_parent(division, state.clock().elapsed())
            .map(FormationRecord::id)
    };
    assert_eq!(parent(&game), None);
    assert_eq!(game.operational_progress(plan).unwrap().participants, 25);
    assert!(
        game.combats()
            .any(|combat| combat.status() == CombatStatus::Active)
    );
    assert_eq!(game.operation_participation(division).manual, 9);
    let before = game.clone();
    handoff(
        &mut game,
        country,
        division,
        HandoffAction::ReportTo(*corps),
    );

    assert_eq!(parent(&game), Some(*corps));
    assert_eq!(
        game.oob().administrative_parent(division),
        before.oob().administrative_parent(division)
    );
    assert_eq!(
        game.effective_operational_manoeuvre_battalion_ids(delegation.army)
            .len(),
        34
    );
    assert_eq!(
        game.operation_participation(division),
        before.operation_participation(division)
    );
    assert_eq!(game.operational_progress(plan).unwrap().participants, 25);
    assert_eq!(game.army_delegation(delegation.source), Some(&delegation));
    assert!(game.combats().eq(before.combats()));
    assert!(game.offensive_plans().eq(before.offensive_plans()));
    for unit in game.effective_operational_manoeuvre_battalion_ids(division) {
        assert_eq!(
            game.destination_intent(unit),
            before.destination_intent(unit)
        );
        assert_eq!(game.order(unit), before.order(unit));
    }

    let transfer = HandoffAction::ReportTo(*other);
    let reviewed = game
        .preview_handoff(country, &[division], transfer)
        .unwrap();
    assert_eq!(reviewed.waiting, None);
    assert_eq!(
        game.apply_country_command(
            country,
            &GameCommand::SetReserveFormation {
                issuing_faction: side,
                owner: *corps,
                formation: division,
                designated: true
            }
        )
        .unwrap(),
        CommandResult::ReserveFormation(ReserveFormationResult::Updated(division)),
    );
    let protected = game.clone();
    assert_eq!(
        game.preview_handoff(country, &[division], transfer),
        Err(HandoffRejection::Reserve)
    );
    assert_eq!(
        game.apply_country_command(country, &reviewed.command())
            .unwrap(),
        CommandResult::Handoff(HandoffResult::Rejected(HandoffRejection::Reserve)),
    );
    assert!(game == protected);
    assert_eq!(parent(&game), Some(*corps));
    assert_eq!(game.reserve_formation(division).unwrap().owner, *corps);
    assert_eq!(game.operational_progress(plan).unwrap().participants, 25);
    game.validate_combat_indexes().unwrap();
    assert_continuation(game, &rivers);
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn free_play_milan_manual_pocket_reduction() {
    let (mut game, _) = load_free_play_v3();
    prepare_frontage_demo(&mut game, FrontageDemo::Milan).unwrap();
    game.advance_ticks(98);
    let source = game
        .front_line_orders()
        .find(|line| game.army_delegation(line.id()).is_some())
        .unwrap()
        .id();
    let roles = game.frontage_responsibilities(source);
    let pocket = roles
        .iter()
        .find(|r| r.kind == FrontageRole::HostilePocket)
        .unwrap()
        .component;
    let orders = game
        .army_delegation(source)
        .unwrap()
        .child_objectives
        .clone();
    let country = game.unique_country_for_faction(FactionId::SideA).unwrap();
    let units = game.effective_operational_manoeuvre_battalion_ids(FormationId::new(140));
    let targets = [MicroHexCoord::new(1, -3), MicroHexCoord::new(2, -3)];
    for (i, unit_id) in units.into_iter().enumerate() {
        let result = game
            .apply_country_command(
                country,
                &GameCommand::IssueAdvanceTo {
                    unit_id,
                    destination: targets[i % 2],
                    append: false,
                },
            )
            .unwrap();
        assert!(
            matches!(result, CommandResult::DestinationIntentSet { .. }),
            "{result:?}"
        );
    }
    for _ in 0..288 {
        game.advance_one_tick();
        if targets
            .iter()
            .all(|&c| game.control_at(c) == Some(TerritorialControl::Controlled(FactionId::SideA)))
            && game
                .committed_frontage_topology(source)
                .is_some_and(|t| t.unresolved.is_none() && t.component(pocket).is_none())
        {
            break;
        }
    }
    let t = game.committed_frontage_topology(source).unwrap();
    println!(
        "Milan reduction tick={} controls={:?} roles={:?} work={:?}",
        game.clock().elapsed().value(),
        targets.map(|c| game.control_at(c)),
        game.frontage_responsibilities(source),
        game.work_diagnostics()
    );
    assert!(
        targets
            .iter()
            .all(|&c| game.control_at(c) == Some(TerritorialControl::Controlled(FactionId::SideA)))
    );
    assert!(t.component(pocket).is_none() && t.unresolved.is_none());
    assert!(!t.responsibilities.values().any(|&id| id == pocket));
    assert_eq!(
        game.army_delegation(source).unwrap().child_objectives,
        orders
    );
    game.validate_frontage_topology(source).unwrap();
    game.validate_combat_indexes().unwrap();
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn free_play_milan_reconnected_pocket_retires_only_the_merged_component() {
    let (mut game, _) = load_free_play_v3();
    prepare_frontage_demo(&mut game, FrontageDemo::Rejoin).unwrap();
    let source = game
        .front_line_orders()
        .find(|line| game.army_delegation(line.id()).is_some())
        .unwrap()
        .id();
    let before = game.committed_frontage_topology(source).unwrap();
    let primary = before.primary.unwrap();
    let pocket = before
        .components
        .iter()
        .find(|c| c.id != primary)
        .unwrap()
        .id;
    let plans = game
        .army_delegation(source)
        .unwrap()
        .child_objectives
        .clone();
    let bridge = MicroHexCoord::new(3, -3);
    assert_eq!(
        game.control_at(bridge),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
    game.advance_ticks(95);
    assert_eq!(
        game.control_at(bridge),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    let after = game.committed_frontage_topology(source).unwrap();
    assert_eq!(after.primary, Some(primary));
    assert!(after.changes.iter().any(|change| matches!(change,FrontTopologyChange::Merged{survivor, retired} if *survivor==primary && retired.as_slice()==[pocket])));
    assert!(after.component(pocket).is_none());
    assert!(
        after
            .components
            .iter()
            .any(|c| c.kind == FrontComponentKind::Closed)
    );
    assert_eq!(
        plans,
        game.army_delegation(source).unwrap().child_objectives
    );
    let audit = game.army_frontage_audit(source).unwrap();
    assert_eq!(audit.status, ArmyFrontageStatus::Complete);
    assert!(audit.overlaps.is_empty() && audit.delegation_gaps.is_empty());
    game.validate_frontage_topology(source).unwrap();
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    println!(
        "Milan rejoin t197 generation={} changes={:?} responsibilities={:?}",
        after.generation,
        after.changes,
        game.frontage_responsibilities(source)
    );
}

pub(super) fn assert_split(
    game: &GameState,
    source: FrontLineOrderId,
    admitted: &BTreeSet<UnitId>,
) {
    let work = game.work_diagnostics();
    let roles = game.frontage_responsibilities(source);
    let main = roles
        .iter()
        .find(|r| r.kind == FrontageRole::Primary)
        .unwrap();
    let pocket = roles
        .iter()
        .find(|r| r.kind == FrontageRole::HostilePocket)
        .unwrap();
    assert_eq!((main.edges, pocket.edges, pocket.assigned), (25, 10, 0));
    let topology = game.committed_frontage_topology(source).unwrap();
    let rim = topology.component(pocket.component).unwrap();
    assert_eq!(rim.parents, vec![main.component]);
    let excluded = rim
        .edges
        .iter()
        .map(|e| e.opposing())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        excluded,
        BTreeSet::from([MicroHexCoord::new(1, -3), MicroHexCoord::new(2, -3)])
    );
    let audit = game.army_frontage_audit(source).unwrap();
    assert_eq!(audit.status, ArmyFrontageStatus::Complete);
    assert!(audit.delegation_gaps.is_empty() && audit.overlaps.is_empty());
    let mut partition = Vec::new();
    let mut participants = BTreeSet::new();
    for sector in &audit.sectors {
        assert!(!sector.edges.is_empty());
        partition.extend_from_slice(&sector.edges);
        let plan = game.offensive_plan_for_source(sector.source).unwrap();
        assert_eq!(plan.owner, sector.corps);
        assert_eq!(plan.execution.phase, OffensiveExecutionPhase::Active);
        let child = game.committed_frontage_topology(sector.source).unwrap();
        assert_eq!(child.primary, plan.source_component);
        assert_eq!(child.components.len(), 1);
        for p in &plan.execution.participants {
            assert!(participants.insert(p.unit_id));
            if let Some(intent) = game
                .destination_intent(p.unit_id)
                .filter(|i| i.status().is_active())
            {
                assert!(
                    !intent
                        .current_destination()
                        .is_some_and(|p| excluded.contains(&p))
                );
            }
        }
    }
    assert_eq!(&participants, admitted);
    assert_eq!(partition, topology.primary_component().unwrap().edges);
    assert_eq!(game.work_diagnostics(), work);
    println!("Milan responsibilities {roles:?}");
}

pub(super) fn save(game: &GameState) -> PathBuf {
    let dir = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("ech-milan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("split.ech");
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Milan split".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let data = encode_save(&metadata, &frozen).unwrap();
    println!(
        "Milan split save bytes={} digest={}",
        data.len(),
        frozen.canonical_digest().unwrap()
    );
    std::fs::write(&path, data).unwrap();
    path
}

pub(super) fn compare_in_new_process(game: &GameState, path: PathBuf) {
    let digest = FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "split::split_process_worker",
            "--nocapture",
        ])
        .env("ECH_MILAN_CHECKPOINT", &path)
        .env("ECH_MILAN_EXPECTED", &digest)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        std::fs::read_to_string(path.with_extension("digest")).unwrap(),
        digest
    );
}

#[test]
#[ignore = "subprocess worker for the real Milan campaign"]
fn split_process_worker() {
    let path = PathBuf::from(std::env::var_os("ECH_MILAN_CHECKPOINT").unwrap());
    let data = std::fs::read(&path).unwrap();
    let (header, frozen) = decode_save(&data).unwrap();
    let (fresh, rivers) = load_free_play_v3();
    let mut state = frozen
        .restore_with_supply_environment(fresh.map().clone(), rivers, free_play_supply_config())
        .unwrap();
    assert_eq!(state.clock().elapsed().value(), 102);
    let again = FrozenSimulation::capture(&state).unwrap();
    assert!(encode_save(&header, &again).unwrap() == data);
    state.advance_ticks(384 - 102);
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
    let digest = FrozenSimulation::capture(&state)
        .unwrap()
        .canonical_digest()
        .unwrap();
    assert_eq!(digest, std::env::var("ECH_MILAN_EXPECTED").unwrap());
    println!("Milan independent replay at 384 {digest}");
    std::fs::write(path.with_extension("digest"), digest).unwrap();
}
