//! Adjacent two-sided combat and temporary-loan traffic on a legal OOB.
use super::{Trial, statistics, strategic::Case};
use ech_sim::{
    BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, CombatStatus, CommandResult,
    GameCommand, GameState, RelocationRequest, UnitId,
};
use serde_json::json;
use std::time::Instant;

fn attack(state: &mut GameState, pair: usize) -> Result<(), String> {
    // Front ranks occupy q=0 and q=1. Reverse attack direction on every
    // other lane so both countries initiate attacks with real participants.
    let base = pair as u32 * 20;
    let (left, right) = (UnitId::new(base + 7), UnitId::new(base + 11));
    let (attacker, defender) = if pair.is_multiple_of(2) {
        (left, right)
    } else {
        (right, left)
    };
    let side = state.unit(attacker).ok_or("missing attacker")?.faction();
    let actor = state
        .unique_country_for_faction(side)
        .ok_or("ambiguous side")?;
    let target = state.unit(defender).ok_or("missing defender")?.position();
    let command = GameCommand::PlayerAttack {
        attacker_ids: vec![attacker],
        target,
    };
    let result = state
        .apply_country_command(actor, &command)
        .map_err(|e| format!("{e:?}"))?;
    if !matches!(&result, CommandResult::AttackOrder(order) if order.accepted_active == [attacker] && order.defenders.contains(&defender))
    {
        return Err(format!("attack {pair} not admitted: {result:?}"));
    }
    Ok(())
}

fn attach(
    state: &mut GameState,
    host: &RelocationRequest,
    donor: &RelocationRequest,
    index: usize,
) -> Result<(), String> {
    let side = host.issuing_faction;
    let actor = state
        .unique_country_for_faction(side)
        .ok_or("ambiguous side")?;
    let mut loan_units: Vec<_> = state
        .player_order_units(donor.formation)
        .into_iter()
        .filter(|&id| {
            state
                .unit(id)
                .and_then(|unit| unit.battalion_type())
                .is_some()
        })
        .collect();
    // The original six-role fixture keeps its first three recipients.
    // Artillery fixtures lend both guns and one manoeuvre unit. The
    // specialist fixture lends one of each local duty instead.
    loan_units.sort_by_key(
        |&id| match state.unit(id).and_then(|unit| unit.battalion_type()) {
            Some(kind) if kind.support().is_some() => 0,
            Some(kind) if kind.artillery().is_some() => 1,
            _ => 2,
        },
    );
    loan_units.truncate(3);
    let support = loan_units
        .iter()
        .copied()
        .filter(|&id| {
            state
                .unit(id)
                .and_then(|u| u.battalion_type())
                .is_some_and(|kind| kind.artillery().is_some() || kind.support().is_some())
        })
        .collect::<Vec<_>>();
    if support
        .iter()
        .any(|&id| state.support_command(id) != Some(donor.formation))
    {
        return Err(format!(
            "missing initial support recipient for loan {index}"
        ));
    }
    let preview = state
        .preview_battle_group(&BattleGroupRequest {
            issuing_faction: side,
            action: BattleGroupAction::Create {
                host: host.formation,
                name: format!("Screen {index}"),
                loan_units,
                duration_ticks: Some(16 + index as u64 * 4),
            },
        })
        .map_err(|e| format!("{e:?}"))?;
    let command = GameCommand::ApplyBattleGroup {
        approved_handoffs: preview.required_handoffs.clone(),
        preview: Box::new(preview),
    };
    let result = state
        .apply_country_command(actor, &command)
        .map_err(|e| format!("{e:?}"))?;
    if !matches!(
        result,
        CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
    ) || state.player_order_units(host.formation).len() != 13
        || state.player_order_units(donor.formation).len() != 7
        || support
            .iter()
            .any(|&id| state.support_command(id) != Some(host.formation))
    {
        return Err(format!("bad loan {index}: {result:?}"));
    }
    Ok(())
}

