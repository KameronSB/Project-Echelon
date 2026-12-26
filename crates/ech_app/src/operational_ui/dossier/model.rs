//! Read-only selected command/physical unit model. All ratios have explicit
//! denominators. Supply is aggregated over distinct physical consumers.
use super::*;
use ech_sim::{GameState, PersonnelCounts, SupplyAccessReason};
use std::collections::BTreeMap;

/// A line may have no offensive plan, or may be an Army with only child
/// defenders. Never use the whole command roster as a proxy for admission.
pub(super) fn battles(
    game: &GameState,
    source: ech_sim::FrontLineOrderId,
) -> BTreeSet<ech_sim::CombatId> {
    let mut result = BTreeSet::new();
    let children = game
        .army_delegation(source)
        .into_iter()
        .flat_map(|army| army.children.values().copied());
    for id in std::iter::once(source).chain(children) {
        if let Some(defence) = game.defensive_operation(id) {
            result.extend(
                defence
                    .participants
                    .iter()
                    .filter_map(|&unit| game.engagement_for_unit(unit)),
            );
        }
    }
    if let Some(plan) = game.offensive_plan_for_source(source) {
        for lane in game.execution_plans(plan) {
            result.extend(
                lane.execution
                    .participants
                    .iter()
                    .filter(|p| p.status != ech_sim::OffensiveParticipantStatus::Removed)
                    .filter_map(|p| game.engagement_for_unit(p.unit_id)),
            );
        }
    }
    result
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(in crate::operational_ui) struct Stocks {
    pub(in crate::operational_ui) stock: u64,
    pub(in crate::operational_ui) capacity: u64,
    units: usize,
    connected: usize,
    pending: usize,
    demand: u64,
    refill: u64,
    consumed: u64,
}

impl Stocks {
    pub(in crate::operational_ui) fn read(
        state: &GameState,
        physical: impl Iterator<Item = UnitId>,
    ) -> Option<Self> {
        state.supply_config()?;
        let mut totals = Self::default();
        for unit in physical {
            if !state.unit(unit).is_some_and(ech_sim::Unit::is_on_map) {
                continue;
            }
            let status = state.unit_supply_status(unit)?;
            totals.units += 1;
            totals.stock += u64::from(status.stock);
            totals.capacity += u64::from(status.capacity);
            totals.demand += u64::from(status.demand_per_cycle);
            totals.refill += u64::from(status.last_refill);
            totals.consumed += u64::from(status.last_consumed);
            totals.connected += usize::from(status.reason == SupplyAccessReason::Connected);
            totals.pending += usize::from(status.reason == SupplyAccessReason::Pending);
        }
        (totals.units > 0).then_some(totals)
    }
}

#[derive(Default)]
struct TacticalRoles {
    attack: usize,
    support: usize,
    hold: usize,
    reserve: usize,
}

impl TacticalRoles {
    fn note(&mut self, role: ech_sim::OffensiveLocalRole) {
        use ech_sim::OffensiveLocalRole as Role;
        match role {
            Role::Attack => self.attack += 1,
            Role::Support => self.support += 1,
            Role::Hold => self.hold += 1,
            Role::Reserve => self.reserve += 1,
        }
    }

    fn summary(&self) -> String {
        format!(
            "{} attack / {} support / {} hold / {} reserve",
            self.attack, self.support, self.hold, self.reserve
        )
    }

    fn branch_summary(&self) -> String {
        [
            (self.attack, "attack"),
            (self.support, "support"),
            (self.hold, "hold"),
            (self.reserve, "reserve"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, role)| format!("{count} {role}"))
        .collect::<Vec<_>>()
        .join(" / ")
    }
}

fn tactical_branch_name(state: &GameState, id: FormationId) -> String {
    state.oob().formation(id).map_or_else(
        || format!("Formation #{}", id.value()),
        |record| record.technical_label().to_owned(),
    )
}

fn tactical_role(role: ech_sim::OffensiveLocalRole) -> &'static str {
    use ech_sim::OffensiveLocalRole as Role;
    match role {
        Role::Attack => "Attack",
        Role::Support => "Support",
        Role::Hold => "Hold",
        Role::Reserve => "Reserve",
    }
}

fn tactical_reason(reason: ech_sim::OffensiveDecisionReason) -> &'static str {
    use ech_sim::OffensiveDecisionReason as Reason;
    match reason {
        Reason::AwaitingRevision => "Awaiting local review",
        Reason::Favourable => "Favourable local step",
        Reason::FrontageHold => "Commitment ceiling reached",
        Reason::InsufficientEstimatedStrength => "Estimated strength below threshold",
        Reason::InsufficientOrganisation => "Organisation needs recovery",
        Reason::NoLegalTarget => "No legal local target",
        Reason::NoLegalApproach => "No legal approach",
        Reason::ManualOverride => "Player order takes priority",
        Reason::AlreadyEngaged => "Already engaged",
        Reason::ExposedAdvance => "Unsafe exposure",
        Reason::OutsideLocalResponsibility => "Outside assigned responsibility",
        Reason::SourceUnresolved => "Frontline unresolved",
        Reason::FailedContact => "Failed contact; review before reactivation",
        Reason::ObjectiveSatisfied => "Objective reached",
        Reason::Removed => "Participant released",
        Reason::OperationalReserve => "Withheld reserve",
        Reason::FrontageSafety => "Required frontage safety",
        Reason::RejoiningObjective => "Rejoining objective",
    }
}

struct TacticalReadout {
    roles: String,
    branches: String,
}

