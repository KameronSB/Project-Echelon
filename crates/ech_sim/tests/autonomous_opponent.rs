//! Installed V3 package only. All intervention is via the player country.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

#[path = "autonomous_opponent/adaptive.rs"]
mod adaptive;
#[path = "autonomous_opponent/continuation.rs"]
mod continuation;
#[path = "autonomous_opponent/evidence.rs"]
mod evidence;
#[path = "autonomous_opponent/handoff.rs"]
mod handoff;
#[path = "autonomous_opponent/initiative.rs"]
mod initiative;
#[path = "autonomous_opponent/restart.rs"]
mod restart;

const DAY: u64 = 96;
const SIDES: [FactionId; 2] = [FactionId::SideA, FactionId::SideB];

fn free_play() -> GameState {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ImportedMap::load(&directory).unwrap();
    assert_eq!(data.metadata["candidate"]["scenario_version"], 3);
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    assert!(rivers.indexed_sides() > 0);
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

fn versus_ai(human: FactionId) -> GameState {
    let mut state = free_play();
    assert!(state.opponent().is_none());
    state.enable_free_play_opponent(human).unwrap();
    let opponent = state.opponent().unwrap();
    assert_ne!(opponent.faction, human);
    assert_eq!(
        Some(opponent.country),
        state.unique_country_for_faction(opponent.faction)
    );
    assert_eq!(state.clock().elapsed(), SimTick::ZERO);
    let player = state.unique_country_for_faction(human).unwrap();
    let unit_id = state
        .units()
        .find(|u| u.faction() == opponent.faction)
        .unwrap()
        .id();
    let before = state.clone();
    assert!(
        state
            .apply_country_command(player, &GameCommand::ClearMovementPlan { unit_id })
            .is_err()
    );
    assert!(state == before);
    state
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn manual_free_play() {
    let mut state = free_play();
    let mut twin = continuation::checkpoint(&state, FactionId::SideA);
    let opening = state
        .units()
        .map(|u| (u.id(), u.position()))
        .collect::<Vec<_>>();
    state.advance_ticks(4 * DAY);
    twin.advance_ticks(4 * DAY);
    assert!(state == twin && twin.opponent().is_none());
    assert!(state.opponent().is_none());
    assert_eq!(state.front_line_orders().len(), 0);
    assert_eq!(state.offensive_plans().len(), 0);
    assert_eq!(state.combats().len(), 0);
    assert_eq!(state.intelligence_diagnostics().controllers, 0);
    assert!(state.units().map(|u| (u.id(), u.position())).eq(opening));
    for side in SIDES {
        let country = state.unique_country_for_faction(side).unwrap();
        assert_eq!(state.independent_commands(country).len(), 5);
    }
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn both_openings() {
    // No orders from the player. Every opposing attack must originate in AI play.
    for human in SIDES {
        let mut state = versus_ai(human);
        let mut twin = continuation::checkpoint(&state, human);
        let mut evidence = evidence::Evidence::new(&state);
        // Capture the actual transition stream. The retained inspector tail
        // can roll over before a third launch.
        let mut decisions = Vec::new();
        for tick in 1..=4 * DAY {
            let outcome = evidence.tick(&mut state);
            if let Some(event) = state
                .opponent()
                .unwrap()
                .history
                .last()
                .filter(|event| event.tick == tick)
            {
                decisions.push(event.clone());
            }
            assert!(
                outcome == twin.advance_one_tick_detailed(),
                "diverged at {tick}"
            );
            if continuation::opening_checkpoint(&state, human, tick) {
                assert!(state == twin, "opening diverged at {tick}");
                twin = continuation::checkpoint(&twin, human);
            }
        }
        assert!(state == twin);
        let ai = state.opponent().unwrap();
        let accepted = |action| {
            decisions
                .iter()
                .filter(|d| d.action == action && d.admission == OpponentAdmission::Accepted)
                .count()
        };
        assert_eq!(ai.rejections, 0);
        if ai.faction == FactionId::SideB {
            assert_eq!(accepted(OpponentAction::Reinforce), 1);
            assert_eq!(ai.assessment, Some(ProgressReason::FailedContacts));
            assert!(
                state
                    .operational_facts(ai.plan.unwrap())
                    .unwrap()
                    .failed_contacts
                    > 0
            );
        }
        // Every follow-up is a separate national order after an
        // actually secured objective and a full regroup period.
        assert!(accepted(OpponentAction::Launch) >= 2);
        assert_eq!(
            accepted(OpponentAction::Launch),
            accepted(OpponentAction::Revise) + 1
        );
        let mut goals = BTreeSet::new();
        let mut secured = None;
        for event in &decisions {
            match event.action {
                OpponentAction::Launch => assert!(goals.insert(&event.objective)),
                OpponentAction::Rest
                    if event.reason == Some(ProgressReason::Completed)
                        && event.phase == OpponentPhase::Recover =>
                {
                    secured = Some(event);
                }
                OpponentAction::Revise => {
                    let prior = secured.take().expect("regroup before revision");
                    assert!(goals.contains(&prior.objective));
                    assert!(event.tick >= prior.tick + 32);
                    assert_ne!(event.objective, prior.objective);
                }
                _ => {}
            }
        }
        assert!(decisions.iter().any(|d| matches!(
            d.action,
            OpponentAction::LeadFirst | OpponentAction::LeadSecond
        ) && d.admission == OpponentAdmission::Accepted));
        let player = state.unique_country_for_faction(human).unwrap();
        assert_eq!(state.independent_commands(player).len(), 5);
        assert!(
            state
                .front_line_orders()
                .all(|line| line.owning_faction() != human)
        );
        assert!(state.offensive_plans().all(|plan| plan.faction != human));
        assert!(
            state
                .oob()
                .formations()
                .filter(|f| f.faction() == human)
                .all(|f| state.commander_policy(f.id()).mode == CommanderMode::Manual)
        );
        evidence.finish(&state, true);
        continuation::takeover(twin, human);
    }
}

/// Country A gives its own 25-Battalion Army a short offensive. The 3rd
/// Division stays independent and receives separate area orders during play.
fn player_army(state: &mut GameState, actor: CountryId) -> OffensivePlanId {
    let issuing_faction = FactionId::SideA;
    let mut issue = |command| state.apply_country_command(actor, &command).unwrap();
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) =
        issue(GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations: [110, 112, 115, 130].map(FormationId::new).to_vec(),
        })
    else {
        panic!("player Army")
    };
    assert_eq!(corps.len(), 2);
    let edges = (-3..=0)
        .flat_map(|r| {
            let home = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(home, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(home, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = issue(GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction,
        commanding_formation: army,
        edges,
    })
    else {
        panic!("player Army frontage")
    };
    let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) =
        issue(GameCommand::CreateOffensivePlan {
            issuing_faction,
            source,
            objective_cells: (-3..=0).map(|r| MicroHexCoord::new(3, r)).collect(),
        })
    else {
        panic!("player Army objective")
    };
    id
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn thirty_days() {
    let mut state = versus_ai(FactionId::SideA);
    let human = state.unique_country_for_faction(FactionId::SideA).unwrap();
    let mut evidence = evidence::Evidence::new(&state);
    let plan_id = player_army(&mut state, human);
    let mut twin = continuation::checkpoint(&state, FactionId::SideA);
    let mut assigned = 0;
    for tick in 0..30 * DAY {
        if tick == 24 {
            let order = GameCommand::SetOffensiveExecution {
                issuing_faction: FactionId::SideA,
                plan_id,
                action: OffensiveExecutionAction::Execute,
            };
            let admitted = state.apply_country_command(human, &order).unwrap();
            assert!(admitted == twin.apply_country_command(human, &order).unwrap());
            assert_eq!(
                admitted,
                CommandResult::OffensivePlan(OffensivePlanCommandResult::ExecutionChanged(plan_id))
            );
            assert!(state.operational_progress(plan_id).unwrap().participants > 0);
        }
        if tick % (4 * DAY) == DAY {
            let order = GameCommand::IssueGroupAreaAdvance {
                unit_ids: state
                    .effective_operational_manoeuvre_battalion_ids(FormationId::new(140)),
                target: MicroHexCoord::new(4, 0),
                append: false,
            };
            let admitted = state.apply_country_command(human, &order).unwrap();
            assert!(admitted == twin.apply_country_command(human, &order).unwrap());
            let CommandResult::GroupAreaAdvance(result) = admitted else {
                panic!("player reinforcement order")
            };
            assigned += result.assigned.len();
            println!(
                "player tick={tick} accepted={} rejected={}",
                result.assigned.len(),
                result.unassigned.len()
            );
        }
        let outcome = evidence.tick(&mut state);
        let elapsed = tick + 1;
        assert!(
            outcome == twin.advance_one_tick_detailed(),
            "diverged at {elapsed}"
        );
        if matches!(elapsed, 96 | 384 | 1440 | 2880) {
            assert!(state == twin, "opposing operations diverged at {elapsed}");
            twin = continuation::checkpoint(&twin, FactionId::SideA);
        }
    }
    assert!(assigned > 0);
    assert_eq!(state.clock().elapsed().value(), 30 * DAY);
    assert!(state == twin);
    evidence.finish(&state, false);
}
