//! Entire rosters use the same country boundary as a direct Free Play order.
//! Run one workload per process to keep working-set peaks attributable.
use super::{
    MEMBERS_PER_DIVISION, Options, advance_with_physical_checks, fixture, message, statistics,
};
use ech_core::MicroHexCoord;
use ech_sim::{
    CommandResult, FireSupportPolicy, GameCommand, GameState, RedeploymentPhase, RelocationRequest,
    TerritorialControl, UnitId,
};
use serde_json::json;
use std::{fs, time::Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Case {
    March,
    Mass,
    Mixed,
    Choke,
    Interrupted,
    Combat,
    Loans,
    Shortage,
    Burst,
}

impl Case {
    pub(super) fn stationary(self) -> bool {
        matches!(self, Self::Shortage | Self::Burst)
    }

    pub(super) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "march" => Ok(Self::March),
            "mass" => Ok(Self::Mass),
            "mixed" => Ok(Self::Mixed),
            "choke" => Ok(Self::Choke),
            "interrupted" => Ok(Self::Interrupted),
            "combat" => Ok(Self::Combat),
            "loans" => Ok(Self::Loans),
            "shortage" => Ok(Self::Shortage),
            "burst" => Ok(Self::Burst),
            _ => Err(
                "use --strategic=march|mass|mixed|choke|interrupted|combat|loans|shortage|burst"
                    .into(),
            ),
        }
    }
}

pub(super) fn run(options: &Options, case: Case) -> Result<(), String> {
    let &[count] = options.divisions.as_slice() else {
        return Err("one roster per worker required".into());
    };
    let contact = matches!(case, Case::Combat | Case::Loans);
    if contact && (count < 4 || count % 4 != 0) {
        return Err("combat and loans require complete groups of four Divisions".into());
    }
    let (mut initial, requests) = fixture(count, count, options)?;
    if options.equipment {
        if !count.is_multiple_of(2) {
            return Err("equipment requires pairs of Divisions".into());
        }
        super::equipment::install(&mut initial, case, count)?;
    }
    if options.artillery && case == Case::Combat {
        // Each Division reserves the second support Battalion. Both remain
        // close enough to be evaluated through the same physical index.
        for group in 0..count {
            let unit_id = UnitId::new(group * MEMBERS_PER_DIVISION + 5);
            let actor = initial
                .unit_country(unit_id)
                .ok_or("missing support owner")?;
            let result = initial
                .apply_country_command(
                    actor,
                    &GameCommand::SetFireSupportPolicy {
                        unit_id,
                        policy: FireSupportPolicy::HoldFire,
                    },
                )
                .map_err(|e| format!("reserve authority: {e:?}"))?;
            if !matches!(result, CommandResult::FireSupportPolicySet { .. }) {
                return Err(format!("reserve policy rejected: {result:?}"));
            }
        }
    }
    // The untimed trial checks every physical step. Timed repeats check full
    // final authority and work against the instrumented trial.
    let mut warm = trial(initial.clone(), &requests, case, options.ticks, true)?;
    // The reference completes before the first design exists. The measured
    // workers start with the same library already populated. Equality below
    // detects any effect on a deployment or on admission and fixed-tick work.
    let deployment_digest = ech_sim::FrozenSimulation::capture(&warm.state)
        .and_then(|frozen| frozen.canonical_digest())
        .map_err(message)?;
    if options.templates {
        publish_designs(&mut initial)?;
        publish_designs(&mut warm.state)?;
    }
    let support = options
        .artillery
        .then(|| support_results(&warm.state, case, count))
        .transpose()?;
    let local = options
        .support
        .then(|| specialist_results(&warm.state, case, count))
        .transpose()?;
    let mut timings = Vec::new();
    let economy = super::equipment::audit(&warm.state, case)?;
    for _ in 0..options.repeats {
        let measured = trial(initial.clone(), &requests, case, options.ticks, false)?;
        if measured.state != warm.state || measured.outcome != warm.outcome {
            return Err("repeat diverged from the physical reference run".into());
        }
        if super::equipment::audit(&measured.state, case)? != economy {
            return Err("repeat diverged from national accounts or delivery work".into());
        }
        if let Some(reference) = &support
            && &support_results(&measured.state, case, count)? != reference
        {
            return Err("repeat diverged from the artillery work reference".into());
        }
        if let Some(reference) = &local
            && &specialist_results(&measured.state, case, count)? != reference
        {
            return Err("repeat diverged from the specialist reference".into());
        }
        timings.push(measured.timing);
    }
    if let Some(parent) = options
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(message)?;
    }
    let report = json!({
        "workload":format!("{case:?}"), "profile":if cfg!(debug_assertions) {"debug"} else {"release"},
        "units":initial.units().len(), "map_cells":initial.map().len(), "divisions":count,
        "mixed_roles":options.roles,"artillery":support,"specialists":local,"outcome":warm.outcome, "timings":timings,
        "deployment_digest":deployment_digest, "template_revisions":initial.templates().revision(),
        "final_digest": if options.templates {
            ech_sim::FrozenSimulation::capture(&warm.state)
                .and_then(|frozen| frozen.canonical_digest()).map_err(message)?
        } else { deployment_digest.clone() },
        "unmeasured_reference_trials":1, "equal_final_authority_and_work":true,
        "equipment":economy,
        "scope":if case.stationary() {
            "Active ticks are scheduled equipment reviews. No movement or combat. Opening shortages and stock are setup."
        } else if contact {
            "Active ticks start with active combats or outstanding loans. Admission includes preview. Validation and setup excluded."
        } else {
            "All units ordered. Fixed ticks exclude admission, lost control injection and verification. Active ticks start with a nonempty movement index. Headless throughput excludes rendering."
        }
    });
    fs::write(
        &options.output,
        serde_json::to_vec_pretty(&report).map_err(message)?,
    )
    .map_err(message)
}

