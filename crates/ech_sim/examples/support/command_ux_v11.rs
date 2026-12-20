//! Independent Free Play command-transition workload through public national admission.
//! A baseline may retain old ownership or wait; the integration test enforces corrected outcomes.
use std::{collections::BTreeSet, path::Path, time::Instant};

use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::*;
use serde_json::{Value, json};

pub fn load() -> GameState {
    let path =
        std::env::var_os("ECH_V3_ASSET_DIR").expect("set ECH_V3_ASSET_DIR to installed V3 map");
    let imported = ImportedMap::load(Path::new(&path)).unwrap();
    let rivers =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    build_northern_italy_free_play(imported.map, rivers).unwrap()
}

fn issue(game: &mut GameState, actor: CountryId, command: GameCommand) -> CommandResult {
    let bytes = bincode::serialize(&command).unwrap();
    let command = bincode::deserialize(&bytes).unwrap();
    game.apply_country_command(actor, &command).unwrap()
}

fn create_corps(
    game: &mut GameState,
    actor: CountryId,
    side: FactionId,
    members: &[FormationId],
) -> FormationId {
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = issue(
        game,
        actor,
        GameCommand::CreateCorps {
            issuing_faction: side,
            subordinate_formations: members.to_vec(),
        },
    ) else {
        panic!("Corps creation failed")
    };
    corps_id
}

fn march(
    game: &mut GameState,
    actor: CountryId,
    side: FactionId,
    formation: FormationId,
    target: MicroHexCoord,
) -> RelocationPlanId {
    let request = RelocationRequest {
        issuing_faction: side,
        formation,
        hq_destination: target,
        facing: game
            .automatic_march_facing(formation, side, target, false)
            .unwrap(),
    };
    let review = game.preview_player_march(request, false).unwrap();
    assert!(!review.march.preview.participants.is_empty());
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        issue(game, actor, review.command())
    else {
        panic!("March admission failed")
    };
    plan_id
}

fn finish(game: &mut GameState, plan: RelocationPlanId) -> u64 {
    for ticks in 0..=800 {
        if game.relocation_plan(plan).unwrap().status == RelocationStatus::Completed {
            return ticks;
        }
        game.advance_one_tick();
    }
    panic!(
        "March failed to physically arrive: {:?}",
        game.relocation_plan(plan).unwrap().status
    )
}

fn line(
    game: &mut GameState,
    actor: CountryId,
    side: FactionId,
    formation: FormationId,
    defensive: bool,
) -> (FrontLineOrderId, u128) {
    let rows = if side == FactionId::SideA {
        -6..=1
    } else {
        -14..=-7
    };
    let edges = rows
        .flat_map(|r| {
            if side == FactionId::SideA {
                let own = MicroHexCoord::new(0, r);
                [
                    FrontLineEdge::new(own, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                    FrontLineEdge::new(own, MicroHexCoord::new(1, r), HexDirection::East),
                ]
            } else {
                let own = MicroHexCoord::new(1, r);
                [
                    FrontLineEdge::new(own, MicroHexCoord::new(0, r), HexDirection::West),
                    FrontLineEdge::new(own, MicroHexCoord::new(0, r + 1), HexDirection::SouthWest),
                ]
            }
        })
        .collect();
    let started = Instant::now();
    let result = issue(
        game,
        actor,
        if defensive {
            GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: side,
                commanding_formation: formation,
                edges,
            }
        } else {
            GameCommand::CreateFrontLineOrder {
                issuing_faction: side,
                commanding_formation: formation,
                edges,
            }
        },
    );
    let elapsed = started.elapsed().as_nanos();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("Frontline creation failed: {result:?}")
    };
    (order_id, elapsed)
}

fn restore(game: &GameState, side: FactionId) -> GameState {
    let frozen = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "V1.1 independent transition".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(side),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &frozen).unwrap();
    let (_, restored) = decode_save(&bytes).unwrap();
    let restored = restored
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .unwrap();
    assert_eq!(restored, *game);
    restored
}

fn validate(game: &GameState) {
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    game.validate_destination_intent_index().unwrap();
}

fn tick_trace(game: &mut GameState, side: FactionId, ticks: usize) -> (Vec<u128>, String, Value) {
    let before = game.work_diagnostics();
    let mut twin = restore(game, side);
    let mut ns = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let started = Instant::now();
        game.advance_one_tick();
        ns.push(started.elapsed().as_nanos());
        twin.advance_one_tick();
        assert_eq!(
            *game,
            twin,
            "Save continuation diverged at {:?}",
            game.clock().elapsed()
        );
        validate(game);
    }
    let digest = FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap();
    let work = game.work_diagnostics().since(before);
    (ns, digest, work_summary(work))
}

