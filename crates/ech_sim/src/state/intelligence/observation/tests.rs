use super::*;
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

const SIDE: FactionId = FactionId::SideA;
const DIVISION: FormationId = FormationId::new(110);

fn free_play() -> GameState {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    crate::build_northern_italy_free_play(map, rivers).unwrap()
}

fn issue(state: &mut GameState, command: GameCommand) -> CommandResult {
    if let Some(country) = state.unique_country_for_faction(SIDE) {
        state.apply_country_command(country, &command).unwrap()
    } else {
        state.apply_command(&command)
    }
}

fn assist(state: &mut GameState, formation: FormationId) {
    assert_eq!(
        issue(
            state,
            GameCommand::SetCommanderPolicy {
                issuing_faction: SIDE,
                formation,
                policy: crate::CommanderPolicy::assisted()
            }
        ),
        CommandResult::Intelligence(crate::IntelligenceResult::Configured)
    );
}

#[test]
fn intelligence_observation_is_passive_faction_scoped_and_cycle_based() {
    let mut state = free_play();
    assist(&mut state, DIVISION);
    let initial = state.observe_command(SIDE, DIVISION).unwrap();
    assert_eq!(initial.manoeuvre_units, 9);
    assert_eq!(initial.organisation_bp, Some(10_000));
    assert!(initial.source.is_none() && initial.coverage.is_none());
    assert_eq!(initial.power, initial.available_power);
    let personnel = initial.personnel.unwrap();
    assert_eq!(
        personnel.actual,
        state.formation_personnel_summary(DIVISION).unwrap().actual
    );
    assert_eq!(personnel.replacements, state.personnel_pools(SIDE));
    let supply = initial.supply.unwrap();
    assert_eq!(supply.unknown_access, supply.units);
    assert_eq!(supply.inaccessible, 0);
    assert!(state.observe_command(SIDE.opposite(), DIVISION).is_none());
    let leaf = state
        .oob
        .battalion_formation_for_unit(UnitId::new(1001))
        .unwrap()
        .id();
    assert!(state.observe_command(SIDE, leaf).is_none());
    state.advance_ticks(state.supply_config().unwrap().cycle_ticks);
    let before = state.clone();
    let current = state.observe_command(SIDE, DIVISION).unwrap();
    let supply = current.supply.unwrap();
    let expected = state.formation_supply_summary(DIVISION).unwrap();
    assert_eq!(supply.completed_cycles, 1);
    assert_eq!(supply.unknown_access, 0);
    assert_eq!(
        (supply.units, supply.stock_bp, supply.last_refill),
        (
            expected.units,
            expected.stock_basis_points,
            expected.last_refill
        )
    );
    for _ in 0..8 {
        assert_eq!(state.observe_command(SIDE, DIVISION).unwrap(), current);
    }
    assert_eq!(state, before);
    // The access field is disposable and absent immediately after load.
    state.supply.cache = Default::default();
    state.refresh_intelligence_observations(&[]);
    assert_eq!(state.observe_command(SIDE, DIVISION).unwrap(), current);
    state.validate_intelligence_observations().unwrap();
    state.intelligence.observations.signals.remove(&DIVISION);
    assert!(state.validate_intelligence_observations().is_err());
}

#[test]
fn player_order_stationary_resume_notifies_assisted_commander_immediately() {
    let mut state = free_play();
    assist(&mut state, DIVISION);
    let id = UnitId::new(1001);
    let report = |s: &GameState| s.observe_command(SIDE, DIVISION).unwrap().manual_orders;
    let result = issue(
        &mut state,
        GameCommand::PlayerOrder {
            unit_ids: vec![id],
            target: MicroHexCoord::new(-3, -2),
            append: false,
        },
    );
    assert!(state.has_player_order(id), "{result:?}");
    state.advance_ticks(40);
    assert!(!state.order(id).unwrap().status().is_active());
    assert_eq!(report(&state), 1);
    let old = state.clone();
    let resume = GameCommand::ResumePlan { unit_ids: vec![id] };
    let opponent = state.unique_country_for_faction(SIDE.opposite()).unwrap();
    assert!(state.apply_country_command(opponent, &resume).is_err());
    assert!(state == old);
    assert_eq!(
        issue(&mut state, resume),
        CommandResult::PlanResumed { unit_ids: vec![id] }
    );
    assert_eq!(report(&state), 0);
    state.validate_intelligence_observations().unwrap();
}