/// Only the retained point execution is consulted. One pass over its admitted
/// participants provides the whole summary and each effective tactical branch.
fn point_tactics(
    state: &GameState,
    point: &ech_sim::FrontLineObjective,
) -> Option<TacticalReadout> {
    if point.objective.mode != ech_sim::FrontLineObjectiveMode::CaptureAndHold
        || point.phase == ech_sim::FrontLineObjectivePhase::Cleared
    {
        return None;
    }
    let plan = state.offensive_plan(point.offensive_plan?)?;
    if !state.is_tactical_point(plan.id)
        || plan.owner != point.execution_owner
        || plan.source != point.execution_source
        || plan.faction != point.faction
    {
        return None;
    }
    use ech_sim::{OffensiveDecisionReason as Reason, OffensiveParticipantStatus as Status};
    let mut roles = TacticalRoles::default();
    let mut branches = BTreeMap::<FormationId, TacticalRoles>::new();
    let mut failed = 0;
    let mut stalled = 0;
    let mut safety = 0;
    let mut overrides = 0;
    for participant in &plan.execution.participants {
        if participant.status == Status::Removed || point.released.contains(&participant.unit_id) {
            continue;
        }
        let decision = &participant.decision;
        roles.note(decision.role);
        branches
            .entry(participant.responsibility)
            .or_default()
            .note(decision.role);
        failed += usize::from(
            participant.status == Status::Failed || decision.reason == Reason::FailedContact,
        );
        stalled += usize::from(participant.status == Status::Stalled);
        overrides += usize::from(participant.status == Status::ManualOverride);
        safety += usize::from(
            plan.execution
                .safety
                .holds
                .contains_key(&participant.unit_id)
                || matches!(
                    decision.reason,
                    Reason::FrontageSafety | Reason::ExposedAdvance
                ),
        );
    }
    if branches.is_empty() {
        return None;
    }
    const DISPLAY_BRANCHES: usize = 3;
    let mut details = branches
        .iter()
        .take(DISPLAY_BRANCHES)
        .map(|(&id, counts)| {
            format!(
                "{}: {}",
                tactical_branch_name(state, id),
                counts.branch_summary()
            )
        })
        .collect::<Vec<_>>();
    if branches.len() > DISPLAY_BRANCHES {
        details.push(format!(
            "+ {} more branches",
            branches.len() - DISPLAY_BRANCHES
        ));
    }
    Some(TacticalReadout {
        roles: format!(
            "Last reviewed: {}\n{} stalled / {} failed / {} safety holds / {} manual",
            roles.summary(),
            stalled,
            failed,
            safety,
            overrides,
        ),
        branches: details.join("\n"),
    })
}

#[derive(Default)]
pub(super) struct Sheet {
    pub(super) fire_policy: Option<FireSupportPolicy>,
    pub(super) title: String,
    pub(super) heading: String,
    pub(super) leader: String,
    pub(super) brief: String,
    pub(super) readings: [Option<u16>; 3],
    pub(super) action: Option<&'static str>,
    pub(super) rows: Vec<(&'static str, String)>,
    pub(super) responsibilities: Vec<responsibility::Row>,
    pub(super) links: Vec<(OperationLink, String)>,
}

impl Sheet {
    pub(super) fn row(&mut self, label: &'static str, value: impl Into<String>) {
        self.rows.push((label, value.into()));
    }

    fn personnel(&mut self, staff: Option<(PersonnelCounts, PersonnelCounts, usize)>) {
        let Some((actual, authorised, containers)) = staff else {
            self.row("Personnel", "Staffing records unavailable");
            return;
        };
        let shortage = actual.deficit(authorised);
        for (name, current, total, missing) in [
            (
                "Regulars",
                actual.regular,
                authorised.regular,
                shortage.regular,
            ),
            ("NCOs", actual.ncos, authorised.ncos, shortage.ncos),
            (
                "Officers",
                actual.officers,
                authorised.officers,
                shortage.officers,
            ),
        ] {
            let state = if missing == 0 {
                "Fully staffed".to_owned()
            } else {
                format!("Short by {missing}")
            };
            self.row(
                name,
                format!("{current} actual  /  {total} authorised\n{state}"),
            );
        }
        self.row(
            "Accounting",
            format!("{containers} physical personnel records. Each HQ counts once."),
        );
    }

    fn logistics(
        &mut self,
        state: &GameState,
        supply: Option<Stocks>,
        owner: Option<ech_sim::CountryId>,
    ) {
        if let Some(supply) = supply {
            self.row(
                "Stock held",
                format!(
                    "{} / {} across {} units",
                    supply.stock, supply.capacity, supply.units
                ),
            );
            self.row(
                "Connection",
                format!(
                    "{} connected  ·  {} pending\n{} without access",
                    supply.connected,
                    supply.pending,
                    supply.units - supply.connected - supply.pending
                ),
            );
            self.row("Demand", format!("{} per supply cycle", supply.demand));
            if state.supply_state().completed_cycles() == 0 {
                self.row("Distribution", "First delivery pending");
            } else {
                self.row(
                    "Last cycle",
                    format!("{} received  ·  {} used", supply.refill, supply.consumed),
                );
            }
        } else {
            self.row("Stock held", "Unit stock unavailable");
        }
        if state.national_supply_enabled() {
            if let Some(country) = owner.and_then(|owner| state.country(owner)) {
                self.row(
                    "National reserve",
                    format!("{} points", country.national_supply),
                );
                self.row(
                    "National delivery",
                    format!("{} issued since the start", country.delivered_supply()),
                );
            } else {
                self.row("National reserve", "Outside your account");
            }
        } else {
            self.row("National reserve", "National funding unavailable");
        }
    }