fn work_summary(work: SimulationWorkDiagnostics) -> Value {
    json!({"route_searches":work.movement_searches,"route_nodes":work.movement_nodes_visited,"front_routes":work.front_line_routes,"front_reconciliations":work.front_line_reconciliations,"headquarters_reservation_visits":work.headquarters_reservation_visits,"command_summary_units":work.command_summary_units})
}

fn held_front(
    base: &GameState,
    side: FactionId,
    divisions: [FormationId; 2],
    target: MicroHexCoord,
) -> Value {
    let mut game = base.clone();
    let actor = game.unique_country_for_faction(side).unwrap();
    let corps = create_corps(&mut game, actor, side, &divisions);
    let members = game.effective_operational_manoeuvre_battalion_ids(corps);
    assert_eq!(members.len(), 18);
    let plan = march(&mut game, actor, side, corps, target);
    let arrival_ticks = finish(&mut game, plan);
    let arrivals = members
        .iter()
        .map(|id| (*id, game.unit(*id).unwrap().position()))
        .collect::<Vec<_>>();
    assert!(
        members
            .iter()
            .all(|id| game.relocation_owner(*id) == Some(plan))
    );
    let admission_before = game.work_diagnostics();
    let (source, admission_ns) = line(&mut game, actor, side, corps, true);
    let admission_work = work_summary(game.work_diagnostics().since(admission_before));
    let (ticks, digest, work) = tick_trace(&mut game, side, 400);
    let coverage = game.front_line_coverage(source).unwrap();
    let aligned = game
        .front_line_deployment_units(source)
        .iter()
        .filter(|row| {
            row.status() == FrontLineUnitDeploymentStatus::Aligned
                && row.assigned_target() == Some(game.unit(row.unit_id()).unwrap().position())
        })
        .count();
    let changed = arrivals
        .iter()
        .filter(|(id, at)| game.unit(*id).unwrap().position() != *at)
        .count();
    let held = members
        .iter()
        .filter(|id| game.relocation_owner(**id).is_some())
        .count();
    json!({"case":"held-front","side":format!("{side:?}"),"arrival_ticks":arrival_ticks,"assigned":coverage.assigned_unit_count(),"frontage_cells":coverage.frontage_hex_count(),"aligned":aligned,"physical_position_changes":changed,"held":held,"admission_ns":admission_ns,"admission_work":admission_work,"tick_ns":ticks,"digest":digest,"work":work})
}

fn transfer(
    base: &GameState,
    side: FactionId,
    divisions: [FormationId; 3],
    target: MicroHexCoord,
    arrived: bool,
) -> Value {
    let mut game = base.clone();
    let actor = game.unique_country_for_faction(side).unwrap();
    let corps = create_corps(&mut game, actor, side, &divisions[1..]);
    let division = divisions[0];
    let plan = march(&mut game, actor, side, division, target);
    if arrived {
        finish(&mut game, plan);
    } else {
        game.advance_ticks(1);
    }
    let members = game.effective_operational_manoeuvre_battalion_ids(division);
    let before = game.clone();
    let started = Instant::now();
    let review = game
        .preview_handoff(actor, &[division], HandoffAction::ReportTo(corps))
        .unwrap();
    let preview_ns = started.elapsed().as_nanos();
    assert_eq!(game, before);
    let started = Instant::now();
    let result = issue(&mut game, actor, review.command());
    let admission_ns = started.elapsed().as_nanos();
    let (ticks, digest, work) = tick_trace(&mut game, side, 180);
    let parent = game
        .oob()
        .effective_parent(division, game.clock().elapsed())
        .map(FormationRecord::id);
    let holds = members
        .iter()
        .filter(|id| game.relocation_owner(**id) == Some(plan))
        .count();
    let status = game.relocation_plan(plan).unwrap().status;
    json!({"case":if arrived {"held-transfer"} else {"active-transfer"},"side":format!("{side:?}"),"preview":format!("{:?}", review.waiting),"receipt":format!("{result:?}"),"parent_changed":parent == Some(corps),"pending":game.pending_handoffs().count(),"terminal":format!("{:?}", game.handoff_for(division).map(|h| &h.status)),"retained_holds":holds,"march_status":format!("{status:?}"),"preview_ns":preview_ns,"admission_ns":admission_ns,"tick_ns":ticks,"digest":digest,"work":work})
}