#[test]
fn intelligence_observation_tracks_effective_loans_and_expiry_once() {
    let mut state = free_play();
    let host = FormationId::new(112);
    assist(&mut state, host);
    let count = |state: &GameState, id| state.observe_command(SIDE, id).unwrap().manoeuvre_units;
    let before = (count(&state, host), count(&state, DIVISION));
    let preview = state
        .preview_battle_group(&crate::BattleGroupRequest {
            issuing_faction: SIDE,
            action: crate::BattleGroupAction::Create {
                host,
                name: "Command observation".into(),
                loan_units: vec![UnitId::new(1001)],
                duration_ticks: Some(16),
            },
        })
        .unwrap();
    issue(
        &mut state,
        GameCommand::ApplyBattleGroup {
            preview: Box::new(preview),
            approved_handoffs: vec![],
        },
    );
    assert_eq!(
        (count(&state, host), count(&state, DIVISION)),
        (before.0 + 1, before.1 - 1)
    );
    state.advance_ticks(17);
    assert_eq!((count(&state, host), count(&state, DIVISION)), before);
}

#[test]
fn intelligence_observation_protects_waiting_handoff_and_its_receiver() {
    let mut state = free_play();
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, corps, .. }) =
        issue(
            &mut state,
            GameCommand::FormArmy {
                issuing_faction: SIDE,
                subordinate_formations: [130, 140].map(FormationId::new).to_vec(),
            },
        )
    else {
        panic!("Army fixture")
    };
    let receiver = *corps.first().unwrap();
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        corps_id: old_parent,
        ..
    }) = issue(
        &mut state,
        GameCommand::CreateCorps {
            issuing_faction: SIDE,
            subordinate_formations: [DIVISION, FormationId::new(112)].to_vec(),
        },
    )
    else {
        panic!("original Corps")
    };
    let edges = (-3..=3)
        .flat_map(|r| {
            let own = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(own, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(own, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = issue(
        &mut state,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: receiver,
            edges,
        },
    )
    else {
        panic!("target frontline")
    };
    assist(&mut state, DIVISION);
    let march = state
        .preview_player_march(
            crate::RelocationRequest {
                issuing_faction: SIDE,
                formation: old_parent,
                hq_destination: MicroHexCoord::new(-7, 6),
                facing: HexDirection::West,
            },
            false,
        )
        .unwrap();
    assert!(matches!(
        issue(&mut state, march.command()),
        CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted { .. })
    ));
    assert!(state.observe_command(SIDE, DIVISION).unwrap().manual_orders > 0);
    let p = state
        .preview_handoff(
            state.unique_country_for_faction(SIDE).unwrap(),
            &[DIVISION],
            crate::HandoffAction::ReportAndJoin {
                superior: receiver,
                source,
            },
        )
        .unwrap();
    let CommandResult::Handoff(crate::HandoffResult::Pending(id, _)) =
        issue(&mut state, p.command())
    else {
        panic!("pending handoff")
    };
    for f in [DIVISION, receiver, army] {
        assert!(state.observe_command(SIDE, f).unwrap().pending_handoff);
    }
    issue(
        &mut state,
        GameCommand::CancelHandoff {
            issuing_faction: SIDE,
            id,
        },
    );
    for f in [DIVISION, receiver, army] {
        assert!(!state.observe_command(SIDE, f).unwrap().pending_handoff);
    }
}

#[test]
fn intelligence_observation_requires_own_uncommitted_reserve_without_manual_work() {
    let mut state = free_play();
    let formation = FormationId::new(115);
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        corps_id: owner, ..
    }) = issue(
        &mut state,
        GameCommand::CreateCorps {
            issuing_faction: SIDE,
            subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
        },
    )
    else {
        panic!("Corps fixture")
    };
    assist(&mut state, owner);
    issue(
        &mut state,
        GameCommand::SetReserveFormation {
            issuing_faction: SIDE,
            owner,
            formation,
            designated: true,
        },
    );
    let subordinate = state.observe_command(SIDE, formation).unwrap();
    assert_eq!(subordinate.superior, Some(owner));
    assert_eq!(subordinate.reserve_owner, Some(owner));
    assert!(subordinate.reserves.is_empty());
    assert_eq!(subordinate.available_power, 0);
    assert!(
        state
            .observe_command(SIDE, owner)
            .unwrap()
            .reserves
            .first()
            .unwrap()
            .eligible
    );
    let unit_id = *state
        .reserve_formation(formation)
        .unwrap()
        .participants
        .first()
        .unwrap();
    issue(
        &mut state,
        GameCommand::ReplaceMovementPlan {
            unit_id,
            destination: MicroHexCoord::new(-5, 0),
        },
    );
    let report = state.observe_command(SIDE, owner).unwrap();
    assert_eq!(report.manual_orders, 1);
    assert!(!report.reserves.first().unwrap().eligible);
    let before = report.clone();
    issue(
        &mut state,
        GameCommand::ReplaceMovementPlan {
            unit_id,
            destination: MicroHexCoord::new(-100, 0),
        },
    );
    assert_eq!(state.observe_command(SIDE, owner), Some(before));
}