/// Cycle through every eligible role and price 64 reusable, fully staffed
/// V2 designs. The deployed fixture remains independent of these drafts.
fn publish_designs(state: &mut GameState) -> Result<(), String> {
    use ech_sim::{
        CompanyAllocation, CompanyKind, FactionId, FormationKind, SupportCompany,
        TemplateBattalion, TemplateChange, TemplateDraft, TemplateGroup, TemplateSlotId,
    };
    for side in [FactionId::SideA, FactionId::SideB] {
        let actor = state
            .unique_country_for_faction(side)
            .ok_or("missing actor")?;
        for index in 0..32 {
            let kind = TemplateBattalion::choices()
                .nth(index % TemplateBattalion::choices().count())
                .ok_or("empty designer catalogue")?;
            let mut companies = vec![SupportCompany {
                kind: CompanyKind::HqStaff,
                allocation: CompanyAllocation::Central,
            }];
            let role = ech_sim::OrganicRole::of(kind);
            for support in [
                CompanyKind::Signals,
                CompanyKind::Supply,
                CompanyKind::Transport,
                CompanyKind::Mortar,
                CompanyKind::Maintenance,
            ] {
                let item = SupportCompany {
                    kind: support,
                    allocation: if index.is_multiple_of(2) {
                        CompanyAllocation::PerBattalion
                    } else {
                        CompanyAllocation::Distributed
                    },
                };
                if item.allowed(FormationKind::Regiment, Some(role)) && companies.len() < 5 {
                    companies.push(item);
                }
            }
            let group = TemplateGroup {
                id: TemplateSlotId(1),
                parent: None,
                kind: FormationKind::Regiment,
                battalions: (2..=5)
                    .map(|i| TemplateBattalion {
                        id: TemplateSlotId(i),
                        kind,
                    })
                    .collect(),
                companies,
            };
            let result = state.apply_country_command(
                actor,
                &GameCommand::ChangeTemplate {
                    issuing_faction: side,
                    change: TemplateChange::Create(TemplateDraft {
                        name: format!("{} Regiment {index}", role.label()),
                        groups: vec![group],
                    }),
                },
            );
            if !matches!(result, Ok(CommandResult::TemplateChanged(_))) {
                return Err(format!("design rejected {result:?}"));
            }
        }
    }
    Ok(())
}

// Read physical records once outside the measured tick loop. A synthetic
// workload with no deliveries or direct losses must retain every item.
fn specialist_results(
    state: &GameState,
    case: Case,
    divisions: u32,
) -> Result<serde_json::Value, String> {
    let mut at = 0;
    let mut aa = 0;
    let mut engineers = 0;
    let mut at_duties = 0;
    let mut engineer_duties = 0;
    let mut equipment = 0;
    for unit in state.units() {
        let Some(definition) = unit
            .battalion_type()
            .and_then(ech_sim::BattalionType::support)
        else {
            continue;
        };
        let id = unit.id();
        let status = state.support_status(id).ok_or("missing specialist")?;
        let division = ech_sim::FormationId::new((id.value() - 1) / MEMBERS_PER_DIVISION * 20 + 1);
        if (!case.stationary() && status.operational_equipment != definition.authorised_equipment)
            || status.assignment != Some(division)
        {
            return Err(format!(
                "unexpected equipment or recipient on {id:?}: {status:?}"
            ));
        }
        equipment += u32::from(status.operational_equipment);
        if definition.anti_tank > 0 {
            at += 1;
            at_duties += status.duties;
        } else if definition.engineering > 0 {
            engineers += 1;
            engineer_duties += status.duties;
        } else {
            aa += 1;
            if status.duties != 0 {
                return Err("air defence spent a duty in a ground battle".into());
            }
        }
    }
    if [at, engineers, aa] != [divisions; 3]
        || (case == Case::Combat && (at_duties == 0 || engineer_duties == 0))
    {
        return Err(format!(
            "invalid specialist workload {at}/{engineers}/{aa}, {at_duties} AT and {engineer_duties} engineer duties"
        ));
    }
    Ok(json!({
        "anti_tank":at, "engineers":engineers, "anti_air":aa, "equipment":equipment,
        "anti_tank_duties":at_duties, "engineer_duties":engineer_duties
    }))
}

