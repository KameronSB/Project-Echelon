//! Matched installed V3 sweep through the ordinary reviewed point-advance route.
//! Run the same source on V1 and V1.1, with ECH_V3_ASSET_DIR set. CSV is stdout.
use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

const TARGETS: [(i32, i32); 16] = [
    (1, 2),
    (2, 2),
    (3, 2),
    (4, 2),
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (1, -3),
    (2, -3),
    (3, -3),
    (4, -3),
    (1, 5),
    (2, 5),
    (3, 5),
    (4, 5),
];
const TICK_LIMIT: u64 = 480;

fn validate(game: &GameState) {
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    game.validate_destination_intent_index().unwrap();
}

fn csv(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

#[derive(Default)]
struct Observation {
    disposition: String,
    reason: String,
    phase: String,
    ticks: u64,
    first_contact: Option<u64>,
    first_target_contact: Option<u64>,
    moved: BTreeSet<UnitId>,
    admitted: usize,
    occupying: Vec<UnitId>,
    organised_at_target: usize,
    hq_safe: bool,
    decisions: String,
}

fn hq_is_safe(game: &GameState, side: FactionId, hq: UnitId) -> bool {
    game.unit(hq).is_some_and(|unit| {
        unit.role() == UnitRole::Headquarters
            && unit.is_on_map()
            && unit.faction() == side
            && game.control_at(unit.position()) == Some(TerritorialControl::Controlled(side))
            && game.occupants_at(unit.position()).contains(&hq)
            && game.stack_load(unit.position()).value()
                <= game.stack_capacity(unit.position()).value()
            && game.engagement_for_unit(hq).is_none()
    })
}

fn occupy(
    game: &GameState,
    side: FactionId,
    target: MicroHexCoord,
    members: &BTreeSet<UnitId>,
    row: &mut Observation,
) {
    row.occupying = game
        .occupants_at(target)
        .iter()
        .copied()
        .filter(|id| {
            members.contains(id)
                && game.unit(*id).is_some_and(|unit| {
                    unit.faction() == side && unit.role() == UnitRole::Battalion && unit.is_on_map()
                })
        })
        .collect();
    row.organised_at_target = row
        .occupying
        .iter()
        .filter(|&&id| game.unit(id).is_some_and(Unit::is_organised_combat_unit))
        .count();
}

fn run_case(
    initial: &GameState,
    game: &mut GameState,
    side: FactionId,
    owner: FormationId,
    target: MicroHexCoord,
) -> Observation {
    assert_ne!(
        game.control_at(target),
        Some(TerritorialControl::Controlled(side))
    );
    let hq = game.oob().formation(owner).unwrap().hq_unit().unwrap();
    let members = game
        .effective_operational_manoeuvre_battalion_ids(owner)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let origins = members
        .iter()
        .map(|&id| (id, initial.unit(id).unwrap().position()))
        .collect::<BTreeMap<_, _>>();
    let mut row = Observation {
        hq_safe: hq_is_safe(game, side, hq),
        ..Default::default()
    };
    let review = game.preview_formation_advance(owner, side, target, false);
    assert_eq!(*game, *initial, "preview mutated authority");
    let review = match review {
        Ok(review) => review,
        Err(reason) => {
            row.disposition = "PreviewRejected".into();
            row.reason = reason;
            validate(game);
            occupy(game, side, target, &members, &mut row);
            return row;
        }
    };
    let actor = game.unique_country_for_faction(side).unwrap();
    let command: GameCommand =
        bincode::deserialize(&bincode::serialize(&review.command()).unwrap()).unwrap();
    let admission = game.apply_country_command(actor, &command);
    let source = match admission {
        Ok(CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
            source,
            ..
        })) => source,
        other => {
            row.disposition = "AdmissionRejected".into();
            row.reason = format!("{other:?}");
            assert_eq!(*game, *initial, "failed admission mutated authority");
            validate(game);
            occupy(game, side, target, &members, &mut row);
            return row;
        }
    };
    let objective = game.objective_for_source(source).unwrap();
    assert_eq!(objective.objective.target, target);
    let admitted = objective.participants.clone();
    row.admitted = admitted.len();
    assert!(admitted.is_subset(&members));
    assert!(!admitted.is_empty());
    for tick in 0..=TICK_LIMIT {
        validate(game);
        row.hq_safe &= hq_is_safe(game, side, hq);
        row.moved.extend(admitted.iter().copied().filter(|id| {
            game.unit(*id)
                .is_some_and(|unit| unit.position() != origins[id])
        }));
        for combat in game.combats().filter(|combat| {
            combat.attacking_faction() == side
                && combat
                    .attackers()
                    .any(|attacker| admitted.contains(&attacker.unit_id()))
        }) {
            row.first_contact.get_or_insert(tick);
            if combat.target() == target {
                row.first_target_contact.get_or_insert(tick);
            }
        }
        let objective = game.objective_for_source(source).unwrap();
        assert_eq!(objective.objective.target, target);
        if tick == TICK_LIMIT || objective.status == FrontLineObjectiveStatus::Secured {
            row.ticks = tick;
            row.phase = format!("{:?}", objective.phase);
            row.disposition = format!("{:?}", objective.status);
            if let FrontLineObjectiveStatus::Waiting(reason) = objective.status {
                row.disposition = "Waiting".into();
                row.reason = format!("{reason:?}");
            } else if let Some(reason) = objective.hold_blocked {
                row.reason = format!("{reason:?}");
            }
            row.decisions = objective
                .offensive_plan
                .and_then(|id| game.offensive_plan(id))
                .into_iter()
                .flat_map(|plan| &plan.execution.participants)
                .map(|p| format!("{}:{:?}:{:?}", p.unit_id, p.status, p.decision.reason))
                .collect::<Vec<_>>()
                .join("|");
            let active_members = objective
                .participants
                .difference(&objective.released)
                .copied()
                .collect::<BTreeSet<_>>();
            occupy(game, side, target, &active_members, &mut row);
            if objective.status == FrontLineObjectiveStatus::Secured {
                assert_eq!(
                    game.control_at(target),
                    Some(TerritorialControl::Controlled(side)),
                    "Secured requires physical control"
                );
                assert!(
                    row.organised_at_target >= usize::from(objective.objective.minimum_holders),
                    "Secured requires physically present admitted combat holders"
                );
                assert!(
                    objective
                        .holders
                        .iter()
                        .all(|id| row.occupying.contains(id)),
                    "retained holder absent from target"
                );
                assert!(
                    objective.holders.len() >= usize::from(objective.objective.minimum_holders)
                );
            }
            return row;
        }
        game.advance_one_tick();
    }
    unreachable!("finite sweep always records a final state")
}