    pub(super) fn formation(
        sim: &SimulationResource,
        summary: &FormationSummary,
        tab: Page,
        front_action: bool,
    ) -> Option<Self> {
        let state = sim.state();
        let id = summary.formation;
        let record = state.oob().formation(id)?;
        let owned = sim.can_command_faction(record.faction());
        let account = sim
            .strategic_country()
            .filter(|owner| state.command_formation_country(id) == Some(*owner));
        let marker = crate::military::symbol(record.kind());
        let leader = if !owned {
            "Outside your command".to_owned()
        } else if let Some(commander) = state.commander_for_formation(id) {
            format!("{} {}", commander.rank.label(), commander.name)
        } else if state.named_commanders_enabled() {
            "Commander vacant".to_owned()
        } else {
            "Commander unavailable".to_owned()
        };
        let leader = if account.is_some() {
            format!("{leader}  /  {}", crate::military::policy(state, id))
        } else {
            leader
        };
        let supply = owned.then_some(summary.supply).flatten();
        let mut result = Self {
            title: summary.label.clone(),
            heading: format!(
                "{marker}   /   #F{}   /   {} direct reports  ·  {} Bn",
                id.value(),
                summary.children.len(),
                summary.effective_battalions
            ),
            leader,
            readings: [
                (summary.readiness.maximum_personnel > 0)
                    .then_some(summary.readiness.personnel_strength_bps),
                (summary.maximum_organisation > 0).then_some(summary.readiness.organisation_bps),
                stock_fraction(supply),
            ],
            ..default()
        };
        if !owned || tab == Page::Equipment {
            return Some(result);
        }
        let line = state.front_line_order_for_formation(id);
        let status = order_status(state, id);
        if matches!(tab, Page::Overview | Page::Command) {
            for action in crate::personnel_ui::CommandShortcut::choices(sim, id)
                .into_iter()
                .flatten()
            {
                result
                    .links
                    .push((OperationLink::Command(action), action.label().into()));
            }
        }
        if tab == Page::Intelligence {
            // Commander observation consumes only retained reports. Even the
            // ordinary frontline participation preview is unnecessary here.
            result.leader = format!("Intent   ·   {status}");
            return Some(result);
        }
        let outside = state.reinforcement_front(id);
        let join =
            outside.map(|source| state.preview_front_line_join(record.faction(), source, id));
        if front_action
            && !sim.encounter_finished()
            && matches!(tab, Page::Overview | Page::Operations)
        {
            result.action = if let Some(join) = &join {
                join.is_ok().then_some("Join frontline")
            } else if line.is_some() {
                Some("Inspect frontline")
            } else if crate::frontline::formation_is_eligible(record) {
                Some("Draw frontline")
            } else {
                None
            };
        }
        if matches!(tab, Page::Overview | Page::Operations | Page::Command)
            && let Some(parent) = state.oob().effective_parent(id, state.clock().elapsed())
            && let Some(front) = state.front_line_order_for_formation(parent.id())
        {
            if let Some(join) = join {
                result.row("Assigned to", parent.technical_label());
                result.row("Current orders", match join {
                    Ok(_) => "Outside this frontline. Joining assigns frontage only. Existing plan rosters stay fixed.",
                    Err(ech_sim::FrontLineRejection::ParticipationRequiresCorps) =>
                        "No Army sector. Use Organise to review joining the existing operation.",
                    Err(ech_sim::FrontLineRejection::ConflictingResponsibility) =>
                        "Outside this frontline. Finish conflicting duties or release reserve responsibility first.",
                    Err(_) => "Outside this frontline. No eligible manoeuvre group is available.",
                });
            } else if front.participating_formations().contains(&id) {
                result.row(
                    "Frontline",
                    format!("Assigned under {}", parent.technical_label()),
                );
                if let Some(plan) = state.offensive_plan_for_source(front.id()) {
                    let count = state
                        .execution_plans(plan)
                        .into_iter()
                        .map(|lane| {
                            lane.execution
                                .participants
                                .iter()
                                .filter(|p| {
                                    p.status != ech_sim::OffensiveParticipantStatus::Removed
                                        && state
                                            .unit(p.unit_id)
                                            .is_some_and(ech_sim::Unit::is_on_map)
                                        && (lane.owner == id || p.responsibility == id)
                                })
                                .count()
                        })
                        .sum::<usize>();
                    result.row(
                        "Offensive",
                        if count == 0
                            && plan.execution.phase == ech_sim::OffensiveExecutionPhase::Planned
                        {
                            "Planned. Awaiting execution.".to_owned()
                        } else {
                            format!("{count} Bn in the current plan roster")
                        },
                    );
                }
            }
        }
        if account.is_some()
            && matches!(tab, Page::Overview | Page::Operations | Page::Command)
            && (line.is_some()
                || state.operation_source_for(id).is_some_and(|source| {
                    state
                        .front_line_order(source)
                        .is_some_and(|front| front.participating_formations().contains(&id))
                }))
            && state
                .effective_operational_manoeuvre_battalion_ids(id)
                .iter()
                .any(|&unit| state.relocation_owner(unit).is_some())
        {
            let action = if crate::personnel_ui::resume_frontline_source(state, id).is_some() {
                "Organise → Resume frontage reviews the release of the retained march."
            } else {
                "Organise → Review blocking march opens its owner. Cancel move there to release the hold."
            };
            result.row(
                "Deployment held",
                format!("Members have a retained march or assembly hold. {action}"),
            );
        }
        if account.is_some() && matches!(tab, Page::Operations | Page::Command) {
            result.row(
                "Participation",
                crate::personnel_ui::operation_brief(state, id),
            );
        }
        match tab {
            Page::Overview => {
                let counts = state.battalion_composition(id);
                // Read the incremental composition index once. This is a
                // roster summary, not a forecast of available contributions.
                let mut anti_tank = 0;
                let mut engineers = 0;
                let mut anti_air = 0;
                let mix = ech_sim::BattalionType::ALL
                    .into_iter()
                    .zip(counts)
                    .filter(|(_, count)| *count > 0)
                    .map(|(kind, count)| {
                        if let Some(def) = kind.support() {
                            if def.anti_tank > 0 {
                                anti_tank += count;
                            }
                            if def.engineering > 0 {
                                engineers += count;
                            }
                            if def.air_defence > 0 {
                                anti_air += count;
                            }
                        }
                        format!("{count} × {}", kind.definition().label)
                    })
                    .collect::<Vec<_>>();
                if anti_tank + engineers + anti_air > 0 {
                    result.row("Specialists", format!("AT {anti_tank} · Engineers {engineers} · AA {anti_air}\nAir combat unavailable"));
                }
                result.row(
                    "Effective Battalions",
                    if mix.is_empty() {
                        "No on-map Battalions".to_owned()
                    } else {
                        mix.join("\n")
                    },
                );
                if summary.blocked_units > 0 {
                    let remedy = if state.formation_relocation(id).is_some_and(|plan| {
                        plan.participants
                            .iter()
                            .any(|p| state.relocation_owner(p.unit_id) == Some(plan.id))
                    }) {
                        "Open Relocate to inspect the march."
                    } else {
                        "Open Operations to check current duties."
                    };
                    result.row(
                        "Needs orders",
                        format!("{} blocked. {remedy}", summary.blocked_units),
                    );
                } else if let Some(reserve) = state.reserve_formation(id) {
                    result.row(
                        "Reserve duty",
                        format!(
                            "Held by {} · moving may release this duty",
                            unit_inspector::formation_label(state, Some(reserve.owner))
                        ),
                    );
                }
                if !result.rows.iter().any(|(label, _)| *label == "Assigned to") {
                    result.relationship(state, id);
                }
                let hq = summary.hq.map_or_else(
                    || headquarters(state, summary, false),
                    |(id, _, _)| format!("HQ · {}", hq_duty(state, id)),
                );
                result.brief = format!("{hq}   /   {status}");
                if let Some((id, position, _)) = summary.hq {
                    let location = format!("({}, {})", position.q(), position.r());
                    let detail = if account.is_some()
                        && let Some(staff) = state.unit_personnel_status(id)
                    {
                        format!(
                            "{location}  ·  {} / {} staff",
                            staff.actual.total(),
                            staff.authorised.total()
                        )
                    } else {
                        location
                    };
                    result.row("Headquarters", detail);
                }
                result.row(
                    "Battalions",
                    format!(
                        "{} engaged  ·  {} moving\n{} idle  ·  {} blocked",
                        summary.engaged_units,
                        summary.moving_units,
                        summary.idle_units,
                        summary.blocked_units
                    ),
                );
                if let Some(s) = supply {
                    result.row(
                        "Supply",
                        if s.pending > 0 {
                            format!("{} connected  ·  {} pending", s.connected, s.pending)
                        } else {
                            format!("{} / {} units connected", s.connected, s.units)
                        },
                    );
                }
                if let Some(bg) = state.battle_group_for_host(id) {
                    result.row(
                        "Battle group",
                        format!("{}  ·  {} loans", bg.name, bg.loans.len()),
                    );
                }
            }
            Page::Operations => {
                let mut tactics = None;
                result.heading = format!(
                    "{marker}  /  {} direct reports  ·  {} Bn",
                    summary.children.len(),
                    summary.effective_battalions
                );
                result.row("Orders", status);
                if let Some(line) = line {
                    let plan = state.offensive_plan_for_source(line.id());
                    let progress = plan.and_then(|p| state.operational_progress(p.id));
                    responsibility::describe(&mut result, state, line.id(), progress.as_ref());
                    if let Some((plan, progress)) = plan.zip(progress.as_ref()) {
                        result.brief = format!(
                            "{}  ·  {}  ·  {} / {} targets held\n{}",
                            responsibility::assessment(progress),
                            progress.reason.label(),
                            progress.held,
                            progress.objectives,
                            crate::offensive::progress_guidance(state, plan, progress)
                        );
                        if !progress.secondary.is_empty() {
                            result
                                .brief
                                .push_str("\nPrimary sectors only · amber marks closed contacts.");
                        }
                        result.row(
                            "Execution",
                            crate::offensive::progress_evidence(plan, progress),
                        );
                        result
                            .links
                            .push((OperationLink::Plan(line.id()), "Plan controls".into()));
                        let lanes = state.execution_plans(plan);
                        let mut contacts = BTreeSet::new();
                        for lane in lanes {
                            contacts.extend(lane.execution.failed_contacts.iter().copied());
                        }
                        if let Some(contact) = contacts.first() {
                            result.row(
                                "Failed contacts",
                                format!(
                                    "{} retained · first at ({}, {})",
                                    contacts.len(),
                                    contact.q(),
                                    contact.r()
                                ),
                            );
                        }
                        if progress.routes > 0
                            || progress.no_approach > 0
                            || progress.capacity_blocks > 0
                        {
                            result.row(
                                "Routes",
                                format!(
                                    "{} active · {} capacity blocks\n{} without a legal approach",
                                    progress.routes, progress.capacity_blocks, progress.no_approach
                                ),
                            );
                        }
                        if let (Some(a), Some(b)) =
                            (plan.objective_cells.first(), plan.objective_cells.last())
                        {
                            result.row(
                                "Objective",
                                format!("({}, {}) to ({}, {})", a.q(), a.r(), b.q(), b.r()),
                            );
                        }
                    } else if let Some(defence) = state.defensive_operation(line.id())
                        && state.army_delegation(line.id()).is_none()
                    {
                        result.brief = responsibility::defence(defence);
                    }
                    let active = battles(state, line.id());
                    if let Some(battle) = active.first().and_then(|&id| state.combat(id)) {
                        let target = battle.target();
                        result.links.push((
                            OperationLink::Battle(battle.id()),
                            format!("Battle ({}, {})", target.q(), target.r()),
                        ));
                        if active.len() > 1 {
                            result.row(
                                "Battles",
                                format!(
                                    "{} active battles · select other markers on the map",
                                    active.len()
                                ),
                            );
                        }
                    }
                    if state.army_delegation(line.id()).is_some()
                        || state
                            .oob()
                            .effective_children(id, state.clock().elapsed())
                            .into_iter()
                            .any(|child| {
                                state
                                    .reserve_formation(child.id())
                                    .is_some_and(|reserve| reserve.owner == id)
                            })
                    {
                        result
                            .links
                            .push((OperationLink::Reserves(line.id()), "Reserves".into()));
                    }
                    if let Some(point) = state.objective_for_source(line.id()) {
                        let target_row = result.rows.len();
                        result.row(
                            "Target",
                            format!(
                                "({}, {}) | {}\n{} holders / {} required",
                                point.objective.target.q(),
                                point.objective.target.r(),
                                crate::frontline_objective::objective_status(state, point),
                                point.holders.len(),
                                point.objective.minimum_holders,
                            ),
                        );
                        tactics = point_tactics(state, point).map(|tactics| (target_row, tactics));
                    }
                }
                if account.is_some()
                    && state.commander_policy(id).mode != ech_sim::CommanderMode::Manual
                    && let Some(decision) = state.commander_decision(id)
                {
                    result.row(
                        "Commander",
                        format!(
                            "{} · {}\n{} · tick {}",
                            decision.outcome, decision.action, decision.reason, decision.tick
                        ),
                    );
                }
                if let Some(s) = state.operational_summary(id) {
                    result.row(
                        "Power",
                        format!("{} ready   /   {} total", s.ready_power, s.power),
                    );
                    if line.is_none_or(|order| state.army_delegation(order.id()).is_none()) {
                        result.row(
                            "Frontage",
                            format!(
                                "{} windows  ·  {} critical gaps",
                                s.frontage, s.critical_gaps
                            ),
                        );
                    }
                }
                result.row(
                    "Battalions",
                    format!(
                        "{} idle  ·  {} engaged\n{} moving  ·  {} blocked",
                        summary.idle_units,
                        summary.engaged_units,
                        summary.moving_units,
                        summary.blocked_units
                    ),
                );
                result.row(
                    "Readiness",
                    format!(
                        "{} routed  ·  {} defeated",
                        summary.readiness.routed_count, summary.readiness.defeated_count
                    ),
                );
                if let Some(reserve) = state.reserve_formation(id) {
                    result.row(
                        "Reserve duty",
                        format!(
                            "Held by {} · {} of {} battalions committed",
                            unit_inspector::formation_label(state, Some(reserve.owner)),
                            reserve.committed.len(),
                            reserve.participants.len()
                        ),
                    );
                }
                // The retained sheet exposes exactly ROWS widgets. Insert
                // tactical detail near its target, using existing row capacity
                // before combining text in a single scrollable row.
                result.rows.truncate(ROWS);
                let free = ROWS.saturating_sub(result.rows.len());
                if let Some((target, tactics)) = tactics
                    && target < result.rows.len()
                {
                    if free == 0 {
                        result.rows[target].1.push_str(&format!(
                            "\nTactical review: {}\nBranches\n{}",
                            tactics.roles, tactics.branches
                        ));
                    } else if free == 1 {
                        result.rows.insert(
                            target + 1,
                            (
                                "Tactical review",
                                format!("{}\nBranches\n{}", tactics.roles, tactics.branches),
                            ),
                        );
                    } else {
                        result
                            .rows
                            .insert(target + 1, ("Tactical review", tactics.roles));
                        result
                            .rows
                            .insert(target + 2, ("Tactical branches", tactics.branches));
                    }
                }
            }
            Page::Personnel => result.personnel(
                account
                    .and_then(|_| state.formation_personnel_summary(id))
                    .map(|s| (s.actual, s.authorised, s.containers)),
            ),
            Page::Logistics => result.logistics(state, supply, account),
            Page::Command => {
                result.row(
                    "Headquarters",
                    headquarters(state, summary, account.is_some()),
                );
                result.row(
                    "Reports to",
                    state
                        .oob()
                        .effective_parent(id, state.clock().elapsed())
                        .map_or("Independent", ech_sim::FormationRecord::technical_label),
                );
                result.row(
                    "Organic parent",
                    summary
                        .administrative_parent
                        .as_deref()
                        .unwrap_or("Independent"),
                );
                result.row(
                    "Attached to",
                    if summary.administrative_parent.is_some()
                        && state
                            .oob()
                            .effective_parent(id, state.clock().elapsed())
                            .is_none()
                    {
                        "Operationally independent"
                    } else {
                        summary
                            .operational_parent
                            .as_deref()
                            .unwrap_or("No override")
                    },
                );
                result.row(
                    "HQ host",
                    summary.command_host.as_deref().unwrap_or("No host"),
                );
                result.row("Direct reports", brief(&summary.children));
                result.row("Attached", brief(&summary.attached));
                result.row("Detached", brief(&summary.detached));
            }
            Page::Advanced | Page::Intelligence | Page::Equipment => {}
        }
        Some(result)
    }