// Read work and conservation once, outside the measured tick loop.
fn support_results(
    state: &GameState,
    case: Case,
    divisions: u32,
) -> Result<serde_json::Value, String> {
    let mut held = 0;
    let mut fired = 0;
    let mut pulses = 0;
    let mut spent = 0;
    for group in 0..divisions {
        for offset in [4, 5] {
            let id = UnitId::new(group * MEMBERS_PER_DIVISION + offset);
            let status = state.artillery_status(id).ok_or("missing artillery")?;
            if case == Case::Loans
                && state.artillery_support_command(id)
                    != Some(ech_sim::FormationId::new(group * 20 + 1))
            {
                return Err(format!(
                    "expired support loan on {id:?} lost original command"
                ));
            }
            let class = state
                .unit(id)
                .and_then(|u| u.battalion_type()?.artillery())
                .ok_or("missing class")?;
            if status.policy == FireSupportPolicy::HoldFire {
                held += 1;
                if status.pulses != 0 {
                    return Err("reserve fired on hold".into());
                }
            }
            fired += u32::from(status.pulses > 0);
            pulses += status.pulses;
            let fired_rounds = u64::from(class.ammunition_per_pulse) * status.pulses;
            if state.supply_config().is_none()
                && u64::from(status.ammunition) + fired_rounds
                    != u64::from(class.ammunition_capacity)
            {
                return Err("ammunition changed without supply or fire".into());
            }
            spent += fired_rounds;
        }
    }
    let work = state.artillery_work();
    if case == Case::Combat
        && (held != divisions || fired == 0 || spent == 0 || work.contributions == 0)
    {
        return Err(format!(
            "invalid combat workload: {held} held, {fired} fired, {spent} ammunition spent, {work:?}"
        ));
    }
    Ok(json!({
        "battalions": divisions*2, "held":held, "fired":fired, "pulses":pulses, "ammunition_spent":spent,
        "queries":work.queries,"candidates":work.candidates,"contributions":work.contributions,
        "range_rebuilds_including_setup":work.range_rebuilds,
    }))
}

