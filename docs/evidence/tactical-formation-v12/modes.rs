//! Opt-in V3 review sweep. Compile against the paired release artifacts in commands.md.
use ech_core::{MicroHexCoord as C, imported_map::ImportedMap};
use ech_sim::*;
use std::{collections::BTreeSet, path::PathBuf};
fn main() {
    let dir = PathBuf::from(std::env::var_os("ECH_V3_ASSET_DIR").unwrap());
    let data = ImportedMap::load(&dir).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let base = build_northern_italy_free_play(data.map, rivers).unwrap();
    for side in [FactionId::SideA, FactionId::SideB] {
        let owner = FormationId::new(if side == FactionId::SideA { 110 } else { 210 });
        let sign = if side == FactionId::SideA { 1 } else { -1 };
        for (q, r) in [
            (1, 0),
            (2, 5),
            (3, 5),
            (2, 0),
            (2, -3),
            (1, 5),
            (3, 0),
            (1, 2),
        ] {
            for mode in [
                TacticalAdvanceMode::Broad,
                TacticalAdvanceMode::Concentrated,
            ] {
                let mut game = base.clone();
                let target = C::new(sign * q, sign * r);
                let actor = game.unique_country_for_faction(side).unwrap();
                let review = match game
                    .preview_formation_advance_with_mode(owner, side, target, false, mode)
                {
                    Ok(r) => r,
                    Err(reason) => {
                        println!("{side:?} {target:?} {mode:?} preview refused {reason}");
                        continue;
                    }
                };
                let result = game
                    .apply_country_command(actor, &review.command())
                    .unwrap();
                let CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
                    source,
                    ..
                }) = result
                else {
                    panic!("{side:?} {target:?} {mode:?} refused {result:?}");
                };
                let o = game.objective_for_source(source).unwrap().clone();
                let id = o.offensive_plan.unwrap();
                let goals = game
                    .offensive_plan(id)
                    .unwrap()
                    .execution
                    .participants
                    .iter()
                    .flat_map(|p| p.objectives.iter().copied())
                    .collect::<BTreeSet<_>>();
                let hq = game.oob().formation(owner).unwrap().hq_unit().unwrap();
                let mut max_holders = 0usize;
                let mut gained = BTreeSet::new();
                let mut max_res = 0;
                let mut actual = 0;
                let mut hq_safe = true;
                let mut contact = false;
                for tick in 0..=480 {
                    let plan = game.offensive_plan(id).unwrap();
                    let observation = goals
                        .iter()
                        .filter(|&&c| {
                            game.control_at(c) == Some(TerritorialControl::Controlled(side))
                                && game
                                    .occupants_at(c)
                                    .iter()
                                    .any(|u| o.participants.contains(u))
                        })
                        .copied()
                        .collect::<BTreeSet<_>>();
                    max_holders = max_holders.max(observation.len());
                    gained.extend(observation);
                    max_res = max_res.max(plan.execution.reserves.selected.len());
                    hq_safe &= game.control_at(game.unit(hq).unwrap().position())
                        == Some(TerritorialControl::Controlled(side))
                        && game.engagement_for_unit(hq).is_none();
                    contact |= game.combats().any(|c| {
                        c.attacking_faction() == side
                            && c.attackers().any(|a| o.participants.contains(&a.unit_id()))
                    });
                    game.validate_combat_indexes().unwrap();
                    game.validate_movement_order_index().unwrap();
                    actual = tick;
                    if game.objective_for_source(source).unwrap().status
                        == FrontLineObjectiveStatus::Secured
                        || tick == 480
                    {
                        break;
                    }
                    game.advance_one_tick();
                }
                let o = game.objective_for_source(source).unwrap();
                assert!(hq_safe);
                assert_eq!(game.tactical_advance_mode(id), Some(mode));
                if o.status == FrontLineObjectiveStatus::Secured {
                    assert_eq!(max_holders, goals.len());
                    assert!(goals.iter().all(|&c| {
                        game.control_at(c) == Some(TerritorialControl::Controlled(side))
                            && game
                                .occupants_at(c)
                                .iter()
                                .any(|u| o.participants.contains(u))
                    }));
                }
                println!(
                    "{side:?} {target:?} {mode:?} goals={goals:?} occupied={gained:?} simultaneous={max_holders} max_reserve={max_res} HQsafe={hq_safe} contact={contact} tick={actual} status={:?}",
                    o.status
                );
            }
        }
    }
}