    fn specialist(&mut self, state: &GameState, id: UnitId, def: &ech_sim::SupportDefinition) {
        let Some(status) = state.support_status(id) else {
            return;
        };
        let deadline = if status.until > state.clock().elapsed().value() {
            format!(" until tick {}", status.until)
        } else {
            String::new()
        };
        let gear = if def.engineering > 0 { "Sets" } else { "Guns" };
        let crew = state
            .unit_personnel_status(id)
            .map_or_else(String::new, |s| {
                format!(" · Crew {}/{}", s.actual.total(), s.authorised.total())
            });
        let (role, rating, note) = if def.air_defence > 0 {
            (
                "Air defence",
                def.air_defence,
                "Future air combat only. Ground movement and self-defence are active.",
            )
        } else if def.anti_tank > 0 {
            (
                "Anti-tank",
                def.anti_tank,
                "Reduces armour power within one hex of the battle. No bonus against infantry.",
            )
        } else {
            (
                "Engineering",
                def.engineering,
                "Share a hex for a river crossing. Stand nearby for prepared defence.",
            )
        };
        self.brief = format!(
            "{:?}{deadline} · {role} {}/{}\n{gear} {}/{}{crew}",
            status.phase,
            status.capacity,
            rating,
            status.operational_equipment,
            def.authorised_equipment
        );
        self.row(role, note);
        if let Some(reason) = status.unavailable {
            self.row("Unavailable", reason);
        }
        if state.has_player_order(id) {
            self.row(
                "Manual order",
                "Resume plan releases the hold and clears remaining waypoints.",
            );
        }
        self.row(
            "Support for",
            status
                .assignment
                .and_then(|command| state.oob().formation(command))
                .map_or(
                    "Unassigned. Ctrl-right-click a friendly HQ to review a loan.",
                    |f| f.technical_label(),
                ),
        );
        if def.engineering > 0 {
            self.row(
                "Local recipient",
                state.engineering_recipient(id).map_or_else(
                    || "No eligible Battalion nearby".to_owned(),
                    |recipient| format!("U{}", recipient.value()),
                ),
            );
        }
        self.row(
            "Readiness",
            format!(
                "Deploy {} ticks · Recover {} ticks · {} duties completed",
                def.deployment_ticks, def.recovery_ticks, status.duties
            ),
        );
    }