fn multi_root(
    base: &GameState,
    side: FactionId,
    divisions: [FormationId; 2],
    target: MicroHexCoord,
) -> Value {
    let mut game = base.clone();
    let actor = game.unique_country_for_faction(side).unwrap();
    let started = Instant::now();
    let batch = game
        .preview_player_marches(&divisions, side, target, false, None)
        .unwrap();
    let preview_ns = started.elapsed().as_nanos();
    assert_eq!(game, *base);
    let anchors = batch
        .reviews
        .iter()
        .map(|r| r.march.preview.request.hq_destination)
        .collect::<BTreeSet<_>>();
    let participants = batch
        .reviews
        .iter()
        .flat_map(|r| &r.march.preview.participants)
        .map(|p| p.unit_id)
        .collect::<BTreeSet<_>>();
    let routing_work = batch
        .reviews
        .iter()
        .map(|r| r.march.routing_work)
        .collect::<Vec<_>>();
    let started = Instant::now();
    let receipt = issue(&mut game, actor, batch.command());
    let admission_ns = started.elapsed().as_nanos();
    assert!(matches!(
        receipt,
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
    ));
    let plans = game.relocation_plans().map(|p| p.id).collect::<Vec<_>>();
    let (ticks, digest, work) = tick_trace(&mut game, side, 400);
    let arrived = plans
        .iter()
        .flat_map(|id| &game.relocation_plan(*id).unwrap().participants)
        .filter(|p| game.unit(p.unit_id).unwrap().position() == p.destination)
        .count();
    json!({"case":"multi-root","side":format!("{side:?}"),"roots":batch.reviews.len(),"anchors":anchors.len(),"members":participants.len(),"arrived":arrived,"preview_ns":preview_ns,"admission_ns":admission_ns,"tick_ns":ticks,"digest":digest,"routing_work":routing_work,"work":work})
}