pub(super) fn trial(
    mut state: GameState,
    requests: &[RelocationRequest],
    case: Case,
    ticks: u64,
    verify: bool,
) -> Result<Trial, String> {
    let mut admission = Vec::new();
    let before = state.work_diagnostics();
    if case == Case::Combat {
        for pair in 0..requests.len() / 2 {
            let started = Instant::now();
            attack(&mut state, pair)?;
            admission.push(started.elapsed().as_nanos());
        }
    } else if case == Case::Loans {
        // Bound transactions independently of roster size. Each pair of
        // hosts borrows three Battalions per side, returning on separate ticks.
        for [a, b, c, d] in requests.as_chunks::<4>().0.iter().take(4) {
            for (host, donor) in [(a, c), (b, d)] {
                let started = Instant::now();
                attach(&mut state, host, donor, admission.len())?;
                admission.push(started.elapsed().as_nanos());
            }
        }
    }
    let work = state.work_diagnostics().since(before);
    let before = state.work_diagnostics();
    let mut all = Vec::new();
    let mut active = Vec::new();
    let mut last_active = None;
    let mut expiries = Vec::new();
    let mut issue = Vec::new();
    let mut peak_issue = 0;
    for tick in 1..=ticks {
        let busy = state
            .combats()
            .any(|battle| battle.status() == CombatStatus::Active)
            || state.battle_groups().next().is_some();
        let expiry = state.battle_group_work_diagnostics().expiry_visits;
        let opening = state.equipment_allocation_work();
        let started = Instant::now();
        state.advance_one_tick();
        let elapsed = started.elapsed().as_nanos();
        all.push(elapsed);
        let closing = state.equipment_allocation_work();
        if closing.reviews != opening.reviews && !tick.is_multiple_of(4) {
            return Err("allocation outside hourly review".into());
        }
        if closing.items > opening.items {
            issue.push(elapsed);
            peak_issue = peak_issue.max(closing.items - opening.items);
        }
        if busy || (case.stationary() && closing.reviews != opening.reviews) {
            active.push(elapsed);
            last_active = Some(tick);
        }
        if state.battle_group_work_diagnostics().expiry_visits != expiry {
            expiries.push(elapsed);
        }
        if verify {
            state
                .validate_combat_indexes()
                .map_err(|e| format!("{e:?}"))?;
            state
                .validate_movement_order_index()
                .map_err(|e| format!("{e:?}"))?;
        }
    }
    let tick_work = state.work_diagnostics().since(before);
    let completed = state
        .combats()
        .filter(|c| c.status() == CombatStatus::Completed)
        .count();
    if state.clock().elapsed().value() != ticks
        || admission.len() != completed + expiries.len()
        || state.battle_groups().next().is_some()
        || (case == Case::Loans
            && requests
                .iter()
                .any(|r| state.player_order_units(r.formation).len() != 10))
    {
        return Err(format!(
            "incomplete {case:?}: {completed} battles, {} returns",
            expiries.len()
        ));
    }
    let outcome = json!({
        "completed_combats":completed,"returned_loans":expiries.len()*3,"expiry_ticks":expiries.len(),
        "peak_issue":peak_issue,"issue_ticks":issue.len(),
        "last_active_tick":last_active,"ticks_delivered":ticks,
        "admission_searches":work.movement_searches,"admission_nodes":work.movement_nodes_visited,
        "tick_searches":tick_work.movement_searches,"tick_nodes":tick_work.movement_nodes_visited,
        "summary_units":tick_work.command_summary_units,"summary_children":tick_work.command_summary_children,
    });
    let timing = json!({
        "admission_ns":statistics(admission),"expiry_tick_ns":statistics(expiries),
        "supply_ns":state.supply_work_diagnostics().elapsed_nanoseconds,
        "issue_tick_ns":statistics(issue),
        "active_ticks_per_second": (active.len() as f64*1e9)/active.iter().sum::<u128>() as f64,
        "active_tick_ns":statistics(active),"all_tick_ns":statistics(all)
    });
    Ok(Trial {
        state,
        timing,
        outcome,
    })
}