    pub(super) fn unit(sim: &SimulationResource, id: UnitId, tab: Page) -> Option<Self> {
        let state = sim.state();
        let unit = state.unit(id)?;
        let owned = sim.can_command_faction(unit.faction());
        let account = sim
            .strategic_country()
            .filter(|owner| state.unit_country(id) == Some(*owner));
        let supply = owned
            .then(|| Stocks::read(state, std::iter::once(id)))
            .flatten();
        let grade = if unit.role() == ech_sim::UnitRole::Headquarters {
            let kind = state.oob().hq_formation_for_unit(id).map(|f| f.kind());
            format!(
                "Physical HQ  {}",
                kind.map(crate::military::symbol).unwrap_or("")
            )
        } else {
            format!(
                "{} {} {}",
                crate::military::symbol(ech_sim::FormationKind::BattalionFormation),
                crate::military::role(unit),
                unit.battalion_definition().map_or("Battalion", |p| p.label)
            )
        };
        let country = state
            .unit_country(id)
            .and_then(|owner| state.country(owner))
            .map_or("Country unavailable", |country| country.name.as_str());
        let mut result = Self {
            title: unit.technical_label().to_owned(),
            heading: format!(
                "{grade}   /   #U{}   /   Side {}   ·   {country}",
                id.value(),
                unit.faction()
            ),
            leader: if !unit.is_on_map() {
                "Off map".into()
            } else {
                format!(
                    "Position  ({}, {})",
                    unit.position().q(),
                    unit.position().r()
                )
            },
            readings: [
                (unit.maximum_strength().value() > 0).then(|| {
                    ratio_basis_points(unit.strength().value(), unit.maximum_strength().value())
                }),
                (unit.maximum_organisation().value() > 0).then(|| {
                    ratio_basis_points(
                        unit.organisation().value(),
                        unit.maximum_organisation().value(),
                    )
                }),
                stock_fraction(supply),
            ],
            ..default()
        };
        if !owned {
            return Some(result);
        }
        match tab {
            Page::Command | Page::Operations => {
                if let Some(duty) = state.unit_duty(id) {
                    if tab == Page::Command {
                        result.unit_command(state, id, &duty);
                    } else {
                        result.unit_orders(state, id, &duty);
                        result.rows.truncate(ROWS);
                    }
                } else {
                    result.row("Duty", "Unit assignment unavailable");
                }
            }
            Page::Personnel => {
                result.personnel(
                    account
                        .and_then(|_| state.unit_personnel_status(id))
                        .map(|s| (s.actual, s.authorised, 1)),
                );
                if let Some(status) = account.and_then(|_| state.unit_personnel_status(id)) {
                    result.row(
                        "Replacements",
                        if status.replacements_enabled {
                            "Enabled"
                        } else {
                            "Disabled"
                        },
                    );
                    result.row(
                        "Losses",
                        format!(
                            "{} regulars  ·  {} NCOs  ·  {} officers",
                            status.losses.regular, status.losses.ncos, status.losses.officers
                        ),
                    );
                }
            }
            Page::Logistics => {
                result.logistics(state, supply, account);
                if let Some(stock) = state.unit_supply_status(id) {
                    result.row("Access", stock.reason.label());
                }
            }
            Page::Overview => {
                if unit.is_on_map()
                    && (account.is_some() || !state.uses_explicit_countries())
                    && let Some(def) = unit
                        .battalion_type()
                        .and_then(ech_sim::BattalionType::support)
                {
                    result.specialist(state, id, def);
                }
                if let Some(definition) = crate::artillery_ui::controlled_guns(sim, id)
                    && let Some(status) = state.artillery_status(id)
                {
                    use ech_sim::ArtilleryPhase::*;
                    let readiness = match status.phase {
                        Moving => "Moving",
                        Deploying => "Deploying",
                        Ready => "Ready",
                        Supporting => "Supporting",
                        Recovering => "Recovering",
                    };
                    let deadline = if status.until > state.clock().elapsed().value() {
                        format!(" until tick {}", status.until)
                    } else {
                        String::new()
                    };
                    result.fire_policy = Some(status.policy);
                    let crew = account
                        .and_then(|_| state.unit_personnel_status(id))
                        .map_or_else(String::new, |s| {
                            format!("  |  Crew {}/{}", s.actual.total(), s.authorised.total())
                        });
                    result.brief = format!(
                        "{readiness}{deadline} · {}{}\nGuns {}/{} · Ammo {}/{} · {} m",
                        fire_label(status.policy),
                        crew,
                        status.operational_guns,
                        definition.authorised_guns,
                        status.ammunition,
                        definition.ammunition_capacity,
                        definition.range_metres
                    );
                    let assignment = status
                        .assignment
                        .and_then(|formation| state.oob().formation(formation))
                        .map_or("Unassigned", |command| command.technical_label());
                    result.row(
                        "Supporting",
                        status.combat.map_or_else(
                            || assignment.to_owned(),
                            |battle| format!("{assignment} · Battle {battle}"),
                        ),
                    );
                    if let Some(battle) = state.artillery_target(id) {
                        result.row(
                            "Fire order",
                            format!("Battle {battle} | Choose any fire policy to release."),
                        );
                    } else {
                        result.row("Indirect fire", "Right-click a gold battle marker within range. Attack orders direct combat.");
                    }
                    if let Some(reason) = status
                        .unavailable
                        .or_else(|| status.assignment.is_none().then_some("No eligible command"))
                    {
                        result.row("Unavailable", reason);
                    }
                    result.row(
                        "Batteries",
                        format!(
                            "{} × {} guns · Firepower {}",
                            definition.batteries, definition.guns_per_battery, definition.firepower
                        ),
                    );
                    result.row(
                        "Ammunition",
                        format!(
                            "{} per round · {} rounds fired",
                            definition.ammunition_per_pulse, status.pulses
                        ),
                    );
                    result.row(
                        "Readiness",
                        format!(
                            "Deploy {} ticks · Recover {} ticks",
                            definition.deployment_ticks, definition.recovery_ticks
                        ),
                    );
                    result.row("Fire support", "The amber line shows maximum range. Ctrl-right-click an HQ to request a temporary assignment.");
                }
                if let Some(profile) = unit.battalion_definition() {
                    result.row("Role", profile.purpose);
                    let staff = account
                        .and_then(|_| state.unit_personnel_status(id))
                        .map_or_else(
                            || format!("{} at establishment", profile.personnel.total()),
                            |status| {
                                format!(
                                    "{} / {} personnel",
                                    status.actual.total(),
                                    status.authorised.total()
                                )
                            },
                        );
                    result.row("Personnel", staff);
                    let [plains, hills, mountains] = profile.movement_ticks;
                    result.row("Base travel", format!(
                        "Plains {plains} · Hills {hills} · Mountains {mountains} ticks per hex before climbs or crossings"
                    ));
                    result.row(
                        "Supply demand",
                        format!("{}% of standard", profile.supply_percent),
                    );
                    result.row(
                        "Full strength",
                        format!(
                            "Attack {} · Defence {} including {}% protection · Max organisation {}",
                            profile.attack,
                            profile.protected_defence(),
                            profile.protection_percent,
                            profile.max_organisation
                        ),
                    );
                    let [plains, hills, mountains] = profile.attack_percent;
                    result.row(
                        "Terrain attack",
                        format!("Plains {plains}% · Hills {hills}% · Mountains {mountains}%"),
                    );
                    if profile.observation_radius > 0 {
                        result.row("Reconnaissance", format!(
                            "Halt a ready scout near its Corps front, free of reserve or other duties. It can screen up to {} hexes for Corps and Army reports.",
                            profile.observation_radius
                        ));
                    }
                }
                if let Some(duty) = state.unit_duty(id) {
                    if let Some(leaf) = state.oob().battalion_formation_for_unit(id) {
                        result.relationship(state, leaf.id());
                    } else if let Some(owner) = state.oob().hq_formation_for_unit(id) {
                        result.row(
                            "Physical HQ for",
                            format!(
                                "{}  {}",
                                crate::military::symbol(owner.kind()),
                                owner.technical_label()
                            ),
                        );
                    }
                    result.row("Current duty", duty.role.label());
                    result.row("Execution", duty.execution.label());
                    result.row("Situation", duty.reason);
                }
                if let Some(status) = state.unit_supply_status(id) {
                    result.row(
                        "Supply",
                        format!(
                            "{} / {}  ·  {}",
                            status.stock,
                            status.capacity,
                            status.reason.label()
                        ),
                    );
                }
            }
            Page::Advanced | Page::Intelligence | Page::Equipment => {}
        }
        Some(result)
    }