/// Transfer with retained assembly, then explicitly join, withdraw, march and rejoin.
/// Baseline may fail at transfer; retain that initial receipt for comparison.
fn continuous(
    base: &GameState,
    side: FactionId,
    divisions: [FormationId; 3],
    target: MicroHexCoord,
) -> Value {
    let mut game = base.clone();
    let actor = game.unique_country_for_faction(side).unwrap();
    let regiments = if side == FactionId::SideA {
        [112, 115]
    } else {
        [212, 215]
    }
    .map(FormationId::new);
    let corps = create_corps(&mut game, actor, side, &regiments);
    let division = divisions[0];
    let members = game.effective_operational_manoeuvre_battalion_ids(division);
    let original_admin = game
        .oob()
        .formation(division)
        .unwrap()
        .administrative_parent();
    let plan = march(&mut game, actor, side, division, target);
    finish(&mut game, plan);
    let (source, _) = line(&mut game, actor, side, corps, false);
    let report = game
        .preview_handoff(actor, &[division], HandoffAction::ReportTo(corps))
        .unwrap();
    let receipt = issue(&mut game, actor, report.command());
    if !matches!(receipt, CommandResult::Handoff(HandoffResult::Completed(_))) {
        return json!({"case":"continuous","side":format!("{side:?}"),"completed":false,"first_receipt":format!("{receipt:?}")});
    }
    assert!(
        members
            .iter()
            .all(|id| game.relocation_owner(*id) == Some(plan))
    );
    let join = game
        .preview_handoff(actor, &[division], HandoffAction::Join(source))
        .unwrap();
    let receipt = issue(&mut game, actor, join.command());
    assert!(
        matches!(receipt, CommandResult::Handoff(HandoffResult::Completed(_))),
        "Join after hold: {receipt:?}"
    );
    assert!(
        members
            .iter()
            .all(|id| game.relocation_owner(*id).is_none())
    );
    let mut tick_ns = Vec::new();
    let (samples, _, _) = tick_trace(&mut game, side, 400);
    tick_ns.extend(samples);
    let initial_aligned = game
        .front_line_deployment_units(source)
        .iter()
        .filter(|row| {
            members.contains(&row.unit_id())
                && row.status() == FrontLineUnitDeploymentStatus::Aligned
                && row.assigned_target() == Some(game.unit(row.unit_id()).unwrap().position())
        })
        .count();
    // V on the responsible Corps ends its owned line, preserving reporting edges.
    // A subordinate on the only occupied cell correctly requires replacement coverage.
    let withdraw = game
        .preview_handoff(actor, &[corps], HandoffAction::LeaveOwned(source))
        .unwrap();
    let result = issue(&mut game, actor, withdraw.command());
    assert!(
        matches!(result, CommandResult::Handoff(HandoffResult::Completed(_))),
        "Leave own line: {result:?}"
    );
    let after_withdraw = game.front_line_order(source).is_none()
        && members
            .iter()
            .all(|id| game.unit_duty(*id).unwrap().source != Some(source));
    let next = march(&mut game, actor, side, corps, target);
    finish(&mut game, next);
    let positions = members
        .iter()
        .map(|id| (*id, game.unit(*id).unwrap().position()))
        .collect::<Vec<_>>();
    let (source, _) = line(&mut game, actor, side, corps, false);
    let (samples, digest, work) = tick_trace(&mut game, side, 400);
    tick_ns.extend(samples);
    let aligned = game
        .front_line_deployment_units(source)
        .iter()
        .filter(|row| {
            members.contains(&row.unit_id())
                && row.status() == FrontLineUnitDeploymentStatus::Aligned
                && row.assigned_target() == Some(game.unit(row.unit_id()).unwrap().position())
        })
        .count();
    let changed = positions
        .iter()
        .filter(|(id, p)| game.unit(*id).unwrap().position() != *p)
        .count();
    let parent = game
        .oob()
        .effective_parent(division, game.clock().elapsed())
        .map(FormationRecord::id);
    assert_eq!(parent, Some(corps));
    assert_eq!(
        game.oob()
            .formation(division)
            .unwrap()
            .administrative_parent(),
        original_admin
    );
    json!({"case":"continuous","side":format!("{side:?}"),"completed":true,"initial_aligned":initial_aligned,"withdrawn":after_withdraw,"rejoined_aligned":aligned,"physical_position_changes":changed,"tick_ns":tick_ns,"digest":digest,"work":work})
}
fn army_march(
    base: &GameState,
    side: FactionId,
    divisions: [FormationId; 3],
    target: MicroHexCoord,
) -> Value {
    let mut game = base.clone();
    let actor = game.unique_country_for_faction(side).unwrap();
    let result = issue(
        &mut game,
        actor,
        GameCommand::FormArmy {
            issuing_faction: side,
            subordinate_formations: divisions.to_vec(),
        },
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result else {
        panic!("Army creation failed: {result:?}")
    };
    assert!(game.front_line_order_for_formation(army).is_none());
    let request = RelocationRequest {
        issuing_faction: side,
        formation: army,
        hq_destination: target,
        facing: game
            .automatic_march_facing(army, side, target, false)
            .unwrap(),
    };
    let started = Instant::now();
    let preview = game.preview_player_march(request, false);
    let preview_ns = started.elapsed().as_nanos();
    let review = match preview {
        Ok(review) => review,
        Err(reason) => {
            return json!({"case":"idle-army","side":format!("{side:?}"),"accepted":false,"preview_ns":preview_ns,"reason":format!("{reason:?}")});
        }
    };
    let participants = review.march.preview.participants.len();
    let started = Instant::now();
    let receipt = issue(&mut game, actor, review.command());
    let admission_ns = started.elapsed().as_nanos();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = receipt
    else {
        return json!({"case":"idle-army","side":format!("{side:?}"),"accepted":false,"preview_ns":preview_ns,"admission_ns":admission_ns,"reason":format!("{receipt:?}")});
    };
    let (ticks, digest, work) = tick_trace(&mut game, side, 400);
    let arrived = game
        .relocation_plan(plan_id)
        .unwrap()
        .participants
        .iter()
        .filter(|p| game.unit(p.unit_id).unwrap().position() == p.destination)
        .count();
    assert!(game.front_line_order_for_formation(army).is_none());
    json!({"case":"idle-army","side":format!("{side:?}"),"accepted":true,"members":participants,"arrived":arrived,"preview_ns":preview_ns,"admission_ns":admission_ns,"tick_ns":ticks,"digest":digest,"work":work})
}

pub fn run(game: &GameState, repeats: usize) -> Vec<Value> {
    let mut results = Vec::new();
    for _ in 0..repeats {
        for (side, ids, destination) in [
            (FactionId::SideA, [110, 130, 140], MicroHexCoord::new(-5, 1)),
            (FactionId::SideB, [210, 230, 240], MicroHexCoord::new(6, -2)),
        ] {
            let divisions = ids.map(FormationId::new);
            results.push(held_front(
                game,
                side,
                [divisions[0], divisions[1]],
                destination,
            ));
            results.push(transfer(game, side, divisions, destination, false));
            results.push(transfer(game, side, divisions, destination, true));
            results.push(army_march(game, side, divisions, destination));
            results.push(continuous(game, side, divisions, destination));
            results.push(multi_root(
                game,
                side,
                [divisions[0], divisions[1]],
                destination,
            ));
        }
    }
    results
}
