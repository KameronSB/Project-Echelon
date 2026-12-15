//! Let the opponent attack first, then launch a player counteroffensive on
//! the newly occupied ground. The player uses the live territorial boundary.
use super::*;

/// Compare the admitted second advance on the two branches.
fn choice(state: &GameState) -> (FormationId, Vec<MicroHexCoord>, bool) {
    let ai = state.opponent().unwrap();
    let lead = state.opponent_lead_corps().unwrap();
    assert_eq!(
        ai.last_command.as_ref().unwrap().action,
        OpponentAction::Launch
    );
    assert_eq!(
        state.opponent_corps_role(lead),
        Some(OpponentCorpsRole::Lead)
    );
    assert!(
        ai.corps
            .iter()
            .any(|&c| c != lead && state.opponent_corps_role(c) == Some(OpponentCorpsRole::Hold))
    );
    let reinforced = ai.history.iter().any(|event| {
        event.action == OpponentAction::Reinforce && event.admission == OpponentAdmission::Accepted
    });
    (lead, ai.objective.clone(), reinforced)
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn delayed_counteroffensive() {
    let mut state = versus_ai(FactionId::SideA);
    let human = state.unique_country_for_faction(FactionId::SideA).unwrap();
    let mut evidence = evidence::Evidence::new(&state);
    let mut first = BTreeMap::new();
    let mut unopposed = None;
    for tick in 0..30 * DAY {
        if tick == 2 * DAY {
            for r in -1..=3 {
                assert_eq!(
                    state.control_at(MicroHexCoord::new(-2, r)),
                    Some(TerritorialControl::Controlled(FactionId::SideB))
                );
            }
            // Branch at the same V11 checkpoint. Only the player's
            // commands differ between the two replays.
            let mut passive = continuation::checkpoint(&state, FactionId::SideA);
            passive.advance_ticks(226 - tick);
            unopposed = Some(choice(&passive));
            prepare_counteroffensive_demo(&mut state).unwrap();
        }
        if tick % (4 * DAY) == 3 * DAY {
            let reinforce = GameCommand::IssueGroupAreaAdvance {
                unit_ids: state
                    .effective_operational_manoeuvre_battalion_ids(FormationId::new(140)),
                target: MicroHexCoord::new(1, 0),
                append: false,
            };
            let CommandResult::GroupAreaAdvance(result) =
                state.apply_country_command(human, &reinforce).unwrap()
            else {
                panic!("player reinforcement order");
            };
            println!(
                "relief t{tick} accepted={} rejected={}",
                result.assigned.len(),
                result.unassigned.len()
            );
        }
        evidence.tick(&mut state);
        for battle in state
            .combats()
            .filter(|b| b.status() == CombatStatus::Active)
        {
            first.entry(battle.attacking_faction()).or_insert_with(|| {
                println!(
                    "first active attack by {:?} at tick {}",
                    battle.attacking_faction(),
                    tick + 1
                );
                tick + 1
            });
        }
        if tick + 1 == 226 {
            let quiet = unopposed.take().unwrap();
            let contested = choice(&state);
            println!("V11 branch t226 passive={quiet:?} counterattack={contested:?}");
            assert_ne!(quiet.0, contested.0);
            assert_ne!(quiet.1, contested.1);
            assert!(!quiet.2 && contested.2);
        }
        if matches!(tick + 1, 384 | 1440 | 2880) {
            continuation::checkpoint(&state, FactionId::SideA);
        }
    }
    assert_eq!(state.clock().elapsed().value(), 30 * DAY);
    let ai = state.opponent().unwrap();
    let facts = state.operational_facts(ai.plan.unwrap()).unwrap();
    assert!(facts.held < facts.objectives);
    assert_eq!(ai.phase, OpponentPhase::Contain);
    assert!(
        ai.history
            .iter()
            .any(|d| d.action == OpponentAction::Secure)
    );
    for side in SIDES {
        let country = state.unique_country_for_faction(side).unwrap();
        let losses = state.country_personnel_losses(country);
        let attacks = state
            .combats()
            .filter(|b| b.attacking_faction() == side)
            .count();
        println!(
            "30 days {side:?} attacks={attacks} first={:?} losses={losses}",
            first.get(&side)
        );
        assert!(first.contains_key(&side) && attacks > 0 && losses > 0);
    }
    evidence.finish(&state, false);
}