    /// Command membership and operational duty are separate facts. In
    /// particular an idle organic Battalion is still part of its Regiment.
    fn relationship(&mut self, state: &GameState, id: FormationId) {
        let oob = state.oob();
        let reports = oob.effective_parent(id, state.clock().elapsed());
        let label = |r: &ech_sim::FormationRecord| {
            format!(
                "{}  {}",
                crate::military::symbol(r.kind()),
                r.technical_label()
            )
        };
        self.row(
            "Reports to",
            reports.map_or_else(|| "Independent".to_owned(), label),
        );
        if let Some(home) = oob.administrative_parent(id)
            && reports.is_none_or(|r| r.id() != home.id())
        {
            if home.is_active() {
                self.row("Organic parent", label(home));
            } else {
                self.row("Former command", format!("{} · disbanded", label(home)));
            }
        }
    }

    fn unit_orders(&mut self, state: &GameState, unit: UnitId, duty: &ech_sim::UnitDuty) {
        self.row("Role", duty.role.label());
        self.row("Execution", duty.execution.label());
        if let Some(record) = state.unit(unit).filter(|u| u.is_on_map()) {
            let here = record.position();
            self.row("Position", format!("({}, {})", here.q(), here.r()));
        }
        self.row(
            "Destination",
            duty.destination.map_or_else(
                || "None assigned".into(),
                |cell| format!("({}, {})", cell.q(), cell.r()),
            ),
        );
        self.row("Situation", duty.reason.as_str());
        let route = state.order(unit).filter(|o| o.status().is_active());
        self.row(
            "Route",
            route.map_or_else(
                || "No active movement route".into(),
                |order| {
                    let source = unit_inspector::movement_source_label(order.source());
                    if let Some(leg) = order.active_route()
                        && let Some(next) = leg.next_coordinate()
                    {
                        format!(
                            "{source} · next ({}, {}) · {} edges left",
                            next.q(),
                            next.r(),
                            leg.remaining_path().len().saturating_sub(1)
                        )
                    } else {
                        format!("{source} · {:?} · no active leg", order.status())
                    }
                },
            ),
        );
        if let Some([plains, hills, mountains]) = route.and_then(|order| order.march_pace()) {
            self.row("Column pace", format!(
                "Plains {plains} · Hills {hills} · Mountains {mountains} base ticks. The slowest member limits the column before transport modifiers."
            ));
        }
        if let Some(plan) = duty.offensive.and_then(|id| state.offensive_plan(id))
            && state.is_tactical_point(plan.id)
            && state
                .unit(unit)
                .is_some_and(|record| record.faction() == plan.faction)
            && let Some(participant) = plan.execution.participants.iter().find(|p| {
                p.unit_id == unit && p.status != ech_sim::OffensiveParticipantStatus::Removed
            })
        {
            self.row(
                "Tactical branch",
                tactical_branch_name(state, participant.responsibility),
            );
            let decision = &participant.decision;
            let mut detail = format!(
                "{} | {}",
                tactical_role(decision.role),
                tactical_reason(decision.reason)
            );
            if let Some(target) = decision.target {
                detail.push_str(&format!("\nLocal target ({}, {})", target.q(), target.r()));
            }
            self.row("Tactical review", detail);
        }
        if let Some(front) = duty.frontage {
            self.row(
                "Frontline",
                unit_inspector::formation_label(state, Some(front.owner)),
            );
            self.row(
                "Sector",
                unit_inspector::formation_label(state, front.sector),
            );
            self.row(
                "Frontage slot",
                front.target.map_or_else(
                    || front.status.label().to_owned(),
                    |cell| format!("({}, {}) · {}", cell.q(), cell.r(), front.status.label()),
                ),
            );
        }
        self.row(
            "Commitment",
            if duty.committed {
                "Committed to current task"
            } else {
                "No active commitment"
            },
        );
        self.row(
            "Player orders",
            if duty.manual_protected {
                "Protected"
            } else {
                "No override"
            },
        );
        if duty.role == ech_sim::UnitDutyRole::Reserve {
            self.row(
                "Reserve owner",
                unit_inspector::formation_label(state, duty.reserve_owner),
            );
            self.row(
                "Reserve unit",
                unit_inspector::formation_label(state, duty.reserve_formation),
            );
        }
    }