#[test]
fn intelligence_observation_army_uses_real_corps_sectors_and_latches() {
    use ech_core::{Elevation, MicroHexTile, TerrainClass};
    let mut map = MicroHexMap::new();
    for q in -10..=10 {
        for r in -10..=10 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut state = crate::build_provisional_scenario(map).unwrap();
    for q in -10..=10 {
        for r in -10..=10 {
            state
                .set_control(
                    MicroHexCoord::new(q, r),
                    TerritorialControl::Controlled(if q <= 0 { SIDE } else { SIDE.opposite() }),
                )
                .unwrap();
        }
    }
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = issue(
        &mut state,
        GameCommand::FormArmy {
            issuing_faction: SIDE,
            subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
        },
    ) else {
        panic!("Army formation")
    };
    let edges = (-3..=3)
        .flat_map(|r| {
            [
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(
                    MicroHexCoord::new(0, r),
                    MicroHexCoord::new(1, r),
                    HexDirection::East,
                ),
            ]
        })
        .collect();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = issue(
        &mut state,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: army,
            edges,
        },
    )
    else {
        panic!("Army source")
    };
    state.advance_ticks(120);
    let CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Created(plan_id)) = issue(
        &mut state,
        GameCommand::CreateOffensivePlan {
            issuing_faction: SIDE,
            source,
            objective_cells: (-3..=3).map(|r| MicroHexCoord::new(2, r)).collect(),
        },
    ) else {
        panic!("delegated objective")
    };
    issue(
        &mut state,
        GameCommand::SetOffensiveExecution {
            issuing_faction: SIDE,
            plan_id,
            action: crate::OffensiveExecutionAction::Execute,
        },
    );
    assist(&mut state, army);
    let report = state.observe_command(SIDE, army).unwrap();
    assert!(report.geometry_valid);
    let coverage = report.coverage.unwrap();
    assert_eq!(coverage.frontage, 7);
    let operation = report.offensive.unwrap();
    assert!(operation.safe, "{operation:?}");
    assert_eq!(operation.children.len(), 2);
    assert!(operation.participants > 0);
    assert!(
        state
            .offensive_plan(plan_id)
            .unwrap()
            .execution
            .participants
            .is_empty()
    );
    let (corps, id, _) = *operation.children.first().unwrap();
    let delegated = state
        .observe_command(SIDE, corps)
        .unwrap()
        .offensive
        .unwrap();
    assert!(delegated.delegated && !delegated.safe);
    let division = state.observe_command(SIDE, DIVISION).unwrap();
    assert_eq!(division.source_owner, division.superior);
    assert!(division.coverage.unwrap().frontage < coverage.frontage);
    // Seed one retained child failure while leaving the parent record unchanged.
    state
        .offensive
        .records
        .get_mut(&id)
        .unwrap()
        .execution
        .failed_contacts
        .insert(MicroHexCoord::new(1, -1));
    let blocked = state
        .observe_command(SIDE, army)
        .unwrap()
        .offensive
        .unwrap();
    assert_eq!(blocked.failed_contacts, 1);
    assert!(!blocked.safe);
    assert!(state.validate_combat_indexes().is_ok());
}