fn trial(
    mut state: GameState,
    requests: &[RelocationRequest],
    case: Case,
    ticks: u64,
    verify: bool,
) -> Result<super::Trial, String> {
    if matches!(case, Case::Combat | Case::Loans) || case.stationary() {
        return super::roles::trial(state, requests, case, ticks, verify);
    }
    let mut admission = Vec::new();
    let mut destinations = Vec::new();
    let mut strategic_units = 0;
    let before = state.work_diagnostics();
    for (index, request) in requests.iter().enumerate() {
        let actor = state
            .unique_country_for_faction(request.issuing_faction)
            .ok_or("ambiguous owner")?;
        let unit_ids = state.player_order_units(request.formation);
        let target = request.hq_destination;
        // Successive pairs alternate so both countries use both modes.
        let command = if case == Case::March || (case == Case::Mixed && index / 2 % 2 == 1) {
            GameCommand::PlayerOrder {
                unit_ids,
                target,
                append: false,
            }
        } else {
            strategic_units += unit_ids.len();
            GameCommand::Redeploy {
                unit_ids,
                target,
                append: false,
            }
        };
        let started = Instant::now();
        let result = state
            .apply_country_command(actor, &command)
            .map_err(|e| format!("authority {e:?}"))?;
        admission.push(started.elapsed().as_nanos());
        let CommandResult::GroupAreaMove(group) = result else {
            return Err(format!("unexpected receipt {result:?}"));
        };
        if !group.unassigned.is_empty() || group.assigned.len() != MEMBERS_PER_DIVISION as usize {
            return Err(format!(
                "incomplete Division {index}: {:?}",
                group.unassigned
            ));
        }
        destinations.extend(
            group
                .assigned
                .into_iter()
                .map(|a| (a.unit_id, a.destination, target.r() - 13)),
        );
    }
    let work = state.work_diagnostics().since(before);
    let before = state.work_diagnostics();
    let mut positions = state
        .units()
        .map(|u| (u.id(), u.position()))
        .collect::<Vec<_>>();
    let mut all = Vec::new();
    let mut active = Vec::new();
    let mut peak = 0;
    let mut last_active = None;
    let mut loss_ns = None;
    let mut closures = 0;
    for tick in 0..ticks {
        if case == Case::Interrupted && tick == 10 {
            let started = Instant::now();
            // Each same-country pair crosses the same two open cells at row
            // 12 of its lane. Close both ahead of the approaching travellers.
            for (index, request) in requests.iter().enumerate().filter(|(i, _)| i / 2 % 2 == 0) {
                for dq in [4, 5] {
                    let position = MicroHexCoord::new(
                        request.hq_destination.q() + dq,
                        request.hq_destination.r() - 13,
                    );
                    if !state.occupants_at(position).is_empty()
                        || !state
                            .set_control(
                                position,
                                TerritorialControl::Controlled(request.issuing_faction.opposite()),
                            )
                            .map_err(|e| format!("{e:?}"))?
                    {
                        return Err(format!("invalid closure in lane {index}"));
                    }
                    closures += 1;
                }
            }
            loss_ns = Some(started.elapsed().as_nanos());
        }
        let backlog = state.active_movement_order_ids().len();
        peak = peak.max(backlog);
        let started = Instant::now();
        if verify {
            advance_with_physical_checks(&mut state, &mut positions, u32::MAX)?;
        } else {
            state.advance_one_tick();
        }
        let elapsed = started.elapsed().as_nanos();
        all.push(elapsed);
        if backlog > 0 {
            last_active = Some(tick + 1);
            active.push(elapsed);
        }
    }
    let tick_work = state.work_diagnostics().since(before);
    state
        .validate_movement_order_index()
        .map_err(|e| format!("{e:?}"))?;
    state
        .validate_combat_indexes()
        .map_err(|e| format!("{e:?}"))?;
    let mut arrived = 0;
    let mut interrupted = 0;
    let mut waiting = 0;
    for (id, destination, passage_row) in destinations {
        let unit = state.unit(id).ok_or("lost physical unit")?;
        if !state.has_player_order(id) {
            return Err(format!("lost manual hold on {id:?}"));
        }
        if case == Case::Interrupted {
            if unit.position().r() >= passage_row {
                return Err(format!("{id:?} crossed a lost passage"));
            }
            let status = state.redeployment(id).ok_or("lost strategic status")?;
            let blocked = status.blocked_at.ok_or("missing obstruction")?;
            // The first ranks halt at the new boundary. Their full stacks
            // physically block following units, which remain live orders.
            match status.phase {
                RedeploymentPhase::Interrupted if blocked.r() == passage_row => interrupted += 1,
                RedeploymentPhase::Travelling
                    if state
                        .remaining_capacity(blocked, unit.faction())
                        .is_some_and(|free| free.value() == 0) =>
                {
                    waiting += 1
                }
                _ => return Err(format!("unexplained halt for {id:?}: {status:?}")),
            }
        } else if unit.position() == destination {
            arrived += 1;
        } else {
            return Err(format!(
                "{id:?} ended at {:?}, expected {destination:?}",
                unit.position()
            ));
        }
    }
    let backlog = state.active_movement_order_ids().len();
    if backlog != waiting
        || (case == Case::Interrupted && interrupted == 0)
        || state.clock().elapsed().value() != ticks
    {
        return Err(format!(
            "unfinished run: {backlog} active after {ticks} ticks"
        ));
    }
    let outcome = json!({
        "redeployed":strategic_units, "arrived":arrived, "interrupted":interrupted, "closed_cells":closures, "waiting_for_capacity":waiting,
        "peak_active_orders":peak, "ending_active_orders":backlog, "last_active_tick":last_active,
        "ticks_delivered":state.clock().elapsed().value(), "admission_searches":work.movement_searches,
        "admission_nodes":work.movement_nodes_visited, "tick_searches":tick_work.movement_searches,
        "tick_nodes":tick_work.movement_nodes_visited,
        "summary_units":tick_work.command_summary_units,"summary_children":tick_work.command_summary_children
    });
    let timing = json!({
        "admission_ns":statistics(admission), "control_loss_ns":loss_ns,
        "active_ticks_per_second": (active.len() as f64*1e9)/active.iter().sum::<u128>() as f64,
        "supply_ns":state.supply_work_diagnostics().elapsed_nanoseconds,
        "active_tick_ns":statistics(active), "all_tick_ns":statistics(all)
    });
    Ok(super::Trial {
        state,
        timing,
        outcome,
    })
}