    fn unit_command(&mut self, state: &GameState, unit: UnitId, duty: &ech_sim::UnitDuty) {
        let node = unit_inspector::represented_formation(state, unit);
        let parent = node.and_then(|id| state.oob().administrative_parent(id));
        let assignment = node.and_then(|id| {
            state
                .oob()
                .active_operational_assignment(id, state.clock().elapsed())
        });
        let chain = unit_inspector::command_chain(state, unit);
        self.row(
            "Controller",
            unit_inspector::formation_label(state, duty.controller),
        );
        self.row(
            "Organic parent",
            parent.map_or("Independent", ech_sim::FormationRecord::technical_label),
        );
        if let Some(leaf) = state.oob().battalion_formation_for_unit(unit) {
            let superior = state
                .oob()
                .effective_parent(leaf.id(), state.clock().elapsed());
            self.row(
                "Reports to",
                superior.map_or("Independent", ech_sim::FormationRecord::technical_label),
            );
            self.row(
                "Participation",
                crate::personnel_ui::operation_brief(state, leaf.id()),
            );
        }
        if let Some(assignment) = assignment {
            self.row(
                "Attached to",
                unit_inspector::formation_label(state, Some(assignment.operational_parent)),
            );
        }
        if duty.role == ech_sim::UnitDutyRole::Headquarters {
            let supported = duty
                .headquarters_formations
                .iter()
                .map(|id| unit_inspector::formation_label(state, Some(*id)))
                .collect::<Vec<_>>();
            self.row("Supports", brief(&supported));
        }
        self.row(
            "Command line",
            if chain.is_empty() {
                "Independent unit".to_owned()
            } else {
                chain.join("\n")
            },
        );
    }
}

fn stock_fraction(stock: Option<Stocks>) -> Option<u16> {
    let s = stock?;
    Some((s.stock * 10_000).checked_div(s.capacity)?.min(10_000) as u16)
}

/// Army orders own delegation, while only their Corps own line staffing.
/// The passive audit reads committed sectors and never runs a projection.
pub(in crate::operational_ui) fn delegated_rows(
    state: &GameState,
    source: ech_sim::FrontLineOrderId,
) -> Vec<(&'static str, String)> {
    use ech_sim::ArmyFrontageStatus as Status;
    let Some(army) = state.army_delegation(source) else {
        return Vec::new();
    };
    let mut rows = vec![(
        "Delegation",
        format!(
            "{} Corps  ·  {} child objectives",
            army.children.len(),
            army.child_objectives.len()
        ),
    )];
    let Some(audit) = state.army_frontage_audit(source) else {
        rows.push(("Sectors", "Responsibility unavailable".to_owned()));
        return rows;
    };
    let status = match audit.status {
        Status::ProjectionPending => Some("Pending sector update"),
        Status::Unresolved => Some("Unresolved frontline"),
        Status::MultiComponent => Some("No supported primary partition. Review separate fronts."),
        Status::DelegationGap => Some("Sector boundaries need review"),
        Status::Complete | Status::Fallback => None,
    };
    if let Some(status) = status {
        rows.push(("Sectors", status.to_owned()));
        return rows;
    }
    let mut sectors = Vec::new();
    for sector in audit.sectors.iter().take(5) {
        let label = unit_inspector::formation_label(state, Some(sector.corps));
        if sector
            .fallback_phase
            .is_some_and(ech_sim::FallbackPhase::holds_responsibility)
        {
            sectors.push(format!("{label}  ·  Fallback"));
        } else if let (Some(first), Some(last)) = (sector.edges.first(), sector.edges.last()) {
            let (a, b) = (first.friendly(), last.friendly());
            let gaps = state.operational_summary(sector.corps).map_or_else(
                || "Coverage unavailable".to_owned(),
                |s| format!("{} gaps  ·  {} critical", s.coverage_gaps, s.critical_gaps),
            );
            let mut detail = format!(
                "{label}  ·  {} edges\n({}, {}) to ({}, {})\n{gaps}",
                sector.edges.len(),
                a.q(),
                a.r(),
                b.q(),
                b.r()
            );
            if let Some(record) = state.defensive_operation(sector.source) {
                detail.push_str(&format!(
                    "\n{}\n{} reinforcing · {} unmet",
                    priority(record),
                    record.active_reinforcements(),
                    record.unmet_threats()
                ));
            }
            sectors.push(detail);
        } else {
            sectors.push(format!("{label}  ·  No current sector"));
        }
    }
    if sectors.len() < audit.sectors.len() {
        sectors.push(format!(
            "+ {} more in the OOB",
            audit.sectors.len() - sectors.len()
        ));
    }
    if !sectors.is_empty() {
        rows.push(("Corps sectors", sectors.join("\n\n")));
    }
    if let Some(s) = state.operational_summary(army.army) {
        rows.push((
            "Coverage",
            format!(
                "{} windows  ·  {} gaps\n{} critical  ·  {} thin",
                s.frontage, s.coverage_gaps, s.critical_gaps, s.thin
            ),
        ));
    }
    if let Some(d) = state.defensive_operation(source) {
        rows.push((
            "Defence",
            format!(
                "{:?}  ·  {} reserve{}",
                d.intent.posture,
                crate::offensive::reserve_policy_label(d.intent.reserve_policy),
                if d.suspended { "  ·  Suspended" } else { "" }
            ),
        ));
    }
    rows
}

fn brief(children: &[String]) -> String {
    let names = children.iter().take(5).cloned().collect::<Vec<_>>();
    if names.len() < children.len() {
        format!(
            "{}\n+ {} more in the OOB",
            names.join("\n"),
            children.len() - names.len()
        )
    } else if names.is_empty() {
        "None".into()
    } else {
        names.join("\n")
    }
}

fn hq_duty(state: &GameState, id: UnitId) -> &'static str {
    state
        .unit_duty(id)
        .map_or("Duty unavailable", |duty| duty.execution.label())
}