fn main() {
    let directory = PathBuf::from(
        std::env::var_os("ECH_V3_ASSET_DIR").expect("set installed V3 asset directory"),
    );
    let map = ImportedMap::load(&directory).unwrap();
    assert_eq!(map.metadata["candidate"]["scenario_version"], 3);
    let rivers =
        RiverCrossings::from_imported(&map.rivers, &map.map, RiverCrossingRules::v1()).unwrap();
    let initial = build_northern_italy_free_play(map.map, rivers).unwrap();
    let initial_digest = FrozenSimulation::capture(&initial)
        .unwrap()
        .canonical_digest()
        .unwrap();
    println!(
        "initial_authority,side,formation,q,r,disposition,reason,phase,ticks,first_contact,first_target_contact,admitted,moved_members,control,occupying_members,organised_at_target,occupying_ids,hq_safe_all_ticks,hq_q,hq_r,decisions,final_authority"
    );
    let mut cases = 0;
    for (side, offset, sign) in [(FactionId::SideA, 100, 1), (FactionId::SideB, 200, -1)] {
        for (q, r) in TARGETS {
            let target = MicroHexCoord::new(q * sign, r * sign);
            for formation in [10, 12, 15] {
                let owner = FormationId::new(offset + formation);
                let mut game = initial.clone();
                let row = run_case(&initial, &mut game, side, owner, target);
                let hq = game.oob().formation(owner).unwrap().hq_unit().unwrap();
                let hq_pos = game.unit(hq).unwrap().position();
                let final_digest = FrozenSimulation::capture(&game)
                    .unwrap()
                    .canonical_digest()
                    .unwrap();
                let optional_tick =
                    |tick: Option<u64>| tick.map_or_else(String::new, |value| value.to_string());
                let occupying = row
                    .occupying
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("|");
                println!(
                    "{initial_digest},{side:?},{owner},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    target.q(),
                    target.r(),
                    csv(&row.disposition),
                    csv(&row.reason),
                    csv(&row.phase),
                    row.ticks,
                    optional_tick(row.first_contact),
                    optional_tick(row.first_target_contact),
                    row.admitted,
                    row.moved.len(),
                    csv(&format!("{:?}", game.control_at(target))),
                    row.occupying.len(),
                    row.organised_at_target,
                    csv(&occupying),
                    row.hq_safe,
                    hq_pos.q(),
                    hq_pos.r(),
                    csv(&row.decisions),
                    final_digest
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 96);
}