fn headquarters(state: &GameState, summary: &FormationSummary, staffing: bool) -> String {
    let Some((id, position, _)) = summary.hq else {
        return if state
            .oob()
            .command_node_formation(summary.formation)
            .and_then(ech_sim::FormationRecord::hq_unit)
            .is_some()
        {
            "HQ off map".into()
        } else {
            "No physical headquarters".into()
        };
    };
    let mut text = format!(
        "({}, {})  ·  {}",
        position.q(),
        position.r(),
        hq_duty(state, id)
    );
    if staffing && let Some(staff) = state.unit_personnel_status(id) {
        text.push_str(&format!(
            "\n{} / {} staff",
            staff.actual.total(),
            staff.authorised.total()
        ));
    }
    text
}

fn order_status(state: &GameState, id: FormationId) -> String {
    if state.frontage_mission_for_owner(id).is_some() {
        return crate::command_cards::operation_status(state, id).to_owned();
    }
    if let Some(reserve) = state.reserve_formation(id) {
        return format!("Reserve  ·  {} committed", reserve.committed.len());
    }
    let Some(line) = state.front_line_order_for_formation(id) else {
        if state.reinforcement_front(id).is_some() {
            return "Outside superior's frontline".into();
        }
        if let Some(parent) = state.oob().effective_parent(id, state.clock().elapsed())
            && state
                .front_line_order_for_formation(parent.id())
                .is_some_and(|line| line.participating_formations().contains(&id))
        {
            return "On Corps frontline".into();
        }
        return "No owned frontline".into();
    };
    let key = line.id();
    if let Some(fallback) = state
        .fallback_for_source(key)
        .filter(|p| p.phase.holds_responsibility())
    {
        return format!("Fallback  ·  {:?}", fallback.phase);
    }
    if let Some(objective) = state.objective_for_source(key) {
        match objective.phase {
            ech_sim::FrontLineObjectivePhase::Capturing => return "Capture and hold".into(),
            ech_sim::FrontLineObjectivePhase::Holding => return "Hold".into(),
            ech_sim::FrontLineObjectivePhase::Cleared => {}
        }
    }
    if let Some(plan) = state.offensive_plan_for_source(key) {
        return format!(
            "Offensive  ·  {}",
            crate::offensive::plan_phase(state, plan)
        );
    }
    if let Some(delegation) = state.army_delegation(key) {
        return format!("Delegated to {} Corps", delegation.children.len());
    }
    if state.defensive_operation(key).is_some() {
        "Defending frontline"
    } else {
        "Frontline assigned"
    }
    .into()
}
